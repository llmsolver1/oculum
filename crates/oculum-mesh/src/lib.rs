//! Mesh metadata, binary layouts and progressive selection shared by native tools and WebGPU.
mod width;
pub use width::{string, width};
use sha2::{Digest, Sha256};
use std::ops::Range;

pub const STRIDE: usize = 24;
/// Full-resolution structures shared with other systems in the respiratory view.
pub const RESPIRATORY_CONTEXT: usize = 61;
pub const HOME: usize = 62;
pub const SYSTEMS: usize = 63;
pub mod compact;

/// Groups with a level between survey and full models: slot of the full models, slot of the middle
/// ones, and their file. A group without one is always drawn from the full models.
pub const MIDDLE: [(usize, usize, &str); 2] = [
    (16, 60, "anatomy/middle-bones.mesh"),
    (17, 59, "anatomy/middle-muscles.mesh"),
];
/// Metres that the outline of a middle model may be off.
pub const MIDDLE_ERROR: f32 = 0.000_5;
pub const MIDDLES: u64 = (1 << MIDDLE[0].1) | (1 << MIDDLE[1].1);
/// The slot of the middle models for the full ones in `slot`.
pub fn middle(slot: usize) -> Option<usize> {
    MIDDLE.iter().find(|m| m.0 == slot).map(|m| m.1)
}

pub const SURVEYS: u64 = (1 << HOME) | (1 << SYSTEMS);
pub const CATALOG: &str = include_str!(concat!(env!("OUT_DIR"), "/catalog.json"));

/// A shipped gzip file and its digests.
pub struct Asset {
    pub path: &'static str,
    /// Download size.
    pub bytes: usize,
    /// Unpacked size. 0 for a composite, which carries its own table.
    pub raw: usize,
    /// SHA-256 of the file as shipped.
    pub sha256: Option<[u8; 32]>,
    /// SHA-256 of the unpacked content.
    pub inflated: Option<[u8; 32]>,
}

/// SHA-256 in hex, to compare a file with the one that was made.
pub fn digest(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

impl Asset {
    /// Whether a buffer is this file, either as shipped or already unpacked: some servers and
    /// browsers unpack gzip on the way. An asset without a digest is never accepted.
    pub fn verify(&self, data: &[u8]) -> bool {
        let packed = data.starts_with(&[0x1f, 0x8b]);
        let want = if packed { self.sha256 } else { self.inflated };
        let size = if packed { self.bytes } else { self.raw };
        (size == 0 || size == data.len())
            && want.is_some_and(|w| Sha256::digest(data).as_slice() == w)
    }
}

/// One download: a whole model, or its parts in one body region.
pub struct File {
    pub slot: usize,
    /// `body` for an undivided model. Other names are listed in the README.
    pub region: &'static str,
    /// 0 loads first. Compare within a view, across all its models.
    pub priority: u8,
    pub mesh: Asset,
    pub surface: Option<Asset>,
    pub vertices: usize,
    pub indices: usize,
    /// (global pick id, vertices, indices) in file order. Pick id - 1 is the catalogue index.
    pub parts: &'static [(u32, u32, u32)],
}

impl File {
    pub fn layout(&self) -> Layout {
        layout(
            self.vertices,
            self.parts
                .iter()
                .map(|&(id, _, n)| (id as usize, n as usize)),
        )
    }

    pub fn holds(&self, pick: u32) -> bool {
        self.parts.binary_search_by_key(&pick, |p| p.0).is_ok()
    }
}

/// The file with this path, whatever its kind.
pub fn asset(path: &str) -> Option<&'static Asset> {
    FILES
        .iter()
        .flat_map(|f| std::iter::once(&f.mesh).chain(&f.surface))
        .chain(COMPOSITES.iter().map(|c| &c.1))
        .find(|a| a.path == path)
}

