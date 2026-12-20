//! Sharded, content-addressed downloadable content blocks.
//!
//! The atlas is not downloaded as one monolith. `manifest` lists immutable blocks with a content
//! hash, byte size, group and priority. `scheduler` is a pure, testable state machine that
//! deduplicates requests, respects a small concurrency budget, retries failures and reports real
//! byte progress. `runtime` is the thin wasm bridge: cache-first fetch through the browser Cache
//! Storage API, completing asynchronously into an event queue drained by `poll`.
//!
//! Functional style: the scheduler is a value transformed by pure transition functions; side
//! effects live only in the runtime bridge.

mod manifest;
pub mod scheduler;
#[cfg(target_arch = "wasm32")]
mod runtime;

pub use manifest::MANIFEST;
pub use scheduler::{BlockSpec, Codec, Group, Scheduler, ViewNeed, VIEW_TAGS};

/// Pump block events and start up to `MAX_CONCURRENCY` queued jobs. Returns true when UI state
/// changed. Called from the Rune poll hook (no blocking work).
pub fn poll(sched: &mut Scheduler, tx: &mut rune::Tx) -> bool {
    let mut changed = false;
    #[cfg(target_arch = "wasm32")]
    {
        for (idx, result) in runtime::drain() {
            sched.complete(idx, result);
            changed = true;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = tx;
    let max = sched.max_concurrent();
    for idx in sched.next_jobs(max) {
        #[cfg(target_arch = "wasm32")]
        runtime::spawn(idx, &MANIFEST[idx]);
        #[cfg(not(target_arch = "wasm32"))]
        sched.complete(idx, Ok((MANIFEST[idx].bytes, false)));
        changed = true;
    }
    if sched.active() {
        #[cfg(target_arch = "wasm32")]
        tx.wake_after(std::time::Duration::from_millis(120));
    }
    changed
}

/// Request the blocks belonging to a coarse view (idempotent).
pub fn request_view(sched: &mut Scheduler, need: ViewNeed) -> bool {
    let mut changed = false;
    for group in need.groups {
        changed |= sched.request_group(*group);
    }
    if need.registry {
        changed |= sched.request_id("anatomy/catalog.json");
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_sharded_content_addressed_and_complete() {
        assert_eq!(MANIFEST.len(), manifest::GENERATED_BLOCKS);
        let mut ids = std::collections::BTreeSet::new();
        for b in MANIFEST {
            assert!(ids.insert(b.id), "duplicate block id {}", b.id);
            assert!(b.bytes > 0, "empty block {}", b.id);
            assert_eq!(b.hash.len(), 16, "short content hash for {}", b.id);
            assert!(b.url.starts_with("anatomy/"));
        }
        assert_eq!(
            MANIFEST.iter().map(|b| u64::from(b.bytes)).sum::<u64>(),
            manifest::GENERATED_BYTES
        );
        // The registry is the first block and skeleton geometry is priority 1.
        assert_eq!(MANIFEST[0].group, Group::Registry);
        assert!(MANIFEST.iter().any(|b| b.id == "anatomy/skeletal.mesh" && b.priority == 1));
    }

    #[test]
    fn view_needs_are_smaller_than_the_whole_atlas() {
        for need in VIEW_TAGS {
            let bytes: u64 = MANIFEST
                .iter()
                .filter(|b| need.groups.contains(&b.group) || (need.registry && b.group == Group::Registry))
                .map(|b| u64::from(b.bytes))
                .sum();
            assert!(bytes < manifest::GENERATED_BYTES, "view {} pulls everything", need.name);
        }
    }
}
