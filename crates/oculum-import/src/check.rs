//! Anatomy checks on the shipped packs: sides, orientation, attachments, continuity and fit.
use crate::{
    blend::Result,
    bvh::Bvh,
    geom::*,
    shipped::{Geometry, Part},
    survey::{self, Item},
    tri::Tri,
};
use rayon::prelude::*;
use std::path::Path;

pub struct Body {
    items: Vec<Item>,
    by_name: HashMap<(usize, String), usize>,
    skin: Bvh,
    stature: f64,
}

struct Report {
    failures: Vec<String>,
}

const SKIN: &str =
    "the skin is from BodyParts3D: its face, hands and feet have another pose than the bones";

/// What the originals lack, by check and part, with the reason. Everything else is a failure.
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "inside the female skin",
        "round ligament of uterus",
        "HuBMAP's ligaments run further forward than this body's groin",
    ),
    (
        "inside the female skin",
        "External anal sphincter",
        "Z-Anatomy's lies lower than the perineum of the BodyParts3D skin",
    ),
    (
        "mirror",
        "vagus nerve",
        "the right one goes on as the posterior vagal trunk, the left one ends at the lung root",
    ),
    (
        "mirror",
        "posterior sternoclavicular ligament",
        "the original differs by side",
    ),
    (
        "mirror",
        "sacrospinous ligament",
        "the original differs by side",
    ),
    (
        "Named side",
        "Right vagus nerve",
        "the posterior vagal trunk lies left of the midline on the stomach",
    ),
    (
        "Attachment",
        "hyoid muscle",
        "the atlas shows no hyoid bone or thyroid cartilage",
    ),
    ("inside the skin", "(head)", SKIN),
    ("inside the skin", "(hand)", SKIN),
    ("inside the skin", "(foot)", SKIN),
    ("inside the skin", "fibular artery", SKIN),
    (
        "inside the skin",
        "of penis",
        "the skin is from BodyParts3D, which has another pose here",
    ),
    (
        "inside the skin",
        "testicular artery",
        "it runs to a scrotum in another pose",
    ),
    (
        "inside the skin",
        "superficial e",
        "a vessel just under the skin of another model",
    ),
    (
        "Veins",
        "Right superior phrenic vein",
        "the original ends on the diaphragm",
    ),
];

impl Report {
    fn say(&mut self, title: &str, checked: usize, mut bad: Vec<String>) {
        let known = |b: &String| {
            KNOWN
                .iter()
                .find(|(check, part, _)| title.contains(check) && b.contains(part))
        };
        let expected: Vec<_> = bad.iter().filter_map(known).map(|k| k.2).collect();
        bad.retain(|b| known(b).is_none());
        println!(
            "{title}: {checked} checked, {} wrong, {} known gaps in the originals",
            bad.len(),
            expected.len()
        );
        bad.sort();
        for b in bad.iter().take(40) {
            println!("  {b}");
        }
        if !bad.is_empty() {
            self.failures.push(format!("{title}: {}", bad.len()));
        }
    }
}

fn tri(g: &Geometry) -> Tri {
    let mut t = Tri {
        pos: g.pos.clone(),
        tris: g.tris.clone(),
        tag: vec![0; g.tris.len()],
    };
    t.clean();
    t
}

/// The 26 directions to the neighbours in a grid, slightly turned.
fn ways() -> Vec<V3> {
    (0..27)
        .filter(|i| *i != 13)
        .map(|i| [i % 3, i / 3 % 3, i / 9].map(|k| f64::from(k - 1) + 0.013))
        .map(unit)
        .collect()
}

/// The skin is a shell. Keep its outer side: the triangles from which some way leads outside.
pub fn outer(shell: &Tri) -> Tri {
    let tree = Bvh::new(&shell.pos, &shell.tris);
    let ways = ways();
    let keep: Vec<u32> = (0..shell.tris.len() as u32)
        .into_par_iter()
        .filter(|i| {
            let [a, b, c] = shell.corners(shell.tris[*i as usize]);
            let n = unit(cross(sub(b, a), sub(c, a)));
            let from = mad(mean([a, b, c]), n, 1e-5);
            ways.iter()
                .any(|d| dot(*d, n) > 0.15 && tree.ray(from, *d, 3.0).is_none())
        })
        .collect();
    shell.subset(&keep)
}

