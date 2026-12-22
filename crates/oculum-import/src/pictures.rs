//! Repacks the public-domain pictures: six cryosections and the plates of Gray's Anatomy.
use crate::geom::HashMap;
use crate::{blend::Result, fetch};
use std::{fmt::Write, fs, path::Path};

const SECTIONS: &str = "https://www.nlm.nih.gov/research/visible/image/png_mri";
const COMMONS: &str = "https://commons.wikimedia.org/wiki/Special:FilePath";
/// Number, box on a quarter-size sheet, digest. The boxes leave out the calibration strip and the
/// handwritten labels.
const PLATES: [(u32, [usize; 4], &str); 6] = [
    (
        1125,
        [176, 52, 336, 244],
        "8b34c03bb3974ca19ef9ac7fe4cd2201db305035fc9f37ac7a59a4ed9f563d43",
    ),
    (
        1450,
        [32, 16, 480, 244],
        "f357fbbcc43c0195e2994d187e63094216e02a4894ad94b2adf0dce9af4ba444",
    ),
    (
        1675,
        [48, 24, 464, 260],
        "7df5d927faf4fc094ac43b437e4cc75ffb610e368bba1d75cb05f144226a92a3",
    ),
    (
        1950,
        [88, 16, 424, 228],
        "14167b3782a4c73a326af84de09bcdbf80a82808bed4a85ebc675628eb18b047",
    ),
    (
        2300,
        [104, 48, 408, 192],
        "119b24b75dea55bf103429a53080cece2e20fe45c337a976466c3bd741e2f576",
    ),
    (
        2825,
        [88, 72, 424, 224],
        "49f75d2d5f27d4261ccebd153dab72b571cc4f7091f978ab89b2edb9b40f249a",
    ),
];

struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<[u8; 3]>,
}

/// Decode a PNG on white paper.
fn decode(data: &[u8]) -> Result<Picture> {
    let mut d = png::Decoder::new(std::io::Cursor::new(data));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info()?;
    let mut raw = vec![0; r.output_buffer_size().ok_or("picture too large")?];
    let info = r.next_frame(&mut raw)?;
    let (width, height) = (info.width as usize, info.height as usize);
    let n = info.color_type.samples();
    let over = |c: u8, a: u8| {
        let (c, a) = (u32::from(c), u32::from(a));
        ((c * a + 255 * (255 - a) + 127) / 255) as u8
    };
    let rgb = raw[..info.buffer_size()]
        .chunks_exact(n)
        .map(|p| match *p {
            [g] => [g; 3],
            [g, a] => [over(g, a); 3],
            [r, g, b] => [r, g, b],
            [r, g, b, a] => [over(r, a), over(g, a), over(b, a)],
            _ => unreachable!("PNG has one to four samples"),
        })
        .collect();
    Ok(Picture { width, height, rgb })
}

pub fn sections(originals: &Path, web: &Path) -> Result<()> {
    for (number, area, digest) in PLATES {
        let name = format!("a_vm{number}.png");
        let data = fetch::file(originals, &name, &format!("{SECTIONS}/{name}"), digest)?;
        let p = decode(&data)?;
        let [x0, y0, x1, y1] = area.map(|v| v * 4);
        // Upside down: the front of the body goes up.
        let out: Vec<u8> = (y0..y1)
            .rev()
            .flat_map(|y| p.rgb[y * p.width + x0..y * p.width + x1].as_flattened())
            .copied()
            .collect();
        let path = web.join(format!("anatomy/sections/{number}.rgb"));
        fetch::keep_or_write(&path, &out, |d| Ok(d.to_vec()))?;
    }
    Ok(())
}

