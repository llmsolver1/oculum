//! Finished tubes, kept by what they depend on: line, size on the screen, ends and wall. The
//! direction of the view is not among it, so a turn makes nothing again.
use crate::{
    End, Mesh, Tree, V3, View, Wall,
    tube::one,
};
use std::{collections::HashMap, rc::Rc};

/// Sizes at which tubes are made: steps of a quarter octave, always the finer one.
pub fn level(scale: f32) -> f32 {
    ((scale.max(1.).log2() * 4. - 1e-3).ceil() / 4.).exp2()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    line: u32,
    /// Allowed error in units of 1/16 octave.
    error: i32,
    /// Which ends are joined to another line that is shown.
    joined: [bool; 2],
    open: bool,
}
struct Kept {
    mesh: Rc<Mesh>,
    used: u64,
}

/// One tube to draw.
pub struct Drawn {
    pub part: u32,
    pub mesh: Rc<Mesh>,
    /// Stays the same as long as the tube does, and is never given to another one.
    pub key: u64,
}
pub struct Picture {
    pub draws: Vec<Drawn>,
    /// Tubes that had to be made.
    pub made: usize,
}

pub struct Store {
    pub tree: Tree,
    wall: Box<dyn Fn(u32) -> Wall>,
    kept: HashMap<Key, (u64, Kept)>,
    now: u64,
    next: u64,
}

fn bytes(m: &Mesh) -> usize {
    m.pos.len() * 24 + m.tris.len() * 12
}

impl Store {
    pub fn new(tree: Tree, wall: impl Fn(u32) -> Wall + 'static) -> Self {
        Self { tree, wall: Box::new(wall), kept: HashMap::new(), now: 0, next: 0 }
    }

    /// The tubes of a picture. `scale`: pixels for a metre; `sees`: whether a box is in it.
    pub fn draw(&mut self, view: View, scale: f32, shown: impl Fn(u32) -> bool, sees: impl Fn([V3; 2]) -> bool) -> Picture {
        self.now += 1;
        let scale = level(scale);
        let error = ((view.error / scale).log2() * 16.).round() as i32;
        let (mut draws, mut made) = (vec![], 0);
        for i in 0..self.tree.lines.len() {
            let part = self.tree.lines[i].part;
            if !shown(part) || !sees(self.tree.bounds[i]) {
                continue;
            }
            let ends = self.tree.ends_among(i, &shown);
            let key = Key { line: i as u32, error, joined: ends.map(|e| e != End::Free), open: view.open };
            let (id, kept) = self.kept.entry(key).or_insert_with(|| {
                let mut mesh = Mesh::default();
                one(&self.tree, i, ends, view, scale, (self.wall)(part), &mut mesh);
                made += 1;
                self.next += 1;
                (self.next, Kept { mesh: Rc::new(mesh), used: 0 })
            });
            kept.used = self.now;
            draws.push(Drawn { part, mesh: kept.mesh.clone(), key: *id });
        }
        Picture { draws, made }
    }

    pub fn bytes(&self) -> usize {
        self.kept.values().map(|k| bytes(&k.1.mesh)).sum()
    }
    /// Lets the tubes go that were not needed for longest, until the rest fits into `most` bytes.
    /// Those of the last picture stay.
    pub fn trim(&mut self, most: usize) {
        let mut old: Vec<_> = self.kept.iter().filter(|k| k.1.1.used < self.now).map(|(key, k)| (k.1.used, k.0, *key)).collect();
        old.sort_unstable_by_key(|o| (o.0, o.1));
        let mut total = self.bytes();
        for (_, _, key) in old {
            if total <= most {
                break;
            }
            total -= bytes(&self.kept.remove(&key).unwrap().1.mesh);
        }
    }
}
