//! Builds one part from its line in `data/parts.tsv`.
//!
//! A recipe is a source and optional steps, separated by `; `:
//! - `object <name> + ...`: Z-Anatomy objects. `bp3d <id> + ...`: BodyParts3D parts,
//!   `<id>@<region>` moves it with the parts named in `REGIONS`: most of the body has another pose
//!   there.
//! - `hra <node> + ...`: parts of the HuBMAP female, registered on our pelvis.
//! - `segment <lobe>; <material>[; <own bronchus>; <other bronchus>]`: a lung segment.
//! - `spot <bone>; <x> <y> <z> <r>`: the bone surface within a distance of a point, for an attachment
//!   that the original muscle does not reach.
//! - For parts no source has, from their textbook course:
//!   - `strip <bone>; <x> <y> <width>; <x> <y> <width>; <thickness>`: a flat muscle on the front of a
//!     bone between two places.
//!   - `drape <object> + ...; <x> <y> <z> <width>; <x> <y> <z> <width>; <x> <y> <z>; <thickness>`: a
//!     band pulled tight over those objects from one place to another, laid on along a direction.
//!   - `tube <x> <y> <z> <radius>; ...`: a vessel through these points, between two known ones. `/` starts
//!     another one.
//! - `skin [female ]<name>`: an area of the dermatome or nerve territory map.
//! - `female <skin> over <id> + ...`: the BodyParts3D skin with a female outline, see `female.rs`.
//! - `contact <bone>; <muscle>[; only x|y|z <from> <to>]`: the bone surface a muscle touches. The
//!   muscle is an object, `bp3d <id>` or `part <id>`: another line of the table.
//! - steps: `tag muscle|tendon` (keep those faces), `all tendon` (paint everything), `above|below <y>`, `over|under <a> <b> <c> <d>` (plane
//!   ax+by+cz against d), `left`, `right`, `mirror`, `span <from> <to>` (share of a curve's length),
//!   `coat <r>` (closed skin around the source), `seat <object>` (join the nearer open rim to
//!   that object), `lift <object> + ...` (raise a vessel that dips into those walls), `reach
//!   [each] <object>` (lead the nearest end, or the nearer end of each line, on to that object).
//!   `fill` closes the widest open rim with a dome.
//!   `and drape ...` or `and tube ...` adds one, with commas between its arguments: the end of a
//!   tendon, or the way on to the next part of a vessel.
//!   Units are metres in the app's frame.
use crate::{
    atlas::*, blend::Result, bp3d::Archive, bvh::Bvh, curve, female, field, geom::*, hra, poly,
    skin, tri::Tri,
};
use rayon::prelude::*;
use std::sync::{Mutex, OnceLock};

pub const TENDON: u8 = 1;
/// The original skin, and what its male part covers.
const FEMALE: &str =
    "FJ2810 over FJ3132 + FJ3133 + FJ3134 + FJ3138 + FJ3142 + FJ3136 + FJ3141 + FJ3135 + FJ3140";
/// Faces more than this apart form a real edge. Just below a right angle: the borders of thick
/// sheets stay sharp, but the coarse facets of a bone do not count.
pub const CREASE: f64 = 1.5;

