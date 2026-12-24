//! A small transport form of an OCS1 survey, for the first download.
//!
//! Positions are stored in 14 bits per axis (about 0.1 mm for a body), normals as 10-bit
//! octahedral pairs, indices relative to the highest index so far. Values are zigzag deltas in
//! byte planes, which gzip packs well. Unpacking gives a normal OCS1 file with the same parts,
//! vertex order, ids and triangles.
use crate::{STRIDE, survey};

const MAGIC: &[u8; 4] = b"OCQ1";
const HEADER: usize = 4 + 4 * 3 + 4 * 4;
const STEPS: f32 = 16383.0;
const NORMAL_STEPS: f32 = 1023.0;

fn zigzag(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}
fn unzigzag(v: u32) -> i32 {
    (v >> 1) as i32 ^ -((v & 1) as i32)
}
fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn octahedral(n: [f32; 3]) -> [f32; 2] {
    let sum = (n[0].abs() + n[1].abs() + n[2].abs()).max(1e-9);
    let (x, y) = (n[0] / sum, n[1] / sum);
    if n[2] >= 0.0 {
        [x, y]
    } else {
        [(1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)]
    }
}
fn direction([x, y]: [f32; 2]) -> [f32; 3] {
    let z = 1.0 - x.abs() - y.abs();
    let (x, y) = if z >= 0.0 { (x, y) } else { ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)) };
    let len = (x * x + y * y + z * z).sqrt().max(1e-9);
    [x / len, y / len, z / len]
}

/// Adds one stream of `u32` values as `bytes` byte planes.
fn planes(out: &mut Vec<u8>, values: &[u32], bytes: usize) {
    for byte in 0..bytes {
        out.extend(values.iter().map(|v| (v >> (8 * byte)) as u8));
    }
}

/// The transport form of an OCS1 file. `None` if `data` is not a valid survey.
pub fn pack(data: &[u8], parts: usize) -> Option<Vec<u8>> {
    let layout = survey(data, parts)?;
    let table = &data[8..layout.vertices.start];
    let vertices = &data[layout.vertices];
    let count = vertices.len() / STRIDE;
    let float = |v: &[u8], axis: usize| f32::from_le_bytes(v[axis * 4..axis * 4 + 4].try_into().unwrap());
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in vertices.chunks_exact(STRIDE) {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(float(v, axis));
            hi[axis] = hi[axis].max(float(v, axis));
        }
    }
    let extent = (0..3).map(|a| hi[a] - lo[a]).fold(1e-6, f32::max);
    let mut out = Vec::new();
    out.extend(MAGIC);
    for n in [table.len() / 12, count, layout.indices.len() / 4] {
        out.extend((n as u32).to_le_bytes());
    }
    for f in [lo[0], lo[1], lo[2], extent] {
        out.extend(f.to_le_bytes());
    }
    out.extend(table);
    let mut stream = |bytes: usize, value: &dyn Fn(&[u8]) -> i32| {
        let mut last = 0;
        let deltas: Vec<u32> = vertices
            .chunks_exact(STRIDE)
            .map(|v| {
                let now = value(v);
                zigzag(now - std::mem::replace(&mut last, now))
            })
            .collect();
        planes(&mut out, &deltas, bytes);
    };
    for (axis, low) in lo.into_iter().enumerate() {
        stream(2, &|v| ((float(v, axis) - low) / extent * STEPS).round() as i32);
    }
    for axis in 0..2 {
        stream(2, &|v| {
            let n = std::array::from_fn(|i| {
                f32::from(i16::from_le_bytes([v[12 + i * 2], v[13 + i * 2]])) / 32767.0
            });
            ((octahedral(n)[axis] * 0.5 + 0.5) * NORMAL_STEPS).round() as i32
        });
    }
    stream(2, &|v| i32::from(u16::from_le_bytes([v[18], v[19]])));
    let mut next = 0i32;
    let indices: Vec<u32> = data[layout.indices]
        .chunks_exact(4)
        .map(|b| {
            let index = i32::from_le_bytes(b.try_into().unwrap());
            let code = zigzag(next - index);
            next = next.max(index + 1);
            code
        })
        .collect();
    planes(&mut out, &indices, 4);
    Some(out)
}

