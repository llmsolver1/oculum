//! Plain `.obj` files in millimetres for the knee and heart guides.
use crate::{atlas::*, blend::Result, bp3d, curve, geom::*, poly::*};
use serde_json::json;
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

const TUBES: curve::Detail = curve::Detail {
    error: 0.000_04,
    min_sides: 8,
    max_sides: 32,
};

const Z_ANATOMY: &str = "Z-Anatomy, CC BY-SA 4.0";
const BODYPARTS3D: &str = "BodyParts3D, (c) The Database Center for Life Science, CC BY 4.0";

const GREAT_VESSELS: &[&str] = &[
    "ascending aorta",
    "arch of aorta",
    "aortic arch",
    "thoracic aorta",
    "descending aorta",
    "vena cava",
    "pulmonary trunk",
    "pulmonary artery",
    "pulmonary vein",
    "brachiocephalic trunk",
    "brachiocephalic vein",
    "left common carotid artery",
    "common carotid artery.l",
    "subclavian artery.l",
    "ligamentum arteriosum",
];

fn system(o: &Object) -> &'static str {
    let has = |s: &str| o.collections.iter().any(|c| c.starts_with(s));
    if o.kind == Kind::Curve && has("7:") {
        "nerve"
    } else if has("5:") {
        // "ven" covers vein, vena and venous arch. One cardiac vein has no readable name.
        let vein = ["ven", "sinus", "vein", "?"];
        let name = o.name.to_lowercase();
        let drains = o.collections.iter().any(|c| c.contains("eins"));
        if o.kind == Kind::Mesh {
            "heart"
        } else if drains || vein.iter().any(|v| name.contains(v)) {
            "vein"
        } else {
            "artery"
        }
    } else if has("1:") {
        "bone"
    } else if has("2:") {
        "attachment"
    } else if has("3:") {
        "joint"
    } else if has("4:") {
        "muscle"
    } else if has("9:") {
        "skin"
    } else if has("7:") {
        "nerve"
    } else {
        "other"
    }
}

fn right_leg(o: &Object, b: &Bounds, kind: &str) -> bool {
    let c = b.centre();
    let upper = o
        .parents
        .iter()
        .chain(&o.collections)
        .any(|p| p.contains("upper limb") || p.contains("Upper limb"));
    // The hip bone reaches about 1.06 m. Hands hang lateral to 0.24 m.
    let there = b.lo[1] < 0.93 && c[1] < 1.06 && c[0] < -0.002 && c[0] > -0.24;
    there && !upper && !o.name.ends_with(".l") && !matches!(kind, "other" | "heart")
}

