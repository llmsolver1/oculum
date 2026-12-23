//! Builds the WGSL modules. No dependencies, so the CI shader check includes this file as is.

/// Sample counts compiled into the shaders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Counts {
    pub shadow: u32,
    pub blockers: u32,
    /// Narrowest shadow edge, in tenths of a shadow map texel.
    pub shadow_soft: u32,
    pub marrow: u32,
    pub ao_slices: u32,
    pub ao_steps: u32,
    pub soft: u32,
    /// The light diffusion pass runs.
    pub scatter: bool,
    /// The pattern of the tissue. Without it only for measuring what it costs.
    pub pattern: bool,
}
impl Counts {
    pub const HIGH: Counts =
        Counts { shadow: 14, blockers: 10, shadow_soft: 12, marrow: 9, ao_slices: 2, ao_steps: 4, soft: 6, scatter: true, pattern: true };
    pub const MEDIUM: Counts =
        Counts { shadow: 10, blockers: 8, shadow_soft: 20, marrow: 6, ao_slices: 1, ao_steps: 4, soft: 4, scatter: true, pattern: true };
    /// For averages of several samples only: each sample is rough, the average is not.
    pub const FILM: Counts =
        Counts { shadow: 5, blockers: 4, shadow_soft: 12, marrow: 7, ao_slices: 1, ao_steps: 3, soft: 5, scatter: true, pattern: true };
    /// Without the diffusion pass: soft light edges are approximated in the surface shader.
    pub const LOW: Counts =
        Counts { shadow: 10, blockers: 9, shadow_soft: 24, marrow: 5, ao_slices: 1, ao_steps: 4, soft: 4, scatter: false, pattern: true };
}
/// Mip level of the studio picture for the roughest surface.
pub const STUDIO_LEVELS: u32 = 5;
/// The same as `script::FLOW_PERIOD`; `job.rs` checks that.
pub const FLOW_PERIOD: f32 = 20.;

const TONE: &str = include_str!("shaders/tone.wgsl");
const SCENE: &str = include_str!("shaders/scene.wgsl");
/// One detail function per `Surface`, by its number.
pub const SURFACES: [(&str, &str); 22] = [
    ("plain", include_str!("shaders/surface/plain.wgsl")),
    ("cortical-bone", include_str!("shaders/surface/cortical-bone.wgsl")),
    ("cancellous-bone", include_str!("shaders/surface/cancellous-bone.wgsl")),
    ("cartilage", include_str!("shaders/surface/cartilage.wgsl")),
    ("muscle", include_str!("shaders/surface/muscle.wgsl")),
    ("tendon", include_str!("shaders/surface/tendon.wgsl")),
    ("fat", include_str!("shaders/surface/fat.wgsl")),
    ("skin", include_str!("shaders/surface/skin.wgsl")),
    ("vessel", include_str!("shaders/surface/vessel.wgsl")),
    ("nerve", include_str!("shaders/surface/nerve.wgsl")),
    ("membrane", include_str!("shaders/surface/membrane.wgsl")),
    ("meniscus", include_str!("shaders/surface/meniscus.wgsl")),
    ("polished-metal", include_str!("shaders/surface/polished-metal.wgsl")),
    ("brushed-metal", include_str!("shaders/surface/brushed-metal.wgsl")),
    ("polymer", include_str!("shaders/surface/polymer.wgsl")),
    ("cement", include_str!("shaders/surface/cement.wgsl")),
    ("cloth", include_str!("shaders/surface/cloth.wgsl")),
    ("overlay", include_str!("shaders/surface/overlay.wgsl")),
    ("blood", concat!(include_str!("shaders/surface/stream.wgsl"), include_str!("shaders/surface/blood.wgsl"))),
    ("heart-muscle", include_str!("shaders/surface/heart-muscle.wgsl")),
    ("leaflet", include_str!("shaders/surface/leaflet.wgsl")),
    ("fluid", concat!(include_str!("shaders/surface/stream.wgsl"), include_str!("shaders/surface/fluid.wgsl"))),
];

fn constants(c: Counts) -> String {
    format!(
        "const SHADOW_TAPS = {};\nconst BLOCKER_TAPS = {};\nconst SHADOW_SOFT = {:.1};\nconst LAMP_SIZE = .18;\nconst MARROW_STEPS = {};\n\
         const AO_SLICES = {};\nconst AO_STEPS = {};\nconst SOFT_TAPS = {};\n\
         const SCATTER = {};\nconst PATTERN = {};\nconst STUDIO_LEVELS = {}.;\n\
         const FLOW_PERIOD = {FLOW_PERIOD:.1};\n",
        c.shadow, c.blockers, c.shadow_soft as f32 / 10., c.marrow, c.ao_slices, c.ao_steps, c.soft, c.scatter, c.pattern, STUDIO_LEVELS
    )
}
pub fn surface(kind: usize, counts: Counts) -> String {
    [&constants(counts), SCENE, include_str!("shaders/lit.wgsl"), SURFACES[kind].1].join("\n")
}
pub fn depth() -> String {
    [SCENE, include_str!("shaders/depth.wgsl")].join("\n")
}
pub fn post(counts: Counts) -> String {
    [&constants(counts), SCENE, TONE, include_str!("shaders/post.wgsl")].join("\n")
}
pub fn warp() -> String {
    [TONE, include_str!("shaders/warp.wgsl")].join("\n")
}
pub fn motes() -> String {
    [SCENE, include_str!("shaders/motes.wgsl")].join("\n")
}
pub fn studio() -> String {
    include_str!("shaders/studio.wgsl").into()
}
/// Every module at every quality, for checking.
#[allow(dead_code)]
pub fn all() -> Vec<(String, String)> {
    let mut out = vec![("depth".into(), depth()), ("studio".into(), studio()), ("warp".into(), warp()), ("motes".into(), motes())];
    for (name, counts) in [("high", Counts::HIGH), ("medium", Counts::MEDIUM), ("film", Counts::FILM), ("low", Counts::LOW)] {
        out.push((format!("post {name}"), post(counts)));
        out.extend((0..SURFACES.len()).map(|k| (format!("{} {name}", SURFACES[k].0), surface(k, counts))));
    }
    out
}
