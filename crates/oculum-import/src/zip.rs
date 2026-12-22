//! Reads zip archives, also when only some byte ranges of the file are at hand.
use crate::blend::Result;
use std::{collections::BTreeMap, io::Read, path::Path};

struct Entry {
    local: usize,
    packed: usize,
    size: usize,
    method: usize,
}

pub struct Zip {
    /// Byte ranges of the file with their offsets, in any order.
    ranges: Vec<(usize, Vec<u8>)>,
    entries: BTreeMap<String, Entry>,
}

fn u16_at(b: &[u8], i: usize) -> Result<usize> {
    let s = b.get(i..i + 2).ok_or("truncated archive")?;
    Ok(u16::from_le_bytes(s.try_into()?) as usize)
}

fn u32_at(b: &[u8], i: usize) -> Result<usize> {
    let s = b.get(i..i + 4).ok_or("truncated archive")?;
    Ok(u32::from_le_bytes(s.try_into()?) as usize)
}

impl Zip {
    pub fn open(path: &Path) -> Result<Self> {
        Self::new(vec![(0, std::fs::read(path)?)])
    }

    /// The last range must hold the directory and the end of the archive.
    pub fn new(ranges: Vec<(usize, Vec<u8>)>) -> Result<Self> {
        let (base, tail) = ranges.last().ok_or("no data")?;
        let end = tail
            .windows(4)
            .rposition(|w| w == b"PK\x05\x06")
            .ok_or("not a zip archive")?;
        let count = u16_at(tail, end + 10)?;
        let mut at = u32_at(tail, end + 16)?
            .checked_sub(*base)
            .ok_or("the directory is missing")?;
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            if tail.get(at..at + 4) != Some(b"PK\x01\x02") {
                return Err("bad zip directory".into());
            }
            let name = u16_at(tail, at + 28)?;
            let path = tail.get(at + 46..at + 46 + name).ok_or("truncated name")?;
            let extra = u16_at(tail, at + 30)?;
            let mut entry = Entry {
                method: u16_at(tail, at + 10)?,
                packed: u32_at(tail, at + 20)?,
                size: u32_at(tail, at + 24)?,
                local: u32_at(tail, at + 42)?,
            };
            // Zip64: values that do not fit follow in this order.
            let mut x = at + 46 + name;
            while x + 4 <= at + 46 + name + extra {
                let (id, n) = (u16_at(tail, x)?, u16_at(tail, x + 2)?);
                let mut y = x + 4;
                for v in [&mut entry.size, &mut entry.packed, &mut entry.local] {
                    if id == 1 && *v == u32::MAX as usize && y + 8 <= x + 4 + n {
                        *v = u32_at(tail, y)? | u32_at(tail, y + 4)? << 32;
                        y += 8;
                    }
                }
                x += 4 + n;
            }
            entries.insert(String::from_utf8_lossy(path).into_owned(), entry);
            at += 46 + name + extra + u16_at(tail, at + 32)?;
        }
        Ok(Self { ranges, entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    fn bytes(&self, at: usize, n: usize) -> Result<&[u8]> {
        self.ranges
            .iter()
            .find_map(|(start, data)| {
                let i = at.checked_sub(*start)?;
                data.get(i..i + n)
            })
            .ok_or_else(|| "this part of the archive is missing".into())
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        let e = self.entries.get(name).ok_or_else(|| format!("no {name}"))?;
        let head = self.bytes(e.local, 30)?;
        let start = e.local + 30 + u16_at(head, 26)? + u16_at(head, 28)?;
        let raw = self.bytes(start, e.packed)?;
        match e.method {
            0 => Ok(raw.to_vec()),
            8 => {
                let mut out = Vec::with_capacity(e.size);
                flate2::read::DeflateDecoder::new(raw)
                    .take(e.size as u64 + 1)
                    .read_to_end(&mut out)?;
                if out.len() != e.size {
                    return Err(format!("{name}: wrong size").into());
                }
                Ok(out)
            }
            m => Err(format!("{name}: compression method {m}").into()),
        }
    }
}
