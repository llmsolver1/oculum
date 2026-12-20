//! Pure block scheduler: priority, dedupe, concurrency limit, retries and byte accounting.

use super::MANIFEST;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Shell,
    Registry,
    Anatomy,
    Mri,
    Detail,
    Extras,
    Scans,
    Volumes,
    Voxels,
    Sections,
    Exams,
    Radiograph,
    Archive,
}

impl Group {
    pub const ALL: [Group; 13] = [
        Group::Shell,
        Group::Registry,
        Group::Anatomy,
        Group::Mri,
        Group::Detail,
        Group::Extras,
        Group::Scans,
        Group::Volumes,
        Group::Voxels,
        Group::Sections,
        Group::Exams,
        Group::Radiograph,
        Group::Archive,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Group::Shell => "Shell",
            Group::Registry => "Registry",
            Group::Anatomy => "Anatomy",
            Group::Mri => "MR-Eye",
            Group::Detail => "Detail meshes",
            Group::Extras => "Extras",
            Group::Scans => "Scans",
            Group::Volumes => "CT volumes",
            Group::Voxels => "Voxels",
            Group::Sections => "Sections",
            Group::Exams => "Exams",
            Group::Radiograph => "Radiographs",
            Group::Archive => "Archive",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Group::Shell => "Interface shell, fonts and icons",
            Group::Registry => "Catalogue and search index",
            Group::Anatomy => "Whole-body reference meshes",
            Group::Mri => "MR-Eye templates and orbital atlas",
            Group::Detail => "Z-Anatomy detail meshes and attachments",
            Group::Extras => "Supplemental anatomical regions",
            Group::Scans => "Brain, abdominal and hip MRI scans",
            Group::Volumes => "CT volumes and segmentation crops",
            Group::Voxels => "Labelled voxel specimens",
            Group::Sections => "Visible Human cryosections",
            Group::Exams => "Teaching specimen exams",
            Group::Radiograph => "Radiographic studies",
            Group::Archive => "Historical atlas plates",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Raw,
    #[allow(dead_code)]
    Gzip,
}

pub struct BlockSpec {
    pub id: &'static str,
    pub url: &'static str,
    pub group: Group,
    pub priority: u8,
    pub bytes: u32,
    pub hash: &'static str,
    pub codec: Codec,
    pub deps: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockState {
    Idle,
    Queued,
    Loading,
    /// Fetched from the network once in this session; content-addressed and persistent.
    Ready,
    /// Served from the browser Cache Storage without a network round trip.
    Cached,
    Error,
}

impl BlockState {
    pub const fn done(self) -> bool {
        matches!(self, BlockState::Ready | BlockState::Cached)
    }
}

/// A coarse view's content requirement. Each navigable family requests only its own blocks.
#[derive(Clone, Copy, Debug)]
pub struct ViewNeed {
    pub name: &'static str,
    pub registry: bool,
    pub groups: &'static [Group],
}

pub const VIEW_TAGS: &[ViewNeed] = &[
    ViewNeed { name: "home", registry: true, groups: &[Group::Anatomy] },
    ViewNeed { name: "eye", registry: false, groups: &[Group::Mri, Group::Detail] },
    ViewNeed { name: "imaging", registry: false, groups: &[Group::Scans, Group::Volumes, Group::Radiograph, Group::Exams] },
    ViewNeed { name: "voxels", registry: false, groups: &[Group::Voxels, Group::Sections] },
    ViewNeed { name: "library", registry: false, groups: &[Group::Extras, Group::Archive] },
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub total: usize,
    pub cached: usize,
    pub ready: usize,
    pub loading: usize,
    pub queued: usize,
    pub failed: usize,
    pub bytes_total: u64,
    pub bytes_local: u64,
    pub bytes_cached: u64,
}

impl Stats {
    pub fn done(self) -> usize {
        self.cached + self.ready
    }
    pub fn fraction(self) -> f32 {
        if self.bytes_total == 0 {
            return 1.0;
        }
        (self.bytes_local as f64 / self.bytes_total as f64).clamp(0.0, 1.0) as f32
    }
}

pub struct Scheduler {
    states: Vec<BlockState>,
    order: Vec<u32>,
    loading: u8,
    max_concurrent: u8,
    clock: u32,
    bytes_local: u64,
    bytes_cached: u64,
    attempts: Vec<u8>,
}

const MAX_ATTEMPTS: u8 = 3;

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            states: vec![BlockState::Idle; MANIFEST.len()],
            order: vec![0; MANIFEST.len()],
            loading: 0,
            max_concurrent: 4,
            clock: 0,
            bytes_local: 0,
            bytes_cached: 0,
            attempts: vec![0; MANIFEST.len()],
        }
    }

    pub fn max_concurrent(&self) -> usize {
        (self.max_concurrent as usize).saturating_sub(self.loading as usize)
    }

    pub fn active(&self) -> bool {
        self.states
            .iter()
            .any(|s| matches!(s, BlockState::Queued | BlockState::Loading))
    }

    pub fn state(&self, idx: usize) -> BlockState {
        self.states.get(idx).copied().unwrap_or(BlockState::Idle)
    }

    pub fn index_of(id: &str) -> Option<usize> {
        MANIFEST.iter().position(|b| b.id == id)
    }

    fn enqueue(&mut self, idx: usize) -> bool {
        match self.states[idx] {
            BlockState::Idle | BlockState::Error => {
                self.states[idx] = BlockState::Queued;
                self.clock = self.clock.wrapping_add(1);
                self.order[idx] = self.clock;
                true
            }
            _ => false,
        }
    }

    /// Queue every block in a group. Idempotent; already-loaded blocks are untouched.
    pub fn request_group(&mut self, group: Group) -> bool {
        let mut changed = false;
        for (idx, b) in MANIFEST.iter().enumerate() {
            if b.group == group {
                changed |= self.enqueue(idx);
            }
        }
        changed
    }

    pub fn request_id(&mut self, id: &str) -> bool {
        Self::index_of(id).is_some_and(|i| self.enqueue(i))
    }

    /// Pick up to `slots` queued blocks, lowest priority value first, then manifest order.
    /// Marks them Loading and returns their manifest indices.
    pub fn next_jobs(&mut self, slots: usize) -> Vec<usize> {
        let slots = slots.min((self.max_concurrent as usize).saturating_sub(self.loading as usize));
        let mut queued: Vec<(u8, usize)> = self
            .states
            .iter()
            .enumerate()
            .filter(|(_, s)| **s == BlockState::Queued)
            .map(|(i, _)| (MANIFEST[i].priority, i))
            .collect();
        queued.sort_unstable();
        let chosen: Vec<usize> = queued.into_iter().take(slots).map(|(_, i)| i).collect();
        for &i in &chosen {
            self.states[i] = BlockState::Loading;
            self.loading = self.loading.saturating_add(1);
        }
        chosen
    }

    /// Complete a started job. `Ok((bytes, from_cache))` records cache vs network bytes; `Err`
    /// re-queues up to `MAX_ATTEMPTS`, then marks Error.
    pub fn complete(&mut self, idx: usize, result: Result<(u32, bool), ()>) {
        if idx >= self.states.len() || self.states[idx] != BlockState::Loading {
            return;
        }
        self.loading = self.loading.saturating_sub(1);
        self.clock = self.clock.wrapping_add(1);
        self.order[idx] = self.clock;
        match result {
            Ok((bytes, cached)) => {
                self.states[idx] = if cached { BlockState::Cached } else { BlockState::Ready };
                self.bytes_local = self.bytes_local.saturating_add(u64::from(bytes));
                if cached {
                    self.bytes_cached = self.bytes_cached.saturating_add(u64::from(bytes));
                }
            }
            Err(()) => {
                self.attempts[idx] = self.attempts[idx].saturating_add(1);
                self.states[idx] = if self.attempts[idx] < MAX_ATTEMPTS {
                    BlockState::Queued
                } else {
                    BlockState::Error
                };
            }
        }
    }

    /// Put failed blocks back in the queue (explicit retry).
    pub fn retry_failed(&mut self) -> bool {
        let mut changed = false;
        for (idx, s) in self.states.iter_mut().enumerate() {
            if *s == BlockState::Error {
                *s = BlockState::Queued;
                self.attempts[idx] = 0;
                changed = true;
            }
        }
        changed
    }

    pub fn stats(&self) -> Stats {
        let mut st = Stats {
            total: MANIFEST.len(),
            bytes_local: self.bytes_local,
            bytes_cached: self.bytes_cached,
            bytes_total: MANIFEST.iter().map(|b| u64::from(b.bytes)).sum(),
            ..Stats::default()
        };
        for s in &self.states {
            match s {
                BlockState::Cached => st.cached += 1,
                BlockState::Ready => st.ready += 1,
                BlockState::Loading => st.loading += 1,
                BlockState::Queued => st.queued += 1,
                BlockState::Error => st.failed += 1,
                BlockState::Idle => {}
            }
        }
        st
    }

    pub fn max_attempts() -> u8 {
        MAX_ATTEMPTS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_state(s: &Scheduler, st: BlockState) -> usize {
        s.states.iter().filter(|x| **x == st).count()
    }

    #[test]
    fn dedupes_requests_and_prioritises_registry() {
        let mut s = Scheduler::new();
        assert!(s.request_group(Group::Registry));
        assert!(!s.request_group(Group::Registry), "second request is a no-op");
        let jobs = s.next_jobs(4);
        assert_eq!(jobs.len(), 1);
        assert_eq!(MANIFEST[jobs[0]].group, Group::Registry);
        assert_eq!(count_state(&s, BlockState::Loading), 1);
    }

    #[test]
    fn priority_and_concurrency_limit_are_respected() {
        let mut s = Scheduler::new();
        s.request_group(Group::Archive);
        s.request_group(Group::Registry);
        s.request_group(Group::Anatomy);
        let jobs = s.next_jobs(99);
        assert_eq!(jobs.len(), 4, "concurrency budget is 4");
        let priorities: Vec<u8> = jobs.iter().map(|&i| MANIFEST[i].priority).collect();
        assert!(priorities.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(MANIFEST[jobs[0]].group, Group::Registry);
        // Filling all slots blocks further dispatch until a completion frees a slot.
        assert!(s.next_jobs(4).is_empty());
        s.complete(jobs[0], Ok((MANIFEST[jobs[0]].bytes, false)));
        assert_eq!(s.next_jobs(1).len(), 1);
    }

    #[test]
    fn failures_retry_then_error_and_explicit_retry_recovers() {
        let mut s = Scheduler::new();
        s.request_group(Group::Registry);
        let idx = s.next_jobs(1)[0];
        for attempt in 1..Scheduler::max_attempts() {
            s.complete(idx, Err(()));
            assert_eq!(s.state(idx), BlockState::Queued, "retry {attempt}");
            assert_eq!(s.next_jobs(1), vec![idx]);
        }
        s.complete(idx, Err(()));
        assert_eq!(s.state(idx), BlockState::Error);
        assert_eq!(s.stats().failed, 1);
        assert!(s.retry_failed());
        assert_eq!(s.state(idx), BlockState::Queued);
    }

    #[test]
    fn cache_hits_are_accounted_separately_from_network_bytes() {
        let mut s = Scheduler::new();
        s.request_group(Group::Registry);
        let idx = s.next_jobs(1)[0];
        let bytes = MANIFEST[idx].bytes;
        s.complete(idx, Ok((bytes, true)));
        let st = s.stats();
        assert_eq!(st.cached, 1);
        assert_eq!(st.ready, 0);
        assert_eq!(st.bytes_cached, u64::from(bytes));
        assert_eq!(st.bytes_local, u64::from(bytes));
        assert_eq!(st.fraction(), (f64::from(bytes) / st.bytes_total as f64) as f32);
        // Cached blocks are not requested again.
        assert!(!s.request_group(Group::Registry));
    }
}