/// What BodyParts3D and Z-Anatomy both have, to carry other parts from one to the other. With
/// `.l` and `.r` the names on the right get that ending.
const REGIONS: [(&str, &[(u32, &str)]); 7] = [
    (
        "hand.l",
        &[
            (3243, "Second metacarpal bone"),
            (3246, "Third metacarpal bone"),
            (3249, "Fourth metacarpal bone"),
            (3252, "Fifth metacarpal bone"),
        ],
    ),
    (
        "hand.r",
        &[
            (3352, "Second metacarpal bone"),
            (3354, "Third metacarpal bone"),
            (3356, "Fourth metacarpal bone"),
            (3358, "Fifth metacarpal bone"),
        ],
    ),
    (
        "foot.l",
        &[
            (3241, "First metatarsal bone"),
            (3244, "Second metatarsal bone"),
            (3247, "Third metatarsal bone"),
            (3250, "Fourth metatarsal bone"),
            (3253, "Fifth metatarsal bone"),
        ],
    ),
    (
        "foot.r",
        &[
            (3351, "First metatarsal bone"),
            (3353, "Second metatarsal bone"),
            (3355, "Third metatarsal bone"),
            (3357, "Fourth metatarsal bone"),
            (3359, "Fifth metatarsal bone"),
        ],
    ),
    (
        "heart",
        &[
            (2432, "Posterior leaflet of left atrioventricular valve"),
            (2433, "Inferior leaflet of right atrioventricular valve"),
            (2436, "Septal leaflet of right atrioventricular valve"),
            (2437, "Septal papillary muscle of right ventricle"),
            (2430, "Inferior papillary muscle of right ventricle"),
            (2419, "Anterior papillary muscle of right ventricle"),
            (2429, "Inferior papillary muscle of left ventricle"),
        ],
    ),
    (
        "brain",
        &[(1730, "Third ventricle"), (1731, "Fourth ventricle")],
    ),
    (
        "larynx",
        &[
            (2808, "Thyroid cartilage"),
            (2775, "Arytenoid cartilage.l"),
            (2792, "Arytenoid cartilage.r"),
        ],
    ),
];

pub struct Library<'a> {
    objects: HashMap<&'a str, &'a Object<'a>>,
    bp3d: &'a Archive,
    hra: hra::Atlas,
    /// Of the male and the female skin.
    maps: [OnceLock<std::result::Result<skin::Maps, String>>; 2],
    /// From BodyParts3D to our pose, by region.
    places: Mutex<HashMap<String, M4>>,
    /// Recipes by part id.
    parts: HashMap<String, String>,
}

pub struct Made {
    /// The detailed surface.
    pub mesh: Tri,
    /// Set for vessels and nerves: they are tessellated again at the final detail.
    pub lines: Vec<curve::Line>,
}

fn numbers<const N: usize>(s: Option<&str>) -> Result<[f64; N]> {
    let v: Vec<f64> = s
        .ok_or("missing numbers")?
        .split(' ')
        .map(str::parse)
        .collect::<std::result::Result<_, _>>()?;
    Ok(v.try_into().map_err(|_| format!("expected {N} numbers"))?)
}

