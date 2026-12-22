//! Crops of the CT teaching collection and the MR atlas of the eye, from their NIfTI originals.
use crate::{
    blend::Result,
    fetch, field,
    geom::*,
    manifest::{gunzip, hex},
    pack::{gzip, vertex},
    shipped::{Part, catalogue},
    zip::Zip,
};
use std::{fmt::Write as _, fs, io::Read, io::Write, path::Path};

struct Nifti {
    size: [usize; 3],
    /// Voxel to millimetres: rows of the 3 x 4 matrix.
    affine: [[f64; 4]; 3],
    value: Vec<f64>,
}

impl Nifti {
    fn read(packed: &[u8]) -> Result<Self> {
        let d = gunzip(packed)?;
        if d.get(344..347) != Some(b"n+1") {
            return Err("not a NIfTI-1 file".into());
        }
        let short = |at: usize| i16::from_le_bytes([d[at], d[at + 1]]);
        let float =
            |at: usize| f64::from(f32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]));
        let size: [usize; 3] = std::array::from_fn(|k| short(42 + 2 * k).max(1) as usize);
        let affine = if short(254) > 0 {
            std::array::from_fn(|r| std::array::from_fn(|c| float(280 + 16 * r + 4 * c)))
        } else {
            let [b, c, e] = [256, 260, 264].map(float);
            let a = (1.0 - b * b - c * c - e * e).max(0.0).sqrt();
            let flip = if float(76) < 0.0 { -1.0 } else { 1.0 };
            let turn = [
                [
                    a * a + b * b - c * c - e * e,
                    2.0 * (b * c - a * e),
                    2.0 * (b * e + a * c),
                ],
                [
                    2.0 * (b * c + a * e),
                    a * a + c * c - b * b - e * e,
                    2.0 * (c * e - a * b),
                ],
                [
                    2.0 * (b * e - a * c),
                    2.0 * (c * e + a * b),
                    a * a + e * e - b * b - c * c,
                ],
            ];
            let step = [float(80), float(84), float(88) * flip];
            std::array::from_fn(|r| {
                std::array::from_fn(|c| match c {
                    3 => float(268 + 4 * r),
                    _ => turn[r][c] * step[c],
                })
            })
        };
        let (slope, shift) = match float(112) {
            s if s == 0.0 || !s.is_finite() => (1.0, 0.0),
            s => (s, float(116)),
        };
        let (kind, start) = (short(70), float(108) as usize);
        let width = match kind {
            2 | 256 => 1,
            4 | 512 => 2,
            8 | 16 | 768 => 4,
            64 => 8,
            k => return Err(format!("NIfTI data type {k}").into()),
        };
        let count: usize = size.iter().product();
        let raw = d
            .get(start..start + count * width)
            .ok_or("truncated image")?;
        let value = raw
            .chunks_exact(width)
            .map(|b| {
                let v = match kind {
                    2 => f64::from(b[0]),
                    256 => f64::from(b[0] as i8),
                    4 => f64::from(i16::from_le_bytes([b[0], b[1]])),
                    512 => f64::from(u16::from_le_bytes([b[0], b[1]])),
                    8 => f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    768 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    16 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    _ => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
                };
                v * slope + shift
            })
            .collect();
        Ok(Self {
            size,
            affine,
            value,
        })
    }

    /// Whether the axes run to the right, the front and the top, with this voxel size.
    fn upright(&self, mm: f64) -> bool {
        (0..3).all(|c| {
            let axis: V3 = std::array::from_fn(|r| self.affine[r][c]);
            (len(axis) - mm).abs() < 1e-3 && axis[c] > 0.9 * mm
        })
    }

    /// Cut out `[x0, x1, y0, y1, z0, z1]` and turn every axis round.
    fn crop(&self, b: [usize; 6]) -> Result<Grid> {
        let n = self.size;
        if !self.upright(1.5) || (0..3).any(|k| b[2 * k + 1] > n[k]) {
            return Err("unexpected orientation or size".into());
        }
        let mut value = vec![];
        for z in (b[4]..b[5]).rev() {
            for y in (b[2]..b[3]).rev() {
                let row = (z * n[1] + y) * n[0];
                value.extend(self.value[row + b[0]..row + b[1]].iter().rev());
            }
        }
        Ok(Grid {
            size: [b[1] - b[0], b[3] - b[2], b[5] - b[4]],
            value,
        })
    }
}

