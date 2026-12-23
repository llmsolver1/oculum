//! Counts of work, so that tests can limit what one movement of the view costs. Counts are the same
//! on every machine; times are not. What a movement sends to the worker is limited in `body::wire`.
use std::cell::Cell;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    /// Entries of the catalogue looked at in a scan over all of them, or over all visible ones.
    Parts,
    /// Selections made (`body::choice`).
    Choices,
    /// Pieces of the interface built: bars, lists, cards.
    Views,
    /// Views of the whole page.
    Frames,
    /// Movements that went to the worker without one.
    Moves,
}
const KINDS: usize = 5;
thread_local! { static COUNTS: [Cell<usize>; KINDS] = const { [const { Cell::new(0) }; KINDS] }; }

pub(crate) fn add(kind: Kind, n: usize) {
    COUNTS.with(|c| c[kind as usize].set(c[kind as usize].get() + n));
}
/// A piece of the interface was built.
pub(crate) fn built(id: &'static str) {
    let _ = id;
    add(Kind::Views, 1);
    #[cfg(test)]
    BUILT.with_borrow_mut(|b| b.push(id));
}
#[cfg(test)]
thread_local! { static BUILT: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) }; }
/// The pieces built since the last call, each once, in order of their names.
#[cfg(test)]
pub(crate) fn pieces() -> Vec<&'static str> {
    let mut all = BUILT.take();
    all.sort_unstable();
    all.dedup();
    all
}
/// Work that only a test does is not counted.
#[cfg(test)]
pub(crate) fn uncounted<T>(f: impl FnOnce() -> T) -> T {
    let before = COUNTS.with(|c| c.each_ref().map(Cell::get));
    let out = f();
    COUNTS.with(|c| c.iter().zip(before).for_each(|(c, n)| c.set(n)));
    out
}
/// The counts since the last call, in the order of [`Kind`].
#[cfg(test)]
pub(crate) fn take() -> [usize; KINDS] {
    COUNTS.with(|c| std::array::from_fn(|i| c[i].replace(0)))
}
