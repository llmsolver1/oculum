//! BodyParts3D 4.0: the original OBJ archive, read without unpacking it.
use crate::{blend::Result, geom::*, poly::Poly};
use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    path::Path,
};

/// Millimetres, Z up, Y towards the back, to metres in the app's frame. The offset puts the
/// feet on the floor and is the one the shipped atlas uses.
pub const TO_APP_MM: M4 = M4([
    [0.001, 0.0, 0.0, 0.0],
    [0.0, 0.0, -0.001, 0.0],
    [0.0, 0.001, 0.0, 0.0],
    [0.0, 0.078_111_2, -0.1, 1.0],
]);

pub struct Archive {
    data: Vec<u8>,
    /// Part id to (offset, packed size, size, method).
    entries: BTreeMap<String, (usize, usize, usize, u16)>,
}

fn u16_at(b: &[u8], i: usize) -> Result<usize> {
    let s = b.get(i..i + 2).ok_or("truncated archive")?;
    Ok(u16::from_le_bytes(s.try_into()?) as usize)
}

fn u32_at(b: &[u8], i: usize) -> Result<usize> {
    let s = b.get(i..i + 4).ok_or("truncated archive")?;
    Ok(u32::from_le_bytes(s.try_into()?) as usize)
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        let data = std::fs::read(path)?;
        let end = data
            .windows(4)
            .rposition(|w| w == b"PK\x05\x06")
            .ok_or("not a zip archive")?;
        let (count, mut at) = (u16_at(&data, end + 10)?, u32_at(&data, end + 16)?);
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            if data.get(at..at + 4) != Some(b"PK\x01\x02") {
                return Err("bad zip directory".into());
            }
            let method = u16_at(&data, at + 10)? as u16;
            let (packed, size) = (u32_at(&data, at + 20)?, u32_at(&data, at + 24)?);
            let (name, extra, note) = (
                u16_at(&data, at + 28)?,
                u16_at(&data, at + 30)?,
                u16_at(&data, at + 32)?,
            );
            let local = u32_at(&data, at + 42)?;
            let path = data.get(at + 46..at + 46 + name).ok_or("truncated name")?;
            let path = String::from_utf8_lossy(path);
            if let Some(id) = path.rsplit('/').next().and_then(|f| f.strip_suffix(".obj")) {
                let start = local + 30 + u16_at(&data, local + 26)? + u16_at(&data, local + 28)?;
                entries.insert(id.to_string(), (start, packed, size, method));
            }
            at += 46 + name + extra + note;
        }
        Ok(Self { data, entries })
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// One part in the app's frame. Seams in the source split vertices; weld them.
    pub fn mesh(&self, id: &str) -> Result<Poly> {
        let &(start, packed, size, method) = self
            .entries
            .get(id)
            .ok_or_else(|| format!("no part {id}"))?;
        let raw = self
            .data
            .get(start..start + packed)
            .ok_or("truncated part")?;
        let mut text = Vec::with_capacity(size);
        match method {
            0 => text.extend_from_slice(raw),
            8 => {
                flate2::read::DeflateDecoder::new(raw)
                    .take(256 << 20)
                    .read_to_end(&mut text)?;
            }
            m => return Err(format!("{id}: compression method {m}").into()),
        }
        let mut p = Poly::default();
        let (mut weld, mut remap) = (HashMap::new(), vec![]);
        for line in std::str::from_utf8(&text)?.lines() {
            let mut w = line.split_ascii_whitespace();
            match w.next() {
                Some("v") => {
                    let v: Vec<f64> = w
                        .take(3)
                        .map(str::parse)
                        .collect::<std::result::Result<_, _>>()?;
                    let v: V3 = v.try_into().map_err(|_| "short vertex")?;
                    let key = v.map(|x| (x * 1000.0).round() as i64);
                    remap.push(*weld.entry(key).or_insert_with(|| {
                        p.pos.push(v);
                        p.pos.len() as u32 - 1
                    }));
                }
                Some("f") => {
                    let mut f = vec![];
                    for c in w {
                        let i: usize = c.split('/').next().unwrap_or("").parse()?;
                        f.push(*remap.get(i.wrapping_sub(1)).ok_or("bad face index")?);
                    }
                    p.faces.push(f);
                    p.smooth.push(true);
                    p.mat.push(0);
                }
                _ => {}
            }
        }
        p.compact();
        p.transform(&TO_APP_MM);
        Ok(p)
    }
}
