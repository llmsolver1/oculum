//! Slow intermediate fields, kept on disk between runs. Bump the name when the recipe changes.
use crate::field::Field;
use oculum_scene::math::v3;
use std::{fs, path::PathBuf};

fn dir() -> PathBuf {
    let d = std::env::var_os("OCULUM_BAKE_CACHE").map_or_else(|| std::env::temp_dir().join("oculum-bake"), PathBuf::from);
    fs::create_dir_all(&d).expect("cache folder");
    d
}
pub fn field(name: &str, make: impl FnOnce() -> Field) -> Field {
    let path = dir().join(format!("{name}.field"));
    if let Some(f) = fs::read(&path).ok().and_then(|b| {
        let u = |i: usize| b.get(i * 4..i * 4 + 4).map(|v| f32::from_le_bytes(v.try_into().unwrap()));
        let n = [u(0)? as usize, u(1)? as usize, u(2)? as usize];
        let d: Vec<f32> = b.get(28..)?.chunks_exact(4).map(|v| f32::from_le_bytes(v.try_into().unwrap())).collect();
        (d.len() == n[0] * n[1] * n[2]).then_some(Field { n, origin: v3(u(3)?, u(4)?, u(5)?), h: u(6)?, d })
    }) {
        return f;
    }
    let t = std::time::Instant::now();
    let f = make();
    let head = [f.n[0] as f32, f.n[1] as f32, f.n[2] as f32, f.origin.x, f.origin.y, f.origin.z, f.h];
    let bytes: Vec<u8> = head.iter().chain(&f.d).flat_map(|v| v.to_le_bytes()).collect();
    fs::write(&path, bytes).expect("write cache");
    println!("  made {name} in {:.1} s", t.elapsed().as_secs_f32());
    f
}
