//! Square, registered photographs in a guide. Compressed bytes use the same
//! offline cache as models. Only the current guide warms decoded photographs.
use super::{ElementShader, Ladder, ShaderSpec, ShaderUniforms, Tx};
use rune::Pixels;
use std::cell::{Cell, RefCell};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

pub(super) fn path(pack: &str, name: &str) -> Option<String> {
    let valid = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    };
    (valid(pack) && valid(name)).then(|| format!("packs/{pack}/plates/{name}.jpg"))
}

fn decode(bytes: &[u8]) -> Option<Pixels> {
    if bytes.len() > 4_194_304 {
        return None;
    }
    let options = DecoderOptions::default()
        .set_max_width(2048)
        .set_max_height(2048)
        .set_strict_mode(true)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().ok()?;
    let (w, h) = decoder.dimensions()?;
    if w != h || w == 0 || decoder.output_buffer_size()? != 4 * w * h {
        return None;
    }
    let rgba = decoder.decode().ok()?;
    let image = Pixels::new();
    image.set(w as u32, h as u32, rgba);
    Some(image)
}

enum State {
    #[cfg(target_arch = "wasm32")]
    Loading,
    Ready(Pixels),
    Failed,
}
thread_local! {
    static IMAGES: RefCell<std::collections::BTreeMap<&'static str,State>> = RefCell::default();
    static DIRTY: Cell<bool> = const {Cell::new(false)};
    static SPEC: ShaderSpec = ShaderSpec::new(concat!(include_str!("../legibility.wgsl"),"\n",include_str!("photo.wgsl")));
}

#[cfg(target_arch = "wasm32")]
fn load(url: &'static str) {
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    IMAGES.with_borrow_mut(|m| m.insert(url, State::Loading));
    spawn_local(async move {
        let mut result = State::Failed;
        for attempt in 0..3 {
            let src = if attempt == 0 {
                url.to_string()
            } else {
                format!("{url}?attempt={attempt}")
            };
            let Some(response) = crate::web::asset_response(&src, 20000).await else {
                continue;
            };
            if response.status() != 200 {
                continue;
            }
            let Ok(body) = response.array_buffer() else {
                continue;
            };
            let Ok(buffer) = JsFuture::from(body).await else {
                continue;
            };
            let bytes = js_sys::Uint8Array::new(&buffer);
            if bytes.length() <= 4_194_304
                && let Some(image) = decode(&bytes.to_vec())
            {
                result = State::Ready(image);
                break;
            }
        }
        IMAGES.with_borrow_mut(|m| m.insert(url, result));
        DIRTY.set(true);
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn load(url: &'static str) {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web")
        .join(url);
    let image = std::fs::read(file)
        .ok()
        .and_then(|b| decode(&b))
        .map_or(State::Failed, State::Ready);
    IMAGES.with_borrow_mut(|m| m.insert(url, image));
}

#[cfg(target_arch = "wasm32")]
pub(in crate::body) fn warm(chain: &'static super::Chain) {
    for path in chain
        .levels
        .iter()
        .filter_map(|l| l.photograph.as_deref())
        .take(2)
    {
        if !IMAGES.with_borrow(|m| m.contains_key(path)) {
            load(path);
        }
    }
}

pub(super) fn advance(_tx: &mut Tx) -> bool {
    #[cfg(target_arch = "wasm32")]
    if IMAGES.with_borrow(|m| m.values().any(|v| matches!(v, State::Loading))) {
        _tx.wake_after(std::time::Duration::from_millis(60));
        return true;
    }
    DIRTY.replace(false)
}

pub(super) fn retry(url: &'static str) {
    IMAGES.with_borrow_mut(|m| m.remove(url));
}

#[derive(Clone, Copy)]
pub(in crate::body) struct View {
    pub side: f32,
    pub origin: [f32; 2],
}

impl View {
    pub fn new(z: &Ladder, [left, top, right, bottom]: [f32; 4]) -> Self {
        let side = (right - left).min(bottom - top).max(1.) * (-z.zoom).exp();
        let origin = [
            (left + right) * 0.5 - side * (0.5 + z.yaw.clamp(-0.45, 0.45)),
            (top + bottom) * 0.5 - side * (0.5 + z.pitch.clamp(-0.45, 0.45)),
        ];
        Self { side, origin }
    }

    pub fn nearest(self, z: &Ladder, x: f32, y: f32) -> Option<usize> {
        let u = (x - self.origin[0]) / self.side;
        let v = (y - self.origin[1]) / self.side;
        z.current()
            .parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let [px, py, r] = p.landmark?;
                let d = (u - px).hypot(v - py);
                (d <= r.max(21. / self.side)).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub fn shader(
        self,
        z: &Ladder,
        w: f32,
        h: f32,
        area: [f32; 4],
    ) -> Result<Option<ElementShader>, ()> {
        let path = z.current().photograph.as_deref().ok_or(())?;
        if !IMAGES.with_borrow(|m| m.contains_key(path)) {
            load(path);
        }
        let mark = z
            .hover
            .or(z.part)
            .and_then(|i| z.current().parts.get(i))
            .and_then(|p| p.landmark)
            .unwrap_or_default();
        let uniforms = area
            .into_iter()
            .chain([w, h])
            .chain(self.origin)
            .chain([self.side])
            .chain(mark)
            .fold(ShaderUniforms::new(), |u, v| u.f32(v));
        IMAGES.with_borrow(|m| match m.get(path) {
            Some(State::Ready(image)) => Ok(Some(SPEC.with(|spec| {
                ElementShader::new(spec.clone())
                    .texture(image)
                    .uniforms(uniforms)
            }))),
            Some(State::Failed) => Err(()),
            _ => Ok(None),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registered_photos_decode_and_keep_the_same_marker_after_pan_and_zoom() {
        assert!(path("example", "../file").is_none());
        assert!(decode(b"not a photograph").is_none());
        let mut z = Ladder {
            active: true,
            chain: super::super::chain_index("visual-clinic").unwrap(),
            ..Default::default()
        };
        let mut checked = 0;
        for (i, lv) in z
            .chain()
            .levels
            .iter()
            .enumerate()
            .filter(|(_, l)| l.photograph.is_some())
        {
            z.go(i, false);
            for (yaw, pitch, zoom) in [(0., 0., 0.), (0.2, -0.1, -0.65)] {
                (z.yaw, z.pitch, z.zoom) = (yaw, pitch, zoom);
                let view = View::new(&z, [10., 110., 380., 515.]);
                assert!(view.shader(&z, 390., 844., [0.; 4]).unwrap().is_some());
                for (j, p) in lv.parts.iter().enumerate() {
                    let [x, y, _] = p.landmark.unwrap();
                    assert_eq!(
                        view.nearest(
                            &z,
                            view.origin[0] + x * view.side,
                            view.origin[1] + y * view.side
                        ),
                        Some(j)
                    );
                }
            }
            checked += 1;
        }
        assert_eq!(checked, 2);
    }
}
