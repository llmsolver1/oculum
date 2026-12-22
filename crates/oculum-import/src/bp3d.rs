//! BodyParts3D 4.0: the original OBJ archive, read without unpacking it.
use crate::{blend::Result, geom::*, poly::Poly, zip::Zip};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

/// Millimetres, Z up, Y towards the back, to metres in the app's frame. The offset puts the
/// feet on the floor and is the one the shipped atlas uses.
pub const TO_APP_MM: M4 = M4([
    [0.001, 0.0, 0.0, 0.0],
    [0.0, 0.0, -0.001, 0.0],
    [0.0, 0.001, 0.0, 0.0],
    [0.0, 0.078_111_2, -0.1, 1.0],
]);

pub struct Archive {
    zip: Zip,
    /// Part id to its path in the archive.
    paths: BTreeMap<String, String>,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        let zip = Zip::open(path)?;
        let id = |p: &str| Some(p.rsplit('/').next()?.strip_suffix(".obj")?.to_string());
        let paths = zip
            .names()
            .filter_map(|p| Some((id(p)?, p.to_string())))
            .collect();
        Ok(Self { zip, paths })
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.paths.keys().map(String::as_str)
    }

    /// One part in the app's frame. Seams in the source split vertices; weld them.
    pub fn mesh(&self, id: &str) -> Result<Poly> {
        let path = self.paths.get(id).ok_or_else(|| format!("no part {id}"))?;
        let text = self.zip.read(path)?;
        let mut p = Poly::default();
        let (mut weld, mut remap) = (HashMap::new(), vec![]);
        for line in std::str::from_utf8(&text)?.lines() {
            let mut w = line.split_ascii_whitespace();
            match w.next() {
                Some("v") => {
                    let v: Vec<f64> = w
                        .take(3)
                        .map(str::parse)
                        .collect::<std::result::Result<_, _>>()?;
                    let v: V3 = v.try_into().map_err(|_| "short vertex")?;
                    let key = v.map(|x| (x * 1000.0).round() as i64);
                    remap.push(*weld.entry(key).or_insert_with(|| {
                        p.pos.push(v);
                        p.pos.len() as u32 - 1
                    }));
                }
                Some("f") => {
                    let mut f = vec![];
                    for c in w {
                        let i: usize = c.split('/').next().unwrap_or("").parse()?;
                        f.push(*remap.get(i.wrapping_sub(1)).ok_or("bad face index")?);
                    }
                    p.faces.push(f);
                    p.smooth.push(true);
                    p.mat.push(0);
                }
                _ => {}
            }
        }
        p.compact();
        p.transform(&TO_APP_MM);
        Ok(p)
    }
}
