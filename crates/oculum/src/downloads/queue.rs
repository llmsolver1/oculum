//! Decides which file to fetch next. No clock, network or browser calls in here.
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// Why a file is wanted, most urgent first. What the current view needs is fetched by the view
/// itself, and everything here waits for it: see [`Conditions::busy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// One click away.
    Next,
    /// The rest of the open system.
    System,
    /// Other systems.
    Rest,
    /// The offline copy the reader asked for.
    Copy,
}

#[derive(Clone, Copy, Debug)]
pub struct Conditions {
    /// The reader is moving something, or something visible is loading.
    pub busy: bool,
    /// Data saver, a cellular or a slow connection.
    pub metered: bool,
    /// Downloads at once.
    pub lanes: usize,
    /// The service worker runs, so there is a place to keep files.
    pub keeps: bool,
}

/// Most that one visit fetches without being asked, in bytes.
pub const AHEAD: u64 = 64_000_000;
const TRIES: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Stored now, or already there (`hit`).
    Kept { hit: bool },
    /// The browser was asked to load it, and may keep it for a while or not. It is not stored.
    Hinted,
    Failed,
    /// The browser refuses to store more.
    Full,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyState {
    #[default]
    None,
    Running,
    Done,
    /// Some files could not be fetched.
    Incomplete,
    Full,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub files: usize,
    pub of_files: usize,
    pub bytes: u64,
    pub of_bytes: u64,
    /// Fetched from the network, not found in the store.
    pub fetched: u64,
}

impl Progress {
    pub fn fraction(self) -> f32 {
        if self.of_bytes == 0 { 0.0 } else { (self.bytes as f64 / self.of_bytes as f64) as f32 }
    }
}

type Path = Rc<str>;

#[derive(Default)]
pub struct Queue {
    /// Every file of this build and its size.
    sizes: BTreeMap<Path, u64>,
    wanted: Vec<(Need, Path)>,
    copy: Vec<Path>,
    active: Vec<(Need, Path)>,
    kept: BTreeSet<Path>,
    /// Asked for without a place to keep them: not again ahead, but the offline copy needs them.
    hinted: BTreeSet<Path>,
    /// Counted along, because every frame of the page asks for it.
    done: Progress,
    tries: BTreeMap<Path, u8>,
    ahead: u64,
    fetched: u64,
    pub state: CopyState,
}

/// Program files first, then models, then studies: an interrupted copy is most useful that way.
fn rank(path: &str) -> u8 {
    let mesh = path.ends_with(".mesh") || path.ends_with(".surface");
    match path {
        p if !p.starts_with("anatomy/") && !p.starts_with("packs/") => 0,
        p if p.contains("survey-") => 1,
        p if p.starts_with("packs/") => 2,
        _ if mesh => 3,
        _ => 4,
    }
}

impl Queue {
    pub fn ready(&self) -> bool {
        !self.sizes.is_empty()
    }

    pub fn set_files(&mut self, files: impl IntoIterator<Item = (String, u64)>) {
        self.sizes = files.into_iter().map(|(path, bytes)| (path.into(), bytes)).collect();
        self.done = self.count();
    }