/// Values on a grid, x fastest.
struct Grid {
    size: [usize; 3],
    value: Vec<f64>,
}

/// Squared distance along one line to the lowest parabola (Felzenszwalb and Huttenlocher).
fn parabolas(f: &mut [f64], v: &mut Vec<usize>, z: &mut Vec<f64>) {
    v.clear();
    z.clear();
    let sq = |x: usize| (x * x) as f64;
    for q in (0..f.len()).filter(|q| f[*q].is_finite()) {
        while let Some(&p) = v.last() {
            let s = (f[q] + sq(q) - f[p] - sq(p)) / (2.0 * (q as f64 - p as f64));
            if s > *z.last().unwrap() {
                z.push(s);
                break;
            }
            v.pop();
            z.pop();
        }
        if v.is_empty() {
            z.push(f64::NEG_INFINITY);
        }
        v.push(q);
    }
    if v.is_empty() {
        return;
    }
    let old: Vec<f64> = v.iter().map(|p| f[*p]).collect();
    let mut k = 0;
    for (q, out) in f.iter_mut().enumerate() {
        while k + 1 < v.len() && z[k + 1] < q as f64 {
            k += 1;
        }
        *out = sq(q.abs_diff(v[k])) + old[k];
    }
}

/// The voxel farthest from the outside of a mask. Beyond the crop counts as outside.
fn landmark(mask: &Grid) -> Result<[usize; 3]> {
    let n = mask.size.map(|k| k + 2);
    let id = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
    let mut d = vec![0.0; n[0] * n[1] * n[2]];
    let mut it = mask.value.iter();
    for z in 1..n[2] - 1 {
        for y in 1..n[1] - 1 {
            for x in 1..n[0] - 1 {
                if *it.next().ok_or("short mask")? != 0.0 {
                    d[id(x, y, z)] = f64::INFINITY;
                }
            }
        }
    }
    let (mut v, mut s, mut line) = (vec![], vec![], vec![]);
    let step = [1, n[0], n[0] * n[1]];
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for i in 0..n[a] {
            for j in 0..n[b] {
                let first = i * step[a] + j * step[b];
                line.clear();
                line.extend((0..n[axis]).map(|k| d[first + k * step[axis]]));
                parabolas(&mut line, &mut v, &mut s);
                for (k, x) in line.iter().enumerate() {
                    d[first + k * step[axis]] = *x;
                }
            }
        }
    }
    let (mut best, mut at) = (0.0, [0; 3]);
    for x in 1..n[0] - 1 {
        for y in 1..n[1] - 1 {
            for z in 1..n[2] - 1 {
                if d[id(x, y, z)] > best {
                    (best, at) = (d[id(x, y, z)], [x - 1, y - 1, z - 1]);
                }
            }
        }
    }
    if best < 4.0 {
        return Err("a landmark lies less than two voxels deep".into());
    }
    Ok(at)
}

const CT: &str =
    "https://zenodo.org/api/records/10047263/files/Totalsegmentator_dataset_small_v201.zip/content";
/// The byte range of the archive with its directory. The archive as a whole is 3.2 GB.
const DIRECTORY: (usize, usize, &str) = (
    3_241_600_000,
    3_244_617_817,
    "04dc39ef884c93eca8204ddbd927daa0f0b75bc74308c8153e3bffbf20a60435",
);

struct Scan {
    /// Folder in the archive, and the byte range that holds it.
    key: &'static str,
    range: (usize, usize),
    sha256: &'static str,
    stem: &'static str,
    title: &'static str,
    /// Half-open voxel bounds: x, y, z.
    bounds: [usize; 6],
    preset: usize,
    plane: usize,
    masks: &'static str,
}

