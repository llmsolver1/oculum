//! Keeps finished results and says which of them still hold. Pure bookkeeping: it knows neither
//! what a result is nor who makes it.
//!
//! - A **kind** of result states in one place what it needs, and which other kinds it is made of.
//! - The **facts** give a number for each need at each place; equal numbers mean equal facts.
//! - The **key** of a result is made of exactly these numbers. So nothing has to be told when
//!   something changes: another fact gives another key, and an old one brings the old result back.
//!   Two moments, steps or views with the same key share one copy.
//! - The results of the longest unused keys go when the memory is full. All can be made again.
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

/// What a kind of result depends on. Make it a `static`, so that it is written down once.
#[derive(Debug)]
pub struct Kind<N: 'static> {
    pub name: &'static str,
    pub needs: &'static [N],
    pub from: &'static [&'static Kind<N>],
}
impl<N: Copy + PartialEq> Kind<N> {
    /// It has to be made again when `need` changes.
    pub fn depends_on(&self, need: N) -> bool {
        self.needs.contains(&need) || self.from.iter().any(|k| k.depends_on(need))
    }
}

/// The state of the world at a place, such as a tile of the screen or of a surface.
pub trait Facts<N, P> {
    fn value(&self, need: N, place: &P) -> u64;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(u64);
impl Key {
    pub fn of<N: Copy, P: Hash>(kind: &Kind<N>, place: &P, facts: &impl Facts<N, P>) -> Key {
        let mut hash = DefaultHasher::new();
        (kind.name, place).hash(&mut hash);
        kind.needs.iter().for_each(|&n| facts.value(n, place).hash(&mut hash));
        kind.from.iter().for_each(|k| Key::of(k, place, facts).hash(&mut hash));
        Key(hash.finish())
    }
}

struct Entry<T> {
    result: T,
    bytes: u64,
    used: u64,
}
pub struct Store<T> {
    entries: HashMap<Key, Entry<T>>,
    limit: u64,
    bytes: u64,
    clock: u64,
}
impl<T> Store<T> {
    /// `limit` in bytes.
    pub fn new(limit: u64) -> Self {
        Self { entries: HashMap::new(), limit, bytes: 0, clock: 0 }
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// The result, if there is one. It counts as used.
    pub fn get(&mut self, key: Key) -> Option<&T> {
        self.clock += 1;
        let entry = self.entries.get_mut(&key)?;
        entry.used = self.clock;
        Some(&entry.result)
    }
    /// Keeps a result. Returns those that had to go for it, so that their memory can be used again.
    pub fn keep(&mut self, key: Key, result: T, bytes: u64) -> Vec<T> {
        self.clock += 1;
        let mut gone = vec![];
        if let Some(old) = self.entries.insert(key, Entry { result, bytes, used: self.clock }) {
            self.bytes -= old.bytes;
            gone.push(old.result);
        }
        self.bytes += bytes;
        // One result that is too large by itself stays: somebody has just asked for it.
        while self.bytes > self.limit && self.entries.len() > 1 {
            let oldest = *self.entries.iter().min_by_key(|e| e.1.used).expect("more than one").0;
            let old = self.entries.remove(&oldest).expect("just found");
            self.bytes -= old.bytes;
            gone.push(old.result);
        }
        gone
    }
    /// The device was lost, and all results with it.
    pub fn clear(&mut self) {
        (self.entries, self.bytes) = (HashMap::new(), 0);
    }
}

/// One slot for each place, such as the tiles of a picture that is drawn over: it holds the newest
/// result only.
#[derive(Clone, Debug, Default)]
pub struct Slots {
    keys: Vec<Option<Key>>,
}
impl Slots {
    /// Takes over the keys of a new picture. Returns the places that have to be made again.
    pub fn renew(&mut self, keys: impl IntoIterator<Item = Key>) -> Vec<usize> {
        let keys: Vec<_> = keys.into_iter().map(Some).collect();
        self.keys.resize(keys.len(), None);
        let stale = (0..keys.len()).filter(|&i| self.keys[i] != keys[i]).collect();
        self.keys = keys;
        stale
    }
    pub fn clear(&mut self) {
        self.keys.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results of a mesh renderer, as the owner's table lists them.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum Need {
        Shape,
        Material,
        Fineness,
        Pose,
        Neighbours,
        Lamp,
        Eye,
    }
    use Need::*;
    static MOVED: Kind<Need> = Kind { name: "moved vertices", needs: &[Shape, Pose], from: &[] };
    static PATTERN: Kind<Need> = Kind { name: "pattern", needs: &[Shape, Material, Fineness], from: &[] };
    static SHADE: Kind<Need> = Kind { name: "shadow and occlusion", needs: &[Neighbours, Lamp, Fineness], from: &[&MOVED] };
    static SOFT: Kind<Need> = Kind { name: "soft light", needs: &[Lamp], from: &[&PATTERN, &SHADE] };
    static SEEN: Kind<Need> = Kind { name: "picture", needs: &[Eye], from: &[&SOFT] };
    static ALL: [&Kind<Need>; 5] = [&MOVED, &PATTERN, &SHADE, &SOFT, &SEEN];