pub struct Model {
    pub slot: usize,
    pub layer: usize,
    /// The first file. Models with several need `files()`.
    pub file: &'static str,
    /// The sidecar of an undivided model.
    pub surface: Option<&'static str>,
    files: Range<usize>,
    pub vertices: usize,
    pub indices: usize,
    pub primary: bool,
    pub detail: bool,
    pub id_base: u32,
}
include!(concat!(env!("OUT_DIR"), "/models.rs"));

pub fn model(slot: usize) -> Option<&'static Model> {
    static BY_SLOT: std::sync::OnceLock<[Option<&Model>; 62]> = std::sync::OnceLock::new();
    BY_SLOT
        .get_or_init(|| {
            let mut table = [None; 62];
            for m in MODELS {
                table[m.slot] = Some(m);
            }
            table
        })
        .get(slot)
        .copied()
        .flatten()
}

/// Both survey and original formats have a contiguous vertex stream followed by u32 indices.
pub struct Layout {
    pub vertices: Range<usize>,
    pub indices: Range<usize>,
    pub draws: Vec<(usize, Range<u32>)>,
}

fn layout(vertices: usize, parts: impl Iterator<Item = (usize, usize)>) -> Layout {
    let draws: Vec<_> = parts
        .scan(0u32, |at, (id, len)| {
            let start = *at;
            *at += len as u32;
            Some((id, start..*at))
        })
        .collect();
    let end = vertices * STRIDE;
    let indices = draws.last().map_or(0, |d| d.1.end as usize);
    Layout {
        vertices: 0..end,
        indices: end..end + indices * 4,
        draws,
    }
}

impl Model {
    pub fn files(&self) -> &'static [File] {
        &FILES[self.files.clone()]
    }

    /// Unpacked size of all files together.
    pub fn bytes(&self) -> usize {
        self.vertices * STRIDE + self.indices * 4
    }

    /// All unpacked files of a model as one vertex stream and one index stream.
    /// For a loader that draws a model as a single buffer.
    pub fn join(&self, pieces: &[Vec<u8>]) -> Option<(Vec<u8>, Layout)> {
        let files = self.files();
        if files.len() != pieces.len()
            || files.iter().zip(pieces).any(|(f, p)| f.mesh.raw != p.len())
        {
            return None;
        }
        let mut data = Vec::with_capacity(self.bytes());
        for (f, p) in files.iter().zip(pieces) {
            data.extend_from_slice(&p[..f.vertices * STRIDE]);
        }
        let mut first = 0u32;
        for (f, p) in files.iter().zip(pieces) {
            for i in p[f.vertices * STRIDE..].as_chunks::<4>().0 {
                data.extend(word(i)?.checked_add(first)?.to_le_bytes());
            }
            first += f.vertices as u32;
        }
        let parts = files.iter().flat_map(|f| f.parts);
        let layout = layout(
            self.vertices,
            parts.map(|&(id, _, n)| (id as usize, n as usize)),
        );
        Some((data, layout))
    }

    pub fn layout(&self, parts: impl Iterator<Item = (usize, usize)>) -> Layout {
        layout(self.vertices, parts)
    }

    pub fn rebase(&self, data: &mut [u8]) -> Option<()> {
        if data.len() != self.bytes() {
            return None;
        }
        if self.id_base != 0 {
            for v in data[..self.vertices * STRIDE].as_chunks_mut::<STRIDE>().0 {
                let id = word(&v[20..])?.checked_add(self.id_base)?;
                v[20..].copy_from_slice(&id.to_le_bytes());
            }
        }
        Some(())
    }
}

fn word(b: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?))
}

