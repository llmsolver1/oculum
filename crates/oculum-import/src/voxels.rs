//! Block models of six body regions, filled from the shipped packs.
use crate::{blend::Result, geom::*, survey};
use rayon::prelude::*;
use std::{fs, path::Path};

struct Region {
    name: &'static str,
    /// Lowest corner in mm.
    origin: V3,
    /// Blocks along x, y, z.
    size: [usize; 3],
    /// Block edge in mm.
    pitch: u8,
    layers: &'static [usize],
}

const ALL: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15];

const REGIONS: [Region; 6] = [
    Region {
        name: "abdomen",
        origin: [-168.0, 760.0, -132.0],
        size: [84, 128, 72],
        pitch: 4,
        layers: ALL,
    },
    Region {
        name: "thorax",
        origin: [-168.0, 1104.0, -144.0],
        size: [84, 88, 72],
        pitch: 4,
        layers: ALL,
    },
    Region {
        name: "lungs",
        origin: [-156.0, 1110.0, -135.0],
        size: [104, 110, 90],
        pitch: 3,
        layers: &[3, 4, 7],
    },
    Region {
        name: "brain",
        origin: [-102.0, 1500.0, -126.0],
        size: [102, 120, 114],
        pitch: 2,
        layers: &[0, 3, 4, 6, 12, 15],
    },
    Region {
        name: "knee",
        origin: [8.0, 320.0, -116.0],
        size: [76, 120, 84],
        pitch: 2,
        layers: &[0, 1, 2, 3, 4, 15],
    },
    Region {
        name: "skeleton",
        origin: [-352.0, -8.0, -160.0],
        size: [88, 224, 40],
        pitch: 8,
        layers: &[0],
    },
];

/// Runs of filled blocks along x: (x, y, z, length). Block (i, j, k) is centred on i + 0.5.
/// Closed parts are filled by counting crossings; thin and open parts keep their surface.
fn fill(tris: &[[V3; 3]], [nx, ny, nz]: [usize; 3]) -> Vec<[u8; 4]> {
    let mut on = vec![false; nx * ny * nz];
    let mut cross_at = vec![vec![]; ny * nz];
    for [a, b, c] in tris {
        // Surface: samples no more than one block apart.
        let far = [sub(*b, *a), sub(*c, *b), sub(*a, *c)]
            .iter()
            .flatten()
            .fold(0.0, |m: f64, x| m.max(x.abs()));
        let n = far.ceil().max(1.0) as usize;
        for i in 0..=n {
            for j in 0..=n - i {
                let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                let p = mad(mad(*a, sub(*b, *a), u), sub(*c, *a), v);
                let q = p.map(|x| x.floor());
                if q[0] >= 0.0 && q[1] >= 0.0 && q[2] >= 0.0 {
                    let q = q.map(|x| x as usize);
                    if q[0] < nx && q[1] < ny && q[2] < nz {
                        on[(q[2] * ny + q[1]) * nx + q[0]] = true;
                    }
                }
            }
        }
        // Lines along x through the block centres. A tiny shift avoids edges.
        let range = |k: usize, n: usize| {
            let lo = (a[k].min(b[k]).min(c[k]) - 0.5).ceil().max(0.0) as usize;
            let hi = (a[k].max(b[k]).max(c[k]) - 0.5).floor();
            lo..((hi + 1.0).max(0.0) as usize).min(n)
        };
        for k in range(2, nz) {
            for j in range(1, ny) {
                let (y, z) = (j as f64 + 0.5 + 1.3e-7, k as f64 + 0.5 + 0.7e-7);
                let e = |p: &V3, q: &V3| (q[1] - p[1]) * (z - p[2]) - (q[2] - p[2]) * (y - p[1]);
                let (u, v, w) = (e(b, c), e(c, a), e(a, b));
                if (u > 0.0 && v > 0.0 && w > 0.0) || (u < 0.0 && v < 0.0 && w < 0.0) {
                    let x = (u * a[0] + v * b[0] + w * c[0]) / (u + v + w);
                    cross_at[k * ny + j].push(x);
                }
            }
        }
    }
    let mut runs = vec![];
    for k in 0..nz {
        for j in 0..ny {
            let line = &mut cross_at[k * ny + j];
            line.sort_unstable_by(f64::total_cmp);
            // An odd count means an open surface: nothing to fill.
            if line.len() % 2 == 0 {
                for pair in line.as_chunks::<2>().0 {
                    let from = (pair[0] + 0.5).floor().clamp(0.0, nx as f64) as usize;
                    let to = (pair[1] + 0.5).floor().clamp(0.0, nx as f64) as usize;
                    on[(k * ny + j) * nx + from..(k * ny + j) * nx + to].fill(true);
                }
            }
            let row = &on[(k * ny + j) * nx..][..nx];
            let mut i = 0;
            while i < nx {
                let start = i;
                while i < nx && row[i] {
                    i += 1;
                }
                if i > start {
                    runs.push([start as u8, j as u8, k as u8, (i - start) as u8]);
                }
                i += 1;
            }
        }
    }
    runs
}

