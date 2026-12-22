//! Compact storage of vertices and indices. Neighbours in a mesh are alike, so the file holds
//! differences between them, byte by byte in separate rows. Gzip then finds little left to store.
use crate::format::{Part, VERTEX_BYTES};

/// Stored steps per value. Positions are stored to 0.02 mm, directions to about 0.1°.
const STEP_MM: f32 = 0.02;
const NORMAL_STEPS: u32 = 2046;
const TANGENT_STEPS: u32 = 254;
const OPEN_STEPS: u32 = 255;
/// Bytes per vertex that are used: eight 16-bit values and eleven single bytes.
const ROWS: usize = 8 * 2 + 11;

/// Number of steps and largest value of the eight 16-bit values of a vertex.
fn scale(p: &Part) -> [(u32, u32); 8] {
    let size = p.max - p.min;
    let along = |v: f32| (((v / STEP_MM).ceil() as u32).clamp(1, 65535), 65535);
    [
        along(size.x), along(size.y), along(size.z), (OPEN_STEPS, 65535),
        (NORMAL_STEPS, 65534), (NORMAL_STEPS, 65534), (TANGENT_STEPS, 65534), (TANGENT_STEPS, 65534),
    ]
}
/// Directions are signed; everything is stored unsigned.
fn lift(i: usize, raw: u16) -> u32 {
    if i < 4 { u32::from(raw) } else { (i32::from(raw as i16) + 32767).max(0) as u32 }
}
fn lower(i: usize, v: u32) -> u16 {
    if i < 4 { v as u16 } else { (v as i32 - 32767) as i16 as u16 }
}
fn level(i: usize, raw: u16, (steps, top): (u32, u32)) -> u16 {
    ((lift(i, raw) * steps + top / 2) / top) as u16
}
fn value(i: usize, level: u16, (steps, top): (u32, u32)) -> u16 {
    lower(i, (u32::from(level) * top + steps / 2) / steps)
}
fn word(v: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([v[i * 2], v[i * 2 + 1]])
}

/// Rounds packed vertices to what the file can hold, so that a scene survives a round trip.
pub fn round(p: &Part, vertices: &mut [u8]) {
    let s = scale(p);
    for v in vertices.chunks_exact_mut(VERTEX_BYTES) {
        for (i, &s) in s.iter().enumerate() {
            let w = value(i, level(i, word(v, i), s), s);
            v[i * 2..i * 2 + 2].copy_from_slice(&w.to_le_bytes());
        }
    }
}

pub fn encode_vertices(parts: &[Part], vertices: &[u8]) -> Vec<u8> {
    let n = vertices.len() / VERTEX_BYTES;
    let mut out = vec![0; n * ROWS];
    for p in parts {
        let s = scale(p);
        let (mut words, mut bytes) = ([0u16; 8], [0u8; 11]);
        for at in p.first_vertex as usize..(p.first_vertex + p.vertices) as usize {
            let v = &vertices[at * VERTEX_BYTES..][..VERTEX_BYTES];
            for i in 0..8 {
                let l = level(i, word(v, i), s[i]);
                let d = l.wrapping_sub(words[i]) as i16;
                let z = ((d << 1) ^ (d >> 15)) as u16;
                out[i * 2 * n + at] = z as u8;
                out[(i * 2 + 1) * n + at] = (z >> 8) as u8;
                words[i] = l;
            }
            for i in 0..11 {
                out[(16 + i) * n + at] = v[16 + i].wrapping_sub(bytes[i]);
                bytes[i] = v[16 + i];
            }
        }
    }
    out
}
/// `None` if the length does not fit.
pub fn decode_vertices(parts: &[Part], rows: &[u8]) -> Option<Vec<u8>> {
    let n = parts.last().map_or(0, |p| (p.first_vertex + p.vertices) as usize);
    if rows.len() != n.checked_mul(ROWS)? {
        return None;
    }
    let mut out = vec![0; n * VERTEX_BYTES];
    for p in parts {
        let s = scale(p);
        let range = p.first_vertex as usize..(p.first_vertex + p.vertices) as usize;
        let part = &mut out[range.start * VERTEX_BYTES..range.end * VERTEX_BYTES];
        // Row by row: this reads memory in order.
        for i in 0..8 {
            let (low, high) = (&rows[i * 2 * n..][range.clone()], &rows[(i * 2 + 1) * n..][range.clone()]);
            let mut last = 0u16;
            for (v, (&l, &h)) in part.chunks_exact_mut(VERTEX_BYTES).zip(low.iter().zip(high)) {
                let z = u16::from_le_bytes([l, h]);
                last = last.wrapping_add((z >> 1) ^ (z & 1).wrapping_neg());
                v[i * 2..i * 2 + 2].copy_from_slice(&value(i, last, s[i]).to_le_bytes());
            }
        }
        for i in 0..11 {
            let mut last = 0u8;
            for (v, &d) in part.chunks_exact_mut(VERTEX_BYTES).zip(&rows[(16 + i) * n..][range.clone()]) {
                last = last.wrapping_add(d);
                v[16 + i] = last;
            }
        }
    }
    Some(out)
}