fn tree(g: &Geometry) -> Bvh {
    Bvh::new(&g.pos, &g.tris)
}

/// Smallest distance between two parts in mm, up to 50.
fn apart(a: &Geometry, b: &Geometry) -> f64 {
    let (ta, tb) = (tree(a), tree(b));
    let near = |p: &[V3], t: &Bvh| {
        p.iter()
            .filter_map(|p| t.closest(*p, 0.05))
            .map(|h| h.distance)
            .fold(0.05, f64::min)
    };
    near(&a.pos, &tb).min(near(&b.pos, &ta)) * 1000.0
}

impl Body {
    pub fn open(web: &Path) -> Result<Self> {
        let items = survey::parts(web, true)?;
        let by_name = items
            .iter()
            .enumerate()
            .map(|(i, x)| ((x.part.layer, x.part.name.to_lowercase()), i))
            .collect();
        let skin = items
            .iter()
            .find(|i| i.part.id == "FJ2810")
            .ok_or("no body skin")?;
        let stature = skin.part.bounds[1][1] - skin.part.bounds[0][1];
        let skin = tree(&skin.geometry);
        Ok(Self {
            items,
            by_name,
            skin,
            stature,
        })
    }

    fn detail(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|i| i.part.id.starts_with("ZA-") && !i.part.id.starts_with("ZA-X-"))
    }

    fn named(&self, layer: usize, name: &str) -> Result<&Item> {
        let i = self.by_name.get(&(layer, name.to_lowercase()));
        Ok(&self.items[*i.ok_or_else(|| format!("no part called {name}"))?])
    }
}

/// Paired parts must mirror each other. Organs and trunk vessels are not symmetrical.
fn sides(body: &Body, out: &mut Report) {
    let pairs: Vec<(&Item, &Item)> = body
        .detail()
        .filter(|i| [0, 1, 2, 15].contains(&i.part.layer))
        .filter_map(|l| {
            let rest = l.part.name.strip_prefix("Left ")?;
            let r = body
                .by_name
                .get(&(l.part.layer, format!("right {}", rest.to_lowercase())))?;
            Some((l, &body.items[*r]))
        })
        .collect();
    let bad = pairs
        .iter()
        .filter_map(|(l, r)| {
            let [a, b] = l.part.bounds;
            let mirrored = [[-b[0], a[1], a[2]], [-a[0], b[1], b[2]]];
            let off = (0..2)
                .flat_map(|k| (0..3).map(move |i| (k, i)))
                .map(|(k, i)| (mirrored[k][i] - r.part.bounds[k][i]).abs())
                .fold(0.0, f64::max);
            (off > 0.004).then(|| format!("{}: {:.1} mm", l.part.name, off * 1000.0))
        })
        .collect();
    out.say("Left and right mirror each other (4 mm)", pairs.len(), bad);
    let wrong: Vec<String> = body
        .detail()
        .filter_map(|i| {
            let x = (i.part.bounds[0][0] + i.part.bounds[1][0]) / 2.0;
            // Attachments are called "Origin · Left ...".
            let name = i.part.name.rsplit("· ").next().unwrap_or_default();
            let side = if name.starts_with("Left ") {
                1.0
            } else if name.starts_with("Right ") {
                -1.0
            } else {
                return None;
            };
            // Chambers and vessels named after a side may cross the midline.
            let own = [0, 1, 2, 6, 12, 14, 15].contains(&i.part.layer);
            (own && x * side < -0.002).then(|| format!("{}: x = {:.0} mm", i.part.name, x * 1000.0))
        })
        .collect();
    out.say("Named side is the real side", body.detail().count(), wrong);
}