const SCANS: [Scan; 13] = [
    Scan {
        key: "s1366",
        range: (5_156, 37_742_718),
        sha256: "831e59c9d031410fef105fc04091f22e87811b30a3fa83d5ff162c6f72f0457e",
        stem: "abdomen",
        title: "Abdomen & pelvis",
        bounds: [53, 277, 104, 268, 58, 328],
        preset: 0,
        plane: 0,
        masks: "liver spleen stomach kidney_right kidney_left aorta vertebrae_L2 sacrum urinary_bladder lung_lower_lobe_right",
    },
    Scan {
        key: "s0310",
        range: (37_742_768, 50_309_948),
        sha256: "c38fe4c07c2047a49ee9a42c73aabe865860094afe4bcf69ecd3e886d0dfae5e",
        stem: "thorax",
        title: "Thorax",
        bounds: [2, 232, 18, 202, 0, 184],
        preset: 2,
        plane: 0,
        masks: "lung_upper_lobe_right lung_middle_lobe_right lung_lower_lobe_right lung_upper_lobe_left lung_lower_lobe_left trachea heart aorta sternum",
    },
    Scan {
        key: "s1164",
        range: (1_592_445_897, 1_615_282_802),
        sha256: "74f338b9d71ca21f1afe921e904a469152f3fbc9f3316b9e39257dafbbc17fa1",
        stem: "heart",
        title: "Heart & great vessels",
        bounds: [56, 208, 64, 204, 44, 204],
        preset: 0,
        plane: 0,
        masks: "heart aorta superior_vena_cava pulmonary_vein trachea esophagus sternum vertebrae_T6",
    },
    Scan {
        key: "s0407",
        range: (870_674_922, 887_210_670),
        sha256: "038903e34befd798f9dda21635f6785f923eadae8ef9091fa9da49475353a1be",
        stem: "ribs",
        title: "Rib cage",
        bounds: [0, 214, 10, 202, 4, 224],
        preset: 1,
        plane: 1,
        masks: "sternum rib_right_2 rib_left_3 rib_right_5 rib_left_7 rib_right_9 rib_left_11 vertebrae_T8",
    },
    Scan {
        key: "s1388",
        range: (1_535_116_928, 1_592_445_847),
        sha256: "ffe30d11f8f543d58889737eedfa3077a1f173b5abc8a732fc9f3523aca26851",
        stem: "neck",
        title: "Cervical spine",
        bounds: [100, 212, 80, 156, 306, 416],
        preset: 1,
        plane: 2,
        masks: "vertebrae_C4 vertebrae_C2 vertebrae_C3 vertebrae_C5 vertebrae_C6 vertebrae_C7 vertebrae_T1 spinal_cord",
    },
    Scan {
        key: "s0011",
        range: (103_599_834, 151_919_108),
        sha256: "7592f5b122522b511c61ae84a29b65b1fd7f3894cf0e29dae2e6841083c011d5",
        stem: "spine",
        title: "Thoracolumbar spine",
        bounds: [92, 212, 48, 164, 68, 424],
        preset: 1,
        plane: 2,
        masks: "vertebrae_T12 vertebrae_T1 vertebrae_T4 vertebrae_T7 vertebrae_T10 vertebrae_L1 vertebrae_L2 vertebrae_L3 vertebrae_L4 vertebrae_L5 sacrum",
    },
    Scan {
        key: "s1206",
        range: (1_720_423_581, 1_768_092_967),
        sha256: "6d27f67103d0e2b03da39a688fbb4412e9fe96db814dfae62ae820a2073c683b",
        stem: "shoulder",
        title: "Left shoulder",
        bounds: [0, 116, 94, 226, 250, 398],
        preset: 1,
        plane: 1,
        masks: "humerus_left scapula_left clavicula_left rib_left_2 lung_upper_lobe_left",
    },
    Scan {
        key: "s0903",
        range: (2_705_833_712, 2_752_411_564),
        sha256: "a5277ad2ae947394a6171466e93b7b7c3bade18f19bc31ff4cc6021d41da9809",
        stem: "arm",
        title: "Right upper arm",
        bounds: [182, 326, 68, 222, 136, 408],
        preset: 1,
        plane: 1,
        masks: "humerus_right scapula_right clavicula_right rib_right_4 lung_upper_lobe_right",
    },
    Scan {
        key: "s1127",
        range: (1_768_093_017, 1_804_619_495),
        sha256: "506d96c3b0896ae4a946a77c294c28ea38e5afc83604c383d30764cbf3b22b01",
        stem: "renal",
        title: "Kidneys & upper abdomen",
        bounds: [40, 224, 42, 202, 128, 276],
        preset: 0,
        plane: 1,
        masks: "kidney_right kidney_left pancreas spleen liver stomach aorta inferior_vena_cava vertebrae_L1",
    },
    Scan {
        key: "s1358",
        range: (1_849_484_005, 1_862_209_940),
        sha256: "8126f94c316cc0622d6ad0bdb29744d98bdf515aaae26253be048f58ad65c2f6",
        stem: "pelvis",
        title: "Bony pelvis",
        bounds: [0, 216, 20, 196, 0, 168],
        preset: 1,
        plane: 0,
        masks: "hip_right hip_left sacrum vertebrae_L5 femur_right femur_left urinary_bladder gluteus_maximus_right",
    },
    Scan {
        key: "s0573",
        range: (520_718_227, 536_524_214),
        sha256: "0154a8d4c5620dc236faab5b7ef52ff47451c57a68b5a552c3546ccdb3a1981c",
        stem: "implant",
        title: "Hip replacement",
        bounds: [4, 220, 22, 198, 64, 240],
        preset: 1,
        plane: 0,
        masks: "femur_left hip_right hip_left sacrum vertebrae_L5 femur_right gluteus_maximus_right",
    },
    Scan {
        key: "s1399",
        range: (578_203_676, 596_578_255),
        sha256: "97a7b23adc8a485cf6b33b2e31f8d6771d0712fa8b770727195dc96726c6029f",
        stem: "hip",
        title: "Left hip",
        bounds: [4, 124, 44, 200, 30, 222],
        preset: 1,
        plane: 1,
        masks: "femur_left hip_left gluteus_maximus_left gluteus_medius_left gluteus_minimus_left iliopsoas_left",
    },
    Scan {
        key: "s0358",
        range: (916_182_570, 958_383_042),
        sha256: "6f927ddb32eafe49d52984a44d73267a6a181f634107e734e4ffc90732419781",
        stem: "thighs",
        title: "Thighs & fixation",
        bounds: [12, 244, 36, 180, 0, 194],
        preset: 1,
        plane: 0,
        masks: "femur_left femur_right gluteus_maximus_right gluteus_maximus_left hip_left hip_right",
    },
];

