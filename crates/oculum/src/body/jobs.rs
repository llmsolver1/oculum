//! What the page has asked the render worker for, free of browser types so that every rule
//! here is tested natively.
//!
//! - **The stage** is a standing order: the newest view counts, and there is no reply to wait
//!   for. The page only remembers what each view was, for the news about it.
//! - **Jobs** beside the stage (previews, compiling ahead) end in exactly one reply each.
//! - **Ids** only grow, whatever they are for. News about something older than what is known
//!   is ignored, so nothing late can undo anything.
//! - **Life**: everything sent is answered at once or by a regular sign of life. Silence after
//!   a question means that the worker is dead.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub(crate) type Id = u32;

/// Where the result of a job goes. Each slot has at most one job open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(usize)]
pub(crate) enum Slot {
    /// A rail preview.
    Thumb,
    /// Getting a scene ready before it is opened.
    Warm,
}
const ALL: [Slot; 2] = [Slot::Thumb, Slot::Warm];
/// Views remembered while the worker is behind. News about older ones is of no use.
const NOTES: usize = 240;

/// The page's side. `N`: what a view was. `J`: a job, kept until its reply.
pub(crate) struct Client<N, J> {
    next: Id,
    ready: bool,
    /// When the worker last said anything, and when it was last asked something.
    heard: f64,
    asked: f64,
    /// Views without news so far, oldest first.
    notes: VecDeque<(Id, N)>,
    /// The view on the stage.
    shown: Option<(Id, N)>,
    slots: [Option<(Id, J)>; ALL.len()],
}

impl<N: Clone, J: Clone> Client<N, J> {
    pub(crate) const fn new() -> Self {
        Self { next: 1, ready: false, heard: 0., asked: 0., notes: VecDeque::new(), shown: None, slots: [const { None }; ALL.len()] }
    }
    fn id(&mut self) -> Id {
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        id
    }
    fn ask(&mut self, now: f64) {
        if self.ready && self.asked <= self.heard {
            self.asked = now;
        }
    }

    /// The stage shows something else from now on. Returns the id to send it with.
    pub(crate) fn show(&mut self, note: N, now: f64) -> Id {
        let id = self.id();
        if self.notes.len() == NOTES {
            // Keep the newest and thin out the rest.
            let mut keep = false;
            self.notes.retain(|_| {
                keep = !keep;
                keep
            });
        }
        self.notes.push_back((id, note));
        self.ask(now);
        id
    }
    /// A picture of view `id` is on the stage. Returns what the view was, unless a newer one
    /// is known to be there.
    pub(crate) fn news(&mut self, id: Id) -> Option<N> {
        if let Some((known, note)) = &self.shown
            && *known >= id
        {
            return (*known == id).then(|| note.clone());
        }
        while self.notes.front().is_some_and(|(older, _)| *older < id) {
            self.notes.pop_front();
        }
        let (_, note) = self.notes.pop_front_if(|(found, _)| *found == id)?;
        self.shown = Some((id, note.clone()));
        Some(note)
    }
    /// The newest view, whether it has a picture or not.
    pub(crate) fn wanted(&self) -> Option<(Id, &N)> {
        self.notes.back().or(self.shown.as_ref()).map(|(id, note)| (*id, note))
    }
    /// The stage is not visible any more.
    pub(crate) fn hide(&mut self) {
        self.notes.clear();
        self.shown = None;
    }

    pub(crate) fn idle(&self, slot: Slot) -> bool {
        self.slots[slot as usize].is_none()
    }
    /// Asks for `job`, instead of what the slot was waiting for. Returns the id to send it
    /// with, or `None` while the worker is still starting (see [`Self::connected`]).
    pub(crate) fn request(&mut self, slot: Slot, job: J, now: f64) -> Option<Id> {
        let id = self.id();
        self.slots[slot as usize] = Some((id, job));
        self.ask(now);
        self.ready.then_some(id)
    }
    /// Job `id` ended. The id is compared before anything is taken, so a late reply for a
    /// cancelled job cannot touch the request that replaced it.
    pub(crate) fn finish(&mut self, id: Id) -> Option<(Slot, J)> {
        let slot = ALL.into_iter().find(|&s| self.slots[s as usize].as_ref().is_some_and(|(open, _)| *open == id))?;
        self.slots[slot as usize].take().map(|(_, job)| (slot, job))
    }
    /// Forgets all jobs. Returns the first id that is still wanted, to tell the worker.
    pub(crate) fn cancel(&mut self) -> Option<Id> {
        let any = self.slots.iter().any(Option::is_some);
        self.slots = [const { None }; ALL.len()];
        (any && self.ready).then_some(self.next)
    }

