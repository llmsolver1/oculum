//! Builds one part from its line in `data/parts.tsv`.
//!
//! A recipe is a source and optional steps, separated by `; `:
//! - `object <name> + ...`: Z-Anatomy objects. `bp3d <id> + ...`: BodyParts3D parts.
//! - `hra <node> + ...`: parts of the HuBMAP female, registered on our pelvis.
//! - `segment <lobe>; <material>[; <own bronchus>; <other bronchus>]`: a lung segment.
//! - `strip <bone>; <x> <y> <width>; <x> <y> <width>; <thickness>`: a flat muscle on the front of a
//!   bone between two places. For a muscle no source has, from its textbook course.
//! - `skin <name>`: an area of the dermatome or nerve territory map.
//! - `contact <bone>; <muscle>`: the bone surface a muscle touches.
//! - steps: `tag muscle|tendon` (keep those faces), `all tendon` (paint everything), `above|below <y>`, `over|under <a> <b> <c> <d>` (plane
//!   ax+by+cz against d), `left`, `right`, `mirror`, `span <from> <to>` (share of a curve's length),
//!   `coat <r>` (closed skin around the source), `seat <object>` (join the nearer open rim to
//!   that object), `lift <object> + ...` (raise a vessel that dips into those walls).
//!   Units are metres in the app's frame.
use crate::{
    atlas::*, blend::Result, bp3d::Archive, bvh::Bvh, curve, field, geom::*, hra, poly, skin,
    tri::Tri,
};
use std::{collections::HashMap, sync::OnceLock};

pub const TENDON: u8 = 1;
/// Faces more than this apart form a real edge.
pub const CREASE: f64 = 1.0;

pub struct Library<'a> {
    objects: HashMap<&'a str, &'a Object<'a>>,
    bp3d: &'a Archive,
    hra: hra::Atlas,
    maps: OnceLock<std::result::Result<skin::Maps, String>>,
}

pub struct Made {
    /// The detailed surface.
    pub mesh: Tri,
    /// Set for vessels and nerves: they are tessellated again at the final detail.
    pub lines: Vec<curve::Line>,
}

fn number(s: Option<&str>) -> Result<f64> {
    Ok(s.ok_or("missing number")?.parse()?)
}

