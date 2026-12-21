//! Rail previews. The reference rail shows a small organ image beside every structure of a
//! system; OCULUM renders its own: each entry is drawn alone by the anatomy studio from the
//! front, framed to its bounds, with a transparent background. Previews are cached per body
//! variant and rendered one at a time between body frames, so the stage never stalls.
use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

/// Preview side in points (the reference uses 26–38 px organ images).
pub(super) const SIDE: f32 = 30.0;

thread_local! {
    static READY: RefCell<HashMap<u32, Pixels>> = RefCell::new(HashMap::new());
    static PENDING: Cell<Option<u32>> = const { Cell::new(None) };
    static FAILED: RefCell<std::collections::HashSet<u32>> = RefCell::new(Default::default());
}

fn key(variant: u8, system: usize, entry: usize) -> u32 {
    (u32::from(variant.min(1)) << 16) | ((system as u32 & 0xff) << 8) | (entry as u32 & 0xff)
}

/// The finished preview of rail entry `entry` of atlas system `system`.
pub(super) fn get(variant: u8, system: usize, entry: usize) -> Option<Pixels> {
    READY.with_borrow(|r| r.get(&key(variant, system, entry)).cloned())
}

/// Stores a rendered preview (straight-alpha RGBA).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn store(tag: u32, width: u32, height: u32, rgba: Vec<u8>) {
    if PENDING.get() == Some(tag) {
        PENDING.set(None);
    }
    #[cfg(target_arch = "wasm32")]
    crate::perf::mark("thumb-store", 1.);
    let pixels = Pixels::new();
    pixels.set(width, height, rgba);
    READY.with_borrow_mut(|r| {
        r.insert(tag, pixels);
    });
}

/// A preview job is in flight.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn pending() -> bool {
    PENDING.get().is_some()
}

/// The in-flight preview failed: mark it done (empty) so the rail keeps its placeholder
/// instead of retrying forever.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn abandon() {
    if let Some(tag) = PENDING.take() {
        FAILED.with_borrow_mut(|f| f.insert(tag));
        #[cfg(target_arch = "wasm32")]
        crate::perf::mark("thumb-fail", 1.);
    }
}

/// Front-view camera framing `group`: centre and half-height with a margin.
pub(super) fn framing(group: &[usize]) -> Option<([f32; 3], f32)> {
    let parts = &catalog().parts;
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for &i in group {
        let p = parts.get(i)?;
        for a in 0..3 {
            lo[a] = lo[a].min(p.bounds[0][a]);
            hi[a] = hi[a].max(p.bounds[1][a]);
        }
    }
    if lo[0] > hi[0] {
        return None;
    }
    let centre = [0, 1, 2].map(|a| (lo[a] + hi[a]) * 0.5);
    let half = ((hi[0] - lo[0]).max(hi[1] - lo[1]) * 0.5 * 1.12).max(0.004);
    Some((centre, half))
}

/// The next missing preview for the open system as a studio job, at `scale` device pixels
/// per point. One preview is in flight at a time.
#[cfg(target_arch = "wasm32")]
pub(super) fn next(b: &Body, scale: f32) -> Option<gpu::Job> {
    if PENDING.get().is_some() {
        return None;
    }
    let system = b.atlas_system.or(b.atlas_parent)?;
    let found = atlas::system_entries(b.variant, system)
        .iter()
        .enumerate()
        .find(|(i, (_, group))| {
            let tag = key(b.variant, system, *i);
            // A cross-system preview may need another download. Keep filling
            // the rest of the rail from resident geometry while it arrives.
            get(b.variant, system, *i).is_none() && !FAILED.with_borrow(|f| f.contains(&tag))
                && gpu::preview_ready(super::mesh_mask(group, false))
        })
        .map(|(i, (_, group))| (i, group));
    let (entry, group) = found?;
    let tag = key(b.variant, system, entry);
    // Software previews draw the coarse survey meshes; wait until those are resident
    // rather than falling back to a detailed organ pack that stalls the worker.
    if gpu::software() {
        let mut tiers = 0u64;
        for &i in group {
            let part = &catalog().parts[i];
            if part.primary() {
                let tier = if OVERVIEW_MASK & (1 << part.layer) != 0 {
                    oculum_mesh::HOME
                } else {
                    oculum_mesh::SYSTEMS
                };
                tiers |= 1 << tier;
            }
        }
        if gpu::resident_bits() & tiers != tiers {
            return None;
        }
    }
    let (centre, half) = framing(group)?;
    let parts = &catalog().parts;
    let stride = parts.len() + 1;
    let mut colors = vec![0u32; stride * 2];
    let mask = super::mesh_mask(group, false);
    for &i in group {
        let p = &parts[i];
        colors[i + 1] = part_color(p, b.variant, false);
        colors[stride + i + 1] = 1f32.to_bits();
    }
    #[rustfmt::skip]
    let view = [
        centre[0], centre[1], centre[2], half,
        0., 0., 1., 0.,            // yaw, pitch, aspect, section position
        0., 0., 0., 0.,            // section axis, hover, selection, style
        0., 0., 1., 1.,            // pan, full contact shadows, bone opacity
        0., 0., 0., 0.,            // no movement preset
        0., 0., f32::from(b.variant), 0., // reference proportions, no breathing
    ];
    let side = (SIDE * scale.clamp(1.0, 2.0)).round() as u32;
    PENDING.set(Some(tag));
    crate::perf::mark("thumb-job", 1.);
    Some(gpu::Job {
        view_key: b.view_key(),
        key: 0x5448_5542_0000_0000 | u64::from(tag),
        geometry: 0,
        tag: gpu::Tag::Thumb(tag),
        width: side,
        height: side,
        scale: 3.0,
        stage: [SIDE, SIDE],
        vignette: 0.,
        contrast: [0.; 4],
        dither: false,
        cutout: true,
        grain: 0.0,
        view,
        mood: [0.0; 4],
        colors,
        mask,
        dimmed: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curated_rail_entry_can_be_framed() {
        for variant in 0..2u8 {
            for system in 0..ATLAS_SYSTEMS.len() {
                for (title, group) in atlas::system_entries(variant, system) {
                    let (centre, half) = framing(group).unwrap_or_else(|| panic!("{title}"));
                    assert!(centre.iter().all(|v| v.is_finite()), "{title}");
                    assert!(half > 0.0 && half < 2.0, "{title}: {half}");
                }
            }
        }
    }

    #[test]
    fn keys_separate_variant_system_and_entry() {
        assert_ne!(key(0, 1, 2), key(1, 1, 2));
        assert_ne!(key(0, 1, 2), key(0, 2, 1));
        assert_eq!(key(7, 0, 0), key(1, 0, 0), "variants clamp to female");
    }
}
