// Generate one appearance byte per global picking ID. The worker does not
// need a separate catalogue fetch or a copy of the translated atlas metadata.
use std::{env, fs, path::PathBuf};

fn main() {
    let catalogue: serde_json::Value = serde_json::from_str(oculum_mesh::CATALOG).unwrap();
    let mut layers = vec![0u8];
    for part in catalogue["parts"].as_array().unwrap() {
        let name = part["name"].as_str().unwrap();
        let layer = part["layer"].as_u64().unwrap() as u8;
        // 32: only in the male body, 64: only in the female one.
        let sex = match part["sex"].as_str() {
            Some("male") => 32,
            Some(_) => 64,
            None => 0,
        };
        let kind = match layer {
            14 if !name.eq_ignore_ascii_case("skin") => 0,
            8 if name.to_ascii_lowercase().contains("liver") => 16,
            8 if name.to_ascii_lowercase().contains("stomach") => 17,
            9 if name.to_ascii_lowercase().contains("pelvis") => 0,
            5 if name.to_ascii_lowercase().contains("cavity") => 0,
            // Of the female pelvis only the urinary organs are in the first view.
            18 => 9,
            _ => layer,
        };
        layers.push(if kind == 0 { 0 } else { kind | sex });
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("layers.bin"), layers).unwrap();
}
