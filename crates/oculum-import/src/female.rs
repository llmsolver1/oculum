//! The outside of the BodyParts3D skin with a female outline. The original is a man; no open source
//! has a female body in this pose. The skin over the male genital organs is let go and pulled
//! smooth between the abdomen, the thighs and the perineum, just wide enough for the female pubic
//! bone and organs. Nothing else is added: external female organs are not modelled.
use crate::{blend::Result, bvh::Bvh, geom::*, tri::Tri};

/// How close the skin of the penis and scrotum lies to the organs inside, in metres.
const OVER: f64 = 0.010;
/// The penis hangs from here. Above it the ducts and vessels run into the abdominal wall.
const TOP: f64 = 0.868;
/// Behind the scrotum the skin rises into a hollow, up to the perineum: this goes with it.
const HOLLOW: Bounds = Bounds {
    lo: [-0.021, 0.778, -0.004],
    hi: [0.021, TOP, 0.045],
};
/// The female pubic bone lies further forward than his. Here the skin makes room for it.
const MONS: Bounds = Bounds {
    lo: [-0.052, 0.8, 0.04],
    hi: [0.052, 0.912, 0.2],
};
/// A plain contour over the female pubic bone and round to the perineum, with a centimetre of skin and
/// fat over the bone and a few millimetres below the ends of urethra and vagina. Both sides alike.
const GUIDES: [V3; 14] = [
    [0.0, 0.862, 0.088],
    [0.0, 0.842, 0.090],
    [0.0, 0.820, 0.085],
    [0.0, 0.800, 0.070],
    [0.0, 0.787, 0.050],
    [0.0, 0.782, 0.031],
    [0.0, 0.783, 0.012],
    [0.026, 0.862, 0.085],
    [0.026, 0.842, 0.087],
    [0.024, 0.822, 0.077],
    [0.020, 0.802, 0.060],
    [0.044, 0.862, 0.076],
    [0.044, 0.844, 0.073],
    [0.040, 0.826, 0.064],
];
/// How far beyond that the skin gives way, so that the crease at the thigh goes too.
const BLEND: f64 = 0.009;

/// Neighbours of each vertex, sorted.
fn around(t: &Tri) -> Vec<Vec<u32>> {
    let mut out = vec![vec![]; t.pos.len()];
    for f in &t.tris {
        for k in 0..3 {
            out[f[k] as usize].extend([f[(k + 1) % 3], f[(k + 2) % 3]]);
        }
    }
    for n in &mut out {
        n.sort_unstable();
        n.dedup();
    }
    out
}

/// Edge weights of the surface as it lies now, so that long and short edges bend alike.
fn weights(t: &Tri, near: &[Vec<u32>]) -> (Vec<Vec<f64>>, Vec<f64>) {
    let mut w: Vec<Vec<f64>> = near.iter().map(|n| vec![0.0; n.len()]).collect();
    let mut area = vec![0.0; near.len()];
    for f in &t.tris {
        let c = t.corners(*f);
        let twice = len(cross(sub(c[1], c[0]), sub(c[2], c[0]))).max(1e-12);
        for k in 0..3 {
            let (a, b, o) = (k, (k + 1) % 3, (k + 2) % 3);
            let cot = (dot(sub(c[a], c[o]), sub(c[b], c[o])) / twice).clamp(0.05, 8.0) / 2.0;
            for (p, q) in [(f[a], f[b]), (f[b], f[a])] {
                let at = near[p as usize].binary_search(&q).unwrap_or(0);
                w[p as usize][at] += cot;
            }
            area[f[k] as usize] += twice / 6.0;
        }
    }
    (w, area)
}

