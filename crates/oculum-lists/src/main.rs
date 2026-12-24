//! Makes the small pictures of the lists without a GPU and without the app: one AVIF sheet for each
//! system and body below `apps/web/anatomy/lists`. `lists.json` there, written by a test of the app,
//! says what stands in each picture. The same input gives the same bytes.
//! After a change of a list the app writes `lists.next.json`. It becomes `lists.json` here, when all
//! pictures are drawn, and `made.json` says from which text each sheet was made and what file it is.
//! The app's own test compares both with the files, so a list never stands beside old pictures.
//!     cargo run --release -p oculum-lists [-- PNG_DIR]
use oculum_soft::{
    Job, Pack, Painter, Span,
    sheet::{CELL, COLUMNS, frame, iris, sheets, size},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::Read,
    path::{Path, PathBuf},
};

/// Raise it when the pictures must be made again although no list and no model has changed.
const EDITION: u32 = 1;
/// Pixels drawn for each pixel of a picture, along each side, and pictures averaged.
const FINE: usize = 3;
const SHIFTS: [[f32; 2]; 4] = [[0., 0.], [0.25, -0.375], [-0.375, 0.125], [0.125, 0.375]];

#[derive(Deserialize)]
struct List {
    /// Below `apps/web`.
    path: String,
    female: bool,
    pictures: Vec<Picture>,
}
#[derive(Deserialize)]
struct Picture {
    title: String,
    /// Id and colour of each part.
    parts: Vec<String>,
    /// Corneas through which the iris is seen.
    irises: Vec<String>,
}
#[derive(Deserialize)]
struct Part {
    id: String,
    pack: usize,
    bounds: [[f32; 3]; 2],
}
struct Catalog {
    parts: Vec<Part>,
    by_id: HashMap<String, usize>,
}
impl Catalog {
    fn read() -> Self {
        #[derive(Deserialize)]
        struct Raw {
            parts: Vec<Part>,
        }
        let parts = serde_json::from_str::<Raw>(oculum_mesh::CATALOG).expect("a valid catalogue").parts;
        let by_id = parts.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
        Self { parts, by_id }
    }
    /// The parts of a picture with their colours.
    fn drawn(&self, p: &Picture) -> Vec<(usize, u32)> {
        let one = |s: &String| {
            let (id, color) = s.rsplit_once(' ').expect("id and colour");
            (self.by_id[id], u32::from_str_radix(color, 16).expect("a colour"))
        };
        p.parts.iter().map(one).collect()
    }
}
fn web() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web")
}
fn recipe(name: &str) -> std::io::Result<String> {
    std::fs::read_to_string(web().join("anatomy/lists").join(name))
}
fn lists(recipe: &str) -> Vec<List> {
    serde_json::from_str(recipe).expect("a valid list")
}
fn hex(hash: impl AsRef<[u8]>) -> String {
    hash.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}