pub fn run(web: &Path) -> Result<()> {
    let items: Vec<_> = survey::parts(web, true)?
        .into_iter()
        .filter(|i| {
            // Cerebral white matter and the urinary organs come from BodyParts3D.
            let base = i.part.id.starts_with("FJ");
            let detail = i.part.id.starts_with("ZA-") && !i.part.id.starts_with("ZA-X-");
            let whole_lung = i.part.name.contains("lobe of") || i.part.name == "Pleura";
            i.part.layer != 14
                && if [6, 9].contains(&i.part.layer) {
                    base
                } else {
                    detail
                }
                && !(i.part.layer == 7 && whole_lung)
        })
        .collect();
    let folder = web.join("anatomy/voxels");
    for r in &REGIONS {
        let pitch = f64::from(r.pitch);
        let mut pieces: Vec<(usize, u16, Vec<[u8; 4]>)> = items
            .par_iter()
            .filter(|i| r.layers.contains(&i.part.layer))
            .filter_map(|i| {
                let to = |p: V3| mul(sub(mul(p, 1000.0), r.origin), 1.0 / pitch);
                let (lo, hi) = (to(i.part.bounds[0]), to(i.part.bounds[1]));
                if (0..3).any(|k| hi[k] < 0.0 || lo[k] >= r.size[k] as f64) {
                    return None;
                }
                let g = &i.geometry;
                let tris: Vec<[V3; 3]> = g
                    .tris
                    .iter()
                    .map(|t| t.map(|v| to(g.pos[v as usize])))
                    .collect();
                let runs = fill(&tris, r.size);
                let count = runs.iter().map(|r| usize::from(r[3])).sum();
                (count > 0).then(|| (count, u16::try_from(i.id).expect("pick id"), runs))
            })
            .collect();
        // Smaller structures come last and win where parts overlap.
        pieces.sort_by_key(|p| std::cmp::Reverse((p.0, p.1)));
        let mut out: Vec<u8> = r.size.iter().map(|n| *n as u8).collect();
        out.push(r.pitch);
        for (_, id, runs) in &pieces {
            out.extend(id.to_le_bytes());
            out.extend((runs.len() as u32).to_le_bytes());
            out.extend(runs.iter().flatten());
        }
        println!("{}: {} parts, {} bytes", r.name, pieces.len(), out.len());
        fs::write(folder.join(format!("{}.vox", r.name)), out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_fills_and_an_open_sheet_keeps_its_surface() {
        let pos: Vec<V3> = (0..8)
            .map(|i| std::array::from_fn(|k| if i >> k & 1 == 1 { 7.0 } else { 2.0 }))
            .collect();
        let tris: Vec<[V3; 3]> = [
            [0, 2, 3],
            [0, 3, 1],
            [4, 5, 7],
            [4, 7, 6],
            [0, 1, 5],
            [0, 5, 4],
            [2, 6, 7],
            [2, 7, 3],
            [0, 4, 6],
            [0, 6, 2],
            [1, 3, 7],
            [1, 7, 5],
        ]
        .map(|t: [usize; 3]| t.map(|v| pos[v]))
        .to_vec();
        let count = |r: &[[u8; 4]]| r.iter().map(|r| usize::from(r[3])).sum::<usize>();
        let solid = fill(&tris, [10, 10, 10]);
        // 5 blocks inside each way, plus the blocks the far faces lie in.
        assert!((125..=216).contains(&count(&solid)), "{}", count(&solid));
        assert!(solid.iter().any(|r| r[1] == 4 && r[2] == 4 && r[3] >= 5));
        let sheet = fill(&tris[..2], [10, 10, 10]);
        assert!(sheet.iter().all(|r| r[2] == 2) && count(&sheet) >= 25);
    }
}