/// The free points in the shape of least stretch or, with the shape at `rest`, of least bending.
/// `free` must be in order of distance from one point: then the equations form a narrow band.
/// Points in `pull` are drawn to a place.
fn settle(
    t: &mut Tri,
    near: &[Vec<u32>],
    free: &[u32],
    rest: Option<&Tri>,
    pull: &HashMap<u32, V3>,
) -> Result<()> {
    let mut slot = vec![usize::MAX; t.pos.len()];
    for (i, v) in free.iter().enumerate() {
        slot[*v as usize] = i;
    }
    let bend = rest.is_some();
    let (w, area) = match rest {
        Some(rest) => weights(rest, near),
        None => {
            let w = near.iter().map(|n| vec![1.0; n.len()]).collect();
            (w, vec![1.0; near.len()])
        }
    };
    // Bending is also counted on the fixed points next to the free ones.
    let mut at: Vec<u32> = free.to_vec();
    if bend {
        at.extend(free.iter().flat_map(|v| near[*v as usize].iter()));
        at.sort_unstable();
        at.dedup();
    }
    // Sums of products of two entries: (own point, other point, value).
    let mut sums: Vec<(u32, u32, f64)> = vec![];
    for v in at {
        let i = v as usize;
        let mut r: Vec<(u32, f64)> = near[i].iter().copied().zip(w[i].iter().copied()).collect();
        r.push((v, -w[i].iter().sum::<f64>()));
        if bend {
            let a = area[i].max(1e-10);
            for (p, x) in &r {
                sums.extend(r.iter().map(|(q, y)| (*p, *q, x * y / a)));
            }
        } else {
            sums.extend(r.iter().map(|(q, y)| (v, *q, -y)));
        }
    }
    sums.retain(|s| slot[s.0 as usize] != usize::MAX);
    let n = free.len();
    let band = (sums.iter())
        .filter(|s| slot[s.1 as usize] != usize::MAX)
        .map(|s| slot[s.0 as usize].abs_diff(slot[s.1 as usize]))
        .max()
        .unwrap_or(0);
    // Row i holds columns i - band to i.
    let mut m = vec![0.0; n * (band + 1)];
    let mut right = vec![[0.0; 3]; n];
    for (p, q, x) in sums {
        let (i, j) = (slot[p as usize], slot[q as usize]);
        if j == usize::MAX {
            right[i] = mad(right[i], t.pos[q as usize], -x);
        } else if j <= i {
            m[i * (band + 1) + j + band - i] += x;
        }
    }
    let force = 10.0 * (0..n).map(|i| m[i * (band + 1) + band]).sum::<f64>() / n as f64;
    for (i, to) in free
        .iter()
        .enumerate()
        .filter_map(|(i, v)| Some((i, pull.get(v)?)))
    {
        m[i * (band + 1) + band] += force;
        right[i] = mad(right[i], *to, force);
    }
    // Cholesky, then the two triangular systems.
    for i in 0..n {
        let first = i.saturating_sub(band);
        for j in first..=i {
            let from = first.max(j.saturating_sub(band));
            let (a, b) = (i * (band + 1) + band - i, j * (band + 1) + band - j);
            let pairs = m[a + from..a + j].iter().zip(&m[b + from..b + j]);
            let x = m[a + j] - pairs.map(|(x, y)| x * y).sum::<f64>();
            m[a + j] = if i > j {
                x / m[b + j]
            } else if x > 0.0 {
                x.sqrt()
            } else {
                return Err("the female outline has no solution".into());
            };
        }
    }
    let l = |i: usize, j: usize| m[i * (band + 1) + j + band - i];
    for i in 0..n {
        for j in i.saturating_sub(band)..i {
            right[i] = mad(right[i], right[j], -l(i, j));
        }
        right[i] = mul(right[i], 1.0 / l(i, i));
    }
    for i in (0..n).rev() {
        right[i] = mul(right[i], 1.0 / l(i, i));
        for j in i.saturating_sub(band)..i {
            right[j] = mad(right[j], right[i], -l(i, j));
        }
    }
    for (v, p) in free.iter().zip(right) {
        t.pos[*v as usize] = p;
    }
    Ok(())
}

