//! The `.osc` scene file: a JSON header followed by packed vertices and indices.
//!
//! ```text
//! "OSC2" | u32 header length | header JSON | u32 length of the indices | indices | vertices
//! ```
//! Files are shipped gzip-compressed; this module works on the inflated bytes. `codec` describes
//! how vertices and indices are stored.
use crate::codec;
use crate::math::{Quat, V3, oct_decode, oct_encode, v3};
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 4] = b"OSC2";
pub const VERTEX_BYTES: usize = 28;
pub const MAX_JOINTS: usize = 64;

/// How a surface looks. Values are linear, not display-encoded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub key: String,
    /// Chooses the procedural detail in the shader.
    pub surface: Surface,
    pub albedo: [f32; 3],
    /// Second colour for the procedural pattern (fibre gaps, lobule borders, marrow).
    pub accent: [f32; 3],
    pub roughness: f32,
    #[serde(default)]
    pub metal: f32,
    /// Thin clear film of fluid, 0 dry to 1 wet.
    #[serde(default)]
    pub wet: f32,
    /// Mean light diffusion distance in mm per colour channel; 0 is opaque.
    #[serde(default)]
    pub scatter: [f32; 3],
    /// Height of the procedural relief in mm.
    #[serde(default)]
    pub relief: f32,
    /// Size of the main procedural feature in mm.
    #[serde(default = "one")]
    pub feature: f32,
}
fn one() -> f32 {
    1.
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u32)]
pub enum Surface {
    Plain = 0,
    /// Periosteum-covered cortex: fine pores and faint long streaks.
    CorticalBone = 1,
    /// Sawn bone: trabecular net with a dense cortical rim (`wear` is the rim).
    CancellousBone = 2,
    Cartilage = 3,
    /// Fibre bundles along the tangent, with pale septa. `wear` is the share of white tendon sheet.
    Muscle = 4,
    /// Tendon, ligament, retinaculum: glossy crimped fibres along the tangent.
    Tendon = 5,
    /// Rounded lobules with thin septa.
    Fat = 6,
    Skin = 7,
    Vessel = 8,
    Nerve = 9,
    /// Capsule, synovium, periosteum.
    Membrane = 10,
    Meniscus = 11,
    PolishedMetal = 12,
    /// Bead-blasted or brushed instrument steel, brushed along the tangent.
    BrushedMetal = 13,
    Polymer = 14,
    Cement = 15,
    /// Woven surgical textile.
    Cloth = 16,
    /// Flat luminous guide line. Not lit.
    Overlay = 17,
    /// A body of moving blood. Its pattern travels along the tangent by `Frame::flow`; `accent` is
    /// the bright edge, `wear` foam and jet streaks.
    Blood = 18,
    /// Cut heart wall: short strokes along the tangent.
    HeartMuscle = 19,
    /// Heart valve leaflet; `wear` is the firm band at its ring.
    Leaflet = 20,
    /// Clear body fluid: see-through and softly glowing, with lights that travel by `Frame::flow`.
    /// `accent` is the glow.
    Fluid = 21,
}

/// A moving frame. `pivot` is in the rest pose.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u8>,
    #[serde(default)]
    pub pivot: V3,
    /// Directions along which the joint stretches: its x, y and z axes, turned by this.
    #[serde(default, skip_serializing_if = "no_turn")]
    pub axes: Quat,
}
fn no_turn(q: &Quat) -> bool {
    *q == Quat::ID
}

/// One closed surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub key: String,
    pub material: u16,
    /// Rest-pose bounds. Positions are stored as fractions of this box.
    pub min: V3,
    pub max: V3,
    pub first_vertex: u32,
    pub vertices: u32,
    pub first_index: u32,
    pub indices: u32,
    /// Where the shape comes from: a source id, or `modelled`.
    pub source: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    /// Rest position in mm.
    pub pos: V3,
    pub normal: V3,
    /// Direction of fibres or brushing.
    pub tangent: V3,
    pub joints: [u8; 4],
    /// Sum to 1.
    pub weights: [f32; 4],
    /// Ambient visibility, 1 open to 0 closed.
    pub open: f32,
    /// Tissue thickness behind the surface, as a fraction of 20 mm.
    pub thick: f32,
    /// Signed curvature: 0.5 flat, 1 sharp ridge, 0 sharp groove.
    pub curve: f32,
    /// Material-specific mask: cartilage loss, cortical rim, blood staining.
    pub wear: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub schema: u32,
    pub key: String,
    pub materials: Vec<Material>,
    pub joints: Vec<Joint>,
    pub parts: Vec<Part>,
    /// Named points and directions in the rest pose (joint centre, cut planes, axes).
    #[serde(default)]
    pub points: Vec<(String, V3)>,
    /// Packed vertices, `VERTEX_BYTES` each.
    #[serde(skip)]
    pub vertices: Vec<u8>,
    #[serde(skip)]
    pub indices: Vec<u32>,
}