/// Rebuilds the OCS1 file. Every read is checked; the caller validates the result with `survey`.
pub fn unpack(data: &[u8]) -> Option<Vec<u8>> {
    if data.get(..4)? != MAGIC {
        return None;
    }
    let [parts, vertices, indices] = [word(data, 4)?, word(data, 8)?, word(data, 12)?].map(|n| n as usize);
    let real = |at| word(data, at).map(f32::from_bits).filter(|f| f.is_finite());
    let lo = [real(16)?, real(20)?, real(24)?];
    let extent = real(28)?;
    let body = HEADER.checked_add(parts.checked_mul(12)?)?;
    let total = body.checked_add(vertices.checked_mul(12)?)?.checked_add(indices.checked_mul(4)?)?;
    if data.len() != total {
        return None;
    }
    let table = &data[HEADER..body];
    let start = 8 + table.len();
    let mut out = vec![0; start + vertices * STRIDE + indices * 4];
    out[..4].copy_from_slice(b"OCS1");
    out[4..8].copy_from_slice(&(parts as u32).to_le_bytes());
    out[8..start].copy_from_slice(table);
    let (rows, tail) = out[start..].split_at_mut(vertices * STRIDE);
    let streams: Vec<&[u8]> = data[body..body + vertices * 12].chunks_exact((vertices * 2).max(1)).collect();
    if streams.len() != 6 {
        return None;
    }
    let mut last = [0i32; 6];
    let mut ids = table.chunks_exact(12).map(|row| (word(row, 0), word(row, 4)));
    let (mut id, mut left) = (0, 0);
    for (i, v) in rows.chunks_exact_mut(STRIDE).enumerate() {
        while left == 0 {
            let (Some(next), Some(n)) = ids.next()? else { return None };
            (id, left) = (next, n);
        }
        left -= 1;
        for (value, stream) in last.iter_mut().zip(&streams) {
            let code = u32::from(stream[i]) | u32::from(stream[i + vertices]) << 8;
            *value = value.wrapping_add(unzigzag(code));
        }
        for axis in 0..3 {
            let p = lo[axis] + last[axis] as f32 / STEPS * extent;
            v[axis * 4..axis * 4 + 4].copy_from_slice(&p.to_le_bytes());
        }
        let n = direction([last[3], last[4]].map(|q| q as f32 / NORMAL_STEPS * 2.0 - 1.0));
        for (axis, c) in n.into_iter().enumerate() {
            v[12 + axis * 2..14 + axis * 2].copy_from_slice(&((c * 32767.0).round() as i16).to_le_bytes());
        }
        v[18..20].copy_from_slice(&(last[5] as u16).to_le_bytes());
        v[20..].copy_from_slice(&id.to_le_bytes());
    }
    let codes = &data[body + vertices * 12..];
    let mut next = 0i32;
    for (i, slot) in tail.chunks_exact_mut(4).enumerate() {
        let code = (0..4).fold(0, |n, byte| n | u32::from(codes[i + indices * byte]) << (8 * byte));
        let index = next.wrapping_sub(unzigzag(code));
        next = next.max(index.wrapping_add(1));
        slot.copy_from_slice(&index.to_le_bytes());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn parts() -> usize {
        serde_json::from_str::<serde_json::Value>(crate::CATALOG).unwrap()["parts"].as_array().unwrap().len()
    }
    fn home() -> Vec<u8> {
        let mut data = Vec::new();
        flate2::read::GzDecoder::new(&include_bytes!("../../../apps/web/anatomy/survey-home.mesh")[..])
            .read_to_end(&mut data)
            .unwrap();
        data
    }

    #[test]
    fn unpacking_keeps_every_part_and_triangle_within_a_tenth_of_a_millimetre() {
        let parts = parts();
        let source = home();
        let small = pack(&source, parts).unwrap();
        let back = unpack(&small).unwrap();
        assert_eq!(back.len(), source.len());
        let (a, b) = (survey(&source, parts).unwrap(), survey(&back, parts).unwrap());
        assert_eq!(a.draws, b.draws);
        assert_eq!(source[a.indices], back[b.indices]);
        let (mut far, mut turned) = (0f32, 1f32);
        let rows = |d: &'static [u8]| d.as_chunks::<STRIDE>().0.iter();
        let (source, back): (&'static [u8], &'static [u8]) = (source.leak(), back.leak());
        for (p, q) in rows(&source[a.vertices]).zip(rows(&back[b.vertices])) {
            assert_eq!(p[18..], q[18..]);
            let float = |v: &[u8], i: usize| f32::from_le_bytes(v[i * 4..i * 4 + 4].try_into().unwrap());
            let normal = |v: &[u8], i: usize| f32::from(i16::from_le_bytes([v[12 + i * 2], v[13 + i * 2]])) / 32767.0;
            far = far.max((0..3).map(|i| (float(p, i) - float(q, i)).powi(2)).sum::<f32>().sqrt());
            // Stored normals are rounded, so neither is exactly one long.
            let length = |v| (0..3).map(|i| normal(v, i).powi(2)).sum::<f32>().sqrt();
            if length(p) > 0.5 {
                let dot = (0..3).map(|i| normal(p, i) * normal(q, i)).sum::<f32>();
                turned = turned.min(dot / (length(p) * length(q)));
            }
        }
        assert!(far < 0.000_12, "{far} m");
        assert!(turned.min(1.0).acos().to_degrees() < 0.3, "{turned}");
    }

    #[test]
    fn damaged_files_are_refused() {
        let small = pack(&home(), parts()).unwrap();
        for n in [0, 3, 4, 31, 32, 500, small.len() - 1] {
            assert!(unpack(&small[..n]).is_none());
        }
        let mut wrong = small.clone();
        wrong[8] ^= 1;
        assert!(unpack(&wrong).is_none());
        // A damaged value may still unpack, but then the survey check refuses foreign indices.
        let mut foreign = small;
        let at = foreign.len() - 1;
        foreign[at] = 0x7f;
        assert!(unpack(&foreign).is_none_or(|d| survey(&d, parts()).is_none()));
    }
}