fn orientation(body: &Body, out: &mut Report) {
    let all: Vec<&Item> = body.detail().collect();
    let found: Vec<Option<String>> = all
        .par_iter()
        .map(|i| {
            let t = tri(&i.geometry);
            if t.open_edges() > 0 {
                return None;
            }
            // Every closed piece must enclose a positive volume, except cavities in a solid.
            let volume = t.volume();
            Some(if volume <= 0.0 {
                format!("{} {}: {:.3} ml", i.part.id, i.part.name, volume * 1e6)
            } else {
                String::new()
            })
        })
        .collect();
    let closed = found.iter().flatten().count();
    let bad = found
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
    out.say("Closed parts face outwards", closed, bad);
    let flipped = all
        .par_iter()
        .filter_map(|i| {
            let g = &i.geometry;
            let (mut all, mut wrong) = (0.0, 0.0);
            for t in &g.tris {
                let p = t.map(|v| g.pos[v as usize]);
                let n = t
                    .iter()
                    .fold([0.0; 3], |s, v| add(s, g.normal[*v as usize]));
                let face = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                all += len(face);
                if dot(face, n) < 0.0 {
                    wrong += len(face);
                }
            }
            let share = 100.0 * wrong / all;
            (share > 0.5).then(|| format!("{}: {share:.1}% of the surface", i.part.name))
        })
        .collect();
    out.say("Normals agree with the triangles", all.len(), flipped);
}

fn attachments(body: &Body, out: &mut Report) {
    let bones: Vec<&Item> = body
        .items
        .iter()
        .filter(|i| i.part.layer == 0 && i.part.id.starts_with("ZA-"))
        .collect();
    let trees: Vec<(Bounds, Bvh)> = bones
        .iter()
        .map(|b| (Bounds::of(&b.geometry.pos), tree(&b.geometry)))
        .collect();
    let patches: Vec<&Item> = body.detail().filter(|i| i.part.layer == 14).collect();
    let bad = patches
        .par_iter()
        .filter_map(|i| {
            let near = trees
                .iter()
                .filter(|(b, _)| {
                    (0..3).all(|k| {
                        b.lo[k] < i.part.bounds[1][k] + 0.01 && b.hi[k] > i.part.bounds[0][k] - 0.01
                    })
                })
                .flat_map(|(_, t)| {
                    i.geometry
                        .pos
                        .iter()
                        .step_by(5)
                        .filter_map(|p| t.closest(*p, 0.01))
                        .map(|h| h.distance)
                })
                .fold(0.01, f64::min);
            (near > 0.0012).then(|| format!("{}: {:.1} mm", i.part.name, near * 1000.0))
        })
        .collect();
    out.say(
        "Attachment patches lie on bone (1.2 mm)",
        patches.len(),
        bad,
    );
}