impl<'a> Library<'a> {
    pub fn new(objects: &'a [Object<'a>], bp3d: &'a Archive, hra: hra::Atlas) -> Result<Self> {
        let mut library = Self {
            objects: objects.iter().map(|o| (o.name.as_str(), o)).collect(),
            bp3d,
            hra,
            maps: OnceLock::new(),
        };
        // Bone on bone: the female organs then sit in our pelvis.
        let mut ours = library.mesh("Hip bone.l")?;
        ours.append(&library.mesh("Hip bone.r")?);
        ours.append(&library.mesh("Sacrum")?);
        let mut theirs = library.hra.mesh("VH_F_sacrum")?;
        for bone in ["ilium", "ischium", "pubis"] {
            theirs.append(&library.hra.mesh(&format!("VH_F_{bone}_compact_bone"))?);
        }
        let (place, rms) = hra::register(&theirs, &ours);
        println!(
            "female pelvis registered: {:.1} mm rms on the nearer four fifths",
            rms * 1000.0
        );
        library.hra.place = place;
        Ok(library)
    }

    /// Marks the geometry code behind an object, for the cache. Raise a number when it changes.
    pub fn version(&self, name: &str) -> &'static str {
        match self.objects.get(name) {
            Some(o) if o.kind == Kind::Curve => "|3",
            Some(o) if o.is_array() => "|array 2",
            _ => "",
        }
    }

    fn object(&self, name: &str) -> Result<&Object<'a>> {
        let o = self.objects.get(name);
        Ok(o.copied().ok_or_else(|| format!("no object {name}"))?)
    }

    fn mesh(&self, name: &str) -> Result<Tri> {
        let o = self.object(name)?;
        let fine = curve::Detail {
            error: 0.000_02,
            min_sides: 8,
            max_sides: 32,
        };
        let (p, _) = o.mesh(Level::Render, fine);
        let tendon: Vec<bool> = o.materials().iter().map(|m| m == "Tendon").collect();
        Ok(to_tri(&p, |m| {
            u8::from(tendon.get(m as usize).copied().unwrap_or(false)) * TENDON
        }))
    }

    fn bones(&self, ids: &str) -> Result<Tri> {
        let mut t = Tri::default();
        for id in ids.split(" + ") {
            t.append(&to_tri(&self.bp3d.mesh(id)?, |_| 0));
        }
        t.clean();
        Ok(t)
    }

    pub fn make(&self, recipe: &str) -> Result<Made> {
        let mut steps = recipe.split("; ");
        let first = steps.next().unwrap_or_default();
        let (kind, name) = first.split_once(' ').ok_or("empty recipe")?;
        let mut lines = vec![];
        let mut mesh = match kind {
            "object" => {
                let mut solid = Tri::default();
                for n in name.split(" + ") {
                    let l = self.object(n)?.lines();
                    if l.is_empty() {
                        solid.append(&self.mesh(n)?);
                    }
                    lines.extend(l);
                }
                if !lines.is_empty() && !solid.tris.is_empty() {
                    return Err("curves and meshes do not mix".into());
                }
                solid
            }
            "bp3d" => self.bones(name)?,
            "skin" => {
                let maps = self.maps.get_or_init(|| {
                    let skin = self.bones("FJ2810").map_err(|e| e.to_string())?;
                    skin::Maps::new(&skin).map_err(|e| e.to_string())
                });
                maps.as_ref().map_err(Clone::clone)?.area(name)?
            }
            "hra" => {
                let mut t = Tri::default();
                for n in name.split(" + ") {
                    t.append(&self.hra.mesh(n)?);
                }
                t.clean();
                t
            }
            "segment" => {
                let rest: Vec<&str> = steps.by_ref().collect();
                self.segment(name, &rest)?
            }
            "strip" => {
                let mut end = || -> Result<[f64; 3]> {
                    let v: Vec<f64> = steps
                        .next()
                        .ok_or("strip needs two places")?
                        .split(' ')
                        .map(str::parse)
                        .collect::<std::result::Result<_, _>>()?;
                    Ok(v.try_into().map_err(|_| "x, y and width")?)
                };
                let (from, to) = (end()?, end()?);
                strip(&self.mesh(name)?, from, to, number(steps.next())?)?
            }
            "contact" => {
                let muscle = steps.next().ok_or("contact needs a muscle")?;
                self.contact(name, muscle)?
            }
            _ => return Err(format!("unknown source {kind}").into()),
        };
        for step in steps {
            let mut w = step.split(' ');
            let op = w.next().unwrap_or_default();
            if !lines.is_empty() && !matches!(op, "span" | "lift" | "mirror") {
                return Err(format!("{op} does not work on a curve").into());
            }
            match op {
                "tag" => {
                    let want = u8::from(w.next() == Some("tendon")) * TENDON;
                    let keep: Vec<u32> = (0..mesh.tris.len() as u32)
                        .filter(|&i| mesh.tag[i as usize] == want)
                        .collect();
                    mesh = mesh.subset(&keep);
                }
                "all" => mesh.tag.fill(TENDON),
                "above" => mesh = cut(&mesh, [0.0, 1.0, 0.0], number(w.next())?),
                "below" => mesh = cut(&mesh, [0.0, -1.0, 0.0], -number(w.next())?),
                "left" => mesh = cut(&mesh, [1.0, 0.0, 0.0], 0.0),
                "right" => mesh = cut(&mesh, [-1.0, 0.0, 0.0], 0.0),
                "over" | "under" => {
                    let s = if op == "over" { 1.0 } else { -1.0 };
                    let n = [
                        number(w.next())? * s,
                        number(w.next())? * s,
                        number(w.next())? * s,
                    ];
                    let d = number(w.next())? * s / len(n);
                    mesh = cut(&mesh, unit(n), d);
                }
                "span" => {
                    let (a, b) = (number(w.next())?, number(w.next())?);
                    lines = lines.iter().map(|l| l.span(a, b)).collect();
                }
                "mirror" => {
                    for p in lines.iter_mut().flat_map(|l| &mut l.points) {
                        p.at[0] = -p.at[0];
                    }
                    mesh.pos.iter_mut().for_each(|p| p[0] = -p[0]);
                    mesh.tris.iter_mut().for_each(|t| t.swap(1, 2));
                }
                "seat" => seat(&mut mesh, &self.mesh(&step[5..])?)?,
                "lift" => {
                    let mut walls = Tri::default();
                    for w in step[5..].split(" + ") {
                        walls.append(&self.mesh(w)?);
                    }
                    let tree = Bvh::new(&walls.pos, &walls.tris);
                    lines.iter_mut().for_each(|l| lift(l, &walls, &tree));
                }
                "coat" => mesh = coat(&mesh, number(w.next())?),
                _ => return Err(format!("unknown step {op}").into()),
            }
        }
        if !lines.is_empty() {
            let fine = curve::Detail {
                error: 0.000_02,
                min_sides: 8,
                max_sides: 32,
            };
            let mut p = poly::Poly::default();
            for l in &lines {
                let mut l = l.clone();
                l.simplify(fine.error);
                p.append(l.tube(fine));
            }
            mesh = to_tri(&p, |_| 0);
        }
        if mesh.tris.is_empty() {
            return Err("empty result".into());
        }
        Ok(Made { mesh, lines })
    }

    /// One bronchopulmonary segment. The original paints the segments on the lobes. Inside, a
    /// point belongs to the segment whose painted surface is nearest: an approximation of the
    /// planes between segments, which follow veins and vary from person to person.
    fn segment(&self, lobe: &str, args: &[&str]) -> Result<Tri> {
        let paint = args.first().ok_or("segment needs a material")?;
        let o = self.object(lobe)?;
        let names = o.materials();
        let (p, _) = o.mesh(
            Level::Render,
            curve::Detail {
                error: 1e-4,
                min_sides: 8,
                max_sides: 8,
            },
        );
        let whole = to_tri(&p, |m| m as u8);
        let solid = field::Solid::new(&whole);
        let patch = |own: bool| {
            let keep: Vec<u32> = (0..whole.tris.len() as u32)
                .filter(|&i| {
                    let m = &names[whole.tag[i as usize] as usize];
                    m != "Lung-base" && (m == paint) == own
                })
                .collect();
            whole.subset(&keep)
        };
        let (own, rest) = (patch(true), patch(false));
        if own.tris.is_empty() {
            return Err(format!("{lobe} has no faces painted {paint}").into());
        }
        let tree = |t: &Tri| Bvh::new(&t.pos, &t.tris);
        let (own, rest) = (tree(&own), tree(&rest));
        let far = |t: &Bvh, p: V3| t.closest(p, 1.0).map_or(1.0, |h| h.distance);
        let bronchi: Vec<Bvh> = args[1..]
            .iter()
            .map(|n| self.mesh(n).map(|t| tree(&t)))
            .collect::<Result<_>>()?;
        let mut t = field::surface(&[&solid], 0.0, 0.0028, |p, inside| {
            let edge = solid.distance(p);
            if !inside[0] {
                return -edge.max(1e-6);
            }
            let mut f = edge.min((far(&rest, p) - far(&own, p)) * 0.5);
            if let [mine, other] = &bronchi[..] {
                f = f.min((far(other, p) - far(mine, p)) * 0.5);
            }
            f
        });
        // Put the outer wall back on the original surface.
        let shell = Bvh::new(&whole.pos, &whole.tris);
        for p in &mut t.pos {
            if let Some(h) = shell.closest(*p, 0.0014) {
                *p = h.point;
            }
        }
        t.clean();
        Ok(t)
    }

    /// The bone surface next to a muscle, as a thin closed patch on the bone.
    fn contact(&self, bone: &str, muscle: &str) -> Result<Tri> {
        let mut b = self.mesh(bone)?;
        let muscle = match muscle.strip_prefix("bp3d ") {
            Some(ids) => self.bones(ids)?,
            None => self.mesh(muscle)?,
        };
        let near = Bounds::of(&muscle.pos);
        let keep: Vec<u32> = (0..b.tris.len() as u32)
            .filter(|&i| {
                let c = Bounds::of(&b.corners(b.tris[i as usize]));
                (0..3).all(|k| c.lo[k] < near.hi[k] + 0.006 && c.hi[k] > near.lo[k] - 0.006)
            })
            .collect();
        b = b.subset(&keep);
        while !b.tris.is_empty() && b.area() / b.tris.len() as f64 > 4e-7 {
            b.refine(1, CREASE);
        }
        let tree = Bvh::new(&muscle.pos, &muscle.tris);
        let gap: Vec<f64> = b
            .tris
            .iter()
            .map(|t| {
                tree.closest(mean(b.corners(*t)), 0.004)
                    .map_or(1.0, |h| h.distance)
            })
            .collect();
        for reach in [0.001, 0.0015, 0.002, 0.003] {
            let keep: Vec<u32> = (0..b.tris.len() as u32)
                .filter(|&i| gap[i as usize] < reach)
                .collect();
            let patch = b.subset(&keep);
            let largest = patch
                .pieces()
                .into_iter()
                .max_by_key(Vec::len)
                .unwrap_or_default();
            let patch = patch.subset(&largest);
            if patch.area() > 8e-6 {
                let mut p = poly::Poly {
                    smooth: vec![true; patch.tris.len()],
                    mat: vec![0; patch.tris.len()],
                    faces: patch.tris.iter().map(|t| t.to_vec()).collect(),
                    pos: patch.pos,
                    ..Default::default()
                };
                p.solidify(0.0004, 1.0, false, true, true);
                return Ok(to_tri(&p, |_| 0));
            }
        }
        Err(format!("{bone} does not touch the muscle").into())
    }
}