    #[derive(Clone, Default)]
    struct World(HashMap<(Need, u32), u64>);
    impl Facts<Need, u32> for World {
        fn value(&self, need: Need, place: &u32) -> u64 {
            self.0.get(&(need, *place)).copied().unwrap_or(0)
        }
    }

    #[test]
    fn a_change_makes_exactly_the_results_again_that_need_it() {
        let wanted: [(Need, &[&str]); 7] = [
            (Shape, &["moved vertices", "pattern", "shadow and occlusion", "soft light", "picture"]),
            (Material, &["pattern", "soft light", "picture"]),
            (Fineness, &["pattern", "shadow and occlusion", "soft light", "picture"]),
            (Pose, &["moved vertices", "shadow and occlusion", "soft light", "picture"]),
            (Neighbours, &["shadow and occlusion", "soft light", "picture"]),
            (Lamp, &["shadow and occlusion", "soft light", "picture"]),
            (Eye, &["picture"]),
        ];
        for (need, wanted) in wanted {
            let (before, mut after) = (World::default(), World::default());
            after.0.insert((need, 3), 1);
            let again = |place: u32| ALL.iter().filter(|k| Key::of(k, &place, &before) != Key::of(k, &place, &after)).map(|k| k.name).collect::<Vec<_>>();
            assert_eq!(again(3), wanted, "{need:?}");
            assert_eq!(again(4), Vec::<&str>::new(), "another place is not touched");
            assert_eq!(ALL.iter().filter(|k| k.depends_on(need)).map(|k| k.name).collect::<Vec<_>>(), wanted);
        }
    }

    #[test]
    fn a_state_that_comes_back_brings_its_result_back() {
        let mut store = Store::new(1_000);
        let mut made = 0;
        // A valve opens and closes three times: four poses, one copy of each.
        for beat in 0..3 {
            for pose in [0, 1, 2, 3, 2, 1] {
                let world = World([((Pose, 0), pose)].into());
                let key = Key::of(&SEEN, &0, &world);
                if store.get(key).is_none() {
                    made += 1;
                    assert!(store.keep(key, pose, 10).is_empty());
                }
                assert_eq!(store.get(key), Some(&pose), "beat {beat}");
            }
        }
        assert_eq!((made, store.len(), store.bytes()), (4, 4, 40));
    }

    #[test]
    fn memory_is_limited_and_the_longest_unused_goes() {
        let key = |i: u64| Key::of(&SEEN, &0, &World([((Pose, 0), i)].into()));
        let mut store = Store::new(100);
        for i in 0..3 {
            assert!(store.keep(key(i), i, 30).is_empty());
        }
        store.get(key(0));
        assert_eq!(store.keep(key(3), 3, 30), [1]);
        assert_eq!(store.keep(key(0), 9, 30), [0], "a new one takes the place of the old");
        assert!(store.get(key(1)).is_none() && store.get(key(0)) == Some(&9));
        // Too large by itself: it stays alone.
        assert_eq!(store.keep(key(4), 4, 500).len(), 3);
        assert_eq!((store.len(), store.bytes()), (1, 500));
        store.clear();
        assert!(store.is_empty() && store.bytes() == 0);
    }

    #[test]
    fn a_picture_drawn_over_knows_its_stale_tiles() {
        let keys = |poses: [u64; 4]| poses.into_iter().enumerate().map(|(i, p)| Key::of(&SEEN, &(i as u32), &World([((Pose, i as u32), p)].into()))).collect::<Vec<_>>();
        let mut slots = Slots::default();
        assert_eq!(slots.renew(keys([0; 4])), [0, 1, 2, 3]);
        assert_eq!(slots.renew(keys([0; 4])), Vec::<usize>::new());
        assert_eq!(slots.renew(keys([0, 5, 0, 1])), [1, 3]);
        // Only the newest is there: going back means drawing again.
        assert_eq!(slots.renew(keys([0; 4])), [1, 3]);
        slots.clear();
        assert_eq!(slots.renew(keys([0; 4])).len(), 4);
    }
}
