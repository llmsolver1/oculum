//! Builds the shipped body meshes from the original open datasets.
mod atlas;
mod blend;
mod bp3d;
mod curve;
mod exchange;
mod geom;
mod manifest;
mod poly;
mod render;

use blend::{Blend, Result};
use geom::V3;
use std::path::Path;

const USAGE: &str = "usage:
  oculum-import exchange <Startup.blend> <bp3d.zip> <isa_element_parts.txt> <out folder>
  oculum-import manifest <apps/web>
  oculum-import view <Startup.blend|bp3d.zip> <a|b|c> <x,y,z,half> <yaw,pitch> <out.png>";

/// Render the objects whose name contains one of the terms. Look-up is case sensitive.
fn view(file: &str, terms: &str, at: &str, turn: &str, out: &str) -> Result<()> {
    let nums = |s: &str| -> Result<Vec<f64>> {
        Ok(s.split(',')
            .map(str::parse)
            .collect::<std::result::Result<_, _>>()?)
    };
    let (at, turn) = (nums(at)?, nums(turn)?);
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
    if file.ends_with(".zip") {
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
    let palette: [V3; 6] = [
        [0.80, 0.42, 0.36],
        [0.45, 0.60, 0.78],
        [0.88, 0.72, 0.42],
        [0.55, 0.72, 0.52],
        [0.70, 0.52, 0.72],
        [0.85, 0.80, 0.70],
    ];
    let solids: Vec<_> = found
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
                    palette[i % 6]
                },
            }
        })
        .collect();
    let cam = render::Camera {
        centre: [at[0], at[1], at[2]],
        half: at[3],
        yaw: turn[0],
        pitch: turn[1],
        size: [900, 900],
    };
    render::png(Path::new(out), cam.size, &render::draw(&solids, &cam))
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
        ["manifest", web] => manifest::run(Path::new(web)),
        ["view", file, terms, at, turn, out] => view(file, terms, at, turn, out),
        _ => Err(USAGE.into()),
    }
}