    /// The worker is up. Returns the jobs it has to be told about, oldest first.
    pub(crate) fn connected(&mut self, now: f64) -> Vec<(Id, Slot, J)> {
        self.ready = true;
        (self.heard, self.asked) = (now, now);
        let mut open: Vec<_> = ALL.into_iter().filter_map(|s| self.slots[s as usize].clone().map(|(id, job)| (id, s, job))).collect();
        open.sort_by_key(|(id, ..)| *id);
        if !open.is_empty() {
            self.asked = now + 0.001;
        }
        open
    }
    /// The worker is gone, and its canvas with it. The jobs stay open for the next one.
    pub(crate) fn disconnected(&mut self) {
        self.ready = false;
        self.shown = None;
    }
    /// A message arrived: the worker is alive.
    pub(crate) fn heard(&mut self, now: f64) {
        self.heard = now;
    }
    /// How long the worker has owed an answer, in ms.
    pub(crate) fn silence(&self, now: f64) -> f64 {
        let owes = self.ready && (self.asked > self.heard || self.slots.iter().any(Option::is_some));
        if owes { now - self.heard.max(self.asked.min(now)) } else { 0. }
    }
}

/// One job on the worker's side.
pub(crate) struct Entry<W> {
    pub id: Id,
    slot: Slot,
    /// Something it needs is still being prepared.
    waiting: bool,
    pub work: W,
}
/// The worker's side: what to do when the stage needs nothing. The newest job goes first.
pub(crate) struct Queue<W> {
    entries: Vec<Entry<W>>,
    dropped: Vec<Id>,
}
impl<W> Queue<W> {
    pub(crate) const fn new() -> Self {
        Self { entries: Vec::new(), dropped: Vec::new() }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    fn drop_if(&mut self, unwanted: impl Fn(&Entry<W>) -> bool) {
        let dropped = &mut self.dropped;
        self.entries.retain(|e| {
            let gone = unwanted(e);
            if gone {
                dropped.push(e.id);
            }
            !gone
        });
    }
    /// Adds a job. It replaces the older job of its slot.
    pub(crate) fn push(&mut self, id: Id, slot: Slot, work: W) {
        self.drop_if(|e| e.slot == slot);
        self.entries.push(Entry { id, slot, waiting: false, work });
    }
    /// Drops every job asked for before `before`, running or not.
    pub(crate) fn cancel(&mut self, before: Id) {
        self.drop_if(|e| e.id < before);
    }
    pub(crate) fn next(&mut self) -> Option<&mut Entry<W>> {
        self.entries.iter_mut().filter(|e| !e.waiting).max_by_key(|e| e.id)
    }
    /// What some jobs waited for has arrived.
    pub(crate) fn wake(&mut self) {
        self.entries.iter_mut().for_each(|e| e.waiting = false);
    }
    /// Takes a job out when it has ended. `None` when it was dropped meanwhile.
    pub(crate) fn remove(&mut self, id: Id) -> Option<Entry<W>> {
        let at = self.entries.iter().position(|e| e.id == id)?;
        Some(self.entries.remove(at))
    }
    /// Jobs dropped since the last call. Each still gets its reply.
    pub(crate) fn dropped(&mut self) -> Vec<Id> {
        std::mem::take(&mut self.dropped)
    }
}
impl<T> Queue<Option<T>> {
    /// Returns the work taken out for a step. The job then waits for [`Queue::wake`].
    pub(crate) fn put_back(&mut self, id: Id, work: T) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            (e.waiting, e.work) = (true, Some(work));
        }
    }
}

/// What to do after the renderer failed or went silent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Remedy {
    /// Start a new worker and ask again.
    NewWorker,
    /// Keep the last picture and offer Retry.
    GiveUp,
}