fn normals(t: &Tri) -> Vec<V3> {
    let mut normal = vec![[0.0; 3]; t.pos.len()];
    for f in &t.tris {
        let c = t.corners(*f);
        let n = cross(sub(c[1], c[0]), sub(c[2], c[0]));
        f.iter()
            .for_each(|v| normal[*v as usize] = add(normal[*v as usize], n));
    }
    normal
}

/// `skin` is the outside of the original, `organs` what the skin of the penis and scrotum covers.
pub fn outline(skin: &Tri, organs: &Tri) -> Result<Tri> {
    let mut t = skin.clone();
    let near = around(&t);
    let tree = Bvh::new(&organs.pos, &organs.tris);
    let normal = normals(&t);
    // The organ is behind its own skin, but in front of the skin of the thigh.
    let covers: Vec<bool> = (t.pos.iter().zip(&normal))
        .map(|(p, n)| {
            let is = |b: &Bounds| (0..3).all(|k| (b.lo[k]..b.hi[k]).contains(&p[k]));
            let behind = |q: V3| dot(sub(q, *p), *n) < 0.0;
            is(&HOLLOW)
                || is(&MONS)
                || p[1] < TOP && tree.closest(*p, OVER).is_some_and(|h| behind(h.point))
        })
        .collect();
    // From the foremost point over the organs, as far as the skin lies on them.
    let tip = (0..t.pos.len())
        .filter(|i| covers[*i])
        .max_by(|a, b| t.pos[*a][2].total_cmp(&t.pos[*b][2]))
        .ok_or("no skin over the male organs")?;
    let mut far = vec![f64::INFINITY; t.pos.len()];
    let mut queue = std::collections::VecDeque::from([tip as u32]);
    far[tip] = 0.0;
    while let Some(v) = queue.pop_front() {
        for &n in &near[v as usize] {
            let step = dist(t.pos[v as usize], t.pos[n as usize]);
            let d = if covers[n as usize] {
                0.0
            } else {
                far[v as usize] + step
            };
            if d < BLEND && d < far[n as usize] {
                far[n as usize] = d;
                queue.push_back(n);
            }
        }
    }
    // Small patches of fixed skin inside would dent it.
    let mut mark = vec![false; t.pos.len()];
    for start in 0..t.pos.len() {
        if mark[start] || far[start] < BLEND {
            continue;
        }
        let mut patch = vec![start as u32];
        mark[start] = true;
        let mut next = 0;
        while let Some(v) = patch.get(next).copied() {
            next += 1;
            for &n in &near[v as usize] {
                if far[n as usize] >= BLEND && !std::mem::replace(&mut mark[n as usize], true) {
                    patch.push(n);
                }
            }
        }
        if patch.len() < 1000 {
            patch.iter().for_each(|v| far[*v as usize] = 0.0);
        }
    }
    // In rings from the tip.
    let mut free = vec![tip as u32];
    let mut seen = vec![false; t.pos.len()];
    seen[tip] = true;
    let mut next = 0;
    while let Some(v) = free.get(next).copied() {
        next += 1;
        for &n in &near[v as usize] {
            if far[n as usize] < BLEND && !std::mem::replace(&mut seen[n as usize], true) {
                free.push(n);
            }
        }
    }
    let mut pull: HashMap<u32, V3> = HashMap::default();
    settle(&mut t, &near, &free, None, &pull)?;
    for _ in 0..3 {
        let rest = t.clone();
        settle(&mut t, &near, &free, Some(&rest), &pull)?;
    }
    // Then through the guide points, each at the skin nearest to it.
    let rest = t.clone();
    for [x, y, z] in GUIDES.iter().flat_map(|g| [*g, [-g[0], g[1], g[2]]]) {
        let far = |v: &&u32| dist(rest.pos[**v as usize], [x, y, z]);
        let skin = free.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        pull.insert(*skin.ok_or("no free skin")?, [x, y, z]);
    }
    settle(&mut t, &near, &free, Some(&rest), &pull)?;
    Ok(t)
}
