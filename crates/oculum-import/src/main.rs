//! Builds the shipped body meshes from the original open datasets.
mod atlas;
mod blend;
mod bp3d;
mod bvh;
mod check;
mod compare;
mod curve;
mod exchange;
mod female;
mod fetch;
mod fibres;
mod field;
mod geom;
mod heart;
mod hra;
mod landmarks;
mod manifest;
mod pack;
mod pictures;
mod poly;
mod recipe;
mod regions;
mod render;
mod scans;
mod shipped;
mod skin;
mod sources;
mod survey;
mod tri;
mod tubes;
mod voxels;
mod zip;

use blend::{Blend, Result};
use geom::{V3, lerp};
use std::path::Path;

const USAGE: &str = "usage:
  oculum-import exchange <Startup.blend> <bp3d.zip> <isa_element_parts.txt> <out folder>
  oculum-import compare <Startup.blend> <anatomy folder> <out.tsv>
  oculum-import build <Startup.blend> <bp3d.zip> <hra-female.glb> <apps/web> <report.tsv>
  oculum-import try <Startup.blend> <bp3d.zip> <hra-female.glb> <id,id,...> [<x,y,z,half> <yaw,pitch> <out.png>]
  oculum-import tubes <Startup.blend> <bp3d.zip> <hra-female.glb> <apps/web> <out folder>
  oculum-import check <apps/web>
  oculum-import survey <apps/web>
  oculum-import middle <apps/web>
  oculum-import levels <apps/web> <layer> <survey.mesh> <middle.mesh> <x,y,z,half> <yaw,pitch> <out.png>
  oculum-import voxels <apps/web>
  oculum-import landmarks <apps/web> <anchors.rs>
  oculum-import sources <apps/web>
  oculum-import manifest <apps/web>
  oculum-import sections <downloads> <apps/web>
  oculum-import archive <downloads> <apps/web> <sources.rs>
  oculum-import volumes <downloads> <apps/web> <points.rs>
  oculum-import mr-eye <downloads> <apps/web>
  oculum-import regions <hra-regions folder> <bp3d.zip> <apps/web>
  oculum-import view <Startup.blend|bp3d.zip|apps/web|survey.mesh> <a|b|c> <x,y,z,half> <yaw,pitch> <out.png>";

const PALETTE: [V3; 6] = [
    [0.80, 0.42, 0.36],
    [0.45, 0.60, 0.78],
    [0.88, 0.72, 0.42],
    [0.55, 0.72, 0.52],
    [0.70, 0.52, 0.72],
    [0.85, 0.80, 0.70],
];