/// One new worker after a failure; a finished picture makes the next failure count as new.
/// (The worker itself first retries once on a new GPU device.)
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Recovery {
    restarted: bool,
}
impl Recovery {
    pub(crate) const fn new() -> Self {
        Self { restarted: false }
    }
    pub(crate) fn failed(&mut self) -> Remedy {
        if std::mem::replace(&mut self.restarted, true) { Remedy::GiveUp } else { Remedy::NewWorker }
    }
    pub(crate) fn worked(&mut self) {
        self.restarted = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl<N, J> Client<N, J> {
        fn shown(&self) -> Option<&N> {
            self.shown.as_ref().map(|(_, note)| note)
        }
    }

    /// Small deterministic generator (xorshift).
    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as usize % n
        }
    }

    /// RENDER-1: a late reply for a cancelled job must leave its successor alone.
    #[test]
    fn a_late_reply_does_not_touch_the_next_request() {
        let mut c: Client<(), _> = Client::new();
        c.connected(0.);
        let first = c.request(Slot::Thumb, "3", 0.).unwrap();
        assert_eq!(c.cancel(), Some(first + 1));
        let second = c.request(Slot::Thumb, "4", 0.).unwrap();
        assert_eq!(c.finish(first), None);
        assert!(!c.idle(Slot::Thumb));
        assert_eq!(c.finish(second), Some((Slot::Thumb, "4")));
        assert!(c.idle(Slot::Thumb));
    }

    #[test]
    fn the_newest_view_counts_and_old_news_changes_nothing() {
        let mut c: Client<char, ()> = Client::new();
        c.connected(0.);
        let ids: Vec<_> = "abcd".chars().map(|n| c.show(n, 0.)).collect();
        assert_eq!(c.wanted().unwrap().1, &'d');
        assert!(c.shown().is_none());
        assert_eq!(c.news(ids[1]), Some('b'), "during a drag some views get a picture");
        assert_eq!((c.news(ids[0]), c.shown()), (None, Some(&'b')), "and some never do");
        assert_eq!(c.news(ids[3]), Some('d'));
        assert_eq!(c.news(ids[3]), Some('d'), "labels move while it plays");
        assert_eq!((c.news(ids[2]), c.news(99)), (None, None));
        assert_eq!(c.wanted(), Some((ids[3], &'d')));
        // A worker far behind: the newest views are remembered exactly, older ones with gaps.
        let many: Vec<_> = (0..2_000).map(|i| c.show(char::from_u32(0x4e00 + i).unwrap(), 0.)).collect();
        assert!(c.notes.len() <= NOTES);
        assert!(many[1_990..].iter().enumerate().all(|(i, &id)| c.notes.iter().any(|n| n.0 == id && n.1 as usize == 0x4e00 + 1_990 + i)));
        c.hide();
        assert!(c.news(many[1_999]).is_none() && c.wanted().is_none());
    }

    #[test]
    fn a_job_that_waits_lets_the_others_run() {
        let mut q = Queue::new();
        q.push(1, Slot::Warm, Some("scene"));
        q.push(2, Slot::Thumb, Some("preview"));
        let work = q.next().unwrap().work.take().unwrap();
        q.put_back(2, work);
        assert_eq!(q.next().unwrap().id, 1);
        q.remove(1);
        assert!(q.next().is_none() && !q.is_empty());
        q.wake();
        assert_eq!(q.next().unwrap().id, 2);
        q.push(3, Slot::Thumb, Some("another"));
        assert_eq!(q.dropped(), [2]);
        q.cancel(4);
        assert_eq!((q.dropped(), q.is_empty()), (vec![3], true));
        q.put_back(3, "late");
        assert!(q.is_empty());
    }

    enum Up {
        Job(Id, Slot),
        Show(Id),
        Cancel(Id),
    }
    enum Down {
        Done(Id),
        Shown(Id),
    }

    /// Page and worker joined by two message queues, driven by random events: views, jobs,
    /// cancels, steps, a worker that dies. Afterwards the stage shows the newest view, no job
    /// is left waiting, and the worker owes nothing.
    #[test]
    fn random_sequences_end_with_the_newest_view_and_no_open_job() {
        for seed in 1..=4_000u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let mut page: Client<u32, u32> = Client::new();
            let mut worker: Queue<usize> = Queue::new();
            let mut stage: Option<Id> = None;
            let (mut up, mut down): (VecDeque<Up>, VecDeque<Down>) = Default::default();
            let (mut serial, mut newest, mut hidden, mut on_stage) = (0, None, true, 0);
            macro_rules! connect {
                () => {{
                    // As `link` does: the standing order first, then the open jobs.
                    if let (Some(note), false) = (newest, hidden) {
                        up.push_back(Up::Show(page.show(note, 0.)));
                    }
                    up.extend(page.connected(0.).into_iter().map(|(id, slot, _)| Up::Job(id, slot)));
                }};
            }
            macro_rules! worker_step {
                () => {{
                    if let Some(id) = stage.take() {
                        down.push_back(Down::Shown(id));
                    } else if let Some(e) = worker.next() {
                        e.work -= 1;
                        if e.work == 0 {
                            let id = e.id;
                            worker.remove(id);
                            down.push_back(Down::Done(id));
                        }
                    }
                    down.extend(worker.dropped().into_iter().map(Down::Done));
                }};
            }
            macro_rules! receive {
                ($steps:expr) => {
                    match up.pop_front() {
                        Some(Up::Job(id, slot)) => worker.push(id, slot, $steps),
                        Some(Up::Show(id)) => stage = Some(id),
                        Some(Up::Cancel(before)) => worker.cancel(before),
                        None => {}
                    }
                };
            }
            macro_rules! deliver {
                () => {
                    if let Some(message) = down.pop_front() {
                        page.heard(0.);
                        match message {
                            Down::Shown(id) => {
                                if let Some(note) = page.news(id) {
                                    assert!(note >= on_stage, "seed {seed}: an older view after a newer one");
                                    on_stage = note;
                                }
                            }
                            Down::Done(id) => {
                                page.finish(id);
                            }
                        }
                    }
                };
            }
            let mut ready = false;
            for _ in 0..80 {
                match rng.below(12) {
                    0 if !ready => {
                        ready = true;
                        connect!();
                    }
                    1..=3 => {
                        serial += 1;
                        (newest, hidden) = (Some(serial), false);
                        let id = page.show(serial, 0.);
                        if ready {
                            up.push_back(Up::Show(id));
                        }
                    }
                    4 | 5 => {
                        let slot = ALL[rng.below(2)];
                        if let Some(id) = page.request(slot, serial, 0.) {
                            up.push_back(Up::Job(id, slot));
                        }
                    }
                    6 => {
                        if let Some(before) = page.cancel() {
                            up.push_back(Up::Cancel(before));
                        }
                    }
                    7 | 8 => receive!(1 + rng.below(4)),
                    9 => worker_step!(),
                    10 => deliver!(),
                    // The worker dies with everything it had.
                    _ if ready && rng.below(4) == 0 => {
                        page.disconnected();
                        (worker, stage, ready) = (Queue::new(), None, false);
                        up.clear();
                        down.clear();
                    }
                    _ => {}
                }
            }
            if !ready {
                connect!();
            }
            for _ in 0..400 {
                receive!(2);
                worker_step!();
                deliver!();
            }
            assert!(up.is_empty() && down.is_empty() && worker.is_empty(), "seed {seed}: never settles");
            assert_eq!(page.shown().copied(), newest, "seed {seed}: the stage shows something old");
            assert!(ALL.iter().all(|&s| page.idle(s)), "seed {seed}: a job was never answered");
            page.heard(1.);
            assert_eq!(page.silence(1e9), 0., "seed {seed}");
        }
    }

    #[test]
    fn silence_counts_only_while_the_worker_owes_an_answer() {
        let mut c: Client<(), ()> = Client::new();
        c.show((), 0.);
        assert_eq!(c.silence(9e9), 0., "it is still starting");
        c.connected(100.);
        assert_eq!(c.silence(9e9), 0., "nothing asked yet");
        c.show((), 1_000.);
        assert_eq!(c.silence(1_050.), 50.);
        c.show((), 1_100.);
        assert_eq!(c.silence(1_200.), 200., "asking for more is not a sign of life");
        c.heard(1_300.);
        assert_eq!(c.silence(9e9), 0., "a view needs no other answer");
        let id = c.request(Slot::Thumb, (), 2_000.).unwrap();
        c.heard(2_100.);
        assert_eq!(c.silence(2_400.), 300., "a job does");
        c.finish(id);
        c.heard(2_500.);
        assert_eq!(c.silence(9e9), 0.);
        c.request(Slot::Warm, (), 5_000.);
        c.disconnected();
        assert_eq!(c.silence(9e9), 0.);
        c.connected(6_000.);
        assert!((c.silence(6_040.) - 40.).abs() < 0.01, "the job was sent again");
    }

    #[test]
    fn one_new_worker_then_the_retry_button() {
        let mut r = Recovery::default();
        assert_eq!((r.failed(), r.failed()), (Remedy::NewWorker, Remedy::GiveUp));
        r.worked();
        assert_eq!(r.failed(), Remedy::NewWorker);
    }
}
