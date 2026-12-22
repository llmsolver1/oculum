//! PNG output for looking at intermediate results.
use std::{fs::File, io::BufWriter, path::Path};

pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}
impl Rgb {
    pub fn new(w: usize, h: usize) -> Self {
        Rgb { w, h, data: vec![0; w * h * 3] }
    }
    pub fn set(&mut self, x: usize, y: usize, c: [u8; 3]) {
        if x < self.w && y < self.h {
            self.data[(y * self.w + x) * 3..][..3].copy_from_slice(&c);
        }
    }
    pub fn save(&self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        let mut e = png::Encoder::new(BufWriter::new(File::create(path).expect("create image")), self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&self.data).unwrap();
        println!("{}", path.display());
    }
}