/// Each index is stored as its distance from the next unused vertex, in 7-bit groups.
/// Needs vertices in order of first use, as [`tidy`] leaves them.
pub fn encode_indices(parts: &[Part], indices: &[u32]) -> Vec<u8> {
    let mut out = vec![];
    for p in parts {
        let mut next = 0;
        for &i in &indices[p.first_index as usize..(p.first_index + p.indices) as usize] {
            let mut code = next - i;
            next += u32::from(code == 0);
            while code > 127 {
                out.push(code as u8 | 128);
                code >>= 7;
            }
            out.push(code as u8);
        }
    }
    out
}
/// `None` if the data ends early, goes on too long or names a vertex that does not exist.
pub fn decode_indices(parts: &[Part], bytes: &[u8]) -> Option<Vec<u32>> {
    let mut bytes = bytes.iter();
    let mut out = vec![];
    for p in parts {
        let mut next = 0u32;
        for _ in 0..p.indices {
            let (mut code, mut shift) = (0u32, 0);
            loop {
                let b = *bytes.next()?;
                code |= u32::from(b & 127).checked_shl(shift)?;
                shift += 7;
                if b < 128 {
                    break;
                }
            }
            let i = next.checked_sub(code)?;
            next += u32::from(code == 0);
            if i >= p.vertices {
                return None;
            }
            out.push(i);
        }
    }
    bytes.next().is_none().then_some(out)
}