pub fn to_tri(p: &poly::Poly, tag: impl Fn(u16) -> u8) -> Tri {
    let mut t = Tri {
        pos: p.pos.clone(),
        ..Default::default()
    };
    for (f, m) in p.faces.iter().zip(&p.mat) {
        let before = t.tris.len();
        poly::triangulate(&p.pos, f, &mut t.tris);
        t.tag.extend(vec![tag(*m); t.tris.len() - before]);
    }
    t.clean();
    t
}

/// Keep the side where n·p > d and close the cut.
fn cut(mesh: &Tri, n: V3, d: f64) -> Tri {
    let side: Vec<f64> = mesh.pos.iter().map(|p| dot(*p, n) - d).collect();
    let (mut out, open) = split(mesh, &side);
    close(&mut out, open, n);
    out.drop_unused();
    out
}

/// Keep the part where the value per vertex is positive. The new border stays open.
pub fn clip(mesh: &Tri, side: &[f64]) -> Tri {
    let (mut out, _) = split(mesh, side);
    out.drop_unused();
    out
}

/// The kept triangles, and the new border as next vertex by vertex, against the faces.
fn split(mesh: &Tri, side: &[f64]) -> (Tri, HashMap<u32, u32>) {
    // Never exactly on the border, so every crossing is a clean edge.
    let side: Vec<f64> = side
        .iter()
        .map(|s| if s.abs() < 1e-9 { 1e-9 } else { *s })
        .collect();
    let mut out = Tri {
        pos: mesh.pos.clone(),
        ..Default::default()
    };
    let mut made: HashMap<(u32, u32), u32> = HashMap::new();
    let mut open: HashMap<u32, u32> = HashMap::new();
    for (t, g) in mesh.tris.iter().zip(&mesh.tag) {
        let mut ring = vec![];
        let (mut leave, mut enter) = (None, None);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (sa, sb) = (side[a as usize], side[b as usize]);
            if sa > 0.0 {
                ring.push(a);
            }
            if (sa > 0.0) != (sb > 0.0) {
                let v = *made.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let p = lerp(mesh.pos[a as usize], mesh.pos[b as usize], sa / (sa - sb));
                    out.pos.push(p);
                    out.pos.len() as u32 - 1
                });
                ring.push(v);
                if sa > 0.0 {
                    leave = Some(v);
                } else {
                    enter = Some(v);
                }
            }
        }
        for k in 2..ring.len() {
            out.tris.push([ring[0], ring[k - 1], ring[k]]);
            out.tag.push(*g);
        }
        if let (Some(a), Some(b)) = (leave, enter) {
            open.insert(b, a); // The cap runs against the face.
        }
    }
    (out, open)
}