/// Split the colours into at most 256 groups, always halving the one with the widest spread.
fn palette(rgb: &[[u8; 3]]) -> Vec<[u8; 3]> {
    let mut count: HashMap<[u8; 3], usize> = HashMap::default();
    rgb.iter().for_each(|c| *count.entry(*c).or_default() += 1);
    let mut all: Vec<_> = count.into_iter().collect();
    all.sort_unstable();
    let spread = |g: &[([u8; 3], usize)]| {
        (0..3)
            .map(|k| {
                let v = g.iter().map(|(c, _)| c[k]);
                (v.clone().max().unwrap_or(0) - v.min().unwrap_or(0), k)
            })
            .max()
            .unwrap_or((0, 0))
    };
    let mut groups = vec![all];
    while groups.len() < 256 {
        let score = |g: &Vec<([u8; 3], usize)>| {
            let n: usize = g.iter().map(|x| x.1).sum();
            f64::from(spread(g).0) * (n as f64).powf(0.25)
        };
        let widest =
            (0..groups.len()).max_by(|a, b| score(&groups[*a]).total_cmp(&score(&groups[*b])));
        let Some(i) = widest.filter(|i| groups[*i].len() > 1) else {
            break;
        };
        let mut g = groups.swap_remove(i);
        let axis = spread(&g).1;
        g.sort_unstable_by_key(|(c, _)| (c[axis], *c));
        let half: usize = g.iter().map(|x| x.1).sum::<usize>() / 2;
        let mut seen = 0;
        let cut = g.iter().position(|x| {
            seen += x.1;
            seen > half
        });
        let rest = g.split_off(cut.unwrap_or(1).clamp(1, g.len() - 1));
        groups.extend([g, rest]);
    }
    let mean = |g: &Vec<([u8; 3], usize)>| {
        let n: usize = g.iter().map(|x| x.1).sum();
        std::array::from_fn(|k| {
            let sum: usize = g.iter().map(|(c, n)| usize::from(c[k]) * n).sum();
            ((sum + n / 2) / n) as u8
        })
    };
    let mut out: Vec<[u8; 3]> = groups.iter().map(mean).collect();
    out.sort_unstable();
    out
}

fn indexed(p: &Picture) -> Result<Vec<u8>> {
    let colours = palette(&p.rgb);
    let far = |a: [u8; 3], b: [u8; 3]| -> i32 {
        (0..3)
            .map(|k| (i32::from(a[k]) - i32::from(b[k])).pow(2))
            .sum()
    };
    let mut known: HashMap<[u8; 3], u8> = HashMap::default();
    let mut out = vec![];
    out.extend(u16::try_from(p.width)?.to_le_bytes());
    out.extend(u16::try_from(p.height)?.to_le_bytes());
    out.extend(colours.as_flattened());
    out.resize(4 + 768, 0);
    for c in &p.rgb {
        out.push(*known.entry(*c).or_insert_with(|| {
            let best = (0..colours.len()).min_by_key(|i| far(colours[*i], *c));
            best.unwrap_or(0) as u8
        }));
    }
    Ok(out)
}

/// The pixels of an `.idx` file, so the order of its colours does not matter.
fn pixels(data: &[u8]) -> Result<Vec<u8>> {
    let (head, body) = data.split_at_checked(772).ok_or("short picture")?;
    let mut out = head[..4].to_vec();
    for i in body {
        let i = 4 + 3 * usize::from(*i);
        out.extend(&head[i..i + 3]);
    }
    Ok(out)
}

pub fn archive(originals: &Path, web: &Path, code: &Path) -> Result<()> {
    let folder = web.join("anatomy/archive");
    let mut rust = String::from(
        "// Generated by `oculum-import archive`. Only dimensions and provenance ship in code.\n\
         pub(super) const fn source(number: u16) -> ([f32; 2], u32) {\n    match number {\n",
    );
    for row in fs::read_to_string(folder.join("sources.tsv"))?
        .lines()
        .skip(1)
    {
        let cells: Vec<&str> = row.split('\t').collect();
        let [number, revision, digest] = cells[..] else {
            return Err("sources.tsv: expected three columns".into());
        };
        let name = format!("Gray{number}.png");
        let url = format!("{COMMONS}/{name}");
        let p = decode(&fetch::file(originals, &name, &url, digest)?)?;
        fetch::keep_or_write(&folder.join(format!("{number}.idx")), &indexed(&p)?, pixels)?;
        let (w, h) = (p.width, p.height);
        writeln!(rust, "        {number} => ([{w}., {h}.], {revision}),")?;
    }
    rust.push_str("        _ => panic!(\"Missing reviewed plate\"),\n    }\n}\n");
    Ok(fs::write(code, rust)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_colours_survive_exactly_and_many_stay_close() {
        let few = Picture {
            width: 16,
            height: 16,
            rgb: (0..=255).map(|g| [g, g, 255 - g]).collect(),
        };
        let out = pixels(&indexed(&few).unwrap()).unwrap();
        assert_eq!(&out[4..], few.rgb.as_flattened());

        let many = Picture {
            width: 64,
            height: 64,
            rgb: (0..4096u32)
                .map(|i| [i % 64 * 4, i / 64 * 4, 128].map(|v| v as u8))
                .collect(),
        };
        let out = pixels(&indexed(&many).unwrap()).unwrap();
        let worst = out[4..]
            .iter()
            .zip(many.rgb.as_flattened())
            .map(|(a, b)| a.abs_diff(*b))
            .max();
        assert!(worst < Some(12), "{worst:?}");
    }
}