fn heart(o: &Object) -> bool {
    let name = o.name.to_lowercase();
    o.collections
        .iter()
        .any(|c| c.contains("Cardiovascular system/Heart") || c.contains("Cardiac vessels"))
        || GREAT_VESSELS.iter().any(|v| name.contains(v))
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '.' {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn write_obj(
    path: &Path,
    name: &str,
    credit: &str,
    p: &Poly,
    materials: &[String],
) -> Result<usize> {
    let mut s = format!(
        "# {name}\n# {credit}. Millimetres, X left, Y up, Z front.\no {}\n",
        slug(name)
    );
    for v in &p.pos {
        let v = mul(*v, 1000.0);
        writeln!(s, "v {:.4} {:.4} {:.4}", v[0], v[1], v[2])?;
    }
    for n in p.normals() {
        writeln!(s, "vn {:.4} {:.4} {:.4}", n[0], n[1], n[2])?;
    }
    let mut by_mat: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    for (i, m) in p.mat.iter().enumerate() {
        by_mat.entry(*m).or_default().push(i);
    }
    let mut triangles = 0;
    for (m, faces) in by_mat {
        let label = materials.get(m as usize).map_or("none", String::as_str);
        writeln!(s, "usemtl {}", slug(label))?;
        let part = Poly {
            pos: p.pos.clone(),
            faces: faces.iter().map(|&i| p.faces[i].clone()).collect(),
            ..Default::default()
        };
        for [a, b, c] in part.triangles() {
            let (a, b, c) = (a + 1, b + 1, c + 1);
            writeln!(s, "f {a}//{a} {b}//{b} {c}//{c}")?;
            triangles += 1;
        }
    }
    fs::write(path, s)?;
    Ok(triangles)
}

pub fn run(objects: &[Object], out: &Path) -> Result<()> {
    let mut index = vec![];
    for (folder, wanted) in [("right-leg", true), ("heart", false)] {
        fs::create_dir_all(out.join(folder))?;
        for o in objects {
            let kind = system(o);
            if !wanted && !heart(o) {
                continue;
            }
            let (p, skipped) = o.mesh(Level::Render, TUBES);
            if p.faces.is_empty() || (wanted && !right_leg(o, &Bounds::of(&p.pos), kind)) {
                continue;
            }
            let b = Bounds::of(&p.pos);
            let materials = o.materials();
            let file = format!("{folder}/{kind}--{}.obj", slug(&o.name));
            let triangles = write_obj(&out.join(&file), &o.name, Z_ANATOMY, &p, &materials)?;
            let edges = edge_faces(&p.faces);
            let mm = |v: V3| v.map(|x| (x * 10_000.0).round() / 10.0);
            index.push(json!({
                "file": file,
                "name": o.name,
                "system": kind,
                "source": if o.kind == Kind::Curve { "curve" } else { "mesh" },
                "vertices": p.pos.len(),
                "triangles": triangles,
                "openEdges": edges.values().filter(|f| f.len() == 1).count(),
                "nonManifoldEdges": edges.values().filter(|f| f.len() > 2).count(),
                "boundsMm": [mm(b.lo), mm(b.hi)],
                "materials": materials,
                "skippedModifiers": skipped,
                "parent": o.parents.first(),
                "lines": o.lines().iter().map(|l| l.points.iter()
                    .map(|p| { let q = mm(p.at); [q[0], q[1], q[2], (p.radius * 1e5).round() / 100.0] })
                    .collect::<Vec<_>>()).collect::<Vec<_>>(),
            }));
        }
    }
    fs::write(out.join("index.json"), serde_json::to_vec(&index)?)?;
    let mut tsv = String::from("file\tname\tvertices\ttriangles\topen edges\tskipped\n");
    for r in &index {
        let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
        writeln!(
            tsv,
            "{}\t{}\t{}\t{}\t{}\t{}",
            s("file"),
            s("name"),
            r["vertices"],
            r["triangles"],
            r["openEdges"],
            r["skippedModifiers"]
        )?;
    }
    fs::write(out.join("index.tsv"), tsv)?;
    println!("{} files in {}", index.len(), out.display());
    Ok(())
}

/// Native BodyParts3D parts in the same frame: the two anterior leaflets Z-Anatomy lacks, the
/// only whole-body skin, and bones, muscles and heart for comparison.
pub fn bodyparts(archive: &bp3d::Archive, names: &Path, out: &Path) -> Result<()> {
    let mut concepts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in fs::read_to_string(names)?.lines().skip(1) {
        let w: Vec<&str> = line.split('\t').collect();
        if let [_, name, id] = w[..] {
            concepts.entry(id.into()).or_default().push(name.into());
        }
    }
    let ids: Vec<String> = archive.ids().map(String::from).collect();
    // The most specific concept is the one that covers the fewest parts.
    let mut size: BTreeMap<&str, usize> = BTreeMap::new();
    for n in concepts.values().flatten() {
        *size.entry(n).or_default() += 1;
    }
    let dir = out.join("bodyparts3d");
    fs::create_dir_all(&dir)?;
    let mut index = vec![];
    for id in ids {
        let mut all = concepts.get(&id).cloned().unwrap_or_default();
        all.sort_by_key(|n| (size[n.as_str()], n.len()));
        let has = |s: &str| all.iter().any(|n| n.contains(s));
        let p = archive.mesh(&id)?;
        if p.faces.is_empty() {
            continue;
        }
        let b = Bounds::of(&p.pos);
        let c = b.centre();
        let skin = all.iter().any(|n| n == "skin");
        let leg = b.lo[1] < 0.93 && c[1] < 1.06 && c[0] < -0.002 && c[0] > -0.24;
        let leg =
            leg && (has("bone organ") || has("muscle organ") || has("ligament") || has("tendon"));
        let heart = has("heart")
            || has("coronary")
            || has("cardiac")
            || has("aorta")
            || has("vena cava")
            || has("pulmonary trunk")
            || has("leaflet")
            || has("papillary")
            || has("ventricle") && !has("brain") && !has("neuraxis");
        let heart = heart && c[1] > 1.15 && c[1] < 1.45;
        if !(skin || leg || heart) {
            continue;
        }
        let name = all.first().cloned().unwrap_or_else(|| id.clone());
        let group = if skin {
            "skin"
        } else if heart {
            "heart"
        } else {
            "right-leg"
        };
        let file = format!("bodyparts3d/{group}--{}--{id}.obj", slug(&name));
        let triangles = write_obj(&out.join(&file), &name, BODYPARTS3D, &p, &[])?;
        let edges = edge_faces(&p.faces);
        let mm = |v: V3| v.map(|x| (x * 10_000.0).round() / 10.0);
        index.push(json!({
            "file": file, "id": id, "name": name, "vertices": p.pos.len(), "triangles": triangles,
            "openEdges": edges.values().filter(|f| f.len() == 1).count(),
            "boundsMm": [mm(b.lo), mm(b.hi)],
        }));
    }
    fs::write(dir.join("index.json"), serde_json::to_vec(&index)?)?;
    println!("{} files in {}", index.len(), dir.display());
    Ok(())
}