fn close(out: &mut Tri, mut open: HashMap<u32, u32>, n: V3) {
    // Nested outlines are the two sides of a wall: leave those open.
    let mut loops = vec![];
    while let Some(&start) = open.keys().min() {
        let mut ring = vec![start];
        let mut at = start;
        while let Some(next) = open.remove(&at) {
            if next == start {
                loops.push(std::mem::take(&mut ring));
                break;
            }
            ring.push(next);
            at = next;
        }
    }
    let inside = |p: V3, ring: &[u32]| {
        // Winding angle in the plane.
        let turn: f64 = (0..ring.len())
            .map(|i| {
                let a = unit(sub(out.pos[ring[i] as usize], p));
                let b = unit(sub(out.pos[ring[(i + 1) % ring.len()] as usize], p));
                dot(cross(a, b), n).atan2(dot(a, b))
            })
            .sum();
        turn.abs() > 3.0
    };
    let single: Vec<Vec<u32>> = loops
        .iter()
        .enumerate()
        .filter(|(i, r)| {
            loops.iter().enumerate().all(|(j, q)| {
                *i == j || !(inside(out.pos[r[0] as usize], q) || inside(out.pos[q[0] as usize], r))
            })
        })
        .map(|(_, r)| r.clone())
        .collect();
    for ring in single {
        let before = out.tris.len();
        poly::triangulate(&out.pos, &ring, &mut out.tris);
        out.tag.extend(vec![0; out.tris.len() - before]);
    }
}

