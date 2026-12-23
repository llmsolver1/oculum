//! Resolve author-supplied part groups, views and tissue rules once per content version.
use super::{catalog, part_index};
use oculum_content::{Content, catalogue, derive};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Group {
    key: String,
    parts: Vec<String>,
}

/// A separate detail mesh can duplicate just one end of a much larger structure.
#[derive(Deserialize)]
struct Overlap {
    key: String,
    whole: String,
    detail: String,
}

impl Content for Overlap {
    const SECTION: &'static str = "mesh_overlaps";
    fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Deserialize, PartialEq)]
pub(super) struct View {
    key: String,
    pub centre: [f32; 3],
    pub half: f32,
    #[serde(default)]
    pub min_width: f32,
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default)]
    pub angles: [f32; 2],
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub cut_slope: [f32; 2],
    #[serde(default)]
    pub walk: bool,
}

impl View {
    pub fn additions(&self) -> impl Iterator<Item = usize> + '_ {
        self.include.iter().flat_map(|key| group(key).iter().copied())
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u32)]
enum Kind {
    Generic,
    Wall,
    Artery,
    Vein,
    Leaflet,
    Vessel,
    Lung,
    Gut,
    Diaphragm,
    Skin,
    Lymph,
}

#[derive(Deserialize)]
struct Tissue {
    key: String,
    #[serde(default)]
    groups: Vec<String>,
    #[serde(default)]
    terms: Vec<String>,
    layer: Option<usize>,
    kind: Kind,
    albedo: String,
    rough: f32,
    bump: f32,
    freq: f32,
}

impl Content for Group {
    const SECTION: &'static str = "mesh_groups";
    fn key(&self) -> &str {
        &self.key
    }
}
impl Content for View {
    const SECTION: &'static str = "mesh_views";
    fn key(&self) -> &str {
        &self.key
    }
}
impl Content for Tissue {
    const SECTION: &'static str = "tissues";
    fn key(&self) -> &str {
        &self.key
    }
}

pub(super) fn view(key: &str) -> Option<&'static View> {
    catalogue::<View>().get(key)
}

struct Table {
    groups: BTreeMap<String, Vec<usize>>,
    overlaps: Vec<(usize, usize)>,
    // Two aligned vec4s per material: linear albedo + roughness, bump + frequency + kind + pad.
    gpu: Vec<u8>,
    assignments: Vec<u32>,
    swatches: Vec<u32>,
}
/// Makes the table now, not at the first view.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn prepare() {
    table();
}
fn table() -> &'static Table {
    derive(|_| {
        let groups: BTreeMap<_, _> = catalogue::<Group>()
            .iter()
            .map(|g| {
                let mut ids: Vec<_> = g.parts.iter().filter_map(|k| part_index(k)).collect();
                ids.sort_unstable();
                ids.dedup();
                (g.key.clone(), ids)
            })
            .collect();
        let rules = catalogue::<Tissue>();
        let mut gpu = vec![0; 32]; // slot zero means use the base paint
        for r in rules {
            let rgb = u32::from_str_radix(&r.albedo, 16).unwrap_or(0x808080);
            let channel = |shift: u32| (((rgb >> shift) & 255) as f32 / 255.0).powf(2.2);
            let record = [
                channel(16),
                channel(8),
                channel(0),
                r.rough,
                r.bump,
                r.freq,
                r.kind as u32 as f32,
                0.0,
            ];
            gpu.extend(record.into_iter().flat_map(f32::to_le_bytes));
        }
        let assignments = std::iter::once(0)
            .chain(catalog().parts.iter().enumerate().map(|(i, p)| {
                let name = p.name.to_ascii_lowercase();
                rules
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| {
                        r.layer.is_none_or(|l| p.layer == l)
                            && (r.terms.is_empty()
                                || r.terms.iter().any(|term| name.contains(term)))
                            && (r.groups.is_empty()
                                || r.groups.iter().any(|k| {
                                    groups
                                        .get(k)
                                        .is_some_and(|ids| ids.binary_search(&i).is_ok())
                                }))
                    })
                    .max_by_key(|(index, r)| {
                        (
                            !r.groups.is_empty(),
                            !r.terms.is_empty(),
                            std::cmp::Reverse(*index),
                        )
                    })
                    .map_or(0, |(index, _)| index as u32 + 1)
            }))
            .collect();
        let overlaps = catalogue::<Overlap>()
            .iter()
            .filter_map(|pair| Some((part_index(&pair.whole)?, part_index(&pair.detail)?)))
            .collect();
        Table {
            groups,
            overlaps,
            gpu,
            assignments,
            swatches: rules.iter().map(|t| u32::from_str_radix(&t.albedo, 16).unwrap_or(0x808080)).collect(),
        }
    })
}

pub(super) fn swatch(index: usize) -> Option<u32> {
    let t = table();
    let slot = t.assignments.get(index + 1)?.checked_sub(1)? as usize;
    t.swatches.get(slot).copied()
}

pub(super) fn eye(ids: &[usize]) -> Option<&'static View> {
    if !ids.first().is_some_and(|&i| catalog().parts[i].layer == 12) { return None; }
    let mut matched = ["eye:right", "eye:left"].into_iter().filter(|key| {
        let pieces = group(key);
        !pieces.is_empty() && pieces.iter().all(|i| ids.contains(i))
    });
    let key = matched.next()?;
    if matched.next().is_some() { return None; }
    view(key)
}