fn label(stem: &str, mask: &str) -> String {
    match (stem, mask) {
        ("implant", "femur_left") => return "Left hip implant".into(),
        ("thighs", "femur_right") => return "Right femoral hardware".into(),
        _ => {}
    }
    if let Some(v) = mask.strip_prefix("vertebrae_") {
        return v.into();
    }
    let mask = mask.replace("clavicula", "clavicle");
    let mut words: Vec<&str> = mask.split('_').collect();
    if let Some(i) = words.iter().position(|w| ["left", "right"].contains(w)) {
        words[..=i].rotate_right(1);
    }
    let text = words.join(" ");
    text[..1].to_uppercase() + &text[1..]
}

/// Hounsfield units to a byte, with most of the range spent on soft tissue.
fn grey(hu: f64) -> u8 {
    const KNOTS: [(f64, f64); 4] = [
        (-1024.0, 0.0),
        (-160.0, 32.0),
        (320.0, 192.0),
        (1832.0, 255.0),
    ];
    let hu = hu.clamp(KNOTS[0].0, KNOTS[3].0);
    let i = (1..3).find(|i| hu <= KNOTS[*i].0).unwrap_or(3);
    let (a, b) = (KNOTS[i - 1], KNOTS[i]);
    (a.1 + (hu - a.0) * (b.1 - a.1) / (b.0 - a.0)).round_ties_even() as u8
}

fn inflate(d: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    flate2::read::ZlibDecoder::new(d).read_to_end(&mut out)?;
    Ok(out)
}