/// The OCS1 header gives (global pick id, vertices, indices) for each part.
/// Reject malformed buffers before any foreign draw range reaches the GPU.
pub fn survey(data: &[u8], part_count: usize) -> Option<Layout> {
    if data.get(..4)? != b"OCS1" {
        return None;
    }
    let count = word(&data[4..])? as usize;
    if count == 0 || count > part_count {
        return None;
    }
    let start = 8usize.checked_add(count.checked_mul(12)?)?;
    let mut seen = vec![false; part_count + 1];
    let mut draws = Vec::with_capacity(count);
    let (mut vertex_end, mut index) = (start, 0u32);
    for row in data.get(8..start)?.as_chunks::<12>().0 {
        let id = word(row)? as usize;
        let vertices = word(&row[4..])? as usize;
        let indices = word(&row[8..])?;
        if id == 0
            || std::mem::replace(seen.get_mut(id)?, true)
            || vertices == 0
            || indices == 0
            || indices % 3 != 0
        {
            return None;
        }
        let end = index.checked_add(indices)?;
        draws.push((id, index..end));
        vertex_end = vertex_end.checked_add(vertices.checked_mul(STRIDE)?)?;
        index = end;
    }
    let end = vertex_end.checked_add((index as usize).checked_mul(4)?)?;
    if end != data.len() {
        return None;
    }
    let mut first = 0u32;
    for (row, (id, range)) in data[8..start].as_chunks::<12>().0.iter().zip(&draws) {
        let next = first.checked_add(word(&row[4..])?)?;
        let vs = &data[start + first as usize * STRIDE..start + next as usize * STRIDE];
        let is = &data[vertex_end + range.start as usize * 4..vertex_end + range.end as usize * 4];
        if vs
            .as_chunks::<STRIDE>()
            .0
            .iter()
            .any(|v| word(&v[20..]) != Some(*id as u32))
            || is
                .as_chunks::<4>()
                .0
                .iter()
                .any(|i| !word(i).is_some_and(|x| (first..next).contains(&x)))
        {
            return None;
        }
        first = next;
    }
    Some(Layout {
        vertices: start..vertex_end,
        indices: vertex_end..end,
        draws,
    })
}

