//! Makes the AVIF pictures of the start page: `avif IN.png OUT.avif QUALITY` (see scripts/start-pictures.ts).
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&a[0]).unwrap())).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    let pixels: Vec<_> = data.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| ravif::RGBA8::new(r, g, b, a)).collect();
    let picture = ravif::Img::new(&pixels[..], info.width as usize, info.height as usize);
    let quality: f32 = a[2].parse().unwrap();
    let file = ravif::Encoder::new().with_quality(quality).with_alpha_quality(quality).with_speed(2).encode_rgba(picture).unwrap().avif_file;
    std::fs::write(&a[1], &file).unwrap();
    println!("{} {} bytes", a[1], file.len());
}