/// A flat belly on the front of a bone, thin at its edges.
fn strip(bone: &Tri, from: [f64; 3], to: [f64; 3], thick: f64) -> Result<Tri> {
    const ACROSS: usize = 14;
    const ALONG: usize = 36;
    let tree = Bvh::new(&bone.pos, &bone.tris);
    let mut t = Tri::default();
    for top in [true, false] {
        for j in 0..=ALONG {
            let v = j as f64 / ALONG as f64;
            let [x, y, w] = lerp(from, to, v);
            for i in 0..=ACROSS {
                let u = i as f64 / ACROSS as f64 * 2.0 - 1.0;
                let p = [x + u * w / 2.0, y, 0.2];
                let hit = tree
                    .ray(p, [0.0, 0.0, -1.0], 0.4)
                    .ok_or("the strip leaves the bone")?;
                let belly = (1.0 - u.powi(4)) * (1.0 - (2.0 * v - 1.0).powi(6));
                let lift = 0.0001 + if top { belly * thick } else { 0.0 };
                t.pos.push([p[0], y, 0.2 - hit + lift]);
            }
        }
    }
    let row = (ACROSS + 1) as u32;
    let half = row * (ALONG as u32 + 1);
    for j in 0..ALONG as u32 {
        for i in 0..ACROSS as u32 {
            let a = j * row + i;
            // Rows run downwards: this order faces the front. In two corners the diagonal turns,
            // or top and bottom would share a triangle that lies on the edge.
            let turn = (i + 1 == ACROSS as u32 && j == 0) || (i == 0 && j + 1 == ALONG as u32);
            let [p, q] = if turn {
                [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]]
            } else {
                [[a, a + row, a + row + 1], [a, a + row + 1, a + 1]]
            };
            t.tris.extend([p, q]);
            t.tris
                .extend([p, q].map(|[a, b, c]| [a + half, c + half, b + half]));
        }
    }
    t.tag = vec![0; t.tris.len()];
    t.clean();
    Ok(t)
}

