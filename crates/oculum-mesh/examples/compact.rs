//! Writes the form of the home survey that is published:
//!   compact SURVEY.mesh OUT.mesh
use std::{fs, io::Read, io::Write};

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [source, out] = args.as_slice() else {
        eprintln!("usage: compact SURVEY.mesh OUT.mesh");
        std::process::exit(2);
    };
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(source).expect("survey")).read_to_end(&mut data).expect("a gzip file");
    let parts = serde_json::from_str::<serde_json::Value>(oculum_mesh::CATALOG).expect("catalogue")["parts"].as_array().expect("parts").len();
    let small = oculum_mesh::compact::pack(&data, parts).expect("a valid survey");
    let mut file = flate2::GzBuilder::new().mtime(0).write(fs::File::create(out).expect("output"), flate2::Compression::best());
    file.write_all(&small).expect("write");
    file.finish().expect("write");
}