/// Prefer the complete structure, except when the separate detail is the subject.
/// Run after adding surrounding meshes so a neighbour cannot erase the selection.
pub(super) fn resolve_overlaps(ids: &mut Vec<usize>, subject: impl Fn(usize) -> bool) {
    for &(whole, detail) in &table().overlaps {
        if ids.contains(&whole) && ids.contains(&detail) {
            let omit = if subject(detail) && !subject(whole) { whole } else { detail };
            ids.retain(|&id| id != omit);
        }
    }
}

pub(super) fn group(key: &str) -> &'static [usize] {
    table().groups.get(key).map_or(&[], Vec::as_slice)
}

/// Corneas of an intact eye, through which the iris is seen, for `oculum_soft`; the GPU renderer
/// does the same in `gpu::Studio::plan`. `colors`: a word per part, as in a job.
pub(super) fn irises(colors: &[u32]) -> Vec<(usize, [f32; 4])> {
    let parts = &catalog().parts;
    let side = |i: usize| parts[i].bounds[0][0].signum();
    let seen = |i: usize| group("sensory:iris").iter().any(|&iris| colors[iris + 1] == 0x916337 && side(iris) == side(i));
    let corneas = group("sensory:cornea").iter().filter(|&&i| colors[i + 1] == 0x9caeb3 && seen(i));
    corneas.map(|&i| (i + 1, oculum_soft::sheet::iris(parts[i].bounds))).collect()
}

/// One local frame per picking ID. The cornea uses its own bounds so that iris
/// detail follows the mesh in rest space through breathing and camera rotation.
pub(super) fn rest_frames() -> Vec<u8> {
    let mut frames = include_bytes!("../../../../apps/web/anatomy/detail/fibres.bin").to_vec();
    frames.resize((catalog().parts.len() + 1) * 32, 0);
    for &i in group("sensory:cornea") {
        let [lo, hi] = catalog().parts[i].bounds;
        let xy = [
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            1.0 / (hi[0] - lo[0]).max(1e-6),
            1.0 / (hi[1] - lo[1]).max(1e-6),
        ];
        let offset = (i + 1) * 32;
        for (dst, v) in frames[offset..].chunks_exact_mut(4).zip(xy) {
            dst.copy_from_slice(&v.to_le_bytes());
        }
    }
    frames
}

pub(super) fn gpu_data() -> &'static [u8] {
    &table().gpu
}
pub(super) fn assignments() -> &'static [u32] {
    &table().assignments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_views_and_materials_resolve() {
        assert!(catalogue::<Group>().errors().is_empty());
        assert!(catalogue::<Overlap>().errors().is_empty());
        assert_eq!(catalogue::<Overlap>().len(), table().overlaps.len());
        assert!(table().overlaps.iter().all(|(whole, detail)| whole != detail));
        assert!(catalogue::<View>().errors().is_empty());
        assert!(catalogue::<Tissue>().errors().is_empty());
        for g in catalogue::<Group>() {
            assert!(!g.parts.is_empty());
            assert_eq!(group(&g.key).len(), g.parts.len(), "{}", g.key);
        }
        for v in catalogue::<View>() {
            assert!(v.hide.iter().all(|id| part_index(id).is_some()));
            assert!(v.half > 0.0 && v.min_width >= 0.0);
            assert!(v.include.iter().all(|k| !group(k).is_empty()));
        }
        for t in catalogue::<Tissue>() {
            assert!(t.groups.iter().all(|k| !group(k).is_empty()));
            assert!(t.albedo.len() == 6 && u32::from_str_radix(&t.albedo, 16).is_ok());
            assert!((0.05..=1.0).contains(&t.rough) && t.freq > 0.0);
        }
        assert_eq!(gpu_data().len(), 32 * (1 + catalogue::<Tissue>().len()));
        assert_eq!(assignments().len(), 1 + catalog().parts.len());
        assert_eq!(rest_frames().len(), 32 * assignments().len());
        let material = |key| assignments()[part_index(key).unwrap() + 1];
        assert_ne!(material("ZA-5-8"), material("ZA-5-5"));
        assert_ne!(material("ZA-3-29"), material("ZA-3-52"));
        assert_ne!(material("FJ3144"), material("FJ3145"));
        assert_ne!(material("ZA-10-1"), material("ZA-10-9"));
    }

    #[test]
    fn an_isolated_pelvis_never_removes_the_opposite_ureter() {
        // His ureters and hers: both hold the collecting system.
        for ureters in [["FJ3144", "FJ3146"], ["ZA-X-20-4", "ZA-X-20-5"]] {
            let [left, right, pelvis_l, pelvis_r] =
                [ureters[0], ureters[1], "ZA-X-20-2", "ZA-X-20-3"].map(|id| part_index(id).unwrap());
            let all = vec![left, right, pelvis_l, pelvis_r];
            let mut visible = all.clone();
            resolve_overlaps(&mut visible, |_| false);
            assert_eq!(visible, [left, right]);
            let mut visible = all;
            resolve_overlaps(&mut visible, |id| id == pelvis_l);
            assert_eq!(visible, [right, pelvis_l]);
            let mut distinct = vec![left, pelvis_r];
            resolve_overlaps(&mut distinct, |_| false);
            assert_eq!(distinct, [left, pelvis_r]);
        }
    }
}
