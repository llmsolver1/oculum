//! Unpacks the app's WOFF2 fonts for the tests. Outside the browser Rune reads them only with a
//! feature that makes a second copy of Rune to compile. (https://www.w3.org/TR/WOFF2/)
use std::io::Read;

const TAGS: &[u8] = b"cmapheadhheahmtxmaxpnameOS/2postcvt fpgmglyflocaprepCFF VORGEBDTEBLCgasphdmxkernLTSHPCLTVDMXvheavmtxBASEGDEFGPOSGSUBEBSCJSTFMATHCBDTCBLCCOLRCPALSVG sbixacntavarbdatblocbslncvarfdscfeatfmtxfvargvarhstyjustlcarmortmorxopbdproptrakZapfSilfGlatGlocFeatSill";

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn u8(&mut self) -> usize {
        self.take(1)[0].into()
    }
    fn u16(&mut self) -> usize {
        self.u8() << 8 | self.u8()
    }
    fn u32(&mut self) -> usize {
        self.u16() << 16 | self.u16()
    }
    fn base128(&mut self) -> usize {
        let mut n = 0;
        loop {
            let b = self.u8();
            n = n << 7 | b & 127;
            if b < 128 {
                return n;
            }
        }
    }
    fn short(&mut self) -> usize {
        match self.u8() {
            253 => self.u16(),
            254 => self.u8() + 506,
            255 => self.u8() + 253,
            n => n,
        }
    }
}
fn put(out: &mut Vec<u8>, v: i32) {
    out.extend((v as i16).to_be_bytes());
}

/// The outlines and where each begins, and the left edge of each glyph.
fn glyphs(data: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<i32>) {
    let mut head = Bytes(data);
    head.take(4);
    let count = head.u16();
    head.u16();
    let sizes = [0; 7].map(|_| head.u32());
    let [mut contours, mut points, mut flags, mut triplets, mut parts, mut boxes, mut code] = sizes.map(|n| Bytes(head.take(n)));
    let given = boxes.take(count.div_ceil(32) * 4);
    let (mut glyf, mut loca, mut lefts) = (vec![], vec![], vec![]);
    for glyph in 0..count {
        loca.extend((glyf.len() as u32).to_be_bytes());
        let n = contours.u16() as u16 as i16;
        let frame = (given[glyph / 8] >> (7 - glyph % 8) & 1 == 1).then(|| boxes.take(8));
        lefts.push(frame.map_or(0, |b| i16::from_be_bytes([b[0], b[1]]).into()));
        if n == 0 {
            continue;
        }
        put(&mut glyf, n.into());
        if n < 0 {
            glyf.extend(frame.expect("a box"));
            let (whole, mut hinted) = (parts.0, false);
            loop {
                let f = parts.u16();
                parts.take(2 + if f & 1 != 0 { 4 } else { 2 } + if f & 8 != 0 { 2 } else if f & 0x40 != 0 { 4 } else if f & 0x80 != 0 { 8 } else { 0 });
                hinted |= f & 0x100 != 0;
                if f & 0x20 == 0 {
                    break;
                }
            }
            glyf.extend(&whole[..whole.len() - parts.0.len()]);
            if hinted {
                let n = triplets.short();
                put(&mut glyf, n as i32);
                glyf.extend(code.take(n));
            }
        } else {
            let mut end = 0;
            let ends: Vec<_> = (0..n).map(|_| { end += points.short(); end }).collect();
            let (mut on, mut steps, mut at) = (vec![], vec![], [0; 2]);
            let [mut least, mut most] = [[i32::MAX; 2], [i32::MIN; 2]];
            for _ in 0..end {
                let flag = flags.u8();
                on.push(u8::from(flag < 128));
                let f = flag & 127;
                let mut b = || triplets.u8();
                let [x, y] = match f {
                    0..10 => [0, ((f & 14) << 7) + b()],
                    10..20 => [((f - 10 & 14) << 7) + b(), 0],
                    20..84 => { let (a, b) = (f - 20, b()); [1 + (a & 0x30) + (b >> 4), 1 + ((a & 12) << 2) + (b & 15)] }
                    84..120 => { let a = f - 84; [1 + (a / 12 << 8) + b(), 1 + (a % 12 >> 2 << 8) + b()] }
                    120..124 => { let (p, q, r) = (b(), b(), b()); [(p << 4) + (q >> 4), ((q & 15) << 8) + r] }
                    _ => { let (p, q, r, s) = (b(), b(), b(), b()); [(p << 8) + q, (r << 8) + s] }
                };
                let sign = |bit: usize, v: usize| if bit & 1 == 1 { v as i32 } else { -(v as i32) };
                // Where only one of the two moves, the lowest bit is its sign.
                let step = [sign(f, x), sign(if f < 10 { f } else { f >> 1 }, y)];
                for i in 0..2 {
                    at[i] += step[i];
                    least[i] = least[i].min(at[i]);
                    most[i] = most[i].max(at[i]);
                }
                steps.push(step);
            }
            match frame {
                Some(b) => glyf.extend(b),
                None => {
                    *lefts.last_mut().unwrap() = least[0];
                    [least[0], least[1], most[0], most[1]].iter().for_each(|&v| put(&mut glyf, v));
                }
            }
            ends.iter().for_each(|&e| put(&mut glyf, e as i32 - 1));
            let n = triplets.short();
            put(&mut glyf, n as i32);
            glyf.extend(code.take(n));
            glyf.extend(on);
            for i in 0..2 {
                steps.iter().for_each(|s| put(&mut glyf, s[i]));
            }
        }
        glyf.resize(glyf.len().next_multiple_of(4), 0);
    }
    loca.extend((glyf.len() as u32).to_be_bytes());
    (glyf, loca, lefts)
}