/// Deterministic, bounded admission. A new selection displaces queued work for the previous view.
pub fn requests(mask: u64, ready: u64, busy: u64, failed: u64, limit: u32) -> Vec<usize> {
    let missing = mask & !(ready | busy | failed);
    let mut items: Vec<_> = MODELS
        .iter()
        .filter(|m| missing & (1 << m.slot) != 0)
        .collect();
    items.sort_by_key(|m| (m.bytes(), m.slot));
    items
        .into_iter()
        .take(limit.saturating_sub(busy.count_ones()) as usize)
        .map(|m| m.slot)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Read};

    fn inflate(file: &str) -> Vec<u8> {
        let mut data = vec![];
        let input = fs::File::open(format!("../../apps/web/{file}")).unwrap();
        flate2::read::GzDecoder::new(input)
            .read_to_end(&mut data)
            .unwrap();
        data
    }

    #[test]
    fn every_shipped_file_matches_its_digests_and_part_table() {
        let mut paths = std::collections::BTreeSet::new();
        for (i, f) in FILES.iter().enumerate() {
            let m = model(f.slot).unwrap();
            assert!(m.files.contains(&i), "{}", f.mesh.path);
            assert!(f.parts.is_sorted_by(|a, b| a.0 < b.0));
            let mut data = inflate(f.mesh.path);
            assert_eq!(data.len(), f.mesh.raw);
            assert!(f.mesh.verify(&data), "{}: stale digest", f.mesh.path);
            let layout = f.layout();
            assert_eq!(
                (layout.vertices.end, layout.indices.end),
                (layout.indices.start, data.len())
            );
            // Ids are relative to the source until the loader rebases them.
            let (mut v, mut i) = (0, layout.indices.start);
            for &(id, vertices, indices) in f.parts {
                let (end, stop) = (v + vertices as usize, i + indices as usize * 4);
                assert!(
                    data[v * STRIDE..end * STRIDE]
                        .as_chunks::<STRIDE>()
                        .0
                        .iter()
                        .all(|x| word(&x[20..]) == Some(id - m.id_base)),
                    "{}: part {id}",
                    f.mesh.path
                );
                assert!(
                    data[i..stop]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|x| (v..end).contains(&(word(x).unwrap() as usize)))
                );
                (v, i) = (end, stop);
            }
            data[0] ^= 1;
            assert!(!f.mesh.verify(&data));
        }
        let all = FILES
            .iter()
            .flat_map(|f| std::iter::once(&f.mesh).chain(&f.surface))
            .chain(COMPOSITES.iter().map(|c| &c.1));
        for a in all {
            assert!(paths.insert(a.path), "{} is listed twice", a.path);
            let data = fs::read(format!("../../apps/web/{}", a.path)).unwrap();
            assert!(
                a.verify(&data),
                "{}: run `oculum-import manifest apps/web`",
                a.path
            );
            assert!(!a.verify(&data[..data.len() - 1]));
            assert!(std::ptr::eq(asset(a.path).unwrap(), a));
        }
        assert_eq!(
            COMPOSITES.iter().map(|c| c.0).collect::<Vec<_>>(),
            [59, 60, 61, 62, 63]
        );
    }

    #[test]
    fn joining_files_keeps_every_part() {
        for m in MODELS.iter().filter(|m| m.indices < 1_000_000) {
            let pieces: Vec<_> = m.files().iter().map(|f| inflate(f.mesh.path)).collect();
            let (data, layout) = m.join(&pieces).unwrap();
            assert_eq!(data.len(), m.bytes());
            let ids = &data[layout.vertices.clone()];
            for (id, range) in &layout.draws {
                let i = &data[layout.indices.start + range.start as usize * 4..];
                let v = word(i).unwrap() as usize;
                assert_eq!(
                    word(&ids[v * STRIDE + 20..]).unwrap() + m.id_base,
                    *id as u32
                );
            }
            assert!(m.join(&pieces[1..]).is_none());
        }
    }

    #[test]
    fn respiratory_context_is_full_resolution_and_preserves_pick_ids() {
        let catalog: serde_json::Value = serde_json::from_str(CATALOG).unwrap();
        let parts = catalog["parts"].as_array().unwrap();
        let data = inflate("anatomy/respiratory-context.mesh");
        let layout = survey(&data, parts.len()).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../../apps/web/packs/geometry/pack.json"))
                .unwrap();
        let group = &manifest["mesh_groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["key"] == "lung:context")
            .unwrap()["parts"];
        assert_eq!(layout.draws.len(), group.as_array().unwrap().len());
        for (i, range) in layout.draws {
            assert!(group.as_array().unwrap().contains(&parts[i - 1]["id"]));
            assert_eq!(parts[i - 1]["indexCount"], range.len());
        }
    }

    #[test]
    fn both_surveys_have_disjoint_valid_primary_ids() {
        let catalog: serde_json::Value = serde_json::from_str(CATALOG).unwrap();
        let parts = catalog["parts"].as_array().unwrap();
        let mut covered = std::collections::BTreeSet::new();
        for tier in ["home", "systems"] {
            let file = format!("anatomy/survey-{tier}.mesh");
            let data = inflate(&file);
            assert!(
                fs::metadata(format!("../../apps/web/{file}"))
                    .unwrap()
                    .len()
                    < if tier == "home" { 1_500_000 } else { 1_700_000 }
            );
            let layout = survey(&data, parts.len()).unwrap();
            for (id, _) in layout.draws {
                assert!(covered.insert(id));
                let part = &parts[id - 1];
                let slot = part["pack"].as_u64().unwrap() as usize;
                assert!(model(slot).unwrap().primary);
                if part["layer"] == 7 || part["layer"] == 9 {
                    assert_eq!(tier, "home");
                }
            }
        }
        assert_eq!(
            covered.len(),
            parts
                .iter()
                .filter(|p| {
                    let m = model(p["pack"].as_u64().unwrap() as usize).unwrap();
                    m.id_base == 0 && m.primary
                })
                .count()
        );
    }

    #[test]
    fn add_on_pick_ids_are_relative_to_the_source_catalogue() {
        let m = Model {
            slot: 44,
            layer: 5,
            file: "packs/test/wall.mesh",
            surface: None,
            files: 0..0,
            vertices: 3,
            indices: 3,
            primary: true,
            detail: true,
            id_base: 6152,
        };
        let mut bytes = vec![0; m.bytes()];
        for v in bytes[..3 * STRIDE].as_chunks_mut::<STRIDE>().0 {
            v[20..].copy_from_slice(&1u32.to_le_bytes());
        }
        let layout = m.layout([(6153, 3)].into_iter());
        m.rebase(&mut bytes).unwrap();
        assert_eq!(layout.draws, [(6153, 0..3)]);
        assert!(
            bytes[layout.vertices]
                .as_chunks::<STRIDE>()
                .0
                .iter()
                .all(|v| word(&v[20..]) == Some(6153))
        );
        assert_eq!(bytes[layout.indices], [0; 12]);
        assert!(m.rebase(&mut bytes[1..]).is_none());
    }

    #[test]
    fn admission_never_reissues_inflight_resident_or_failed_work() {
        let want = (1 << 19) | (1 << 20) | (1 << 21) | (1 << 23);
        assert_eq!(requests(want, 1 << 19, 1 << 20, 1 << 21, 2), [23]);
        assert!(requests(want, 0, 1 << 20, 0, 1).is_empty());
        assert_eq!(requests(want, 0, 0, 0, 1), [21]);
        assert!(requests(1 << 50, 0, 0, 0, 3).is_empty());
    }

    #[test]
    fn the_middle_level_holds_every_part_of_its_group() {
        let catalog: serde_json::Value = serde_json::from_str(CATALOG).unwrap();
        let parts = catalog["parts"].as_array().unwrap();
        for (full, slot, file) in MIDDLE {
            let layout = survey(&inflate(file), parts.len()).unwrap();
            let m = model(full).unwrap();
            let mut own: Vec<usize> = m.files().iter().flat_map(|f| f.parts).map(|p| p.0 as usize).collect();
            own.sort_unstable();
            assert_eq!(layout.draws.iter().map(|d| d.0).collect::<Vec<_>>(), own, "{file}");
            assert!(layout.draws.last().unwrap().1.end as usize * 3 < m.indices, "{file}");
            assert_eq!(middle(full), Some(slot));
            assert!(COMPOSITES.iter().any(|c| c.0 == slot && c.1.path == file));
        }
        assert_eq!(middle(19), None, "vessels are always drawn from the full models");
    }

    #[test]
    fn invalid_surveys_rejected() {
        let mut data = b"OCS1".to_vec();
        for i in [1u32, 1, 1, 3] {
            data.extend(i.to_le_bytes());
        }
        data.extend([0; 20]);
        data.extend(1u32.to_le_bytes());
        data.extend([0; 12]);
        assert!(survey(&data, 1).is_some());
        for n in 0..data.len() {
            assert!(survey(&data[..n], 1).is_none());
        }
        data[44] = 1;
        assert!(survey(&data, 1).is_none());
        data[44] = 0;
        data[8] = 2;
        assert!(survey(&data, 1).is_none());
    }

    /// The mesh files hold pick numbers. A part added in the middle changes nearly every file, and each
    /// returning reader downloads them again. Add new parts at the end of `parts.tsv`, as extras. If old
    /// numbers have to change, change the count and the hash here.
    #[test]
    fn new_parts_come_last() {
        let catalog: serde_json::Value = serde_json::from_str(CATALOG).unwrap();
        let ids = catalog["parts"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap());
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for b in ids.take(6029).flat_map(|id| id.bytes().chain(*b"\n")) {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
        assert_eq!(hash, 0x6bca19c1f4b83fb);
    }
}