/// SHA-256 of everything a sheet depends on: its list, colours, framing and models.
fn inputs(list: &List, catalog: &Catalog) -> String {
    let mut hash = Sha256::new();
    hash.update([EDITION, CELL as u32, COLUMNS as u32, u32::from(list.female)].map(u32::to_le_bytes).concat());
    let mut models = BTreeSet::new();
    for p in &list.pictures {
        hash.update(b"picture");
        for (part, color) in catalog.drawn(p) {
            let part = &catalog.parts[part];
            models.insert(part.pack);
            hash.update(part.id.as_bytes());
            hash.update(color.to_le_bytes());
            hash.update(part.bounds.as_flattened().iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
        }
        p.irises.iter().for_each(|id| hash.update(id.as_bytes()));
    }
    for slot in models {
        for file in oculum_mesh::model(slot).expect("a model").files() {
            hash.update(file.mesh.inflated.expect("a digest"));
        }
    }
    hex(hash.finalize())
}
fn model(slot: usize) -> Pack {
    let m = oculum_mesh::model(slot).expect("a model");
    let unpack = |path: &str| {
        let mut out = vec![];
        flate2::read::GzDecoder::new(&std::fs::read(web().join(path)).expect(path)[..]).read_to_end(&mut out).expect(path);
        out
    };
    let files: Vec<Vec<u8>> = m.files().iter().map(|f| unpack(f.mesh.path)).collect();
    let (mut data, layout) = m.join(&files).expect("a valid model");
    m.rebase(&mut data).expect("valid ids");
    Pack::new(data, layout)
}
/// One picture, `CELL` pixels a side. Colours are averaged by how much each pixel is covered.
fn draw(p: &Picture, female: bool, catalog: &Catalog, models: &BTreeMap<usize, Pack>) -> Vec<u8> {
    let (parts, side) = (catalog.drawn(p), CELL * FINE);
    let (centre, half) = frame(parts.iter().map(|(i, _)| catalog.parts[*i].bounds)).expect("something to frame");
    let stride = catalog.parts.len() + 1;
    let mut colors = vec![0u32; stride * 2];
    for &(i, color) in &parts {
        (colors[i + 1], colors[stride + i + 1]) = (color, 1f32.to_bits());
    }
    let mut view = [0.; 24];
    view[..3].copy_from_slice(&centre);
    // Half height, shape, full detail, bones solid, body.
    (view[3], view[6], view[14], view[15], view[22]) = (half, 1., 1., 1., f32::from(u8::from(female)));
    let irises: Vec<_> = p.irises.iter().map(|id| catalog.by_id[id]).map(|i| (i + 1, iris(catalog.parts[i].bounds))).collect();
    let mut order: Vec<_> = parts.iter().map(|&(i, _)| (catalog.parts[i].pack, i + 1)).collect();
    order.sort_unstable();
    let mut sum = vec![[0u32; 4]; CELL * CELL];
    for (i, shift) in SHIFTS.into_iter().enumerate() {
        let job = Job {
            size: [side; 2],
            view,
            mood: [0.; 4],
            slope: [0.; 3],
            colors: colors.clone(),
            dimmed: vec![],
            vignette: 0.,
            contrast: [0.; 4],
            irises: irises.clone(),
            cutout: true,
            veil: false,
            shift,
            sample: i as u32 + 1,
        };
        let spans = order.iter().flat_map(|&(pack, part)| {
            let draws = models[&pack].layout.draws.iter().filter(move |d| d.0 == part);
            draws.map(move |d| Span { pack, part, indices: d.1.clone() })
        });
        let mut painter = Painter::new(job, spans.collect());
        while painter.step(|slot| models.get(&slot), || false) < 1. {}
        for (at, rgba) in painter.rgba.as_chunks::<4>().0.iter().enumerate() {
            let to = &mut sum[at / side / FINE * CELL + at % side / FINE];
            let cover = u32::from(rgba[3]);
            (0..3).for_each(|k| to[k] += u32::from(rgba[k]) * cover);
            to[3] += cover;
        }
    }
    let of = (FINE * FINE * SHIFTS.len()) as u32;
    let color = |p: [u32; 4], k: usize| (p[k] + p[3] / 2).checked_div(p[3]).unwrap_or(0) as u8;
    sum.into_iter().flat_map(|p| [color(p, 0), color(p, 1), color(p, 2), ((p[3] + of / 2) / of) as u8]).collect()
}
/// All pictures of a list, RGBA.
fn sheet(list: &List, catalog: &Catalog, models: &BTreeMap<usize, Pack>) -> Vec<u8> {
    let [w, h] = size(list.pictures.len());
    let mut sheet = vec![0u8; w * h * 4];
    for (i, p) in list.pictures.iter().enumerate() {
        let picture = draw(p, list.female, catalog, models);
        assert!(picture.as_chunks::<4>().0.iter().any(|p| p[3] > 64), "{}: {} is empty", list.path, p.title);
        for (y, row) in picture.chunks_exact(CELL * 4).enumerate() {
            let at = ((i / COLUMNS * CELL + y) * w + i % COLUMNS * CELL) * 4;
            sheet[at..at + row.len()].copy_from_slice(row);
        }
    }
    sheet
}
fn pack(rgba: &[u8], [w, h]: [usize; 2]) -> Vec<u8> {
    let pixels: Vec<rgb::RGBA8> = rgba.as_chunks::<4>().0.iter().map(|c| rgb::RGBA8::new(c[0], c[1], c[2], c[3])).collect();
    // One thread: their number changes the bytes.
    let encoder = ravif::Encoder::new().with_quality(72.).with_alpha_quality(80.).with_speed(3).with_num_threads(Some(1));
    encoder.encode_rgba(imgref::Img::new(&pixels[..], w, h)).expect("an image").avif_file
}

fn main() {
    let plain = std::env::args().nth(1).map(PathBuf::from);
    let next = recipe("lists.next.json").ok();
    let text = next.clone().unwrap_or_else(|| recipe("lists.json").expect("lists.json: scripts/lists.sh --lists"));
    let texts: BTreeMap<&str, &str> = sheets(&text).collect();
    let (lists, catalog) = (lists(&text), Catalog::read());
    let slots: BTreeSet<usize> = lists.iter().flat_map(|l| &l.pictures).flat_map(|p| catalog.drawn(p)).map(|(i, _)| catalog.parts[i].pack).collect();
    let models: BTreeMap<_, _> = slots.into_iter().map(|slot| (slot, model(slot))).collect();
    let (mut made, mut total) = (BTreeMap::new(), 0);
    for l in &lists {
        let (rgba, wh) = (sheet(l, &catalog, &models), size(l.pictures.len()));
        let file = pack(&rgba, wh);
        std::fs::write(web().join(&l.path), &file).expect("a file");
        if let Some(dir) = &plain {
            std::fs::create_dir_all(dir).expect("a folder");
            let name = Path::new(&l.path).with_extension("png");
            let mut png = png::Encoder::new(std::fs::File::create(dir.join(name.file_name().unwrap())).expect("a file"), wh[0] as u32, wh[1] as u32);
            png.set_color(png::ColorType::Rgba);
            png.write_header().and_then(|mut p| p.write_image_data(&rgba)).expect("an image");
        }
        println!("{:<46} {:>3} pictures {:>7} bytes", l.path, l.pictures.len(), file.len());
        total += file.len();
        made.insert(&l.path, serde_json::json!({ "pictures": l.pictures.len(), "inputs": inputs(l, &catalog), "list": oculum_mesh::digest(texts[&*l.path].as_bytes()), "file": hex(Sha256::digest(&file)) }));
    }
    // Only now that every picture is there.
    let folder = web().join("anatomy/lists");
    if next.is_some() {
        std::fs::rename(folder.join("lists.next.json"), folder.join("lists.json")).expect("a file");
    }
    std::fs::write(folder.join("made.json"), serde_json::to_string_pretty(&made).unwrap() + "\n").expect("a file");
    println!("{} sheets, {total} bytes", lists.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fails when a list has changed, a model in it is another one, or a file is not the one made
    /// for it. Then: `scripts/lists.sh`.
    #[test]
    fn every_list_has_its_current_pictures() {
        let made: serde_json::Value = serde_json::from_slice(&std::fs::read(web().join("anatomy/lists/made.json")).unwrap()).unwrap();
        let (lists, catalog) = (lists(&recipe("lists.json").unwrap()), Catalog::read());
        assert_eq!(made.as_object().unwrap().len(), lists.len(), "a sheet that no list uses");
        let mut total = 0;
        for l in &lists {
            let entry = &made[&l.path];
            assert_eq!(entry["pictures"], l.pictures.len(), "{}: scripts/lists.sh", l.path);
            assert_eq!(entry["inputs"], inputs(l, &catalog), "{}: its list or a model has changed: scripts/lists.sh", l.path);
            let file = std::fs::read(web().join(&l.path)).unwrap();
            assert_eq!(entry["file"], hex(Sha256::digest(&file)), "{}: not the file that was made", l.path);
            assert!(file.len() <= 40_000, "{}: {} bytes", l.path, file.len());
            total += file.len();
        }
        assert!(total <= 600_000, "{total} bytes in all");
    }
    /// The sheet of the smallest list, made again.
    #[test]
    fn the_same_input_gives_the_same_bytes() {
        let (lists, catalog) = (lists(&recipe("lists.json").unwrap()), Catalog::read());
        let l = lists.iter().min_by_key(|l| l.pictures.iter().map(|p| p.parts.len()).sum::<usize>()).unwrap();
        let slots: BTreeSet<usize> = l.pictures.iter().flat_map(|p| catalog.drawn(p)).map(|(i, _)| catalog.parts[i].pack).collect();
        let models = slots.into_iter().map(|slot| (slot, model(slot))).collect();
        let file = pack(&sheet(l, &catalog, &models), size(l.pictures.len()));
        assert!(std::fs::read(web().join(&l.path)).unwrap() == file, "{}", l.path);
    }
}