fn adler(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for part in data.chunks(5552) {
        for x in part {
            a += u32::from(*x);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

pub fn volumes(originals: &Path, web: &Path, code: &Path) -> Result<()> {
    let out = web.join("anatomy/volumes");
    let mut rust = String::from(
        "// Generated by `oculum-import volumes` from segmentation interiors.\n\
         use super::Study;\n\npub(super) const STUDIES: &[Study] = &[\n",
    );
    let mut sums = String::new();
    let (from, to, digest) = DIRECTORY;
    let directory = fetch::range(originals, "directory.part-of-zip", CT, from..to, digest)?;
    for s in &SCANS {
        let name = format!("{}.part-of-zip", s.key);
        let scan = fetch::range(originals, &name, CT, s.range.0..s.range.1, s.sha256)?;
        let zip = Zip::new(vec![(s.range.0, scan), (from, directory.clone())])?;
        let raw = zip.read(&format!("{}/ct.nii.gz", s.key))?;
        let ct = Nifti::read(&raw)?.crop(s.bounds)?;
        let data: Vec<u8> = ct.value.iter().map(|v| grey(*v)).collect();
        // The abdomen is built into the app, the others are loaded when they are opened.
        let (name, packed) = if s.stem == "abdomen" {
            let name = "abdomen.bin".to_string();
            (
                name.clone(),
                fetch::keep_or_write(&out.join(name), &data, |d| Ok(d.to_vec()))?,
            )
        } else {
            let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
            z.write_all(&data)?;
            let name = format!("{}.ctz", s.stem);
            (
                name.clone(),
                fetch::keep_or_write(&out.join(name), &z.finish()?, inflate)?,
            )
        };
        writeln!(
            rust,
            "    Study {{\n        title: \"{}\",\n        file: \"{name}\",\n        size: {:?},\n        \
             bytes: {},\n        adler: {},\n        preset: {},\n        plane: {},\n        points: &[",
            s.title,
            ct.size,
            packed.len(),
            adler(&data),
            s.preset,
            s.plane
        )?;
        for mask in s.masks.split(' ') {
            let path = format!("{}/segmentations/{mask}.nii.gz", s.key);
            let mut region = Nifti::read(&zip.read(&path)?)?.crop(s.bounds)?;
            let at = landmark(&region)?;
            writeln!(rust, "            (\"{}\", {at:?}),", label(s.stem, mask))?;
            if (s.stem, mask) == ("arm", "humerus_right") {
                region.value[..178 * ct.size[0] * ct.size[1]].fill(0.0);
                writeln!(
                    rust,
                    "            (\"Distal humerus\", {:?}),",
                    landmark(&region)?
                )?;
            }
        }
        rust.push_str("        ],\n    },\n");
        writeln!(
            sums,
            "{}  {}/ct.nii.gz\n{}  {name}",
            hex(&raw),
            s.key,
            hex(&packed)
        )?;
    }
    rust.push_str("];\n");
    fs::write(out.join("SHA256SUMS"), sums)?;
    Ok(fs::write(code, rust)?)
}

const EYE: (&str, &str) = (
    "https://zenodo.org/api/records/13325371/files/C_eye_atlas.zip/content",
    "686d2ebe1b6c4627a3b567392696495c5342322142b1141a4ccceac4144db2ef",
);
const EYE_PARTS: [&str; 9] = [
    "Lens",
    "Globe",
    "Optic nerve",
    "Intraconal fat",
    "Extraconal fat",
    "Lateral rectus",
    "Medial rectus",
    "Inferior rectus",
    "Superior rectus",
];

/// The value below which the given share of all values lies, interpolated.
fn percentile(value: &[f64], share: f64) -> f64 {
    let mut v = value.to_vec();
    v.sort_unstable_by(f64::total_cmp);
    let at = share * (v.len() - 1) as f64;
    let i = at.floor() as usize;
    let next = v[(i + 1).min(v.len() - 1)];
    v[i] + (next - v[i]) * (at - at.floor())
}

/// The right orbit of the MR-Eye atlas: intensities with labels, and a surface for each label.
pub fn eye(originals: &Path, web: &Path) -> Result<()> {
    let web = web.join("anatomy");
    let zip = Zip::new(vec![(
        0,
        fetch::file(originals, "C_eye_atlas.zip", EYE.0, EYE.1)?,
    )])?;
    let before = catalogue(&web.join("catalog.json"))?.len()
        + catalogue(&web.join("detail/catalog.json"))?.len();
    let (mut parts, mut vs, mut is, mut base) = (vec![], vec![], vec![], 0u32);
    for group in ["male", "female"] {
        let image =
            |name: &str| Nifti::read(&zip.read(&format!("eye_atlas/{group}/{name}.nii.gz"))?);
        let (t1, labels) = (image("template")?, image("max_prob_map")?);
        if !t1.upright(1.0) || !labels.upright(1.0) || t1.size != labels.size {
            return Err("unexpected orientation of the MR atlas".into());
        }
        let n = t1.size;
        let white = percentile(&t1.value, 0.9995);
        // Label last and x slowest: the order the viewer reads.
        let mut data = Vec::with_capacity(t1.value.len() * 2);
        let id = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
        let (mut centre, mut count) = ([0.0; 3], 0.0);
        for x in 0..n[0] {
            for y in 0..n[1] {
                for z in 0..n[2] {
                    let label = labels.value[id(x, y, z)];
                    data.push((t1.value[id(x, y, z)] * 255.0 / white).clamp(0.0, 255.0) as u8);
                    data.push(label as u8);
                    if label == 2.0 {
                        centre = add(centre, [x, y, z].map(|v| v as f64));
                        count += 1.0;
                    }
                }
            }
        }
        let centre = mul(centre, 1.0 / count);
        fetch::keep_or_write(&web.join(format!("mr-{group}.bin")), &data, |d| {
            Ok(d.to_vec())
        })?;
        for (label, name) in (1..).zip(EYE_PARTS) {
            let inside: Vec<f64> = labels
                .value
                .iter()
                .map(|v| if *v == f64::from(label) { 1.0 } else { -1.0 })
                .collect();
            // Right to left, so the surface has to be turned as well.
            let mut t = field::nets(&inside, n, |p| {
                let q = mul(sub(p, centre), 0.001);
                [-q[0], q[2], q[1]]
            });
            if t.volume() < 0.0 {
                t.tris.iter_mut().for_each(|f| f.swap(1, 2));
            }
            let mut normal = vec![[0.0; 3]; t.pos.len()];
            for f in &t.tris {
                let [a, b, c] = t.corners(*f);
                let d = cross(sub(b, a), sub(c, a));
                for v in f {
                    normal[*v as usize] = add(normal[*v as usize], d);
                }
            }
            let pick = (before + parts.len() + 1) as u32;
            for (p, d) in t.pos.iter().zip(&normal) {
                vertex(*p, unit(*d), 0.0, pick, &mut vs);
            }
            is.extend(
                t.tris
                    .iter()
                    .flatten()
                    .flat_map(|v| (v + base).to_le_bytes()),
            );
            base += t.pos.len() as u32;
            let b = Bounds::of(&t.pos);
            parts.push(Part {
                id: format!("MR-{group}-{label}"),
                name: name.into(),
                concept_id: format!("MR-Eye · {group}"),
                bounds: [b.lo, b.hi],
                layer: 9,
                vertex_count: t.pos.len(),
                index_count: t.tris.len() * 3,
                region: None,
            });
        }
    }
    vs.extend(is);
    fs::write(web.join("mr-eye.mesh"), gzip(&vs)?)?;
    let json = serde_json::to_string_pretty(&parts)? + "\n";
    Ok(fs::write(web.join("mr-eye.json"), json)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_landmark_is_the_middle_of_a_box() {
        let n = [9, 11, 13];
        let mut value = vec![0.0; 9 * 11 * 13];
        for z in 2..9 {
            for y in 3..10 {
                for x in 1..8 {
                    value[(z * n[1] + y) * n[0] + x] = 1.0;
                }
            }
        }
        assert_eq!(landmark(&Grid { size: n, value }).unwrap(), [4, 6, 5]);
    }

    #[test]
    fn greys_labels_and_checksums() {
        let all = [-2000.0, -1024.0, -160.0, 80.0, 320.0, 1832.0, 9000.0];
        assert_eq!(all.map(grey), [0, 0, 32, 112, 192, 255, 255]);
        assert_eq!(label("ribs", "rib_left_7"), "Left rib 7");
        assert_eq!(label("arm", "clavicula_right"), "Right clavicle");
        assert_eq!(label("spine", "vertebrae_L1"), "L1");
        assert_eq!(
            label("thorax", "lung_middle_lobe_right"),
            "Right lung middle lobe"
        );
        assert_eq!(adler(b"Wikipedia"), 0x11E6_0398);
    }
}