/// The curve through `x y z radius` points.
fn tube(points: &[&str]) -> Result<curve::Line> {
    let points = points
        .iter()
        .map(|s| {
            let [x, y, z, radius] = numbers(Some(s))?;
            Ok(curve::Point {
                at: [x, y, z],
                radius,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if points.len() < 2 {
        return Err("a tube needs two points".into());
    }
    let line = curve::Line {
        points,
        cyclic: false,
        mat: 0,
    };
    Ok(line.smooth(8))
}

fn tubes(lines: &[curve::Line]) -> Tri {
    let fine = curve::Detail {
        error: 0.000_02,
        min_sides: 8,
        max_sides: 32,
    };
    let mut p = poly::Poly::default();
    for l in lines {
        let mut l = l.clone();
        l.simplify(fine.error);
        p.append(l.tube(fine));
    }
    to_tri(&p, |_| 0)
}

fn number(s: Option<&str>) -> Result<f64> {
    Ok(s.ok_or("missing number")?.parse()?)
}

impl<'a> Library<'a> {
    pub fn new(
        objects: &'a [Object<'a>],
        bp3d: &'a Archive,
        hra: hra::Atlas,
        parts: HashMap<String, String>,
    ) -> Result<Self> {
        let mut library = Self {
            objects: objects.iter().map(|o| (o.name.as_str(), o)).collect(),
            bp3d,
            hra,
            maps: [OnceLock::new(), OnceLock::new()],
            places: Mutex::default(),
            parts,
        };
        // Bone on bone: the female organs then sit in our pelvis.
        let mut ours = library.mesh("Hip bone.l")?;
        ours.append(&library.mesh("Hip bone.r")?);
        ours.append(&library.mesh("Sacrum")?);
        let mut theirs = library.hra.mesh("VH_F_sacrum")?;
        for bone in ["ilium", "ischium", "pubis"] {
            theirs.append(&library.hra.mesh(&format!("VH_F_{bone}_compact_bone"))?);
        }
        let (place, rms) = hra::register(&theirs, &ours, false);
        println!(
            "female pelvis registered: {:.1} mm rms on the nearer four fifths",
            rms * 1000.0
        );
        library.hra.place = place;
        Ok(library)
    }

    /// The recipe of another part that this one refers to.
    pub fn refers(&self, recipe: &str) -> Option<&str> {
        let id = recipe.split("; ").find_map(|s| s.strip_prefix("part "))?;
        self.parts.get(id).map(String::as_str)
    }

    /// Marks the geometry code behind an object, for the cache. Raise a number when it changes.
    pub fn version(&self, name: &str) -> &'static str {
        match self.objects.get(name) {
            // Vessels and nerves are tessellated again at the end.
            Some(o) if o.kind == Kind::Curve => "|1",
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

    /// From BodyParts3D to our pose, for one region.
    fn place(&self, region: &str) -> Result<M4> {
        if let Some(m) = self.places.lock().unwrap().get(region) {
            return Ok(*m);
        }
        let (_, pairs) = REGIONS
            .iter()
            .find(|r| r.0 == region)
            .ok_or_else(|| format!("no region {region}"))?;
        let side = region.find('.').map_or("", |i| &region[i..]);
        let (mut theirs, mut ours) = (Tri::default(), Tri::default());
        for (id, name) in *pairs {
            theirs.append(&self.bones(&format!("FJ{id}"))?);
            ours.append(&self.mesh(&format!("{name}{side}"))?);
        }
        let (m, rms) = hra::register(&theirs, &ours, true);
        println!(
            "{region}: {:.2} mm rms, size {:.3}",
            rms * 1000.0,
            m.det().cbrt()
        );
        if rms > 0.0015 {
            return Err(format!("{region}: the two models do not fit").into());
        }
        self.places.lock().unwrap().insert(region.into(), m);
        Ok(m)
    }

    fn bones(&self, ids: &str) -> Result<Tri> {
        let mut t = Tri::default();
        for id in ids.split(" + ") {
            let (id, region) = id.split_once('@').map_or((id, None), |(i, r)| (i, Some(r)));
            let mut p = self.bp3d.mesh(id)?;
            if let Some(region) = region {
                p.transform(&self.place(region)?);
            }
            t.append(&to_tri(&p, |_| 0));
        }
        t.clean();
        Ok(t)
    }

    fn female(&self, recipe: &str) -> Result<Tri> {
        let (skin, organs) = recipe.split_once(" over ").ok_or("over which organs?")?;
        female::outline(&skin::outside(&self.bones(skin)?), &self.bones(organs)?)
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
                let (body, name) = match name.strip_prefix("female ") {
                    Some(n) => (1, n),
                    None => (0, name),
                };
                let maps = self.maps[body].get_or_init(|| {
                    let skin = match body {
                        1 => self.female(FEMALE),
                        _ => self.bones("FJ2810"),
                    };
                    let skin = skin.map_err(|e| e.to_string())?;
                    skin::Maps::new(&skin).map_err(|e| e.to_string())
                });
                maps.as_ref().map_err(Clone::clone)?.area(name)?
            }
            "female" => {
                if name != FEMALE {
                    return Err(format!("the female skin is `female {FEMALE}`").into());
                }
                self.female(name)?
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
                let (from, to) = (numbers(steps.next())?, numbers(steps.next())?);
                strip(&self.mesh(name)?, from, to, number(steps.next())?)?
            }
            "drape" => {
                let rest: Vec<&str> = steps.by_ref().take(4).collect();
                self.band(name, &rest)?
            }
            "spot" => {
                let [x, y, z, radius] = numbers(steps.next())?;
                let b = near(self.mesh(name)?, |c| {
                    dist(c.centre(), [x, y, z]) < radius + 0.01
                });
                let inside: Vec<f64> = b.pos.iter().map(|p| radius - dist(*p, [x, y, z])).collect();
                patch(&b, &inside).ok_or_else(|| format!("{name} is not at this spot"))?
            }
            "tube" => {
                let all: Vec<&str> = std::iter::once(name).chain(steps.by_ref()).collect();
                for one in all.split(|s| *s == "/") {
                    lines.push(tube(one)?);
                }
                Tri::default()
            }
            "contact" => {
                let muscle = steps.next().ok_or("contact needs a muscle")?;
                let only = steps.clone().next().and_then(|s| s.strip_prefix("only "));
                if only.is_some() {
                    steps.next();
                }
                self.contact(name, muscle, only)?
            }
            _ => return Err(format!("unknown source {kind}").into()),
        };
        for step in steps {
            let mut w = step.split(' ');
            let op = w.next().unwrap_or_default();
            if !lines.is_empty() && !matches!(op, "span" | "lift" | "mirror" | "reach" | "above") {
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
                "and" => {
                    let (kind, args) = step[4..].split_once(' ').ok_or("add what?")?;
                    let args: Vec<&str> = args.split(", ").collect();
                    mesh.append(&match kind {
                        "drape" => self.band(args[0], &args[1..])?,
                        "tube" => tubes(&[tube(&args)?]),
                        _ => return Err("only a band or a tube can be added".into()),
                    });
                }
                "above" if !lines.is_empty() => {
                    let y = number(w.next())?;
                    lines = lines.iter().flat_map(|l| l.above(y)).collect();
                }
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
                "reach" => {
                    let (each, name) = match step[6..].strip_prefix("each ") {
                        Some(n) => (true, n),
                        None => (false, &step[6..]),
                    };
                    let goal = self.mesh(name)?;
                    reach(&mut lines, &Bvh::new(&goal.pos, &goal.tris), each)?;
                }
                "fill" => fill(&mut mesh)?,
                "coat" => mesh = coat(&mesh, number(w.next())?),
                _ => return Err(format!("unknown step {op}").into()),
            }
        }
        if !lines.is_empty() {
            mesh = tubes(&lines);
        }
        if mesh.tris.is_empty() {
            return Err("empty result".into());
        }
        // A few closed originals are inside out.
        if mesh.open_edges() == 0 && mesh.volume() < 0.0 {
            mesh.tris.iter_mut().for_each(|t| t.swap(1, 2));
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
        // The painted border follows the triangles of the original. Soften it on a finer surface.
        let mut lobe = whole;
        lobe.tag.fill(0);
        while lobe.area() / lobe.tris.len() as f64 > 3e-6 {
            lobe.refine(1, CREASE);
        }
        let mut share: Vec<f64> = lobe
            .pos
            .par_iter()
            .map(|p| {
                let mut f = far(&rest, *p) - far(&own, *p);
                if let [mine, other] = &bronchi[..] {
                    f = f.min(far(other, *p) - far(mine, *p));
                }
                (f / 0.008).clamp(-1.0, 1.0)
            })
            .collect();
        lobe.soften(&mut share, 14);
        let (mut outer, border) = split(&lobe, &share);
        share.iter_mut().for_each(|s| *s = -*s);
        let (own, rest) = (tree(&outer), tree(&split(&lobe, &share).0));
        // The walls inside: half way between the two parts of the surface.
        let solid = field::Solid::new(&lobe);
        let b = Bounds::of(&outer.pos);
        const CELL: f64 = 0.002;
        let lo = b.lo.map(|x| x - 3.0 * CELL);
        let n: [usize; 3] = std::array::from_fn(|k| ((b.hi[k] - lo[k]) / CELL) as usize + 5);
        let place = |p: V3| -> V3 { std::array::from_fn(|k| lo[k] + p[k] * CELL) };
        let value: Vec<f64> = (0..n[0] * n[1] * n[2])
            .into_par_iter()
            .map(|i| {
                let p = place([i % n[0], i / n[0] % n[1], i / n[0] / n[1]].map(|k| k as f64));
                far(&rest, p) - far(&own, p)
            })
            .collect();
        let mut wall = field::nets(&value, n, place);
        wall.relax(3);
        let depth: Vec<f64> = wall.pos.par_iter().map(|p| solid.depth(*p)).collect();
        let (mut wall, rim) = split(&wall, &depth);
        // Join the walls to the border of the surface.
        let line: Vec<[V3; 2]> = border
            .iter()
            .map(|(a, b)| [outer.pos[*a as usize], outer.pos[*b as usize]])
            .collect();
        for v in rim.keys() {
            let p = wall.pos[*v as usize];
            let near = line
                .iter()
                .map(|[a, b]| {
                    let d = sub(*b, *a);
                    let t = dot(sub(p, *a), d) / dot(d, d).max(1e-18);
                    mad(*a, d, t.clamp(0.0, 1.0))
                })
                .min_by(|a, b| dist(*a, p).total_cmp(&dist(*b, p)));
            if let Some(q) = near.filter(|q| dist(*q, p) < 0.005) {
                wall.pos[*v as usize] = q;
            }
        }
        wall.drop_unused();
        outer.drop_unused();
        outer.append(&wall);
        outer.clean();
        Ok(outer)
    }

    fn band(&self, ground: &str, args: &[&str]) -> Result<Tri> {
        let mut under = Tri::default();
        for n in ground.split(" + ") {
            under.append(&self.mesh(n)?);
        }
        let at = |i: usize| args.get(i).copied();
        drape(
            &under,
            numbers(at(0))?,
            numbers(at(1))?,
            numbers(at(2))?,
            number(at(3))?,
        )
    }

    /// The bone surface next to a muscle, as a thin closed patch on the bone.
    fn contact(&self, bone: &str, muscle: &str, only: Option<&str>) -> Result<Tri> {
        let muscle = match muscle.split_once(' ') {
            Some(("bp3d", ids)) => self.bones(ids)?,
            Some(("part", id)) => {
                let recipe = self.parts.get(id).ok_or_else(|| format!("no part {id}"))?;
                self.make(recipe)?.mesh
            }
            _ => self.mesh(muscle)?,
        };
        let mut area = Bounds::of(&muscle.pos);
        if let Some(only) = only {
            let (axis, range) = only.split_once(' ').ok_or("only needs an axis")?;
            let k = "xyz".find(axis).ok_or("only needs x, y or z")?;
            let [from, to] = numbers(Some(range))?;
            // Undo the margin that is added below.
            (area.lo[k], area.hi[k]) = (from + 0.006, to - 0.006);
        }
        let b = near(self.mesh(bone)?, |c| {
            (0..3).all(|k| c.lo[k] < area.hi[k] + 0.006 && c.hi[k] > area.lo[k] - 0.006)
        });
        let tree = Bvh::new(&muscle.pos, &muscle.tris);
        let gap: Vec<f64> = b
            .pos
            .iter()
            .map(|p| tree.closest(*p, 0.004).map_or(0.004, |h| h.distance))
            .collect();
        for reach in [0.001, 0.0015, 0.002, 0.003] {
            // Cut along the line of equal distance, for a smooth border.
            let inside: Vec<f64> = gap.iter().map(|g| reach - g).collect();
            if let Some(t) = patch(&b, &inside) {
                return Ok(t);
            }
        }
        Err(format!("{bone} does not touch the muscle").into())
    }
}

/// The triangles of a bone in some area, fine enough to cut a patch from.
fn near(bone: Tri, area: impl Fn(&Bounds) -> bool) -> Tri {
    let keep: Vec<u32> = (0..bone.tris.len() as u32)
        .filter(|&i| area(&Bounds::of(&bone.corners(bone.tris[i as usize]))))
        .collect();
    let mut b = bone.subset(&keep);
    while !b.tris.is_empty() && b.area() / b.tris.len() as f64 > 4e-7 {
        b.refine(1, CREASE);
    }
    b
}

/// The largest piece where the value per vertex is positive, as a thin closed patch. Nothing if it
/// is smaller than 8 square millimetres.
fn patch(bone: &Tri, inside: &[f64]) -> Option<Tri> {
    let (mut t, _) = split(bone, inside);
    t.drop_unused();
    let t = t.subset(&t.pieces().into_iter().max_by_key(Vec::len)?);
    if t.area() < 8e-6 {
        return None;
    }
    let mut p = poly::Poly {
        smooth: vec![true; t.tris.len()],
        mat: vec![0; t.tris.len()],
        faces: t.tris.iter().map(|t| t.to_vec()).collect(),
        pos: t.pos,
        ..Default::default()
    };
    p.solidify(0.0004, 1.0, false, true, true);
    Some(to_tri(&p, |_| 0))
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
    let mut made: HashMap<(u32, u32), u32> = HashMap::default();
    let mut open: HashMap<u32, u32> = HashMap::default();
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

/// A band over uneven ground, from `from` to `to` with a width at each end. It lies on the ground
/// where that bulges and bridges the hollows, as a retinaculum does over tendons.
fn drape(under: &Tri, from: [f64; 4], to: [f64; 4], down: V3, thick: f64) -> Result<Tri> {
    const ACROSS: usize = 10;
    const ALONG: usize = 40;
    let down = unit(down);
    let (a, b): (V3, V3) = ([from[0], from[1], from[2]], [to[0], to[1], to[2]]);
    let side = unit(cross(down, sub(b, a)));
    let tree = Bvh::new(&under.pos, &under.tris);
    let mut p = poly::Poly::default();
    for i in 0..=ACROSS {
        let u = i as f64 / ACROSS as f64 - 0.5;
        let place = |j: usize| {
            let v = j as f64 / ALONG as f64;
            mad(lerp(a, b, v), side, u * (from[3] + (to[3] - from[3]) * v))
        };
        let height: Vec<f64> = (0..=ALONG)
            .map(|j| {
                tree.ray(mad(place(j), down, -0.04), down, 0.08)
                    .map_or(f64::NEG_INFINITY, |h| 0.04 - h)
            })
            .collect();
        if !height[0].is_finite() || !height[ALONG].is_finite() {
            return Err("an end of the band misses the ground".into());
        }
        // Pulled tight: the upper hull of the ground.
        let mut hull: Vec<usize> = vec![];
        for j in (0..=ALONG).filter(|j| height[*j].is_finite()) {
            while let [.., x, y] = hull[..]
                && (height[y] - height[x]) * (j - x) as f64
                    <= (height[j] - height[x]) * (y - x) as f64
            {
                hull.pop();
            }
            hull.push(j);
        }
        let mut k = 0;
        for j in 0..=ALONG {
            while hull[k + 1] < j {
                k += 1;
            }
            let (x, y) = (hull[k], hull[k + 1]);
            let t = (j - x) as f64 / (y - x) as f64;
            let h = height[x] + (height[y] - height[x]) * t;
            p.pos.push(mad(place(j), down, -h - 0.0002));
        }
    }
    let row = (ALONG + 1) as u32;
    for i in 0..ACROSS as u32 {
        for j in 0..ALONG as u32 {
            let v = i * row + j;
            p.faces.push(vec![v, v + 1, v + row + 1, v + row]);
        }
    }
    p.smooth = vec![true; p.faces.len()];
    p.mat = vec![0; p.faces.len()];
    // Thicken towards the outside.
    let outward = p.normals().iter().map(|n| dot(*n, down)).sum::<f64>() < 0.0;
    p.solidify(thick, if outward { 1.0 } else { -1.0 }, false, true, true);
    let mut t = to_tri(&p, |_| TENDON);
    if t.volume() < 0.0 {
        t.tris.iter_mut().for_each(|t| t.swap(1, 2));
    }
    Ok(t)
}

/// Close the widest open rim. The cap leaves each rim point along the surface around it.
fn fill(mesh: &mut Tri) -> Result<()> {
    const RINGS: usize = 14;
    let rim = mesh
        .rims()
        .into_iter()
        .max_by_key(Vec::len)
        .ok_or("no open rim")?;
    let at: Vec<V3> = rim.iter().map(|v| mesh.pos[*v as usize]).collect();
    let n = at.len();
    let centre = mean(at.iter().copied());
    let mut slope = vec![[0.0; 3]; n];
    // The triangle at each rim edge shows how the surface runs there.
    let place: HashMap<u32, usize> = rim.iter().enumerate().map(|(i, v)| (*v, i)).collect();
    for t in &mesh.tris {
        for k in 0..3 {
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            if let (Some(&i), Some(&j)) = (place.get(&a), place.get(&b))
                && (i + 1) % n == j
            {
                let (p, q, o) = (at[i], at[j], mesh.pos[c as usize]);
                let along = unit(sub(q, p));
                let back = sub(o, p);
                let out = unit(sub(mul(along, dot(back, along)), back));
                slope[i] = add(slope[i], out);
                slope[j] = add(slope[j], out);
            }
        }
    }
    let slope: Vec<V3> = slope
        .iter()
        .zip(&at)
        .map(|(s, p)| mul(unit(*s), dist(*p, centre)))
        .collect();
    // Half way to where the slopes meet: the height of a shallow dome.
    let top = mad(centre, mean(slope.iter().copied()), 0.5);
    let up = unit((0..n).fold([0.0; 3], |s, i| {
        add(s, cross(sub(at[i], centre), sub(at[(i + 1) % n], centre)))
    }));
    let mut last = rim.clone();
    for ring in 1..RINGS {
        let t = ring as f64 / RINGS as f64;
        let (t2, t3) = (t * t, t * t * t);
        let mut row: Vec<V3> = at
            .iter()
            .zip(&slope)
            .map(|(p, s)| {
                let flat = sub(top, *p);
                let end = sub(flat, mul(up, dot(flat, up)));
                let w = [
                    2.0 * t3 - 3.0 * t2 + 1.0,
                    t3 - 2.0 * t2 + t,
                    3.0 * t2 - 2.0 * t3,
                    t3 - t2,
                ];
                add(
                    add(mul(*p, w[0]), mul(*s, w[1])),
                    add(mul(top, w[2]), mul(end, w[3])),
                )
            })
            .collect();
        // Unevenness of the rim fades towards the centre.
        for _ in 0..ring * ring {
            let old = row.clone();
            for i in 0..n {
                let around = add(old[(i + n - 1) % n], old[(i + 1) % n]);
                row[i] = add(mul(old[i], 0.5), mul(around, 0.25));
            }
        }
        let first = mesh.pos.len() as u32;
        let next: Vec<u32> = (first..first + n as u32).collect();
        mesh.pos.extend(row);
        for i in 0..n {
            let j = (i + 1) % n;
            // The rim runs along the triangles outside, so the cap runs against it.
            mesh.tris
                .extend([[last[j], last[i], next[i]], [last[j], next[i], next[j]]]);
            mesh.tag.extend([0; 2]);
        }
        last = next;
    }
    let apex = mesh.pos.len() as u32;
    mesh.pos.push(top);
    for i in 0..n {
        mesh.tris.push([last[(i + 1) % n], last[i], apex]);
        mesh.tag.push(0);
    }
    mesh.clean();
    Ok(())
}

/// Lead vessels on to the one they come from, where the original stops short of it.
fn reach(lines: &mut [curve::Line], goal: &Bvh, each: bool) -> Result<()> {
    const FAR: f64 = 0.02;
    let gap = |p: V3| goal.closest(p, FAR).map_or(f64::INFINITY, |h| h.distance);
    // (line, whether it is the last point) of the ends to extend.
    let ends = |i: usize, l: &curve::Line| {
        let (a, b) = (gap(l.points[0].at), gap(l.points[l.points.len() - 1].at));
        (a.min(b), i, b < a)
    };
    let mut all: Vec<_> = lines.iter().enumerate().map(|(i, l)| ends(i, l)).collect();
    all.retain(|e| e.0.is_finite());
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    if all.is_empty() {
        return Err("the vessel is more than 20 mm away".into());
    }
    if !each {
        all.truncate(1);
    }
    for (distance, i, last) in all {
        let points = &mut lines[i].points;
        if !last {
            points.reverse();
        }
        let [.., before, end] = points[..] else {
            continue;
        };
        // Already inside.
        if distance > end.radius * 0.5 {
            let to = goal.closest(end.at, FAR).ok_or("lost the vessel")?.point;
            let way = unit(sub(to, end.at));
            let to = mad(to, way, end.radius * 0.5);
            // Leave in the direction of the vessel and turn towards the goal.
            let on = mul(unit(sub(end.at, before.at)), distance * 0.4);
            let into = mul(way, distance);
            for k in 1..=8 {
                let t = f64::from(k) / 8.0;
                let (t2, t3) = (t * t, t * t * t);
                let w = [
                    2.0 * t3 - 3.0 * t2 + 1.0,
                    t3 - 2.0 * t2 + t,
                    3.0 * t2 - 2.0 * t3,
                    t3 - t2,
                ];
                let at = add(
                    add(mul(end.at, w[0]), mul(on, w[1])),
                    add(mul(to, w[2]), mul(into, w[3])),
                );
                points.push(curve::Point {
                    at,
                    radius: end.radius,
                });
            }
        }
        if !last {
            points.reverse();
        }
    }
    Ok(())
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
    fn a_window_in_a_ball_is_closed_with_a_dome() {
        let mut t = Tri::default();
        let (rows, n) = (24u32, 48u32);
        for i in 0..=rows {
            // From 0.5 rad off the pole down to the other pole.
            let a = 0.5 + (std::f64::consts::PI - 0.5) * f64::from(i) / f64::from(rows);
            for j in 0..n {
                let b = std::f64::consts::TAU * f64::from(j) / f64::from(n);
                t.pos.push([
                    0.05 * a.sin() * b.sin(),
                    0.05 * a.cos(),
                    0.05 * a.sin() * b.cos(),
                ]);
                if i < rows {
                    let (p, q) = (i * n + j, i * n + (j + 1) % n);
                    t.tris.extend([[p, p + n, q + n], [p, q + n, q]]);
                    t.tag.extend([0; 2]);
                }
            }
        }
        t.clean();
        assert!(t.open_edges() == n as usize && t.volume() > 0.0);
        fill(&mut t).unwrap();
        assert_eq!(t.open_edges(), 0);
        let off = t
            .pos
            .iter()
            .map(|p| (len(*p) - 0.05).abs())
            .fold(0.0, f64::max);
        assert!(off < 0.0006, "{off}");
    }

    #[test]
    fn a_band_bridges_hollows() {
        // Two ridges 20 mm apart on a floor, seen from above.
        let mut ground = slab(0.0);
        for x in [-0.01, 0.01] {
            let mut ridge = slab(0.004);
            ridge.pos.iter_mut().for_each(|p| p[0] = p[0] * 0.02 + x);
            ground.append(&ridge);
        }
        let t = drape(
            &ground,
            [-0.018, 0.0, 0.0, 0.008],
            [0.018, 0.0, 0.0, 0.008],
            [0.0, -1.0, 0.0],
            0.001,
        )
        .unwrap();
        assert_eq!(t.open_edges(), 0);
        assert!(t.volume() > 0.0);
        let middle: Vec<f64> = t
            .pos
            .iter()
            .filter(|p| p[0].abs() < 0.005)
            .map(|p| p[1])
            .collect();
        assert!(!middle.is_empty() && middle.iter().all(|y| *y > 0.004));
    }

    #[test]
    fn a_vessel_is_led_to_its_origin() {
        let wall = slab(0.0);
        let points = (0..5).map(|i| curve::Point {
            at: [0.0, 0.006 + 0.001 * f64::from(i), 0.0],
            radius: 0.0005,
        });
        let mut lines = vec![curve::Line {
            points: points.collect(),
            cyclic: false,
            mat: 0,
        }];
        reach(&mut lines, &Bvh::new(&wall.pos, &wall.tris), false).unwrap();
        let p = &lines[0].points;
        assert_eq!(p.len(), 13);
        assert!(p[0].at[1] < 0.0 && p[0].at[1] > -0.0005);
        assert!(p.windows(2).all(|w| w[0].at[1] < w[1].at[1]));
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
