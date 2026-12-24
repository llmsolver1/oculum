//! The stored form: small numbers, so that they compress well.
//! `OCT1`, number of lines, then for each line: step of the part, number of knots, and for each
//! knot the change of its step in 1/65536 m, and the change of its radius in 1/262144 m.
use crate::{Knot, Line};

const PLACE: f32 = 65_536.;
const RADIUS: f32 = 262_144.;

fn put(mut v: u32, out: &mut Vec<u8>) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}
fn signed(v: i32, out: &mut Vec<u8>) {
    put(((v << 1) ^ (v >> 31)) as u32, out);
}

/// What a decoder will see.
pub fn round(k: Knot) -> Knot {
    Knot { at: k.at.map(|x| (x * PLACE).round() / PLACE), radius: (k.radius * RADIUS).round() / RADIUS }
}

/// Lines have to be in the order of their parts.
pub fn pack(lines: &[Line]) -> Vec<u8> {
    let mut out = b"OCT1".to_vec();
    put(lines.len() as u32, &mut out);
    let mut part = 0;
    for l in lines {
        put(l.part - part, &mut out);
        part = l.part;
        put(l.knots.len() as u32, &mut out);
        let (mut at, mut step, mut radius) = ([0i32; 3], [0i32; 3], 0);
        for (i, k) in l.knots.iter().enumerate() {
            for a in 0..3 {
                let to = (k.at[a] * PLACE).round() as i32;
                let now = to - at[a];
                signed(now - step[a], &mut out);
                // The way to the first knot says nothing about the next step.
                step[a] = if i == 0 { 0 } else { now };
                at[a] = to;
            }
            let to = (k.radius * RADIUS).round() as i32;
            signed(to - radius, &mut out);
            radius = to;
        }
    }
    out
}

/// `None` if the data is damaged.
pub fn unpack(data: &[u8]) -> Option<Vec<Line>> {
    let mut rest = data.strip_prefix(b"OCT1")?.iter();
    let mut take = || -> Option<u32> {
        let mut v = 0u32;
        for shift in (0..35).step_by(7) {
            let b = *rest.next()?;
            v |= u32::from(b & 127).checked_shl(shift)?;
            if b < 128 {
                return Some(v);
            }
        }
        None
    };
    let count = take()? as usize;
    // A knot takes at least four bytes: no length beyond the data is believed.
    let most = data.len() / 4;
    if count > most {
        return None;
    }
    let mut lines = Vec::with_capacity(count);
    let mut part = 0u32;
    for _ in 0..count {
        part = part.checked_add(take()?)?;
        let n = take()? as usize;
        if !(2..=most).contains(&n) {
            return None;
        }
        let (mut at, mut step, mut radius) = ([0i32; 3], [0i32; 3], 0i32);
        let mut knots = Vec::with_capacity(n);
        for i in 0..n {
            let mut number = || take().map(|v| (v >> 1) as i32 ^ -((v & 1) as i32));
            for a in 0..3 {
                let now = step[a].checked_add(number()?)?;
                at[a] = at[a].checked_add(now)?;
                step[a] = if i == 0 { 0 } else { now };
            }
            radius = radius.checked_add(number()?)?;
            if radius < 0 {
                return None;
            }
            knots.push(Knot { at: at.map(|x| x as f32 / PLACE), radius: radius as f32 / RADIUS });
        }
        lines.push(Line { part, knots });
    }
    rest.next().is_none().then_some(lines)
}