fn unorm16(v: f32) -> [u8; 2] {
    ((v.clamp(0., 1.) * 65535.).round() as u16).to_le_bytes()
}
fn unorm8(v: f32) -> u8 {
    (v.clamp(0., 1.) * 255.).round() as u8
}
/// Weights as bytes that sum to exactly 255, so a rigid part never shrinks.
fn pack_weights(w: [f32; 4]) -> [u8; 4] {
    let sum: f32 = w.iter().map(|v| v.max(0.)).sum::<f32>().max(1e-9);
    let mut out = w.map(|v| (v.max(0.) / sum * 255.).round() as i32);
    let largest = (0..4).max_by_key(|&i| out[i]).unwrap();
    out[largest] += 255 - out.iter().sum::<i32>();
    out.map(|v| v.clamp(0, 255) as u8)
}

impl Part {
    /// Where its vertices are among those of the scene.
    pub fn bytes(&self) -> std::ops::Range<usize> {
        let first = self.first_vertex as usize * VERTEX_BYTES;
        first..first + self.vertices as usize * VERTEX_BYTES
    }
    /// `vertices`: the bytes of this part only.
    pub fn vertex(&self, vertices: &[u8], i: u32) -> Vertex {
        let b = &vertices[i as usize * VERTEX_BYTES..][..VERTEX_BYTES];
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let i16_at = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
        let size = self.max - self.min;
        let frac = |o: usize| u16_at(o) as f32 / 65535.;
        Vertex {
            pos: self.min + v3(size.x * frac(0), size.y * frac(2), size.z * frac(4)),
            open: frac(6),
            normal: oct_decode([i16_at(8), i16_at(10)]),
            tangent: oct_decode([i16_at(12), i16_at(14)]),
            joints: [b[16], b[17], b[18], b[19]],
            weights: [b[20], b[21], b[22], b[23]].map(|v| v as f32 / 255.),
            thick: b[24] as f32 / 255.,
            curve: b[25] as f32 / 255.,
            wear: b[26] as f32 / 255.,
        }
    }
}

