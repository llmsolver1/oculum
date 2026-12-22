//! Reads the app's `.mesh` packs.
use crate::{blend::Result, geom::*, manifest::gunzip};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub const STRIDE: usize = 24;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: String,
    pub name: String,
    pub concept_id: String,
    pub bounds: [[f64; 3]; 2],
    pub layer: usize,
    pub vertex_count: usize,
    pub index_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
}

/// One part's geometry with indices from 0.
#[derive(Clone, Default)]
pub struct Geometry {
    pub pos: Vec<V3>,
    pub normal: Vec<V3>,
    /// `normal.w`: how much of the surface is tendon.
    pub tendon: Vec<f32>,
    pub tris: Vec<[u32; 3]>,
}

pub fn catalogue(path: &Path) -> Result<Vec<Part>> {
    let v: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    let parts = if v.is_object() { v["parts"].clone() } else { v };
    Ok(serde_json::from_value(parts)?)
}

/// Geometry of the given parts, which must be the file's parts in order.
pub fn mesh(path: &Path, parts: &[&Part]) -> Result<Vec<Geometry>> {
    let data = gunzip(&fs::read(path)?)?;
    let nv: usize = parts.iter().map(|p| p.vertex_count).sum();
    let ni: usize = parts.iter().map(|p| p.index_count).sum();
    if data.len() != nv * STRIDE + ni * 4 {
        return Err(format!("{}: size does not match the catalogue", path.display()).into());
    }
    let (vs, is) = data.split_at(nv * STRIDE);
    let (mut v, mut i) = (0, 0);
    let mut out = vec![];
    for p in parts {
        let mut g = Geometry::default();
        for x in vs[v * STRIDE..(v + p.vertex_count) * STRIDE]
            .as_chunks::<STRIDE>()
            .0
        {
            let f = |k: usize| f64::from(f32::from_le_bytes([x[k], x[k + 1], x[k + 2], x[k + 3]]));
            let n = |k: usize| f64::from(i16::from_le_bytes([x[k], x[k + 1]])) / 32767.0;
            g.pos.push([f(0), f(4), f(8)]);
            g.normal.push([n(12), n(14), n(16)]);
            g.tendon.push(n(18) as f32);
        }
        for t in is[i * 4..(i + p.index_count) * 4].as_chunks::<12>().0 {
            let k = |j: usize| u32::from_le_bytes([t[j], t[j + 1], t[j + 2], t[j + 3]]);
            g.tris.push([k(0), k(4), k(8)].map(|k| k - v as u32));
        }
        v += p.vertex_count;
        i += p.index_count;
        out.push(g);
    }
    Ok(out)
}
