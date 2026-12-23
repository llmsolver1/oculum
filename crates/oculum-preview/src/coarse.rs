//! A quick, rough reduction of a scene's triangles, only to measure what coarser meshes would save.
//! Vertices that share a cell of a grid become one of them, with its normal and weights.
use oculum_scene::format::VERTEX_BYTES;
use oculum_scene::{Scene, V3};
use std::collections::HashMap;

/// The triangles of a part with cells of `cell` mm.
fn merged(places: &[V3], indices: &[u32], cell: f32) -> Vec<u32> {
    let mut first: HashMap<[i32; 3], u32> = HashMap::new();
    let to: Vec<u32> = places
        .iter()
        .enumerate()
        .map(|(i, p)| *first.entry(p.arr().map(|v| (v / cell).floor() as i32)).or_insert(i as u32))
        .collect();
    let kept = indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| to[i as usize]));
    kept.filter(|[a, b, c]| a != b && b != c && a != c).flatten().collect()
}

/// Leaves about `share` of the triangles of every part.
pub fn reduce(scene: &mut Scene, share: f32) {
    let mut all = vec![];
    for p in &mut scene.parts {
        let size = p.max - p.min;
        let bytes = &scene.vertices[p.first_vertex as usize * VERTEX_BYTES..][..p.vertices as usize * VERTEX_BYTES];
        let place = |v: &[u8; VERTEX_BYTES]| {
            let at = |o: usize| f32::from(u16::from_le_bytes([v[o], v[o + 1]])) / 65535.;
            V3::from([size.x * at(0), size.y * at(2), size.z * at(4)])
        };
        let places: Vec<V3> = bytes.as_chunks::<VERTEX_BYTES>().0.iter().map(place).collect();
        let indices = &scene.indices[p.first_index as usize..][..p.indices as usize];
        // The size of the cells that gives the wanted number.
        let (mut low, mut high) = (1e-3f32, size.len().max(1e-2));
        for _ in 0..14 {
            let middle = (low * high).sqrt();
            if merged(&places, indices, middle).len() as f32 > share * indices.len() as f32 { low = middle } else { high = middle }
        }
        let new = merged(&places, indices, low);
        (p.first_index, p.indices) = (all.len() as u32, new.len() as u32);
        all.extend(new);
    }
    scene.indices = all;
}