/// Puts neighbouring triangles after one another. Returns the new indices and, for each new
/// vertex, its old number. Vertices that no triangle uses are dropped. This also suits the
/// vertex cache of a GPU. Method: T. Forsyth, "Linear-speed vertex cache optimisation", 2006.
pub fn tidy(vertices: usize, indices: &[u32]) -> (Vec<u32>, Vec<u32>) {
    const RECENT: usize = 32;
    let count = indices.len() / 3;
    // The triangles around each vertex.
    let mut first = vec![0usize; vertices + 1];
    for &v in indices {
        first[v as usize + 1] += 1;
    }
    for v in 0..vertices {
        first[v + 1] += first[v];
    }
    let mut fill = first.clone();
    let mut around = vec![0usize; indices.len()];
    for (at, &v) in indices.iter().enumerate() {
        around[fill[v as usize]] = at / 3;
        fill[v as usize] += 1;
    }
    let mut left: Vec<u32> = (0..vertices).map(|v| (first[v + 1] - first[v]) as u32).collect();
    let mut done = vec![false; count];
    let mut order = Vec::with_capacity(count);
    let mut recent: Vec<u32> = vec![];
    let mut from = 0;
    while order.len() < count {
        // Vertices used lately count most, then those with few triangles left.
        let score = |v: u32| -> f32 {
            let place = recent.iter().position(|&r| r == v);
            let near = match place {
                Some(0..=2) => 0.75,
                Some(p) => (1. - (p - 3) as f32 / (RECENT - 3) as f32).powf(1.5),
                None => 0.,
            };
            near + 2. / (left[v as usize].max(1) as f32).sqrt()
        };
        let mut best: Option<(f32, usize)> = None;
        for &v in &recent {
            for &t in &around[first[v as usize]..first[v as usize + 1]] {
                if !done[t] {
                    let s = (0..3).map(|k| score(indices[t * 3 + k])).sum();
                    if best.is_none_or(|b| s > b.0) {
                        best = Some((s, t));
                    }
                }
            }
        }
        let t = best.map_or_else(|| { while done[from] { from += 1; } from }, |b| b.1);
        done[t] = true;
        order.push(t);
        for k in 0..3 {
            let v = indices[t * 3 + k];
            left[v as usize] -= 1;
            recent.retain(|&r| r != v);
            recent.insert(0, v);
        }
        recent.truncate(RECENT);
    }
    let mut new = vec![u32::MAX; vertices];
    let (mut old, mut out) = (vec![], Vec::with_capacity(indices.len()));
    for t in order {
        let tri = [0, 1, 2].map(|k| indices[t * 3 + k]);
        // Same winding, but a new vertex comes last.
        let turn = (0..3).max_by_key(|&k| { let v = new[tri[(k + 2) % 3] as usize]; (v, 2 - k) }).unwrap();
        for k in 0..3 {
            let v = tri[(turn + k) % 3];
            if new[v as usize] == u32::MAX {
                new[v as usize] = old.len() as u32;
                old.push(v);
            }
            out.push(new[v as usize]);
        }
    }
    (out, old)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A bumpy grid with its triangles in a random order.
    fn grid(n: u32) -> (usize, Vec<u32>) {
        let mut t = vec![];
        for y in 0..n {
            for x in 0..n {
                let a = y * (n + 1) + x;
                t.push([a, a + 1, a + n + 2]);
                t.push([a, a + n + 2, a + n + 1]);
            }
        }
        let count = t.len();
        for i in 0..count {
            t.swap(i, (i * 7919 + 13) % count);
        }
        (((n + 1) * (n + 1)) as usize, t.concat())
    }
    fn turned(t: &[u32]) -> [u32; 3] {
        let k = (0..3).min_by_key(|&k| t[k]).unwrap();
        [t[k], t[(k + 1) % 3], t[(k + 2) % 3]]
    }
    #[test]
    fn tidying_keeps_every_triangle_and_its_winding() {
        let (n, t) = grid(20);
        let (new, old) = tidy(n, &t);
        assert_eq!(old.len(), n);
        let mut a: Vec<_> = t.chunks_exact(3).map(turned).collect();
        let mut b: Vec<_> = new.chunks_exact(3).map(|c| turned(&[old[c[0] as usize], old[c[1] as usize], old[c[2] as usize]])).collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }
    #[test]
    fn tidy_indices_take_about_one_byte() {
        let (n, t) = grid(60);
        let (new, _) = tidy(n, &t);
        let part = Part {
            key: String::new(), material: 0, min: Default::default(), max: Default::default(), first_vertex: 0, vertices: n as u32,
            first_index: 0, indices: new.len() as u32, source: String::new(),
        };
        let bytes = encode_indices(std::slice::from_ref(&part), &new);
        assert!(bytes.len() < new.len() * 5 / 4, "{} bytes for {} indices", bytes.len(), new.len());
        assert_eq!(decode_indices(std::slice::from_ref(&part), &bytes).unwrap(), new);
        assert!(decode_indices(std::slice::from_ref(&part), &bytes[1..]).is_none());
    }
    #[test]
    fn rounding_a_value_twice_changes_nothing() {
        for i in 0..8 {
            for s in [(1, 65535), (37, 65535), (6500, 65535), (NORMAL_STEPS, 65534), (TANGENT_STEPS, 65534)] {
                if (i < 4) != (s.1 == 65535) {
                    continue;
                }
                for raw in (0..=65535u16).step_by(97) {
                    let once = value(i, level(i, raw, s), s);
                    assert_eq!(value(i, level(i, once, s), s), once, "{i} {s:?} {raw}");
                }
            }
        }
        // A direction straight along an axis stays exact.
        assert_eq!(value(4, level(4, 0, (NORMAL_STEPS, 65534)), (NORMAL_STEPS, 65534)), 0);
    }
}