    /// Replace the automatic downloads. Called when the view changes. The offline copy stays.
    pub fn plan<'a>(&mut self, files: impl IntoIterator<Item = (Need, &'a str)>) {
        self.wanted.clear();
        self.add(files);
    }

    /// More files for the same view. The order within one need is the order they came in.
    pub fn add<'a>(&mut self, files: impl IntoIterator<Item = (Need, &'a str)>) {
        for (need, path) in files {
            match self.wanted.iter_mut().find(|(_, p)| **p == *path) {
                Some((known, _)) => *known = need.min(*known),
                None => self.wanted.push((need, path.into())),
            }
        }
        self.wanted.sort_by_key(|(need, _)| *need);
    }

    pub fn start_copy(&mut self) {
        self.copy = self.sizes.keys().cloned().collect();
        self.copy.sort_by_key(|path| (rank(path), path.clone()));
        self.tries.clear();
        self.fetched = 0;
        // Ask for every file again: only the service worker knows what is stored. It answers at once
        // for a file that is there.
        self.kept.clear();
        self.done = self.count();
        self.state = CopyState::Running;
        self.settle();
    }

    /// Stop. Files that are already stored stay.
    pub fn cancel_copy(&mut self) {
        self.copy.clear();
        self.state = CopyState::None;
    }

    fn open(&self, path: &Path) -> bool {
        !self.kept.contains(path)
            && self.tries.get(path).is_none_or(|n| *n < TRIES)
            && !self.active.iter().any(|(_, p)| p == path)
    }

    fn pick(&self, c: &Conditions) -> Option<(Need, Path)> {
        let size = |path: &Path| self.sizes.get(path).copied();
        let ahead = self.wanted.iter().filter(|(need, path)| {
            let Some(bytes) = size(path) else { return false };
            self.open(path)
                && !self.hinted.contains(path)
                && (*need == Need::Next || (c.keeps && !c.metered && self.ahead + bytes <= AHEAD))
        });
        let copy = self.copy.iter().filter(|path| c.keeps && self.open(path));
        ahead.cloned().chain(copy.map(|path| (Need::Copy, path.clone()))).next()
    }

    /// The next file to fetch, now marked as running.
    pub fn next(&mut self, c: &Conditions) -> Option<Rc<str>> {
        if c.busy || self.active.len() >= c.lanes {
            return None;
        }
        let (need, path) = self.pick(c)?;
        self.active.push((need, path.clone()));
        Some(path)
    }

    /// Nothing runs and nothing would start even if the reader were resting.
    pub fn idle(&self, c: &Conditions) -> bool {
        self.active.is_empty() && self.pick(&Conditions { busy: false, ..*c }).is_none()
    }

    pub fn finish(&mut self, path: &str, outcome: Outcome) {
        let Some(at) = self.active.iter().position(|(_, p)| &**p == path) else { return };
        let (need, path) = self.active.swap_remove(at);
        match outcome {
            Outcome::Kept { hit } => {
                if !hit {
                    let bytes = self.sizes.get(&path).copied().unwrap_or(0);
                    self.fetched += bytes;
                    if need != Need::Copy {
                        self.ahead += bytes;
                    }
                }
                let bytes = self.sizes.get(&path).copied();
                if self.kept.insert(path) && let Some(bytes) = bytes {
                    self.done.files += 1;
                    self.done.bytes += bytes;
                }
            }
            Outcome::Hinted => {
                self.ahead += self.sizes.get(&path).copied().unwrap_or(0);
                self.hinted.insert(path);
            }
            Outcome::Failed => *self.tries.entry(path).or_default() += 1,
            Outcome::Full => {
                // Nothing more fits: stop everything that would only be stored.
                self.wanted.clear();
                self.copy.clear();
                if self.state == CopyState::Running {
                    self.state = CopyState::Full;
                }
            }
        }
        self.settle();
    }

    fn settle(&mut self) {
        if self.state != CopyState::Running || !self.active.is_empty() {
            return;
        }
        if self.copy.iter().all(|path| self.kept.contains(path)) {
            self.state = CopyState::Done;
        } else if !self.copy.iter().any(|path| self.open(path)) {
            self.state = CopyState::Incomplete;
        }
    }

    pub fn progress(&self) -> Progress {
        Progress { fetched: self.fetched, ..self.done }
    }
    /// Goes through every file of the site.
    fn count(&self) -> Progress {
        let mut p = Progress::default();
        for (path, bytes) in &self.sizes {
            p.of_files += 1;
            p.of_bytes += bytes;
            if self.kept.contains(path) {
                p.files += 1;
                p.bytes += bytes;
            }
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Conditions = Conditions { busy: false, metered: false, lanes: 2, keeps: true };
    const KEPT: Outcome = Outcome::Kept { hit: false };

    fn queue(files: &[(&str, u64)]) -> Queue {
        let mut q = Queue::default();
        q.set_files(files.iter().map(|(p, b)| (p.to_string(), *b)));
        q
    }
    fn drain(q: &mut Queue, c: Conditions) -> Vec<String> {
        let mut order = vec![];
        while let Some(path) = q.next(&c) {
            order.push(path.to_string());
            q.finish(&path, KEPT);
        }
        assert!(q.idle(&c));
        order
    }

    /// What is counted along is what a count of all files gives.
    #[test]
    fn progress_is_counted_along() {
        let mut q = queue(&[("a", 1), ("b", 20), ("c", 300)]);
        q.plan([(Need::Next, "a"), (Need::Next, "b"), (Need::Next, "c")]);
        for outcome in [KEPT, Outcome::Kept { hit: true }, Outcome::Failed, KEPT] {
            let Some(path) = q.next(&REST) else { panic!() };
            q.finish(&path, outcome);
            assert_eq!(q.progress(), Progress { fetched: q.fetched, ..q.count() });
        }
        assert_eq!((q.progress().files, q.progress().bytes), (3, 321));
        // A list that comes later counts what is there already.
        q.set_files([("a".to_string(), 1), ("d".to_string(), 4000)]);
        assert_eq!((q.progress().files, q.progress().of_files, q.progress().of_bytes), (1, 2, 4001));
    }

    #[test]
    fn one_click_away_comes_before_the_system_and_other_systems() {
        let mut q = queue(&[("a", 1), ("b", 1), ("c", 1), ("d", 1)]);
        q.plan([(Need::Rest, "a"), (Need::System, "b"), (Need::Next, "c"), (Need::Next, "d"), (Need::Rest, "c")]);
        assert_eq!(drain(&mut q, REST), ["c", "d", "b", "a"]);
        q.plan([(Need::Next, "a")]);
        assert_eq!(drain(&mut q, REST), Vec::<String>::new(), "nothing is fetched twice");
        let mut q = queue(&[("a", 1), ("b", 1), ("c", 1)]);
        q.plan([(Need::System, "a")]);
        q.add([(Need::Rest, "b"), (Need::Rest, "a"), (Need::Next, "c")]);
        assert_eq!(drain(&mut q, REST), ["c", "a", "b"]);
    }

    #[test]
    fn it_waits_while_the_reader_moves_or_a_view_loads() {
        let mut q = queue(&[("a", 1)]);
        q.plan([(Need::Next, "a")]);
        let busy = Conditions { busy: true, ..REST };
        assert_eq!(q.next(&busy), None);
        assert!(!q.idle(&busy), "work remains, so the caller must come back");
        assert_eq!(q.next(&REST).as_deref(), Some("a"));
    }

    #[test]
    fn metered_connections_fetch_only_what_is_one_click_away() {
        let mut q = queue(&[("next", 90_000_000), ("system", 1), ("rest", 1)]);
        q.plan([(Need::Next, "next"), (Need::System, "system"), (Need::Rest, "rest")]);
        assert_eq!(drain(&mut q, Conditions { metered: true, ..REST }), ["next"]);
        // Without a service worker nothing can be kept for later either.
        let mut q = queue(&[("next", 1), ("rest", 1)]);
        q.plan([(Need::Next, "next"), (Need::Rest, "rest")]);
        assert_eq!(drain(&mut q, Conditions { keeps: false, ..REST }), ["next"]);
    }

    #[test]
    fn a_visit_fetches_a_limited_amount_unasked() {
        let mut q = queue(&[("a", AHEAD / 2), ("b", AHEAD), ("c", AHEAD / 2), ("d", 1)]);
        q.plan([(Need::System, "a"), (Need::System, "b"), (Need::Rest, "c"), (Need::Rest, "d")]);
        assert_eq!(drain(&mut q, REST), ["a", "c"]);
        assert_eq!(q.state, CopyState::None, "the full copy never starts by itself");
    }

    #[test]
    fn lanes_limit_what_runs_at_once() {
        let mut q = queue(&[("a", 1), ("b", 1), ("c", 1)]);
        q.plan([(Need::Next, "a"), (Need::Next, "b"), (Need::Next, "c")]);
        assert!(q.next(&REST).is_some() && q.next(&REST).is_some());
        assert_eq!(q.next(&REST), None);
        q.finish("a", KEPT);
        assert_eq!(q.next(&REST).as_deref(), Some("c"));
    }

    #[test]
    fn the_copy_covers_every_file_and_works_on_a_metered_connection() {
        let mut q = queue(&[("anatomy/volumes/x.ctz", 200_000_000), ("anatomy/y.mesh", 5), ("app.js", 3)]);
        q.start_copy();
        let metered = Conditions { metered: true, ..REST };
        assert_eq!(drain(&mut q, metered), ["app.js", "anatomy/y.mesh", "anatomy/volumes/x.ctz"]);
        assert_eq!(q.state, CopyState::Done);
        let p = q.progress();
        assert_eq!((p.files, p.of_files, p.bytes, p.fraction()), (3, 3, 200_000_008, 1.0));
    }

    #[test]
    fn the_copy_can_be_cancelled_and_resumed() {
        let mut q = queue(&[("a", 1), ("b", 1)]);
        q.start_copy();
        let first = q.next(&REST).unwrap();
        q.cancel_copy();
        q.finish(&first, KEPT);
        assert_eq!((q.state, q.next(&REST)), (CopyState::None, None));
        // Every file is asked for again. What is stored costs no download.
        q.start_copy();
        assert_eq!(q.progress().files, 0);
        assert_eq!(drain(&mut q, REST), ["a", "b"]);
        assert_eq!(q.state, CopyState::Done);
    }

    /// On a first visit files are asked for before the service worker can store them.
    #[test]
    fn the_copy_does_not_count_what_was_only_hinted() {
        let mut q = queue(&[("a", 1), ("b", 1)]);
        q.plan([(Need::Next, "a")]);
        let path = q.next(&Conditions { keeps: false, ..REST }).unwrap();
        q.finish(&path, Outcome::Hinted);
        assert_eq!(q.next(&REST), None, "it is not asked for ahead twice");
        assert_eq!(q.progress().files, 0);
        q.start_copy();
        assert_eq!(drain(&mut q, REST), ["a", "b"]);
        assert_eq!((q.state, q.progress().files), (CopyState::Done, 2));
    }

    #[test]
    fn failures_are_reported_and_can_be_tried_again() {
        let mut q = queue(&[("a", 1), ("b", 1)]);
        q.start_copy();
        while let Some(path) = q.next(&REST) {
            q.finish(&path, if &*path == "a" { Outcome::Failed } else { KEPT });
        }
        assert_eq!(q.state, CopyState::Incomplete);
        q.start_copy();
        assert_eq!(drain(&mut q, REST), ["a", "b"]);
        assert_eq!(q.state, CopyState::Done);

        let mut q = queue(&[("a", 1), ("b", 1)]);
        q.start_copy();
        let path = q.next(&REST).unwrap();
        q.finish(&path, Outcome::Full);
        assert_eq!((q.state, q.next(&REST)), (CopyState::Full, None));
    }
}