/// Pull the open rim nearest to `target` onto it, slightly inside, and spread the shift over
/// the tube so its wall stays smooth. The other rim does not move.
fn seat(mesh: &mut Tri, target: &Tri) -> Result<()> {
    const INSET: f64 = 0.0004;
    let tree = Bvh::new(&target.pos, &target.tris);
    let far = |v: u32| {
        tree.closest(mesh.pos[v as usize], 0.05)
            .map_or(0.05, |h| h.distance)
    };
    let mut rims = mesh.rims();
    rims.sort_by(|a, b| {
        let d = |r: &Vec<u32>| r.iter().map(|v| far(*v)).sum::<f64>() / r.len() as f64;
        d(a).total_cmp(&d(b))
    });
    let rim = rims.first().ok_or("no open rim to seat")?;
    let mut fixed = vec![false; mesh.pos.len()];
    rims.iter()
        .flatten()
        .for_each(|v| fixed[*v as usize] = true);
    let mut shift = vec![[0.0; 3]; mesh.pos.len()];
    for v in rim {
        let p = mesh.pos[*v as usize];
        let h = tree.closest(p, 0.01).ok_or("the rim is over 10 mm away")?;
        shift[*v as usize] = mad(sub(h.point, p), unit(sub(h.point, p)), INSET);
    }
    let mut ring = vec![vec![]; mesh.pos.len()];
    for t in &mesh.tris {
        for k in 0..3 {
            ring[t[k] as usize].extend([t[(k + 1) % 3], t[(k + 2) % 3]]);
        }
    }
    for _ in 0..200 {
        let next: Vec<V3> = (0..shift.len())
            .map(|v| {
                if fixed[v] {
                    shift[v]
                } else {
                    mean(ring[v].iter().map(|n| shift[*n as usize]))
                }
            })
            .collect();
        shift = next;
    }
    for (p, d) in mesh.pos.iter_mut().zip(shift) {
        *p = add(*p, d);
    }
    Ok(())
}

