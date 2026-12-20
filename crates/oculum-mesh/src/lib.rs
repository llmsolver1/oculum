//! Mesh metadata, binary layouts and progressive selection shared by native tools and WebGPU.
use std::ops::Range;

pub const STRIDE: usize = 24;
/// Full-resolution structures shared with other systems in the respiratory view.
pub const RESPIRATORY_CONTEXT: usize = 61;
pub const HOME: usize = 62;
pub const SYSTEMS: usize = 63;
pub const SURVEYS: u64 = (1 << HOME) | (1 << SYSTEMS);
pub const CATALOG: &str = include_str!(concat!(env!("OUT_DIR"), "/catalog.json"));

pub struct Model {
    pub slot: usize,
    pub layer: usize,
    pub file: &'static str,
    pub surface: Option<&'static str>,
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

impl Model {
    pub fn bytes(&self) -> usize {
        self.vertices * STRIDE + self.indices * 4
    }

    pub fn layout(&self, parts: impl Iterator<Item = (usize, usize)>) -> Layout {
        let draws = parts
            .scan(0u32, |at, (id, len)| {
                let start = *at;
                *at += len as u32;
                Some((id, start..*at))
            })
            .collect();
        let end = self.vertices * STRIDE;
        Layout {
            vertices: 0..end,
            indices: end..self.bytes(),
            draws,
        }
    }

    pub fn rebase(&self, data: &mut [u8]) -> Option<()> {
        if data.len() != self.bytes() {
            return None;
        }
        if self.id_base != 0 {
            for v in data[..self.vertices * STRIDE].chunks_exact_mut(STRIDE) {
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
    for row in data.get(8..start)?.chunks_exact(12) {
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
    for (row, (id, range)) in data[8..start].chunks_exact(12).zip(&draws) {
        let next = first.checked_add(word(&row[4..])?)?;
        let vs = &data[start + first as usize * STRIDE..start + next as usize * STRIDE];
        let is = &data[vertex_end + range.start as usize * 4..vertex_end + range.end as usize * 4];
        if vs
            .chunks_exact(STRIDE)
            .any(|v| word(&v[20..]) != Some(*id as u32))
            || is
                .chunks_exact(4)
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
    fn every_pick_and_draw_belongs_to_its_source_part() {
        let catalog: serde_json::Value = serde_json::from_str(CATALOG).unwrap();
        let parts = catalog["parts"].as_array().unwrap();
        for m in MODELS {
            let mut data = inflate(m.file);
            m.rebase(&mut data).unwrap();
            let (mut vertex, mut index) = (0, m.vertices * STRIDE);
            for (i, p) in parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p["pack"] == m.slot)
            {
                assert_eq!(p["layer"], m.layer);
                let end = vertex + p["vertexCount"].as_u64().unwrap() as usize;
                let stop = index + p["indexCount"].as_u64().unwrap() as usize * 4;
                assert!(
                    data[vertex * STRIDE..end * STRIDE]
                        .chunks_exact(STRIDE)
                        .all(|v| word(&v[20..]) == Some(i as u32 + 1)),
                    "{}",
                    m.file
                );
                assert!(
                    data[index..stop]
                        .chunks_exact(4)
                        .all(|v| (vertex..end).contains(&(word(v).unwrap() as usize))),
                    "{}",
                    m.file
                );
                (vertex, index) = (end, stop);
            }
            assert_eq!((vertex, index), (m.vertices, data.len()));
            if let Some(file) = m.surface {
                assert_eq!(inflate(file).len(), m.vertices * 4);
            }
        }
    }

    #[test]
    fn respiratory_context_is_full_resolution_and_preserves_pick_ids() {
        let catalog:serde_json::Value=serde_json::from_str(CATALOG).unwrap();
        let parts=catalog["parts"].as_array().unwrap();
        let data=inflate("anatomy/respiratory-context.mesh");
        let layout=survey(&data,parts.len()).unwrap();
        let manifest:serde_json::Value=serde_json::from_str(include_str!("../../../apps/web/packs/geometry/pack.json")).unwrap();
        let group=&manifest["mesh_groups"].as_array().unwrap().iter().find(|g|g["key"]=="lung:context").unwrap()["parts"];
        assert_eq!(layout.draws.len(),group.as_array().unwrap().len());
        for (i,range) in layout.draws {
            assert!(group.as_array().unwrap().contains(&parts[i-1]["id"]));
            assert_eq!(parts[i-1]["indexCount"],range.len());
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
                    < 3_200_000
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
            vertices: 3,
            indices: 3,
            primary: true,
            detail: true,
            id_base: 6152,
        };
        let mut bytes = vec![0; m.bytes()];
        for v in bytes[..3 * STRIDE].chunks_exact_mut(STRIDE) {
            v[20..].copy_from_slice(&1u32.to_le_bytes());
        }
        let layout = m.layout([(6153, 3)].into_iter());
        m.rebase(&mut bytes).unwrap();
        assert_eq!(layout.draws, [(6153, 0..3)]);
        assert!(
            bytes[layout.vertices]
                .chunks_exact(STRIDE)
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
        assert!(requests(1 << 15, 0, 0, 0, 3).is_empty());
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
}