/// The same font as TrueType.
pub fn unpack(file: &[u8]) -> Vec<u8> {
    let mut b = Bytes(file);
    assert_eq!(b.take(4), b"wOF2");
    let flavor = b.take(4);
    b.take(4);
    let count = b.u16();
    b.take(6);
    let size = b.u32();
    b.take(24);
    let mut list: Vec<([u8; 4], bool, usize)> = vec![];
    for _ in 0..count {
        let f = b.u8();
        let tag: [u8; 4] = if f & 63 == 63 { b.take(4) } else { &TAGS[(f & 63) * 4..][..4] }.try_into().unwrap();
        let changed = if matches!(&tag, b"glyf" | b"loca") { f >> 6 != 3 } else { f >> 6 != 0 };
        let plain = b.base128();
        list.push((tag, changed, if changed { b.base128() } else { plain }));
    }
    let mut data = vec![];
    brotli_decompressor::Decompressor::new(b.take(size), 4096).read_to_end(&mut data).expect("Brotli");
    let mut b = Bytes(&data);
    let mut tables: Vec<_> = list.into_iter().map(|(tag, changed, n)| (tag, changed, b.take(n).to_vec())).collect();
    let find = |tables: &[([u8; 4], bool, Vec<u8>)], tag: &[u8; 4]| tables.iter().position(|t| t.0 == *tag).expect("a table");
    let (glyf, loca) = (find(&tables, b"glyf"), find(&tables, b"loca"));
    if tables[glyf].1 {
        let (outlines, starts, lefts) = glyphs(&tables[glyf].2);
        (tables[glyf].2, tables[loca].2) = (outlines, starts);
        let head = find(&tables, b"head");
        tables[head].2[50..52].copy_from_slice(&[0, 1]);
        let (hmtx, hhea) = (find(&tables, b"hmtx"), find(&tables, b"hhea"));
        if tables[hmtx].1 {
            let wide = usize::from(u16::from_be_bytes([tables[hhea].2[34], tables[hhea].2[35]]));
            let old = std::mem::take(&mut tables[hmtx].2);
            let mut b = Bytes(&old);
            let flags = b.u8();
            let mut widths = Bytes(b.take(wide * 2));
            for (glyph, &left) in lefts.iter().enumerate() {
                if glyph < wide {
                    tables[hmtx].2.extend(widths.take(2));
                }
                let missing = flags & if glyph < wide { 1 } else { 2 } != 0;
                put(&mut tables[hmtx].2, if missing { left } else { b.u16() as i32 });
            }
        }
    }
    tables.sort_by_key(|t| t.0);
    let mut out = flavor.to_vec();
    put(&mut out, count as i32);
    out.extend([0; 6]); // For a binary search nobody makes.
    let mut at = 12 + 16 * count;
    for (tag, _, data) in &tables {
        out.extend(tag);
        out.extend([0; 4]);
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        at += data.len().next_multiple_of(4);
    }
    for (_, _, data) in &tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}