/// Render the objects whose name contains one of the terms. Look-up is case sensitive.
fn view(file: &str, terms: &str, at: &str, turn: &str, out: &str) -> Result<()> {
    let tubes = curve::Detail {
        error: 0.000_05,
        min_sides: 8,
        max_sides: 24,
    };
    let terms: Vec<&str> = terms.split('|').collect();
    let wanted = |n: &str| {
        terms.iter().any(|t| match t.strip_prefix('=') {
            Some(t) => n == t,
            None => n.contains(t),
        })
    };
    let mut found = vec![];
    let mut packed = vec![];
    // In a packed folder a term can also be `layer:<n>`.
    if file.ends_with(".zip") && ["dermatome", "territory"].contains(&terms[0]) {
        let a = bp3d::Archive::open(Path::new(file))?;
        let skin = recipe::to_tri(&a.mesh("FJ2810")?, |_| 0);
        for (name, t) in skin::Maps::new(&skin)?.all(terms[0])? {
            let faces: Vec<Vec<u32>> = t.tris.iter().map(|t| t.to_vec()).collect();
            let p = poly::Poly {
                smooth: vec![true; faces.len()],
                mat: vec![0; faces.len()],
                faces,
                pos: t.pos,
                ..Default::default()
            };
            found.push((name, String::new(), p));
        }
    } else if file.ends_with(".mesh") {
        let mut drawn = vec![];
        for (id, g) in survey::read(Path::new(file))? {
            drawn.push(render::Solid {
                pos: g.pos,
                normal: g.normal,
                tris: g.tris,
                colour: PALETTE[id as usize % 6],
            });
        }
        return draw(drawn, at, turn, out);
    } else if Path::new(file).is_dir() {
        for i in survey::parts(Path::new(file), true)? {
            let layer = format!("layer:{}", i.layer);
            // The base copies and the extra views repeat structures: the first only by id,
            // the others by layer or id.
            let own = i.part.id.starts_with("ZA-");
            if own && terms.contains(&layer.as_str())
                || own && !i.part.id.starts_with("ZA-X") && wanted(&i.part.name)
                || wanted(&i.part.id)
            {
                packed.push((i.part, i.geometry));
            }
        }
    } else if file.ends_with(".zip") {
        let a = bp3d::Archive::open(Path::new(file))?;
        for id in a.ids().filter(|i| wanted(i)) {
            found.push((id.to_string(), String::new(), a.mesh(id)?));
        }
    } else {
        let f = Blend::open(Path::new(file))?;
        for o in atlas::objects(&f).iter().filter(|o| wanted(&o.name)) {
            let kind = o.collections.first().cloned().unwrap_or_default();
            found.push((o.name.clone(), kind, o.mesh(atlas::Level::Render, tubes).0));
        }
    }
    let mut solids: Vec<_> = found
        .iter()
        .enumerate()
        .map(|(i, (name, kind, p))| {
            println!("{name}: {} triangles", p.triangles().len());
            let bone = kind.starts_with("1:");
            render::Solid {
                pos: p.pos.clone(),
                normal: p.normals(),
                tris: p.triangles(),
                colour: if bone {
                    [0.90, 0.86, 0.76]
                } else {
                    PALETTE[i % 6]
                },
            }
        })
        .collect();
    solids.extend(self::solids(packed));
    draw(solids, at, turn, out)
}

/// The parts of a layer from two files with their own tables and from the full models, side by side.
fn levels(web: &Path, layer: usize, files: [&str; 2], at: &str, turn: &str, out: &str) -> Result<()> {
    let own: Vec<_> = survey::parts(web, false)?.into_iter().filter(|i| i.layer == layer).collect();
    let mut sets = vec![];
    for file in files {
        let own: Vec<_> = survey::read(Path::new(file))?
            .into_iter()
            .filter_map(|(id, g)| own.iter().find(|i| i.id == id).map(|i| (i.part.clone(), shipped::Geometry { tendon: vec![0.0; g.pos.len()], ..g })))
            .collect();
        sets.push(own);
    }
    sets.push(own.into_iter().map(|i| (i.part, i.geometry)).collect());
    for (k, set) in sets.into_iter().enumerate() {
        draw(solids(set), at, turn, &out.replace(".png", &format!("-{k}.png")))?;
    }
    Ok(())
}

fn solids(packed: Vec<(shipped::Part, shipped::Geometry)>) -> Vec<render::Solid> {
    let mut solids = vec![];
    const LAYERS: [V3; 16] = [
        [0.90, 0.86, 0.76],
        [0.72, 0.30, 0.26],
        [0.80, 0.82, 0.80],
        [0.80, 0.22, 0.18],
        [0.30, 0.42, 0.72],
        [0.74, 0.36, 0.32],
        [0.88, 0.76, 0.66],
        [0.84, 0.62, 0.62],
        [0.82, 0.58, 0.46],
        [0.70, 0.45, 0.40],
        [0.80, 0.66, 0.42],
        [0.52, 0.70, 0.46],
        [0.80, 0.80, 0.84],
        [0.78, 0.55, 0.55],
        [0.30, 0.62, 0.70],
        [0.88, 0.78, 0.36],
    ];
    for (i, (part, g)) in packed.into_iter().enumerate() {
        let tendon: f32 = g.tendon.iter().sum::<f32>() / g.tendon.len().max(1) as f32;
        let pale = lerp(
            *LAYERS.get(part.layer).unwrap_or(&PALETTE[i % 6]),
            [0.90, 0.86, 0.80],
            f64::from(tendon),
        );
        solids.push(render::Solid {
            pos: g.pos,
            normal: g.normal,
            tris: g.tris,
            colour: pale,
        });
    }
    solids
}