/// Pairs a textbook shows in contact: (layer, part), (layer, part), limit in mm. No source models
/// the fibrous rings between the leaflets and the atria.
type Place = (usize, &'static str);
const TOUCH: &[(Place, Place, f64)] = &[
    ((1, "Right calcaneal tendon"), (0, "Right calcaneus"), 1.0),
    ((1, "Right patellar tendon"), (0, "Right patella"), 1.0),
    ((1, "Right patellar tendon"), (0, "Right tibia"), 1.0),
    (
        (1, "Right patellar tendon"),
        (1, "Right quadriceps tendon"),
        0.5,
    ),
    (
        (1, "Right quadriceps tendon"),
        (1, "Right rectus femoris muscle"),
        0.5,
    ),
    ((1, "Right semitendinosus muscle"), (0, "Right tibia"), 2.0),
    (
        (1, "Right long head of biceps femoris"),
        (0, "Right fibula"),
        2.0,
    ),
    (
        (1, "Right long head of biceps brachii"),
        (0, "Right scapula"),
        2.0,
    ),
    ((1, "Right brachialis muscle"), (0, "Right ulna"), 2.0),
    (
        (1, "Right tibialis anterior muscle"),
        (0, "Right medial cuneiform bone"),
        2.0,
    ),
    (
        (2, "Right anterior cruciate ligament"),
        (0, "Right femur"),
        1.0,
    ),
    (
        (2, "Right anterior cruciate ligament"),
        (0, "Right tibia"),
        1.0,
    ),
    (
        (2, "Right posterior cruciate ligament"),
        (0, "Right femur"),
        1.0,
    ),
    (
        (2, "Right posterior cruciate ligament"),
        (0, "Right tibia"),
        1.0,
    ),
    ((2, "Right medial meniscus"), (0, "Right tibia"), 1.0),
    (
        (1, "Right superior fibular retinaculum"),
        (0, "Right fibula"),
        0.5,
    ),
    (
        (1, "Right superior fibular retinaculum"),
        (0, "Right calcaneus"),
        0.5,
    ),
    (
        (1, "Right inferior fibular retinaculum"),
        (0, "Right calcaneus"),
        0.5,
    ),
    (
        (1, "Right inferior extensor retinaculum of ankle"),
        (0, "Right calcaneus"),
        2.0,
    ),
    (
        (1, "Right articularis genus muscle"),
        (0, "Right femur"),
        0.5,
    ),
    (
        (1, "Right palmar interossei muscles"),
        (0, "Right second metacarpal bone"),
        1.0,
    ),
    (
        (1, "Right palmar interossei muscles"),
        (0, "Right proximal phalanx of fifth finger of hand"),
        1.0,
    ),
    (
        (1, "Left palmar interossei muscles"),
        (0, "Left proximal phalanx of second finger of hand"),
        1.0,
    ),
    (
        (1, "Right first lumbrical muscle of foot"),
        (1, "Right flexor digitorum longus"),
        3.0,
    ),
    (
        (3, "Right short posterior ciliary arteries"),
        (12, "Right sclera"),
        0.5,
    ),
    (
        (3, "Left long posterior ciliary arteries"),
        (12, "Left sclera"),
        0.5,
    ),
    ((12, "Right zonular fibres"), (6, "Right lens"), 1.0),
    ((12, "Left zonular fibres"), (6, "Left lens"), 1.0),
    (
        (7, "Right vocal fold"),
        (1, "Right external part of thyro-arytenoid muscle"),
        3.0,
    ),
    ((2, "Right lateral meniscus"), (0, "Right femur"), 1.0),
    (
        (5, "Anterior leaflet of left atrioventricular valve"),
        (5, "Left atrium"),
        3.0,
    ),
    (
        (5, "Posterior leaflet of left atrioventricular valve"),
        (5, "Left atrium"),
        3.0,
    ),
    (
        (5, "Anterior leaflet of right atrioventricular valve"),
        (5, "Right atrium"),
        3.0,
    ),
    (
        (5, "Septal leaflet of right atrioventricular valve"),
        (5, "Right atrium"),
        3.0,
    ),
    (
        (5, "Inferior leaflet of right atrioventricular valve"),
        (5, "Right atrium"),
        3.0,
    ),
    (
        (5, "Posterior leaflet of left atrioventricular valve"),
        (5, "Inferior papillary muscle of left ventricle"),
        0.5,
    ),
    (
        (5, "Inferior papillary muscle of left ventricle"),
        (5, "Left ventricle"),
        0.5,
    ),
    (
        (5, "Anterior papillary muscle of right ventricle"),
        (5, "Right ventricle"),
        0.5,
    ),
    ((3, "Pulmonary trunk"), (5, "Right ventricle"), 0.5),
    (
        (3, "Pulmonary trunk"),
        (3, "Bifurcation of pulmonary trunk"),
        0.5,
    ),
    ((3, "Ascending aorta"), (5, "Left ventricle"), 2.0),
    ((3, "Ascending aorta"), (3, "Aortic arch"), 0.5),
    ((3, "Right coronary artery"), (3, "Ascending aorta"), 1.5),
    ((3, "Left coronary artery"), (3, "Ascending aorta"), 1.5),
    ((4, "Superior vena cava"), (5, "Right atrium"), 1.0),
    ((8, "Caecum"), (8, "Ascending colon"), 0.5),
    ((8, "Descending colon"), (8, "Sigmoid colon"), 0.5),
    ((8, "Sigmoid colon"), (8, "Rectum"), 3.0),
    ((8, "Rectum"), (8, "Anal canal"), 0.5),
    ((8, "Jejunum"), (8, "Ileum"), 0.5),
];

fn contacts(body: &Body, out: &mut Report) -> Result<()> {
    let mut bad = vec![];
    for ((la, a), (lb, b), limit) in TOUCH {
        let gap = apart(&body.named(*la, a)?.geometry, &body.named(*lb, b)?.geometry);
        if gap > *limit {
            bad.push(format!("{a} to {b}: {gap:.2} mm (limit {limit})"));
        }
    }
    out.say("Tendons, joints, valves and bowel meet", TOUCH.len(), bad);
    Ok(())
}

/// No vessel or nerve may float: each must come near another part of the same tree.
fn continuity(body: &Body, out: &mut Report) {
    for (title, layers) in [
        ("Arteries connect (1.5 mm)", &[3usize, 5][..]),
        ("Veins connect (1.5 mm)", &[4, 5]),
        ("Nerves connect (2 mm)", &[15, 6]),
    ] {
        let own: Vec<&Item> = body
            .detail()
            .filter(|i| layers.contains(&i.part.layer))
            .collect();
        let trees: Vec<Bvh> = own.par_iter().map(|i| tree(&i.geometry)).collect();
        let trees = &trees;
        let limit = if layers[0] == 15 { 0.002 } else { 0.0015 };
        let bad: Vec<String> = own
            .par_iter()
            .enumerate()
            .filter(|(_, i)| i.part.layer == layers[0])
            .filter_map(|(k, i)| {
                let near = own
                    .iter()
                    .enumerate()
                    .filter(|(j, o)| {
                        *j != k
                            && (0..3).all(|a| {
                                o.part.bounds[0][a] < i.part.bounds[1][a] + 0.02
                                    && o.part.bounds[1][a] > i.part.bounds[0][a] - 0.02
                            })
                    })
                    .flat_map(|(j, _)| {
                        i.geometry
                            .pos
                            .iter()
                            .step_by(3)
                            .filter_map(move |p| trees[j].closest(*p, 0.02))
                            .map(|h| h.distance)
                    })
                    .fold(0.02, f64::min);
                (near > limit).then(|| format!("{}: {:.1} mm", i.part.name, near * 1000.0))
            })
            .collect();
        let count = own.iter().filter(|i| i.part.layer == layers[0]).count();
        out.say(title, count, bad);
    }
}

fn inside(body: &Body, out: &mut Report) -> Result<()> {
    let find = |id: &str| body.items.iter().find(|i| i.part.id == id);
    let female = tree(&find("ZA-X-21-0").ok_or("no female skin")?.geometry);
    // Without the bones: the published pelvis is wider than this body.
    let bone = |n: &str| n.ends_with("hip bone") || n == "Sacrum" || n == "Coccyx";
    let pelvis: Vec<&Item> = (body.items.iter())
        .filter(|i| i.part.id.starts_with("ZA-X-18-") && !bone(&i.part.name))
        .collect();
    enclosed(
        &female,
        &pelvis,
        "Female pelvic organs lie inside the female skin (2 mm)",
        out,
    );
    let deep: Vec<&Item> = body
        .detail()
        .filter(|i| [0, 3, 5, 6, 7, 8, 10].contains(&i.part.layer))
        .collect();
    enclosed(
        &body.skin,
        &deep,
        "Bones and organs lie inside the skin (2 mm)",
        out,
    );
    Ok(())
}

fn enclosed(skin: &Bvh, deep: &[&Item], title: &'static str, out: &mut Report) {
    let ways = ways();
    let bad = deep
        .par_iter()
        .filter_map(|i| {
            let p = &i.geometry.pos;
            let step = (p.len() / 80).max(1);
            let (mut out, mut worst, mut count) = (0, 0.0, 0);
            for q in p.iter().step_by(step) {
                count += 1;
                let near = skin.closest(*q, 0.1).map_or(0.1, |h| h.distance);
                // Mouth, nose and eyes are open: some ways lead out from inside as well.
                let free = |d: &&V3| skin.ray(*q, **d, 3.0).is_none();
                if near > 0.002 && ways.iter().filter(free).count() >= 5 {
                    out += 1;
                    worst = f64::max(worst, near);
                }
            }
            (out * 20 > count).then(|| {
                format!(
                    "{} ({}): {}% outside, up to {:.1} mm",
                    i.part.name,
                    i.part.region.as_deref().unwrap_or("body"),
                    100 * out / count,
                    worst * 1000.0
                )
            })
        })
        .collect();
    out.say(title, deep.len(), bad);
}

/// Known sizes of this body, in mm.
fn sizes(body: &Body, out: &mut Report) -> Result<()> {
    let height = |p: &Part| (p.bounds[1][1] - p.bounds[0][1]) * 1000.0;
    let stature = body.stature * 1000.0;
    let mut bad = vec![];
    let femur = height(&body.named(0, "Left femur")?.part);
    let tibia = height(&body.named(0, "Left tibia")?.part);
    for (name, value, low, high) in [
        ("Stature", stature, 1700.0, 1740.0),
        ("Femur", femur, 445.0, 462.0),
        ("Tibia", tibia, 348.0, 366.0),
        // Femur length is about 26 to 27% of stature.
        (
            "Femur in percent of stature",
            femur / stature * 100.0,
            25.5,
            27.5,
        ),
    ] {
        println!("  {name}: {value:.1}");
        if value < low || value > high {
            bad.push(format!("{name}: {value:.1}, expected {low} to {high}"));
        }
    }
    out.say("Known sizes", 4, bad);
    Ok(())
}

pub fn run(web: &Path) -> Result<()> {
    let body = Body::open(web)?;
    let mut out = Report { failures: vec![] };
    sizes(&body, &mut out)?;
    sides(&body, &mut out);
    orientation(&body, &mut out);
    contacts(&body, &mut out)?;
    attachments(&body, &mut out);
    continuity(&body, &mut out);
    inside(&body, &mut out)?;
    if out.failures.is_empty() {
        println!("all checks passed");
        Ok(())
    } else {
        Err(out.failures.join("; ").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outer_side_of_a_shell() {
        // Two boxes, one in the other, the inner one facing its own cavity.
        let mut shell = Tri::default();
        for (half, inward) in [(1.0, false), (0.9, true)] {
            let base = shell.pos.len() as u32;
            shell.pos.extend((0..8).map(|i| {
                [i & 1, i >> 1 & 1, i >> 2].map(|k: i32| if k == 1 { half } else { -half })
            }));
            for [a, b, c, d] in [
                [0, 4, 6, 2],
                [1, 3, 7, 5],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 2, 3, 1],
                [4, 5, 7, 6],
            ] {
                for t in [[a, b, c], [a, c, d]] {
                    let t: [u32; 3] = t.map(|v| v + base);
                    shell.tris.push(if inward { [t[0], t[2], t[1]] } else { t });
                    shell.tag.push(0);
                }
            }
        }
        let t = outer(&shell);
        assert_eq!(t.tris.len(), 12);
        assert!((t.volume() - 8.0).abs() < 1e-9);
        let tree = Bvh::new(&shell.pos, &shell.tris);
        let free = |p: V3| {
            ways()
                .iter()
                .filter(|d| tree.ray(p, **d, 9.0).is_none())
                .count()
        };
        assert_eq!(free([0.1, 0.2, 0.3]), 0);
        assert!(free([0.1, 1.01, 0.3]) > 5);
    }
}