impl Scene {
    pub fn new(key: &str) -> Self {
        Scene { schema: 1, key: key.into(), ..Default::default() }
    }
    pub fn part(&self, key: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.key == key)
    }
    pub fn joint(&self, key: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.key == key)
    }
    pub fn point(&self, key: &str) -> Option<V3> {
        self.points.iter().find(|(k, _)| k == key).map(|(_, p)| *p)
    }
    /// Adds a closed surface. Indices are local to `vertices`. Triangles and vertices are put in a
    /// new order that is quick to draw and small to store.
    pub fn push(&mut self, key: &str, material: u16, source: &str, vertices: &[Vertex], indices: &[u32]) {
        let (indices, old) = codec::tidy(vertices.len(), indices);
        let vertices: Vec<Vertex> = old.iter().map(|&i| vertices[i as usize]).collect();
        let (mut min, mut max) = (v3(f32::MAX, f32::MAX, f32::MAX), v3(f32::MIN, f32::MIN, f32::MIN));
        for v in &vertices {
            min = min.min(v.pos);
            max = max.max(v.pos);
        }
        let part = Part {
            key: key.into(),
            material,
            min,
            max,
            first_vertex: (self.vertices.len() / VERTEX_BYTES) as u32,
            vertices: vertices.len() as u32,
            first_index: self.indices.len() as u32,
            indices: indices.len() as u32,
            source: source.into(),
        };
        let size = max - min;
        let unit = |v: f32, lo: f32, size: f32| if size > 0. { (v - lo) / size } else { 0. };
        let start = self.vertices.len();
        for v in &vertices {
            for (p, lo, s) in [(v.pos.x, min.x, size.x), (v.pos.y, min.y, size.y), (v.pos.z, min.z, size.z)] {
                self.vertices.extend(unorm16(unit(p, lo, s)));
            }
            self.vertices.extend(unorm16(v.open));
            for n in [v.normal, v.tangent] {
                self.vertices.extend(oct_encode(n).into_iter().flat_map(i16::to_le_bytes));
            }
            self.vertices.extend(v.joints);
            self.vertices.extend(pack_weights(v.weights));
            self.vertices.extend([unorm8(v.thick), unorm8(v.curve), unorm8(v.wear), 0]);
        }
        codec::round(&part, &mut self.vertices[start..]);
        self.indices.extend(indices);
        self.parts.push(part);
    }
    /// Reads vertex `i` (0-based in the file) of `part` back.
    pub fn vertex(&self, part: &Part, i: u32) -> Vertex {
        part.vertex(&self.vertices[part.bytes()], i)
    }
    pub fn write(&self) -> Vec<u8> {
        let header = serde_json::to_vec(self).expect("scene header is plain data");
        let (indices, vertices) = (codec::encode_indices(&self.parts, &self.indices), codec::encode_vertices(&self.parts, &self.vertices));
        let mut out = Vec::with_capacity(12 + header.len() + indices.len() + vertices.len());
        out.extend(MAGIC);
        out.extend((header.len() as u32).to_le_bytes());
        out.extend(header);
        out.extend((indices.len() as u32).to_le_bytes());
        out.extend(indices);
        out.extend(vertices);
        out
    }
    /// Parses and checks a file. Rejects anything that could index out of range later.
    pub fn read(bytes: &[u8]) -> Result<Scene, String> {
        let take = |from: usize, n: usize| bytes.get(from..from.checked_add(n)?);
        if take(0, 4) != Some(MAGIC.as_slice()) {
            return Err("not a scene file".into());
        }
        let len = u32::from_le_bytes(take(4, 4).ok_or("truncated")?.try_into().unwrap()) as usize;
        let mut scene: Scene =
            serde_json::from_slice(take(8, len).ok_or("truncated header")?).map_err(|e| e.to_string())?;
        if scene.schema != 1 {
            return Err(format!("unsupported schema {}", scene.schema));
        }
        let (mut nv, mut ni) = (0u64, 0u64);
        for p in &scene.parts {
            if u64::from(p.first_vertex) != nv || u64::from(p.first_index) != ni || !p.indices.is_multiple_of(3) {
                return Err(format!("{}: ranges are not contiguous", p.key));
            }
            if p.material as usize >= scene.materials.len() {
                return Err(format!("{}: unknown material", p.key));
            }
            nv += u64::from(p.vertices);
            ni += u64::from(p.indices);
        }
        if nv > u64::from(u32::MAX) {
            return Err("too many vertices".into());
        }
        if scene.joints.is_empty() || scene.joints.len() > MAX_JOINTS {
            return Err(format!("a scene needs 1 to {MAX_JOINTS} joints"));
        }
        for (i, j) in scene.joints.iter().enumerate() {
            if j.parent.is_some_and(|p| p as usize >= i) {
                return Err(format!("{}: a parent must come before its child", j.key));
            }
        }
        let start = 12 + len;
        let size = u32::from_le_bytes(take(8 + len, 4).ok_or("truncated")?.try_into().unwrap()) as usize;
        // Every index takes at least a byte, so a small file cannot ask for a lot of memory.
        let indices = take(start, size).filter(|b| b.len() as u64 >= ni).ok_or("truncated indices")?;
        scene.indices = codec::decode_indices(&scene.parts, indices).ok_or("damaged indices")?;
        scene.vertices = codec::decode_vertices(&scene.parts, &bytes[start + size..]).ok_or("wrong file size")?;
        let joints = scene.joints.len() as u8;
        if scene.vertices.as_chunks::<VERTEX_BYTES>().0.iter().any(|v| v[16..20].iter().any(|&j| j >= joints)) {
            return Err("vertex uses an unknown joint".into());
        }
        Ok(scene)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn tetrahedron() -> Scene {
        let mut s = Scene::new("test");
        s.materials.push(Material {
            key: "bone".into(),
            surface: Surface::CorticalBone,
            albedo: [0.7, 0.6, 0.45],
            accent: [0.5, 0.3, 0.2],
            roughness: 0.5,
            metal: 0.,
            wet: 0.4,
            scatter: [1.2, 0.6, 0.3],
            relief: 0.05,
            feature: 0.8,
        });
        s.joints.push(Joint { key: "root".into(), parent: None, pivot: V3::ZERO, axes: Quat::ID });
        s.joints.push(Joint { key: "tibia".into(), parent: Some(0), pivot: v3(0., 5., 0.), axes: Quat::ID });
        let pts = [v3(10., 10., 10.), v3(-10., -10., 10.), v3(-10., 10., -10.), v3(10., -10., -10.)];
        let vs = pts.map(|p| Vertex {
            pos: p,
            normal: p.unit(),
            tangent: V3::Y,
            joints: [0, 1, 0, 0],
            weights: [0.3, 0.7, 0., 0.],
            open: 0.9,
            thick: 0.2,
            curve: 0.5,
            wear: 0.1,
        });
        s.push("tet", 0, "modelled", &vs, &[0, 1, 2, 0, 3, 1, 0, 2, 3, 1, 3, 2]);
        s
    }
    #[test]
    fn a_scene_round_trips() {
        let s = tetrahedron();
        let back = Scene::read(&s.write()).unwrap();
        assert_eq!(back, s);
        let v = back.vertex(&back.parts[0], 1);
        assert!((v.pos - v3(-10., -10., 10.)).len() < 1e-3);
        assert!((v.weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
    }
    #[test]
    fn damaged_files_are_rejected() {
        let good = tetrahedron().write();
        for cut in [0, 3, 7, 20, good.len() - 1] {
            assert!(Scene::read(&good[..cut]).is_err(), "cut at {cut}");
        }
        // The first index can only be the first vertex.
        let mut wrong_index = good.clone();
        let header = u32::from_le_bytes(good[4..8].try_into().unwrap()) as usize;
        wrong_index[12 + header] = 9;
        assert!(Scene::read(&wrong_index).is_err());
    }
    #[test]
    fn packed_weights_always_sum_to_one() {
        for w in [[1., 0., 0., 0.], [0.333, 0.333, 0.334, 0.], [0.25; 4], [0.1, 0.2, 0.3, 0.4], [0.; 4]] {
            assert_eq!(pack_weights(w).iter().map(|&v| v as u32).sum::<u32>(), 255, "{w:?}");
        }
    }
}