fn numbers(s: &str) -> Result<Vec<f64>> {
    Ok(s.split(',')
        .map(str::parse)
        .collect::<std::result::Result<_, _>>()?)
}

fn draw(solids: Vec<render::Solid>, at: &str, turn: &str, out: &str) -> Result<()> {
    let (at, turn) = (numbers(at)?, numbers(turn)?);
    println!(
        "{} parts, {} triangles",
        solids.len(),
        solids.iter().map(|s| s.tris.len()).sum::<usize>()
    );
    let cam = render::Camera {
        centre: [at[0], at[1], at[2]],
        half: at[3],
        yaw: turn[0],
        pitch: turn[1],
        size: [900, 900],
    };
    render::png(Path::new(out), cam.size, &render::draw(&solids, &cam))
}

fn sources<'a>(blend: &'a str, bp3d: &'a str, hra: &'a str) -> pack::Sources<'a> {
    pack::Sources {
        blend: Path::new(blend),
        bp3d: Path::new(bp3d),
        hra: Path::new(hra),
    }
}

fn table() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data/parts.tsv")
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["exchange", file, zip, names, out] => {
            let file = Blend::open(Path::new(file))?;
            exchange::run(&atlas::objects(&file), Path::new(out))?;
            let zip = bp3d::Archive::open(Path::new(zip))?;
            exchange::bodyparts(&zip, Path::new(names), Path::new(out))
        }
        ["compare", file, base, out] => {
            let file = Blend::open(Path::new(file))?;
            compare::run(&atlas::objects(&file), Path::new(base), Path::new(out))
        }
        ["build", blend, bp3d, hra, web, report] => {
            let web = Path::new(web);
            pack::run(&sources(blend, bp3d, hra), &table(), web, Path::new(report))?;
            survey::run(web)?;
            survey::middle(web)?;
            manifest::run(web)
        }
        ["middle", web] => {
            survey::middle(Path::new(web))?;
            manifest::run(Path::new(web))
        }
        ["levels", web, layer, coarse, middle, at, turn, out] => levels(Path::new(web), layer.parse()?, [coarse, middle], at, turn, out),
        ["try", blend, bp3d, hra, ids, ref picture @ ..] => {
            let from = sources(blend, bp3d, hra);
            let parts = pack::try_parts(&from, &table(), &ids.split(',').collect::<Vec<_>>())?;
            match picture {
                [at, turn, out] => draw(solids(parts), at, turn, out),
                _ => Ok(()),
            }
        }
        ["tubes", blend, bp3d, hra, web, out] => {
            tubes::run(&sources(blend, bp3d, hra), &table(), Path::new(web), Path::new(out))
        }
        ["check", web] => check::run(Path::new(web)),
        ["survey", web] => {
            survey::run(Path::new(web))?;
            survey::middle(Path::new(web))?;
            manifest::run(Path::new(web))
        }
        ["voxels", web] => voxels::run(Path::new(web)),
        ["landmarks", web, table] => landmarks::run(Path::new(web), Path::new(table)),
        ["sources", web] => sources::run(Path::new(web), &table()),
        ["manifest", web] => manifest::run(Path::new(web)),
        ["sections", from, web] => pictures::sections(Path::new(from), Path::new(web)),
        ["archive", from, web, code] => {
            pictures::archive(Path::new(from), Path::new(web), Path::new(code))
        }
        ["volumes", from, web, code] => {
            scans::volumes(Path::new(from), Path::new(web), Path::new(code))
        }
        ["mr-eye", from, web] => scans::eye(Path::new(from), Path::new(web)),
        ["regions", hra, bp3d, web] => {
            regions::run(Path::new(hra), Path::new(bp3d), Path::new(web))?;
            manifest::run(Path::new(web))
        }
        ["view", file, terms, at, turn, out] => view(file, terms, at, turn, out),
        _ => Err(USAGE.into()),
    }
}