/// Vessels on the heart lie in the fat on its surface. Where a stretch between two visible
/// parts dips into the muscle, raise it until 60% of its radius shows, by 0.6 mm at most.
fn lift(line: &mut curve::Line, walls: &Tri, tree: &Bvh) {
    let n = line.points.len();
    // Height of the crest above the wall, and the way out.
    let state: Vec<Option<(f64, V3)>> = line
        .points
        .iter()
        .map(|p| {
            let h = tree.closest(p.at, 0.006)?;
            let [a, b, c] = walls.corners(walls.tris[h.triangle as usize]);
            let up = unit(cross(sub(b, a), sub(c, a)));
            Some((dot(sub(p.at, h.point), up) + p.radius, up))
        })
        .collect();
    let want = |i: usize| 0.6 * line.points[i].radius;
    let low = |i: usize| state[i].is_some_and(|(h, _)| h < want(i));
    let mut raise = vec![0.0; n];
    let mut i = 0;
    while i < n {
        if !low(i) {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && low(i) {
            i += 1;
        }
        // A run that reaches an end is an attachment or a branch that enters the muscle.
        if start == 0 || i == n {
            continue;
        }
        let depth = |k: usize| want(k) - state[k].unwrap().0;
        // Deeper than its own radius is a true intramural course.
        if (start..i).any(|k| depth(k) > 1.6 * line.points[k].radius) {
            continue;
        }
        for (k, r) in raise.iter_mut().enumerate().take(i).skip(start) {
            *r = depth(k).min(0.0006);
        }
    }
    for _ in 0..12 {
        let old = raise.clone();
        for k in 1..n - 1 {
            raise[k] = old[k].max(0.25 * old[k - 1] + 0.5 * old[k] + 0.25 * old[k + 1]);
        }
    }
    for (k, r) in raise.iter().enumerate().take(n - 1).skip(1) {
        if let Some((_, up)) = state[k] {
            line.points[k].at = mad(line.points[k].at, up, *r);
        }
    }
}

fn coat(mesh: &Tri, r: f64) -> Tri {
    let solids: Vec<field::Solid> = mesh
        .pieces()
        .iter()
        .map(|p| field::Solid::new(&mesh.subset(p)))
        .collect();
    let refs: Vec<&field::Solid> = solids.iter().collect();
    field::surface(&refs, r, r * 0.75, |p, inside| {
        let d = solids
            .iter()
            .zip(inside)
            .map(|(s, i)| s.distance(p) * if *i { -1.0 } else { 1.0 })
            .fold(f64::INFINITY, f64::min);
        r - d
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutting_a_box_closes_both_halves() {
        let mut b = Tri {
            pos: (0..8)
                .map(|i| std::array::from_fn(|k| f64::from(i >> k & 1) * 0.02))
                .collect(),
            tris: vec![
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
            ],
            tag: vec![0; 12],
        };
        b.clean();
        let whole = b.volume();
        assert!((whole - 8e-6).abs() < 1e-15);
        let up = cut(&b, [0.0, 1.0, 0.0], 0.005);
        let down = cut(&b, [0.0, -1.0, 0.0], -0.005);
        assert!((up.volume() - 6e-6).abs() < 1e-12, "{}", up.volume());
        assert!((up.volume() + down.volume() - whole).abs() < 1e-12);
        assert_eq!(up.open_edges() + down.open_edges(), 0);
    }

    fn slab(y: f64) -> Tri {
        let mut t = Tri {
            pos: vec![
                [-0.1, y, -0.1],
                [-0.1, y, 0.1],
                [0.1, y, 0.1],
                [0.1, y, -0.1],
            ],
            tris: vec![[0, 1, 2], [0, 2, 3]],
            tag: vec![0; 2],
        };
        t.clean();
        t
    }

    #[test]
    fn a_strip_is_closed_and_lies_on_the_bone() {
        // A wall 4 mm behind the origin stands in for the bone.
        let bone = Tri {
            pos: vec![
                [-0.1, 0.0, -0.004],
                [0.1, 0.0, -0.004],
                [0.1, 1.0, -0.004],
                [-0.1, 1.0, -0.004],
            ],
            tris: vec![[0, 1, 2], [0, 2, 3]],
            tag: vec![0; 2],
        };
        let t = strip(&bone, [0.0, 0.62, 0.014], [0.0, 0.55, 0.018], 0.002).unwrap();
        assert_eq!(t.open_edges(), 0);
        // Most of width x length x thickness: 16 x 70 x 2 mm.
        assert!((1.2e-6..2.24e-6).contains(&t.volume()), "{}", t.volume());
        let b = Bounds::of(&t.pos);
        assert!((b.hi[2] + 0.0019).abs() < 1e-5 && (b.lo[2] + 0.0039).abs() < 1e-5);
    }

    #[test]
    fn seating_joins_one_rim_and_leaves_the_other() {
        // An open tube from y = 0 to 20 mm, 2 mm short of a floor.
        let mut t = Tri::default();
        for ring in 0..6u32 {
            for k in 0..12u32 {
                let a = f64::from(k) / 12.0 * std::f64::consts::TAU;
                t.pos
                    .push([0.01 * a.cos(), f64::from(ring) * 0.004, 0.01 * a.sin()]);
                if ring < 5 {
                    let (p, q) = (ring * 12 + k, ring * 12 + (k + 1) % 12);
                    t.tris.extend([[p, p + 12, q + 12], [p, q + 12, q]]);
                    t.tag.extend([0; 2]);
                }
            }
        }
        let floor = slab(-0.002);
        let top = t.pos[60..].to_vec();
        seat(&mut t, &floor).unwrap();
        assert!(t.pos[..12].iter().all(|p| (p[1] + 0.0024).abs() < 1e-9));
        assert_eq!(&t.pos[60..], &top[..]);
        assert!(t.pos[12..24].iter().all(|p| p[1] < 0.004 && p[1] > 0.0));
    }

    #[test]
    fn lifting_raises_a_dip_but_not_the_ends() {
        let wall = slab(0.0);
        let up = |p: [V3; 3]| unit(cross(sub(p[1], p[0]), sub(p[2], p[0])))[1];
        assert!(up(wall.corners(wall.tris[0])) > 0.9);
        let mut line = curve::Line {
            points: (0..41)
                .map(|i| {
                    let x = f64::from(i - 20) * 0.001;
                    let dip = if (15..26).contains(&i) {
                        -0.0007
                    } else {
                        0.0005
                    };
                    let end = if i < 4 { -0.0008 } else { dip };
                    curve::Point {
                        at: [x, end, 0.0],
                        radius: 0.001,
                    }
                })
                .collect(),
            cyclic: false,
            mat: 0,
        };
        let before = line.clone();
        lift(&mut line, &wall, &Bvh::new(&wall.pos, &wall.tris));
        // The crest was at 0.3 mm; 60% of the radius is 0.6 mm.
        assert!(
            (line.points[20].at[1] - (-0.0004)).abs() < 1e-6,
            "{:?}",
            line.points[20].at
        );
        assert_eq!(line.points[1].at, before.points[1].at);
        assert_eq!(line.points[40].at, before.points[40].at);
    }
}
