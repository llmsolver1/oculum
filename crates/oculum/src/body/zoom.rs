//! Explore ladder: below the atlas meshes an organ continues through tissue, cells, organelles
//! and molecules. Levels are mesh sections or ray-marched scenes (`packs/*/scenes/*.wgsl`);
//! the reading card's link dives the camera into the next level, the rail lists the levels and
//! the parts in view.
use super::notes::NameRule;
use super::*;
use oculum_content::{Content, Text, catalogue};
use rune::{ElementShader, ShaderSpec, ShaderUniforms};
use serde::{Deserialize, Serialize};

const COMMON: &str = concat!(include_str!("legibility.wgsl"), "\n", include_str!("zoom/common.wgsl"));
mod motion;
mod physiology;
pub(super) mod photo;
pub(super) mod location;
pub(in crate::body) mod guide;
#[cfg(target_arch = "wasm32")]
mod stream;
#[cfg(target_arch="wasm32")]
pub(super) mod scene;

/// A ray-marched scene shader as packs see it (section `explore_shaders`): the names of its
/// scenes in `sdf` case order and of the material ids its `paint` knows. The WGSL itself is
/// code, found by key in [`SHADERS`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct ShaderDef {
    pub key: String,
    pub scenes: Vec<String>,
    pub materials: Vec<MaterialSlot>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct MaterialSlot {
    pub key: String,
    /// The id `paint` branches on.
    pub id: i32,
}

impl Content for ShaderDef {
    const SECTION: &'static str = "explore_shaders";
    fn key(&self) -> &str {
        &self.key
    }
}

/// An explore chain as written in a pack (section `explore_chains`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct ChainDef {
    pub key: String,
    /// Reading-card kicker.
    pub organ: Text,
    /// Key of its [`ShaderDef`]. A guide with a mesh scene can do without.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shader: String,
    /// The levels are the steps of a mesh scene's script, instead of ray-marched scenes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_scene: Option<guide::MeshSceneDef>,
    /// Atlas structures that offer this ladder.
    pub target: Target,
    /// Alternate routes from the reading card, addressed by stable chain key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<String>,
    /// A clinical guide can change scale between cases; its diagrams have no scale bar.
    #[serde(default)]
    pub guide: bool,
    #[serde(default)]
    pub sources: Option<Text>,
    #[serde(default)]
    pub sites: std::collections::BTreeMap<String,location::Site>,
    /// An illustrated diagram offered from the first level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<DiagramLink>,
    /// Ordered sets of primary atlas parts shown by the chain's mesh cuts.
    #[serde(default)]
    pub cut_parts: Vec<PartSelector>,
    pub levels: Vec<LevelDef>,
}

impl Content for ChainDef {
    const SECTION: &'static str = "explore_chains";
    fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct DiagramLink {
    /// Key of the diagram (section `explore_diagrams`).
    pub diagram: String,
    pub label: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Target {
    pub layer: usize,
    #[serde(default)]
    pub also: Vec<usize>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub priority: u8,
    /// Match any word prefix in the name or title; omit to match the whole layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stems: Vec<String>,
}

/// Atlas parts on these layers whose names pass any of the given rules.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct PartSelector {
    pub layers: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<NameRule>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct LevelDef {
    pub key: String,
    pub title: Text,
    pub body: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Text>,
    /// Name of the square JPEG in this shader pack's plates directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photograph: Option<String>,
    /// Scene name in the chain's shader. This, `camera` and `dive` have no use in a mesh scene.
    #[serde(default)]
    pub scene: String,
    #[serde(default)]
    pub camera: Orbit,
    /// The point the camera dives towards on the way to the next level (scene units).
    #[serde(default)]
    pub dive: [f32; 3],
    /// Two neighbouring levels may be separate anatomical sites.
    #[serde(default)]
    pub crossfade: bool,
    /// Scale of a copy of the next scene embedded at `dive`. The two
    /// renderers can follow a single camera in different coordinate systems.
    #[serde(default, skip_serializing_if="Option::is_none")]
    pub child_scale: Option<f32>,
    /// The retinal focus follows the opposite quadrant of a worked field example.
    #[serde(default)]
    pub follows_field: bool,
    #[serde(default)]
    pub choose_field: bool,
    /// Height of the resting view in metres, for the scale bar. A guide has none.
    #[serde(default)]
    pub span_m: f32,
    pub parts: Vec<PartDef>,
    /// Shown as a real section through the atlas meshes instead of the ray-marched scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<CutDef>,
}

/// Resting camera: yaw, pitch (radians), distance and the point looked at (scene units).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(super) struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub look: [f32; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct PartDef {
    pub name: Text,
    pub note: Text,
    /// Stable index of an explanatory hypothesis tied to this material.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub mechanism: Option<u16>,
    /// Material name in the chain's shader, or label key in the mesh scene's script
    /// (highlighted when the part is chosen).
    pub material: String,
    /// Image-space landmark (x, y, radius), divided by the image side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landmark: Option<[f32; 3]>,
}

/// A section through the atlas meshes.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) struct CutDef {
    /// The half of the organ on this side of the plane is removed.
    pub plane: Plane,
    /// Position of the plane along its axis (m, catalogue frame).
    pub at_m: f32,
    /// Camera centre (m), half-height of the view (m), yaw and pitch (radians).
    pub centre: [f32; 3],
    pub half: f32,
    pub yaw: f32,
    pub pitch: f32,
}

/// Section axis and the side that goes, as `Body::plane` codes it (±1 x, ±2 y, ±3 z).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Plane {
    #[serde(rename = "x")]
    X,
    #[serde(rename = "-x")]
    NegX,
    #[serde(rename = "y")]
    Y,
    #[serde(rename = "-y")]
    NegY,
    #[serde(rename = "z")]
    Z,
    #[serde(rename = "-z")]
    NegZ,
}

impl Plane {
    pub(super) const fn code(self) -> i32 {
        match self {
            Plane::X => 1,
            Plane::NegX => -1,
            Plane::Y => 2,
            Plane::NegY => -2,
            Plane::Z => 3,
            Plane::NegZ => -3,
        }
    }
}

/// The system asks for less motion: no animation and no dives.
pub(crate) fn calm() -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::web::reduced_motion();
    #[cfg(all(test, not(target_arch = "wasm32")))]
    return CALM.get();
    #[cfg(not(any(test, target_arch = "wasm32")))]
    false
}
#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! { static CALM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn set_calm(on: bool) {
    CALM.set(on);
}
// A chain made by a test, open in every ladder of its thread.
#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! { static CHAIN: std::cell::Cell<Option<&'static Chain>> = const { std::cell::Cell::new(None) }; }
#[cfg(all(test, not(target_arch = "wasm32")))]
fn set_chain(chain: Option<&'static Chain>) {
    CHAIN.set(chain);
}

include!(concat!(env!("OUT_DIR"), "/shaders.rs"));

/// A named part of a scene: material id in the shader (highlighted when chosen) and a note.
#[derive(Debug)]
pub(crate) struct Part {
    pub name: &'static str,
    pub material: &'static str,
    pub id: i32,
    pub mechanism: Option<u16>,
    pub note: &'static str,
    pub landmark: Option<[f32; 3]>,
}
impl Part {
    // Multiple hypotheses may highlight one structure. Material ids are
    // positive; keep the two namespaces distinct in existing bookmarks.
    fn bookmark(&self)->i32 {self.mechanism.map_or(self.id,|n|-i32::from(n))}
}

#[derive(Debug)]
pub(crate) struct Level {
    pub key: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub detail: Option<&'static str>,
    pub photograph: Option<String>,
    pub scene: u8,
    /// Resting camera: yaw, pitch (radians), distance and the point looked at (scene units).
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub look: [f32; 3],
    /// The point the camera dives towards on the way to the next level.
    pub dive: [f32; 3],
    pub crossfade: bool,
    pub child_scale: Option<f32>,
    pub site: Option<location::Site>,
    pub follows_field: bool,
    pub choose_field: bool,
    /// Height of the resting view in metres, for the scale bar.
    pub span: f32,
    /// All movement repeats after this many seconds.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub parts: Vec<Part>,
    /// Shown as a real section through the atlas meshes instead of a ray-marched scene.
    pub cut: Option<Cut>,
}

/// A section through the atlas meshes: which parts, where the plane lies, and the camera.
#[derive(Debug)]
pub(crate) struct Cut {
    /// Section axis as in `Body::plane` (±1 x, ±2 y, ±3 z; the half on the sign's side goes).
    pub plane: i32,
    /// Position of the plane along its axis (m, catalogue frame).
    pub at: f32,
    /// Camera centre (m), half-height of the view (m), yaw and pitch (radians).
    pub centre: [f32; 3],
    pub half: f32,
    pub yaw: f32,
    pub pitch: f32,
}

/// An explore chain from the packs, with its text resolved.
#[derive(Debug)]
pub(crate) struct Chain {
    pub key: &'static str,
    /// Reading-card kicker.
    pub organ: &'static str,
    pub branches: &'static [String],
    pub guide: bool,
    pub sources: Option<&'static str>,
    /// Key of the shader, for the compiled-shader cache.
    pub shader: &'static str,
    pub target: &'static Target,
    /// Validated source on native builds; asset URL on the web.
    pub wgsl: &'static str,
    /// Set when the levels are steps of a mesh scene.
    pub mesh: Option<guide::Files>,
    /// Never empty.
    pub levels: &'static [Level],
    /// An illustrated diagram (`micro` group and link text) offered from the first level.
    pub diagram: Option<(usize, &'static str)>,
    /// The atlas parts its cut levels show.
    pub cut_parts: Vec<usize>,
}

impl Level {
    const fn empty() -> Self { Self {
    key: "",
    title: "",
    text: "",
    detail: None,
    photograph: None,
    scene: 0,
    yaw: 0.0,
    pitch: 0.0,
    dist: 1.0,
    look: [0.0; 3],
    dive: [0.0; 3],
    crossfade: false,
    child_scale: None,
    site: None,
    follows_field: false,
    choose_field: false,
    span: 1.0,
    parts: Vec::new(),
    cut: None,
    } }
}
/// Stands in when the packs define no usable chain, so lookups never fail.
static EMPTY_LEVEL: Level = Level::empty();
static NOWHERE: Target = Target {
    layer: usize::MAX,
    also: Vec::new(),
    exclude: Vec::new(),
    priority: 0,
    stems: Vec::new(),
};
static EMPTY: Chain = Chain::empty();
impl Chain {
    const fn empty() -> Self { Self {
    key: "",
    organ: "",
    branches: &[],
    guide: false,
    sources: None,
    shader: "",
    target: &NOWHERE,
    wgsl: "",
    mesh: None,
    levels: std::slice::from_ref(&EMPTY_LEVEL),
    diagram: None,
    cut_parts: Vec::new(),
    } }
}

/// The chains of every loaded pack, resolved once per registry version.
struct ChainTable(Vec<Chain>);

pub(super) fn chains() -> &'static [Chain] {
    &oculum_content::derive(|reg| {
        // Legacy atlas actions address the heart by index zero, even when e.g. an
        // alphabetically earlier pack is added.
        let defs = catalogue::<ChainDef>();
        let mut chains: Vec<_> = defs
            .iter()
            .enumerate()
            .filter_map(|(i, c)| resolve(reg, c, defs.pack_of(i).as_str()))
            .collect();
        chains.sort_by_key(|c| c.key != "heart");
        ChainTable(chains)
    })
    .0
}

/// A chain ready to show, or `None` if it has no levels or its shader is unknown (the pack
/// tests report both).
fn resolve(reg: &'static oculum_content::Registry, def: &'static ChainDef, pack: &str) -> Option<Chain> {
    let mesh = match &def.mesh_scene {
        Some(files) => Some(guide::Files::new(pack, files)?),
        None => None,
    };
    let wgsl = SHADERS.iter().find(|(k, _)| *k == def.shader).map(|s| s.1);
    let shader = catalogue::<ShaderDef>().get(&def.shader);
    if mesh.is_none() && (wgsl.is_none() || shader.is_none()) {
        return None;
    }
    let scene = |name: &str| {
        shader?
            .scenes
            .iter()
            .position(|n| n == name)
            .and_then(|i| u8::try_from(i).ok())
    };
    let material = |name: &str| {
        shader.and_then(|s| s.materials.iter().find(|m| m.key == name)).map(|m| m.id).or_else(|| {
            // Labels of a script have no numbers of their own. Bookmarks need one that lasts.
            let hash = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
            mesh.is_some().then_some((hash >> 2) as i32 | 0x4000_0000)
        })
    };
    let text = |t: &'static Text| reg.text(t);
    let level = |lv: &'static LevelDef| {
        if lv.child_scale.is_some_and(|s| !s.is_finite() || !(0.01..=1.).contains(&s)) {
            return None;
        }
        let photograph = if let Some(name) = &lv.photograph {
            if !def.guide || lv.cut.is_some() || !lv.parts.iter().all(|p| {
                p.landmark.is_some_and(|[x,y,r]| (0.0..=1.0).contains(&x)
                    && (0.0..=1.0).contains(&y) && (0.005..=0.5).contains(&r))
            }) { return None; }
            Some(photo::path(def.shader.split_once(':')?.0, name)?)
        } else { None };
        Some(Level {
            key: &lv.key,
            title: text(&lv.title),
            text: text(&lv.body),
            detail: lv.detail.as_ref().map(text),
            photograph,
            scene: if mesh.is_some() { 0 } else { scene(&lv.scene)? },
            yaw: lv.camera.yaw,
            pitch: lv.camera.pitch,
            dist: lv.camera.dist,
            look: lv.camera.look,
            dive: lv.dive,
            crossfade: lv.crossfade,
            child_scale: lv.child_scale,
            site: def.sites.get(&lv.key).copied(),
            follows_field: lv.follows_field,
            choose_field:lv.choose_field,
            span: lv.span_m,
            parts: lv
                .parts
                .iter()
                .map(|p| {
                    Some(Part {
                        name: text(&p.name),
                        material: &p.material,
                        id: material(&p.material)?,
                        mechanism:p.mechanism,
                        note: text(&p.note),
                        landmark: p.landmark,
                    })
                })
                .collect::<Option<Vec<_>>>()?,
            cut: lv.cut.map(|c| Cut {
                plane: c.plane.code(),
                at: c.at_m,
                centre: c.centre,
                half: c.half,
                yaw: c.yaw,
                pitch: c.pitch,
            }),
        })
    };
    let levels = def.levels.iter().map(level).collect::<Option<Vec<_>>>()?;
    (!levels.is_empty()).then(|| Chain {
        key: &def.key,
        organ: text(&def.organ),
        branches: &def.branches,
        guide: def.guide,
        sources: def.sources.as_ref().map(text),
        shader: &def.shader,
        target: &def.target,
        wgsl: wgsl.unwrap_or(""),
        mesh,
        levels: levels.leak(),
        diagram: def
            .diagram
            .as_ref()
            .and_then(|d| Some((super::micro::group_index(&d.diagram)?, text(&d.label)))),
        cut_parts: if def.cut_parts.is_empty() {
            Vec::new()
        } else {
            super::with_heart_vessels(cut_parts(&def.cut_parts))
        },
    })
}

/// A specific structure (e.g. a tooth) takes priority over its layer (e.g. bone).
pub(super) fn target(layer: usize, words: &[&str]) -> Option<(usize, &'static str)> {
    let has = |stem: &String| {
        let tokens: Vec<_> = stem.split_whitespace().collect();
        !tokens.is_empty()
            && words.windows(tokens.len()).any(|window| {
                window
                    .iter()
                    .zip(&tokens)
                    .all(|(word, stem)| word.starts_with(stem))
            })
    };
    chains()
        .iter()
        .enumerate()
        .filter(|(_, chain)| {
            let t = chain.target;
            (t.layer == layer || t.also.contains(&layer))
                && (t.stems.is_empty() || t.stems.iter().any(has))
                && !t.exclude.iter().any(has)
        })
        .max_by_key(|(i, c)| {
            (
                c.target.priority,
                !c.target.stems.is_empty(),
                std::cmp::Reverse(*i),
            )
        })
        .map(|(i, c)| (i, c.levels[0].title))
}

impl PartSelector {
    fn matches(&self, layer: usize, name: &str) -> bool {
        self.layers.contains(&layer)
            && (self.rules.is_empty() || self.rules.iter().any(|r| r.matches(name)))
    }
}

/// Seconds a dive between levels takes.
const DIVE_S: f32 = 0.64;
/// Seconds a mesh guide takes to move from one step to the next.
pub(super) const STEP_S: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dive {
    /// The level being left; `None` when the ladder is just opening.
    pub from: Option<usize>,
    pub t: f32,
    /// Going back up a level (zooming out).
    pub up: bool,
    /// Orbit offsets the left level had.
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan: [f32;2],
    /// The moment a guide's step was left at, in seconds.
    pub left_at: f32,
}

#[derive(Default)]
pub(crate) struct Ladder {
    pub active: bool,
    pub chain: usize,
    pub level: usize,
    pub entry: usize,
    pub show_detail: bool,
    pub field: location::Field,
    pub map_open: bool,
    parent: Option<Box<Bookmark>>,
    pub dive: Option<Dive>,
    pub time: f32,
    /// Seconds a guide's step has played; `None` until it begins.
    pub clock: Option<f32>,
    pub paused: bool,
    /// Orbit offsets from the level's resting camera; `zoom` is log distance.
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub drag_from: [f32; 2],
    pub pan: [f32;2],
    pub dragging: bool,
    /// Preserve the user's orbit when following a connection back out.
    trail: Vec<(usize,[f32;3],[f32;2])>,
    /// The levels visited since the ladder was entered, oldest first, without the current one.
    visited: Vec<usize>,
    /// Chosen part of the level (index into `parts`).
    pub part: Option<usize>,
    /// Temporary material highlight; leaving a row restores the selected material.
    pub hover: Option<usize>,
    pub last: f64,
    /// The atlas view the ladder was opened from, restored on the way out.
    pub saved: Option<Saved>,
    /// The cut level whose section the body currently shows.
    pub applied: Option<usize>,
}

/// The parts of the atlas view a cut level replaces.
pub(crate) struct Saved {
    pub(super) only: Option<Vec<usize>>,
    pub(super) selected: Option<usize>,
    pub(super) title: Option<String>,
    plane: i32,
    cut: f32,
    pivot: [f32; 3],
    half: f32,
    angles: [f32; 2],
    pan: [f32; 2],
}
impl Saved {
    pub(super) fn pose(&self)->[f32;8] {
        let [x,y,z]=self.pivot;
        [x,y,z,self.half,self.angles[0],self.angles[1],self.pan[0],self.pan[1]]
    }
}

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub(super) struct Bookmark {
    chain:String,
    level:String,
    camera:[f32;3],
    #[serde(default)]
    pan:[f32;2],
    material:Option<i32>,
    paused:bool,
    #[serde(default)]
    show_detail:bool,
    #[serde(default)]
    field:location::Field,
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    parent: Option<Box<Bookmark>>,
}
impl Bookmark {
    pub(super) fn capture(z:&Ladder)->Option<Self> {
        z.active.then(||Self{
            chain:z.chain().key.into(),
            level:z.current().key.into(),
            camera:[z.yaw,z.pitch,z.zoom],
            pan:z.pan,
            material:z.part.and_then(|i| z.current().parts.get(i)).map(Part::bookmark),
            paused:z.paused,
            show_detail:z.show_detail,
            field:z.field,
            entry:z.chain().levels.get(z.entry).map(|l| l.key.into()),
            parent:z.parent.clone(),
        })
    }
    pub(super) fn restore(&self,s:&mut AppState) {
        open_named(s,&self.chain,&self.level);
        let z=&mut s.body.zoom;
        if !z.active {return;}
        if self.camera.iter().all(|v|v.is_finite()) {
            z.yaw=self.camera[0];
            z.pitch=self.camera[1].clamp(-1.,1.);
            z.zoom=self.camera[2].clamp(-1.3,0.9);
        }
        z.part=self.material.and_then(|id|z.current().parts.iter().position(|p|p.bookmark()==id));
        z.paused=self.paused;
        z.show_detail=self.show_detail;
        z.field=self.field;
        z.pan=self.pan.map(|x|if x.is_finite() {x.clamp(-0.45,0.45)}else{0.});
        // A saved camera is already at its destination. An opening animation
        // would temporarily replace its orbit with the default one.
        z.dive=None;
        z.entry=self.entry.as_ref().and_then(|key|z.chain().levels.iter().position(|l|l.key==key)).unwrap_or(0);
        z.parent=self.parent.clone();
    }
}

impl Ladder {
    pub(crate) fn field_guide(&self)->bool { self.chain().levels.first().is_some_and(|l|l.choose_field) }
    pub(super) fn select(&mut self, i:usize) {
        if self.current().choose_field {
            if let Some(field) = location::Field::from_row(i) {
                self.field = field;
                self.part = Some(i);
            }
        } else {
            self.part = (self.part!=Some(i)).then_some(i);
        }
        self.show_detail=false;
    }

    fn focus(&self,level:&Level)->[f32;3] {
        let [x,y,z]=level.dive;
        if !level.follows_field {return level.dive;}
        let [sx,sy]=self.field.signs();
        [-sx*x,-sy*y,z]
    }
    pub(crate) fn chain(&self) -> &'static Chain {
        #[cfg(all(test, not(target_arch = "wasm32")))]
        if let Some(chain) = CHAIN.get() {
            return chain;
        }
        chains().get(self.chain).unwrap_or(&EMPTY)
    }
    pub(crate) fn current(&self) -> &'static Level {
        let levels = self.chain().levels;
        &levels[self.level.min(levels.len() - 1)]
    }
    pub(crate) fn next(&self) -> Option<&'static Level> {
        self.chain().levels.get(self.level + 1)
    }
    /// Move to `level`, diving in or out from where the camera is.
    pub(crate) fn go(&mut self, level: usize, motion: bool) {
        let level = level.min(self.chain().levels.len() - 1);
        if level == self.level {
            return;
        }
        self.visited.push(self.level);
        let motion = motion && self.current().photograph.is_none()
            && self.chain().levels[level].photograph.is_none();
        let camera = [self.yaw,self.pitch,self.zoom];
        let mut dest = [0.;3];
        let mut pan=[0.;2];
        if level == self.level+1 {
            self.trail.retain(|(index,..)| *index < self.level);
            self.trail.push((self.level,camera,self.pan));
        } else if level+1 == self.level {
            if let Some((_,saved,offset)) = self.trail.iter().find(|(i,..)|*i==level) {
                dest = *saved;
                pan = *offset;
            }
        } else {
            self.trail.clear();
        }
        // A Back press during a flight reverses its clock instead of
        // restarting the camera from the not-yet-reached destination.
        let mut start = 0.;
        let left_at = self.moment();
        self.clock = None;
        let mut leaving = self.level;
        if let Some(d) = self.dive.filter(|d| d.from==Some(level)) {
            start = 1.-d.t;
            dest = [d.yaw,d.pitch,d.zoom];
            pan=d.pan;
            self.clock = motion.then_some(d.left_at);
        } else if let Some(d) = self.dive.filter(|d| d.t < 0.5 && self.chain().mesh.is_some())
            && let Some(from) = d.from
        {
            // The step before is still what is mostly seen.
            leaving = from;
            [self.yaw,self.pitch,self.zoom] = [d.yaw,d.pitch,d.zoom];
            self.pan = d.pan;
        }
        let left_at = self.dive.filter(|d| d.from == Some(leaving)).map_or(left_at, |d| d.left_at);
        self.dive = motion.then_some(Dive {
            from: Some(leaving),
            t: start,
            up: level < self.level,
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            pan:self.pan,
            left_at,
        });
        self.level = level;
        [self.yaw,self.pitch,self.zoom] = dest;
        self.pan=pan;
        self.dragging=false;
        self.part = None;
        self.hover = None;
        self.show_detail = false;
        self.map_open = false;
        self.last = 0.;
    }
    /// The level Back leads to, or `None` when it leaves. A guide retraces the steps taken;
    /// a ladder zooms out one level, down to where it was entered.
    fn back(&self) -> Option<usize> {
        if self.chain().guide && let Some(&step) = self.visited.last() {
            return Some(step);
        }
        let entered = self.level == self.entry && self.visited.is_empty();
        (self.level > 0 && !entered).then(|| self.level - 1)
    }
}

pub(crate) fn chain_index(key: &str) -> Option<usize> {
    chains().iter().position(|c| c.key == key)
}

pub(super) fn open_named(s: &mut AppState, key: &str, level: &str) {
    let Some(i) = chain_index(key) else { return };
    if let Some(j) = chains()[i].levels.iter().position(|lv| lv.key == level) {
        open_at(s, i, j);
    }
}

pub(crate) fn open(s: &mut AppState, chain: usize) {
    open_at(s, chain, 0);
}

/// Open a selected level directly. Back from this point returns to the
/// invoking system, organ, or previous guide, even after saving a moment.
pub(super) fn jump(s: &mut AppState, chain: usize, level: usize) {
    if !waits(&mut s.body, chain, level, true) {
        jump_now(&mut s.body, chain, level);
    }
}
fn jump_now(b: &mut Body, chain: usize, level: usize) {
    let field=b.zoom.field_guide().then_some(b.zoom.field);
    let parent = Bookmark::capture(&b.zoom).map(Box::new);
    open_now(b, chain, level);
    let z = &mut b.zoom;
    if let Some(field)=field && z.field_guide(){z.field=field;}
    z.entry = z.level;
    z.parent = parent;
}

/// Opens a chain at `level` (the card's link opens the first, a rail link any), arriving with
/// the usual dive.
/// Guides and their steps that match all words of `query`: chain, level, title, and what it is.
pub(crate) fn find_guides(query: &str) -> Vec<(usize, usize, String, String)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let has = |text: &str| {
        let text = text.to_lowercase();
        !words.is_empty() && words.iter().all(|w| text.contains(w.as_str()))
    };
    let mut found = Vec::new();
    for (i, c) in chains().iter().enumerate().filter(|(_, c)| c.guide) {
        if has(&format!("{} {}", c.organ, c.target.stems.join(" "))) {
            found.push((i, 0, c.organ.to_owned(), format!("Guide · {} steps", c.levels.len())));
        }
        let steps = c.levels.iter().enumerate().filter(|(_, l)| has(l.title));
        found.extend(steps.map(|(k, l)| (i, k, l.title.to_owned(), c.organ.to_owned())));
    }
    found
}

pub(crate) fn open_at(s: &mut AppState, chain: usize, level: usize) {
    if !waits(&mut s.body, chain, level, false) {
        open_now(&mut s.body, chain, level);
    }
}
fn open_now(b: &mut Body, chain: usize, level: usize) {
    let Some(c) = chains().get(chain) else { return };
    station::back(b);
    let motion = !calm() && c.levels[level.min(c.levels.len()-1)].photograph.is_none();
    // The organ on the stage comes closer until the scene's first picture arrives.
    let approach = motion && level == 0 && !b.zoom.active && b.only.is_some()
        && c.levels.get(level).is_some_and(|lv| lv.cut.is_none()) && !c.guide;
    let saved = if b.zoom.active {
        b.zoom.saved.take()
    } else {
        None
    }
    .unwrap_or_else(|| Saved {
        only: b.only.clone(),
        selected: b.selected,
        title: b.atlas_title.clone(),
        plane: b.plane,
        cut: b.cut,
        pivot: b.pivot,
        half: b.half,
        angles: b.angles,
        pan: b.pan,
    });
    b.zoom = Ladder {
        active: true,
        chain,
        level: level.min(c.levels.len() - 1),
        saved: Some(saved),
        // The body's clock runs on, so the heart does not skip on the way in. An hour is a whole
        // number of beats and breaths.
        time: (b.anim_t % 3600.0) as f32,
        ..Default::default()
    };
    b.zoom.dive = motion.then_some(Dive {
        from: None,
        t: 0.0,
        up: false,
        yaw: 0.0,
        pitch: 0.0,
        zoom: 0.0,
        pan:[0.;2],
        left_at: 0.,
    });
    b.phone = phone::Sheet::None;
    b.hover = None;
    b.spotlight = None;
    b.flight=None;
    b.dragging=false;
    if approach {
        let from = b.pose();
        b.half *= 0.38;
        b.pan = [0.; 2];
        b.fly_from(from);
    }
    sync(b);
}

/// Moves to `level` of the open chain.
pub(crate) fn goto(s: &mut AppState, level: usize) {
    station::back(&mut s.body);
    s.body.spotlight = None;
    change(&mut s.body, level, false);
}
/// Another level of the open chain, as soon as the renderer can draw the way there. Until then the open
/// one stays as it is.
fn change(b: &mut Body, level: usize, back: bool) {
    if !waits_for_step(b, level, back) {
        change_now(b, level, back);
    }
}
fn change_now(b: &mut Body, level: usize, back: bool) {
    if back {
        b.zoom.visited.pop();
    }
    b.zoom.go(level, !calm());
    if back {
        b.zoom.visited.pop();
    }
    sync(b);
}

/// One level up, or back to the atlas from the first level.
pub(crate) fn up(s: &mut AppState) {
    step_up(&mut s.body);
}
pub(crate) fn step_up(b: &mut Body) {
    if std::mem::take(&mut b.zoom.map_open) {return;}
    if station::back(b) {
        return;
    }
    let Some(level) = b.zoom.back() else {
        if let Some(parent) = b.zoom.parent.take()
            && let Some(index) = chain_index(&parent.chain)
            && let Some(level) = chains()[index].levels.iter().position(|l| l.key == parent.level)
        {
            let z = &mut b.zoom;
            *z = Ladder {
                active: true, chain: index, level,
                entry: parent.entry.as_ref().and_then(|key| chains()[index].levels.iter().position(|l| l.key == key)).unwrap_or(0),
                yaw: parent.camera[0], pitch: parent.camera[1], zoom: parent.camera[2],
                time: z.time, paused: parent.paused, show_detail: parent.show_detail,
                field: parent.field, pan:parent.pan,
                parent: parent.parent, saved: z.saved.take(),
                part: parent.material.and_then(|id| chains()[index].levels[level].parts.iter().position(|p| p.bookmark() == id)),
                ..Default::default()
            };
            sync(b);
            return;
        }
        leave(b);
        return;
    };
    change(b, level, true);
}

/// Back to the level's own camera.
pub(super) fn recenter(b: &mut Body) {
    let z = &mut b.zoom;
    [z.yaw, z.pitch, z.zoom] = [0.; 3];
    z.pan = [0.; 2];
    z.applied = None;
    sync(b);
}

/// Zooms the open level by `factor` (> 1 magnifies), keeping the point `at` in place.
/// `centre` is where the scene's camera looks on a stage of `size`.
pub(super) fn zoom_at(b: &mut Body, factor: f32, at: [f32; 2], centre: [f32; 2], size: [f32; 2]) {
    if b.zoom.current().cut.is_some() {
        b.interrupt();
        b.zoom_at(factor, at[0], at[1], size[0], size[1]);
        return;
    }
    let z = &mut b.zoom;
    let before = z.zoom;
    z.zoom = (before - factor.max(0.05).ln()).clamp(-1.3, 0.9);
    // The field guide is picked by position and a photograph pans with its orbit.
    if z.current().choose_field || z.current().photograph.is_some() {
        return;
    }
    let f = (before - z.zoom).exp();
    for i in 0..2 {
        let m = (at[i] - centre[i]) / size[i].max(1.);
        z.pan[i] = (m - f * (m - z.pan[i])).clamp(-0.45, 0.45);
    }
}

/// A departing view is visual only: navigation, picking and the card already
/// belong to the destination. It is dropped if another action interrupts it.
pub(super) struct Exit { plane:i32, at:f32, span:f32, initial:f32 }

impl Exit {
    /// The section `t` of the way out: it moves off the organ.
    pub(super) fn section(&self,t:f32)->(i32,f32) {
        (self.plane,self.at+self.initial+(self.span-self.initial)*ease(t))
    }
}

/// Closes the ladder, putting back the atlas view it was opened from.
pub(crate) fn leave(b: &mut Body) {
    b.focused = None;
    let exit = if calm() || !b.on_stage() || b.zoom.level!=0
        || !b.zoom.saved.as_ref().is_some_and(|s|s.only.is_some() && s.plane==0) {
        None
    } else if let Some(cut)=&b.zoom.current().cut {
        Some(Exit {
            plane:cut.plane,at:cut.at,span:cut.plane.signum() as f32 * cut.half * 1.35,
            initial:plane_offset(&b.zoom),
        })
    } else {None};
    let z = &mut b.zoom;
    z.active = false;
    z.dive = None;
    z.applied = None;
    b.spotlight = None;
    if let Some(v) = b.zoom.saved.take() {
        let from = b.pose();
        b.only = v.only;
        b.selected = v.selected;
        b.atlas_title = v.title;
        b.plane = v.plane;
        b.cut = v.cut;
        b.pivot = v.pivot;
        b.half = v.half;
        b.angles = v.angles;
        b.pan = v.pan;
        if !calm() {
            b.fly_from(from);
            if let Some(f)=&mut b.flight {f.exit=exit;}
        }
    }
}

pub(crate) fn deeper(s: &mut AppState) {
    if s.body.zoom.next().is_some() {
        let level = s.body.zoom.level + 1;
        goto(s, level);
    }
}

/// Resolve once per registry version, preserving selector order and catalogue order within a
/// selector. A part matched by more than one selector is shown only once.
fn cut_parts(selectors: &[PartSelector]) -> Vec<usize> {
    let mut parts = Vec::new();
    for sel in selectors {
        for (i, p) in catalog().parts.iter().enumerate() {
            if p.primary()
                && sel.matches(p.layer, &p.name.to_ascii_lowercase())
                && !parts.contains(&i)
            {
                parts.push(i);
            }
        }
    }
    parts
}

/// Shows the current level's section on the body stage, flying there from where it was.
pub(crate) fn sync(b: &mut Body) {
    if !b.zoom.active || b.zoom.applied == Some(b.zoom.level) {
        return;
    }
    let Some(cut) = &b.zoom.current().cut else {
        if let Some(i) = b.zoom.dive.and_then(|d| d.from)
            && i + 1 == b.zoom.level
            && let Some(section) = &b.zoom.chain().levels[i].cut
            && b.zoom.applied == Some(i)
        {
            let from = b.pose();
            // A section authors its target relative to the resting half-height,
            // in atlas axes. Keep the plane fixed while orbiting into the wall.
            let focus = b.zoom.chain().levels[i].dive;
            let axis = section.plane.unsigned_abs() as usize - 1;
            b.pivot = std::array::from_fn(|j| section.centre[j] + section.half * focus[j]);
            b.cut = (section.at - b.pivot[axis]) * 1000.;
            b.half = (b.half * 0.44).min(section.half * 0.36);
            b.pan = [0.; 2];
            b.fly_from(from);
            b.zoom.applied = None;
        }
        return;
    };
    let from = b.pose();
    b.only = Some(b.zoom.chain().cut_parts.clone());
    b.selected = None;
    b.hover = None;
    b.plane = cut.plane;
    b.pivot = cut.centre;
    b.cut = (cut.at - cut.centre[(cut.plane.unsigned_abs() as usize).clamp(1, 3) - 1]) * 1000.0;
    b.half = cut.half;
    b.angles = [cut.yaw, cut.pitch];
    b.pan = [0.0; 2];
    b.zoom.applied = Some(b.zoom.level);
    if !calm() {
        b.fly_from(from);
    }
}

/// On entry, draw the front of the organ first and sweep to the authored
/// section. The stored plane stays exact for bookmarks and subsequent cuts.
pub(super) fn plane_offset(z: &Ladder) -> f32 {
    if let Some(d) = z.dive && d.from.is_none() && z.level == 0
        && let Some(cut) = &z.current().cut
    {
        return cut.plane.signum() as f32 * cut.half * 1.35 * (1. - smooth(0., 0.69, d.t));
    }
    0.
}

/// The level is a section of the atlas meshes, drawn by the body renderer.
pub(crate) fn uses_mesh(z: &Ladder) -> bool {
    z.current().cut.is_some()
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    ease((x - a) / (b - a))
}

/// Advances the dive and the scene's clock. Returns whether the view changed.
pub(super) fn advance(b: &mut Body, t: f64, tx: &mut Tx, reading:bool) -> bool {
    let z = &mut b.zoom;
    let dt = super::elapsed(z.last, t) as f32;
    z.last = t;
    if z.current().photograph.is_some() {
        return photo::advance(tx);
    }
    #[cfg(target_arch = "wasm32")]
    if z.chain().mesh.is_none() && stream::waiting(z.chain().shader) {
        tx.wake_after(std::time::Duration::from_millis(50));
        return true;
    }
    let mut changed = false;
    let short = z.dive.and_then(|d| d.from).is_some_and(|i| {
        i.abs_diff(z.level) != 1 || z.chain().levels[i.min(z.level)].crossfade
    });
    let duration = if z.chain().mesh.is_some() {
        STEP_S
    } else if short || (z.chain().guide && dive_target(z)[0]==0.) { 0.29 } else { DIVE_S };
    if let Some(d) = &mut z.dive {
        d.t += dt / duration;
        #[cfg(target_arch="wasm32")]
        crate::perf::mark("dive-progress",f64::from(d.t.min(1.)));
        if d.t >= 1.0 {
            z.dive = None;
        }
        changed = true;
    }
    // Scene time is real time, whatever the renderer can do.
    let live = !reading && !z.paused && !calm() && !z.ended();
    if live {
        z.time += dt;
        b.anim_t += f64::from(dt);
        // A guide's step begins when it is on the stage, not while it loads.
        #[cfg(target_arch = "wasm32")]
        let begun = z.chain().mesh.is_some() && scene::shows(z);
        #[cfg(not(target_arch = "wasm32"))]
        let begun = z.chain().mesh.is_some();
        if begun {
            z.clock = Some(z.clock.map_or(0., |t| t + dt));
            // Its last moment is drawn too, and then better.
            changed |= z.ended();
        }
        // The worker's clock runs by itself. This copy only has to keep up.
        tx.wake_after(std::time::Duration::from_millis(250));
    }
    if z.dive.is_some() {
        tx.wake_after(std::time::Duration::from_millis(16));
    }
    changed
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Camera eye for a look-at point, orbit angles and distance.
fn orbit(look: [f32; 3], yaw: f32, pitch: f32, dist: f32) -> [f32; 3] {
    let p = pitch.clamp(-1.35, 1.35);
    [
        look[0] + dist * p.cos() * yaw.sin(),
        look[1] + dist * p.sin(),
        look[2] + dist * p.cos() * yaw.cos(),
    ]
}

/// Direction, 3D focus and progress. Only adjacent, nested levels have
/// a meaningful focus in the outgoing coordinate system.
fn dive_target(z: &Ladder) -> [f32; 5] {
    let Some(d) = z.dive else { return [0.; 5] };
    let Some(i) = d.from else { return [0.; 5] };
    let chain = z.chain();
    if i.abs_diff(z.level) != 1 { return [0.; 5] }
    let outer = &chain.levels[i.min(z.level)];
    let inner = &chain.levels[i.max(z.level)];
    if chain.guide && outer.child_scale.is_none() {return [0.;5];}
    if outer.crossfade || outer.cut.is_some() || inner.cut.is_some() { return [0.; 5] }
    let [x, y, depth] = z.focus(outer);
    [if d.up { -1. } else { 1. }, x, y, depth, d.t.clamp(0., 1.)]
}

/// Scene, eye and look-at of the two cameras and the blend between them.
pub(crate) fn cameras(z: &Ladder) -> ([f32; 7], [f32; 7], f32) {
    let levels = z.chain().levels;
    let b = z.current();
    let rest = |lv: &Level, yaw: f32, pitch: f32, zoom: f32, scale: f32, look: [f32; 3]| {
        let eye = orbit(
            look,
            lv.yaw + yaw,
            lv.pitch + pitch,
            lv.dist * zoom.exp() * scale,
        );
        [
            lv.scene as f32,
            eye[0],
            eye[1],
            eye[2],
            look[0],
            look[1],
            look[2],
        ]
    };
    let still = rest(b, z.yaw, z.pitch, z.zoom, 1.0, b.look);
    let Some(d) = z.dive else {
        return (still, still, 1.0);
    };
    let p = d.t.clamp(0.0, 1.0);
    let Some(from) = d.from.map(|i| &levels[i.min(levels.len() - 1)]) else {
        // Opening: the first level arrives from further out.
        return (
            still,
            rest(b, z.yaw, z.pitch, z.zoom, 1.0 + (if z.chain().guide { 0.12 } else { 1.25 }) * (1.0 - ease(p)), b.look),
            1.0,
        );
    };
    if from.cut.is_some() {
        // In from a section: the scene arrives from further out, as when opening.
        return (
            still,
            rest(b, 0.0, 0.0, 0.0, 1.0 + 0.87 * (1.0 - ease(p)), b.look),
            1.0,
        );
    }
    if dive_target(z)[0] == 0. {
        return (
            rest(from, d.yaw, d.pitch, d.zoom, 1. + 0.06 * ease(p), from.look),
            rest(b, z.yaw, z.pitch, z.zoom, 1. + 0.08 * (1. - ease(p)), b.look),
            ease(p)
        );
    }
    let before = [d.yaw,d.pitch,d.zoom];
    let after = [z.yaw,z.pitch,z.zoom];
    let (outer,inner,a,b,t) = if d.up {
        (b,from,after,before,1.-p)
    } else { (from,b,before,after,p) };
    let travel = ease(t);
    let (wide,detail) = if let Some(scale) = outer.child_scale {
        // Convert a single moving eye and look point into each level's
        // units. At the handover the highlighted neuron occupies exactly
        // the same pixels, down to its branches, at any starting orbit.
        let radius = outer.dist*a[2].exp();
        let ratio = inner.dist*b[2].exp()*scale/radius;
        let factor = ratio.powf(travel);
        let towards = 1.-(1.-travel)*factor.min(1.);
        let yaw0 = outer.yaw+a[0];
        let delta = inner.yaw+b[0]-yaw0;
        let yaw = yaw0 + delta.sin().atan2(delta.cos())*travel;
        let pitch = (outer.pitch+a[1])*(1.-travel)+(inner.pitch+b[1])*travel;
        let focus=z.focus(outer);
        let look = lerp3(outer.look,focus,towards);
        let local = std::array::from_fn(|j| inner.look[j]+(look[j]-focus[j])/scale);
        let eye = rest(outer,yaw-outer.yaw,pitch-outer.pitch,a[2],factor,look);
        let close = rest(inner,yaw-inner.yaw,pitch-inner.pitch,b[2],factor/ratio,local);
        (eye,close)
    } else {
        let focus = ease(t/0.68);
        let factor = 0.235f32.powf(ease(t/0.76));
        let eye = rest(outer,a[0],a[1],a[2],factor,lerp3(outer.look,outer.dive,1.-(1.-focus)*factor));
        let close = rest(inner,b[0],b[1],b[2],3.7f32.powf(1.-travel),inner.look);
        (eye,close)
    };
    let blend = smooth(0.38,0.73,t);
    if d.up { (detail,wide,1.-blend) } else { (wide,detail,blend) }
}

/// Turns points of the open scene into places on the stage (0..1), for the camera of now.
pub(super) fn placer(z: &Ladder, w: f32, h: f32, offset: f32) -> impl Fn([f32; 3]) -> Option<[f32; 2]> + '_ {
    let guide = z.chain().mesh.is_some();
    let camera = guide.then(|| guide::camera(z, w, h, offset, z.moment())).flatten();
    move |point| match &camera {
        Some(camera) => guide::place(camera, point, w / h.max(1.)),
        None if guide => None,
        None => project(z, point, w, h, offset),
    }
}
/// The moment the open step of a guide shows, and after what time it repeats.
pub(super) fn step_time(z: &Ladder) -> Option<(f32, Option<f32>)> {
    let (_, timing) = guide::pose(z, 1000., 700., 0.)?;
    Some((timing.t, timing.period))
}

/// Where a point of the scene appears on a stage of `w` x `h` (0..1), or `None` during a dive
/// or behind the camera.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn project(z: &Ladder, point: [f32; 3], w: f32, h: f32, offset: f32) -> Option<[f32; 2]> {
    if z.dive.is_some() || !point.iter().all(|v| v.is_finite()) {
        return None;
    }
    let (a, _, blend) = cameras(z);
    if blend < 0.999 {
        return None;
    }
    let eye = [a[1], a[2], a[3]];
    let look = [a[4], a[5], a[6]];
    let sub = |u: [f32; 3], v: [f32; 3]| [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
    let fw = normalize(sub(look, eye))?;
    let rt = normalize(cross3(fw, [0., 1., 0.]))?;
    let up = cross3(rt, fw);
    let d = sub(point, eye);
    let depth = dot3(d, fw);
    if depth <= 1e-5 {
        return None;
    }
    let focal = 1. / 17_f32.to_radians().tan();
    let ux = focal * dot3(d, rt) / depth;
    let uy = focal * dot3(d, up) / depth;
    let aspect = w / h.max(1.);
    let (sx, sy, shift) = if w > 0. && w < 760. && h > 0. {
        // Match zoom.rs's mobile frame uniform: U(31)=side/h and U(32)=shift.
        let [side, shift] = atlas::mobile_stage(w, h);
        (side / w.max(1.), side / h.max(1.), shift)
    } else {
        let scale = aspect.clamp(0.2, 1.);
        (scale / aspect, scale, 0.)
    };
    Some([
        0.5 + 0.5 * (ux * sx + offset + 2. * z.pan[0]),
        0.5 - 0.5 * (uy * sy + shift - 2. * z.pan[1]),
    ])
}
fn normalize(v: [f32; 3]) -> Option<[f32; 3]> {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (len > 1e-8).then(|| [v[0] / len, v[1] / len, v[2] / len])
}
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Uniforms for `zoom/common.wgsl` (slot table at the top of that file).
pub(crate) fn uniforms(z: &Ladder, aspect: f32, quality: f32, offset: f32) -> ShaderUniforms {
    let (a, b, blend) = cameras(z);
    let sel = z
        .hover
        .or(z.part)
        .and_then(|i| z.current().parts.get(i))
        .map_or(-1.0, |p| p.id as f32);
    let motion = if calm() { 0.0 } else { 1.0 };
    let fov: f32 = 34.0;
    let floats = [
        aspect.max(0.2),
        z.time,
        a[0],
        b[0],
        blend,
        quality,
        sel,
        1.0 / (fov.to_radians() * 0.5).tan(),
        a[1],
        a[2],
        a[3],
        a[4],
        a[5],
        a[6],
        b[1],
        b[2],
        b[3],
        b[4],
        b[5],
        b[6],
        motion,
        offset,
    ];
    floats.iter().fold(ShaderUniforms::new(), |u, &v| u.f32(v))
}

#[cfg(not(target_arch = "wasm32"))]
fn spec(chain: usize) -> Result<Option<ShaderSpec>, ()> {
    thread_local! {
        static SPECS: std::cell::RefCell<Vec<(&'static str, ShaderSpec)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let c = chains().get(chain).unwrap_or(&EMPTY);
    Ok(Some(SPECS.with_borrow_mut(
        |specs| match specs.iter().find(|(k, _)| *k == c.shader) {
            Some((_, spec)) => spec.clone(),
            None => {
                let spec = ShaderSpec::new(format!("{COMMON}\n{}", c.wgsl));
                specs.push((c.shader, spec.clone()));
                spec
            }
        },
    )))
}

pub(super) fn retry(z: &Ladder) {
    if let Some(path) = z.current().photograph.as_deref() {
        return photo::retry(path);
    }
    guide::retry(z.chain());
    #[cfg(target_arch = "wasm32")]
    stream::retry(z.chain().shader);
}

pub(crate) fn shader(
    z: &Ladder,
    aspect: f32,
    quality: f32,
    offset: f32,
    contrast: [f32; 4],
) -> Result<Option<ElementShader>, ()> {
    #[cfg(target_arch = "wasm32")]
    let spec = stream::request(z.chain())?;
    #[cfg(not(target_arch = "wasm32"))]
    let spec = spec(z.chain)?;
    Ok(spec.map(|s| {
        let [w,h,_,_] = contrast;
        let frame = if w>0. && w<760. && h>0. {
            let [side, shift] = atlas::mobile_stage(w,h);
            [side/h,shift]
        } else { [aspect.clamp(0.2,1.),0.] };
        let registered = z.dive.and_then(|d|d.from)
            .is_some_and(|i| z.chain().levels[i.min(z.level)].child_scale.is_some());
        let pan = z.dive.map_or(z.pan, |d|std::array::from_fn(|i|d.pan[i]+(z.pan[i]-d.pan[i])*ease(d.t)));
        let params = contrast.into_iter().chain(dive_target(z)).chain(frame).chain([if registered {1.} else {0.}])
            .chain(z.field.signs()).chain(pan)
            // Slot 38 is set by the worker.
            .chain([0.]).chain(physiology::slots(physiology::moment(z)))
            .fold(uniforms(z, aspect, quality, offset), |u, v| u.f32(v));
        ElementShader::new(s).uniforms(params)
    }))
}

/// What the worker should draw for the open level, once its files are here.
#[cfg(target_arch = "wasm32")]
pub(super) fn source(z: &Ladder, w: f32, h: f32, offset: f32, contrast: [f32; 4]) -> Result<Option<scene::Source>, ()> {
    if z.chain().mesh.is_none() {
        return Ok(shader(z, w / h.max(1.), 1., offset, contrast)?.map(scene::Source::March));
    }
    if !guide::request(z.chain())? {
        return Ok(None);
    }
    let key = guide::key(z.chain()).ok_or(())?;
    let (pose, step) = guide::pose(z, w, h, offset).ok_or(())?;
    Ok(Some(scene::Source::Guide { key, pose, step }))
}

/// Sets the uniforms of a scene shader that depend on time. The worker does this for every
/// moment it draws.
#[cfg(target_arch = "wasm32")]
pub(super) fn at_time(params: &mut super::wire::Params, t: f64) {
    params[0][1] = t as f32;
    for (i, v) in physiology::slots(t).into_iter().enumerate() {
        params[(39 + i) / 4][(39 + i) % 4] = v;
    }
}

/// The key the worker knows a chain by, once its script or shader is here. `Err`: it will not come.
#[cfg(target_arch = "wasm32")]
fn key(c: &'static Chain) -> Result<Option<u32>, ()> {
    if c.mesh.is_some() {
        return Ok(if guide::request(c)? { guide::key(c) } else { None });
    }
    Ok(stream::request(c)?.map(|s| super::link::shader(s.source(), s.content_hash())))
}
/// Fetches the scene that is most likely to be opened next, and then compiles it.
#[cfg(target_arch = "wasm32")]
pub(super) fn warm(chain: usize) {
    let Some(c) = chains().get(chain) else { return };
    // The scene of a guide is large.
    if c.mesh.is_some() && crate::web::metered() {
        return;
    }
    if let Ok(Some(key)) = key(c) {
        scene::warm(key, guide::step(c, 0));
    }
}

/* ------------------------- made ready beside the open view ------------------------ */

/// What the reader has asked for. The open view stays, with everything it can do, until the worker
/// can draw this one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wanted {
    goal: Goal,
    /// What was open. Another view takes this one back.
    from: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    /// `jump`: opened with [`jump`].
    Scene { chain: usize, level: usize, jump: bool },
    /// Another step of the open guide. `back`: it retraces the way.
    Step { level: usize, back: bool },
    /// A system of the body whose models are not here.
    System(usize),
}
impl Wanted {
    /// Mesh packs to load for it.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn packs(&self, variant: u8) -> u64 {
        match self.goal {
            Goal::System(system) => system_packs(variant, system),
            Goal::Scene { .. } | Goal::Step { .. } => 0,
        }
    }
}
#[cfg(target_arch = "wasm32")]
fn system_packs(variant: u8, system: usize) -> u64 {
    atlas::system_entries(variant, system).iter().fold(0, |mask, (_, ids)| mask | mesh_mask(ids, false))
}
/// The worker can draw this system, at least with the simplified models, or will never be able to.
#[cfg(target_arch = "wasm32")]
fn system_here(variant: u8, system: usize) -> bool {
    let here = super::gpu::resident_bits();
    let packs = system_packs(variant, system);
    // Its middle models are enough where it has them.
    let least = super::gpu::needs(packs, 0., false);
    here & (1 << oculum_mesh::SYSTEMS) != 0 || packs & !here == 0 || least & !here == 0 || super::gpu::failed_detail().is_some()
}
#[cfg(test)]
thread_local! {
    /// Scenes take their time, as in a browser, until this is `Some(true)`.
    pub(crate) static ARRIVES: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}
fn place(b: &Body) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    let z = &b.zoom;
    (b.overview, b.variant, b.atlas_system, b.system, &b.only, b.selected, b.plane, b.compare_mode).hash(&mut hash);
    (z.active.then_some((z.chain, z.level)), b.micro.active, b.plates.active, b.subworkspace()).hash(&mut hash);
    hash.finish()
}
/// Whether a scene opens later, when it is ready. Remembers it then.
fn waits(b: &mut Body, chain: usize, level: usize, jump: bool) -> bool {
    forget(b);
    let Some(c) = chains().get(chain) else { return false };
    let level = level.min(c.levels.len() - 1);
    // A photograph and a section of the body need nothing from the worker, and the steps of the open
    // scene are there.
    let there = c.levels[level].photograph.is_some() || c.levels[level].cut.is_some() || b.zoom.active && b.zoom.chain == chain;
    if there {
        return false;
    }
    hold(b, Goal::Scene { chain, level, jump })
}
/// The same for another step of the open guide.
fn waits_for_step(b: &mut Body, level: usize, back: bool) -> bool {
    forget(b);
    let z = &b.zoom;
    let level = level.min(z.chain().levels.len() - 1);
    if z.chain().mesh.is_none() || level == z.level {
        return false;
    }
    #[cfg(target_arch = "wasm32")]
    if guide::key(z.chain()).is_none_or(|key| super::link::step_ready(key, guide::step(z.chain(), z.level), guide::step(z.chain(), level))) {
        return false;
    }
    hold(b, Goal::Step { level, back })
}
/// The same for a system of the body.
pub(super) fn waits_for_system(b: &mut Body, system: usize) -> bool {
    forget(b);
    #[cfg(target_arch = "wasm32")]
    if system_here(b.variant, system) {
        return false;
    }
    hold(b, Goal::System(system))
}
fn hold(b: &mut Body, goal: Goal) -> bool {
    #[cfg(target_arch = "wasm32")]
    let slow = super::link::can_wait() && b.on_stage() && !b.subworkspace();
    #[cfg(all(test, not(target_arch = "wasm32")))]
    let slow = ARRIVES.get() == Some(false);
    #[cfg(all(not(test), not(target_arch = "wasm32")))]
    let slow = false;
    if slow {
        b.wanted = Some(Wanted { goal, from: place(b) });
        #[cfg(target_arch = "wasm32")]
        {
            super::waiting::begin();
            super::link::beside(Some(matches!(goal, Goal::System(_))));
        }
    }
    slow
}
/// The reader has gone somewhere else.
fn forget(b: &mut Body) {
    if b.wanted.take().is_some() {
        #[cfg(target_arch = "wasm32")]
        {
            super::link::drop_ready();
            super::link::beside(None);
            super::waiting::end(false);
        }
    }
}
/// Opens what was asked for, as soon as it is ready. Returns whether the view changes. Called with
/// every poll.
pub(crate) fn arrive(s: &mut AppState, tx: &mut Tx) -> bool {
    let b = &mut s.body;
    let Some(w) = b.wanted else { return false };
    if place(b) != w.from {
        forget(b);
        return false;
    }
    #[cfg(target_arch = "wasm32")]
    let ready = match w.goal {
        Goal::System(system) => system_here(b.variant, system),
        Goal::Step { level, .. } => {
            let z = &b.zoom;
            let [from, to] = [z.level, level].map(|l| guide::step(z.chain(), l));
            guide::key(z.chain()).is_none_or(|key| super::link::step_ready(key, from, to) || super::link::ready(key, Some(from), to).is_some())
        }
        Goal::Scene { chain, level, .. } => {
            let c = &chains()[chain];
            match key(c) {
                Ok(None) => false,
                Ok(Some(key)) => super::link::ready(key, None, guide::step(c, level)).is_some(),
                // The view says what is wrong with it.
                Err(()) => true,
            }
        }
    };
    #[cfg(all(test, not(target_arch = "wasm32")))]
    let ready = ARRIVES.get() != Some(false);
    #[cfg(all(not(test), not(target_arch = "wasm32")))]
    let ready = true;
    if !ready {
        tx.wake_after(std::time::Duration::from_millis(250));
        return false;
    }
    b.wanted = None;
    #[cfg(target_arch = "wasm32")]
    {
        super::link::beside(None);
        // A guide still has to draw its picture, unless it cannot come at all.
        let more = matches!(w.goal, Goal::Scene { chain, .. } if key(&chains()[chain]).is_ok());
        if more { super::link::go_on() } else { super::waiting::end(false) }
    }
    match w.goal {
        Goal::Scene { chain, level, jump: true } => jump_now(b, chain, level),
        Goal::Scene { chain, level, .. } => open_now(b, chain, level),
        Goal::Step { level, back } => change_now(b, level, back),
        Goal::System(system) => atlas_open_system(s, system),
    }
    true
}

/// Height of the current view in metres (follows zoom, ignores a dive in progress).
pub(crate) fn view_span(z: &Ladder) -> f32 {
    z.current().span * z.zoom.exp()
}

/// Height of the stage in metres on a cut level (follows the body camera).
pub(crate) fn mesh_span(b: &Body) -> f32 {
    b.pose()[3] * 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_is_complete() {
        for c in chains() {
            assert!(!c.levels.is_empty(), "{}", c.key);
            let (first, last) = (c.levels[0].span, c.levels[c.levels.len() - 1].span);
            assert!(
                c.guide || last < first * 0.01,
                "{}: the ladder should end far below where it starts",
                c.key
            );
            for (i, lv) in c.levels.iter().enumerate() {
                if lv.child_scale.is_some() {
                    assert!(!lv.crossfade && lv.cut.is_none());
                    assert!(c.levels.get(i+1).is_some_and(|child|child.cut.is_none()));
                }
                assert!(!lv.title.is_empty() && lv.text.len() > 60, "{} {i}", c.key);
                assert!(lv.parts.len() >= 2, "{}: {}", c.key, lv.title);
                assert!((lv.dist > 0.5 && lv.span > 0.0) || c.mesh.is_some(), "{}: {}", c.key, lv.title);
                if i > 0 && !c.guide && !c.levels[i-1].crossfade {
                    // A continuous dive stays local. A separate orientation view can zoom out.
                    assert!(
                        lv.span <= c.levels[i - 1].span * 1.6,
                        "{}: {} is wider than the level above",
                        c.key,
                        lv.title
                    );
                }
                for p in &lv.parts {
                    assert!(!p.note.is_empty() && p.id > 0, "{}: {}", lv.title, p.name);
                }
            }
        }
    }

    /// A guide with a mesh scene names two files instead of a shader. The camera is in the script.
    #[test]
    fn a_mesh_guide_needs_no_shader_and_no_cameras() {
        let def = |scene: &str| -> &'static ChainDef {
            let json = format!(
                r#"{{"key": "test", "organ": "Knee", "guide": true, "target": {{"layer": 0}},
                "mesh_scene": {{"scene": "{scene}", "script": "guide.json"}},
                "levels": [{{"key": "approach", "title": "Approach", "body": "Text.", "parts": [
                    {{"name": "Skin", "note": "Note.", "material": "skin"}},
                    {{"name": "Tendon", "note": "Note.", "material": "tendon"}}]}}]}}"#
            );
            Box::leak(Box::new(serde_json::from_str(&json).unwrap()))
        };
        let registry = oculum_content::registry();
        let chain = resolve(registry, def("knee.osc.gz"), "zoom-knee-surgery").expect("complete");
        let files = chain.mesh.as_ref().unwrap();
        assert_eq!((files.scene.as_str(), files.script.as_str()), ("packs/zoom-knee-surgery/knee.osc.gz", "packs/zoom-knee-surgery/guide.json"));
        let parts = &chain.levels[0].parts;
        assert_eq!((parts[0].material, parts[1].material), ("skin", "tendon"));
        assert!(parts[0].id > 0 && parts[1].id > 0 && parts[0].id != parts[1].id, "each can be marked and bookmarked");
        assert!(resolve(registry, def("../other.osc.gz"), "zoom-knee-surgery").is_none());
        // Every other chain still has to name a shader that exists.
        let bare: ChainDef = serde_json::from_str(r#"{"key": "x", "organ": "X", "target": {"layer": 0}, "levels": []}"#).unwrap();
        assert!(resolve(registry, Box::leak(Box::new(bare)), "x").is_none());
    }

    #[test]
    fn each_case_mechanism_has_a_unique_bookmark_and_a_tissue_target() {
        let case=&chains()[chain_index("spot-case").unwrap()];
        assert_eq!(case.levels.len(),24);
        let mut ids=Vec::new();
        for level in case.levels {
            assert!(level.site.is_some());
            for p in &level.parts {
                if let Some(n)=p.mechanism {
                    assert!(level.parts.iter().any(|label|label.mechanism.is_none() && label.id==p.id));
                    assert!(p.note.len()>38);
                    assert_eq!(p.bookmark(),-i32::from(n));
                    ids.push(n);
                }
            }
        }
        assert_eq!(ids,(1..=128).collect::<Vec<_>>());
    }

    #[test]
    fn every_selected_field_quadrant_drives_the_registered_camera_and_shader() {
        let chain=chain_index("scotoma").unwrap();
        let at=chains()[chain].levels.iter().position(|l|l.follows_field).unwrap();
        for row in 0..4 {
            let mut z=Ladder{active:true,chain,..Default::default()};
            z.select(row);
            let [x,y]=z.field.signs();
            z.go(at,false);
            z.go(at+1,true);
            let [direction,u,v,_,_]=dive_target(&z);
            assert_eq!([direction,u,v],[1.,-x*0.26,-y*0.22]);
            let data=shader(&z,1.6,1.,0.,[0.;4]).unwrap().unwrap().uniform_data().resolve().0;
            assert_eq!([data[8][2],data[8][3]],[x,y]);
            z.go(at,true);
            assert_eq!(&dive_target(&z)[..3],&[-1.,u,v]);
        }
    }

    #[test]
    fn interrupted_camera_flights_reverse_without_a_jump() {
        for (index,c) in chains().iter().enumerate() {
            for (i,levels) in c.levels.windows(2).enumerate() {
                if (c.guide && levels[0].child_scale.is_none()) || levels[0].crossfade || levels.iter().any(|l|l.cut.is_some()) {continue;}
                for progress in [0.09,0.42,0.56,0.83] {
                    let mut z=Ladder{active:true,chain:index,level:i,yaw:0.21,pitch:-0.17,zoom:0.12,..Default::default()};
                    z.go(i+1,true);
                    z.dive.as_mut().unwrap().t=progress;
                    let (a,b,t)=cameras(&z);
                    z.go(i,true);
                    let (c0,d,u)=cameras(&z);
                    assert!((1.-u-t).abs()<2e-6);
                    for j in 0..7 {
                        assert!((a[j]-d[j]).abs()<1e-5 && (b[j]-c0[j]).abs()<1e-5,"{} {}",c.key,i);
                    }
                    assert_eq!([z.yaw,z.pitch,z.zoom],[0.21,-0.17,0.12]);
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn dump_flight_uniforms() {
        let mut rows = Vec::new();
        for (index,c) in chains().iter().enumerate() {
            for (i,level) in c.levels.iter().enumerate() {
                if level.child_scale.is_none() {continue;}
                let mut z=Ladder{active:true,chain:index,level:i,time:0.18,..Default::default()};
                for (destination,back) in [(i+1,false),(i,true)] {
                    z.dive=None;
                    z.go(destination,true);
                    let mut frames=Vec::new();
                    for t in [0.,0.23,0.4,0.53,0.66,0.82,1.] {
                        z.dive.as_mut().unwrap().t=t;
                        let source=shader(&z,1.6,-1.,0.,[0.;4]).unwrap().unwrap();
                        let (params,_)=source.uniform_data().resolve();
                        frames.push(serde_json::json!({"t":t,"data":params}));
                    }
                    rows.push(serde_json::json!({"chain":c.key,"title":level.title,"back":back,"frames":frames}));
                }
            }
        }
        let out=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/flight-uniforms.json");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(out,serde_json::to_vec(&rows).unwrap()).unwrap();
    }

    #[test]
    fn adjacent_levels_share_the_authored_focus_in_both_directions() {
        let eye = chain_index("eye").unwrap();
        let retina = chains()[eye].levels.iter().position(|v| v.key=="retina").unwrap();
        let mut z = Ladder {
            active: true, chain: eye, level: retina,
            yaw: 0.63, pitch: -0.27, zoom: -0.18, ..Default::default()
        };
        let focus = z.current().dive;
        let initial = cameras(&z).0;
        z.go(retina+1, true);
        assert_eq!(cameras(&z).0, initial);
        assert_eq!(dive_target(&z)[0], 1.);
        assert_eq!(&dive_target(&z)[1..4], &focus);
        z.dive.as_mut().unwrap().t = 0.7;
        let (outer,inner,_) = cameras(&z);
        let scale = z.chain().levels[retina].child_scale.unwrap();
        let look = z.current().look;
        for i in 0..6 {
            let j = i%3;
            let world = focus[j]+scale*(inner[1+i]-look[j]);
            assert!((outer[1+i]-world).abs()<2e-6);
        }
        z.dive.as_mut().unwrap().t = 1.;
        let end = cameras(&z).1;
        z.dive = None;
        for (x,y) in cameras(&z).1.into_iter().zip(end) { assert!((x-y).abs()<1e-5); }
        z.go(retina, true);
        assert_eq!(dive_target(&z)[0], -1.);
        assert_eq!(&dive_target(&z)[1..4], &focus);
        z.go(retina-1, true);
        assert_eq!(dive_target(&z), [0.;5], "separate anatomical sites");
        z.go(8, true);
        assert_eq!(dive_target(&z), [0.;5], "non-adjacent jump");
        z.go(9, false);
        assert!(z.dive.is_none(), "reduced motion");
    }

    #[test]
    fn leaving_the_chambers_retracts_the_plane_without_delaying_navigation() {
        let mut s=AppState::new();
        s.body.ids=vec![0];
        s.body.only=Some(vec![2,3,4]);
        open(&mut s,chain_index("heart").unwrap());
        s.body.flight=None;
        s.body.zoom.dive=None;
        let plane=s.body.zoom.current().cut.as_ref().unwrap();
        up(&mut s);
        assert_eq!(s.body.plane,0);
        assert!(!s.body.zoom.active);
        let exit=s.body.flight.as_ref().unwrap().exit.as_ref().unwrap();
        assert_eq!(exit.section(0.),(plane.plane,plane.at));
        assert!(exit.section(1.).1>plane.at+plane.half);
    }

    #[test]
    fn a_dive_moves_in_then_settles_on_the_next_level() {
        let mut z = Ladder {
            active: true,
            level: 2,
            ..Default::default()
        };
        let (_, rest0, _) = cameras(&z);
        z.go(3, true);
        let (a, b, blend) = cameras(&z);
        assert_eq!(blend, 0.0, "starts on the old level");
        assert_eq!(a[0], chains()[0].levels[2].scene as f32);
        assert_eq!(a[1..], rest0[1..], "from where the camera was");
        assert!(b[0] == chains()[0].levels[3].scene as f32);
        z.dive.as_mut().unwrap().t = 0.6;
        let (a6, _, mid) = cameras(&z);
        let d = |c: [f32; 7]| {
            ((c[1] - c[4]).powi(2) + (c[2] - c[5]).powi(2) + (c[3] - c[6]).powi(2)).sqrt()
        };
        assert!(d(a6) < d(a) * 0.5, "the camera closes in");
        assert!(mid > 0.0 && mid < 1.0, "crossfading");
        z.dive = None;
        let (_, end, blend) = cameras(&z);
        assert_eq!(blend, 1.0);
        let lv = &chains()[0].levels[3];
        assert!(
            (d(end) - lv.dist).abs() < 1e-4,
            "rests at the level's distance"
        );
    }

    /// The first levels are real sections through the atlas heart: the cut is applied to the
    /// body stage, the cavity casts stay hidden, and leaving puts the organ view back as it was.
    #[test]
    fn section_levels_cut_the_atlas_heart_and_restore_it() {
        let mut s = AppState::new();
        s.body.only = Some(vec![1, 2, 3]);
        s.body.half = 0.2;
        open(&mut s, 0);
        let b = &s.body;
        assert!(uses_mesh(&b.zoom));
        assert_eq!(b.plane, 3);
        assert!(plane_offset(&b.zoom) > 0.08);
        let shown = b.only.clone().unwrap();
        assert!(
            shown
                .iter()
                .any(|&i| catalog().parts[i].name == "Left ventricle")
        );
        assert!(!shown.iter().any(|&i| {
            catalog().parts[i]
                .name
                .to_ascii_lowercase()
                .contains("cavity")
        }));
        assert!(
            shown
                .iter()
                .any(|&i| catalog().parts[i].name.contains("coronary")),
            "its own vessels"
        );
        deeper(&mut s);
        assert_eq!(s.body.zoom.applied, Some(1));
        assert_eq!(plane_offset(&s.body.zoom), 0.);
        assert!((s.body.half - chains()[0].levels[1].cut.as_ref().unwrap().half).abs() < 1e-6);
        deeper(&mut s);
        assert!(s.body.pivot[0] > 0.06, "camera heads to the free wall");
        assert!((s.body.pivot[2] + s.body.cut / 1000. - 0.021).abs() < 1e-6);
        let z = &mut s.body.zoom;
        assert!(!uses_mesh(z), "the scene takes over at once; the stage keeps the section until it arrives");
        z.dive = None;
        for _ in 0..3 {
            up(&mut s);
        }
        assert!(!s.body.zoom.active);
        assert_eq!(s.body.only, Some(vec![1, 2, 3]));
        assert_eq!((s.body.plane, s.body.half), (0, 0.2));
    }

    /// RENDER-6: the scene's clock is real time at any frame rate; pausing holds it.
    #[test]
    fn scene_time_is_wall_time_at_any_frame_rate() {
        for ms in [10., 16.7, 90., 240., 400., 1000.] {
            let mut rt = rune::Runtime::new(AppState::new(), crate::view, (1280., 800.), rune::Env::new(true, 1.));
            open(&mut rt.state, chain_index("kidney").unwrap());
            let start = 50.;
            let mut t = start;
            while t < start + 20. {
                rt.update(|s, tx| { advance(&mut s.body, t, tx, false); });
                t += ms / 1000.;
            }
            let time = rt.state.body.zoom.time as f64;
            let real = t - ms / 1000. - start;
            assert!((time - real).abs() <= ms / 1000. + 1e-3, "{ms} ms: {time} of {real} s");
            rt.state.body.zoom.paused = true;
            rt.update(|s, tx| { advance(&mut s.body, t, tx, false); });
            rt.update(|s, tx| { advance(&mut s.body, t + 1., tx, false); });
            assert_eq!(rt.state.body.zoom.time as f64, time);
        }
    }

    /// RENDER-7: drivers inline every call, so a second call site doubles the shader.
    #[test]
    fn scene_functions_are_called_from_one_place_in_sdf() {
        // The two largest shaders. In others a second copy costs less.
        for (key, wgsl) in SHADERS.iter().filter(|(key, _)| ["explore:heart", "zoom-knee-surgery:knee"].contains(key)) {
            let start = wgsl.find("fn sdf(").unwrap();
            let body = &wgsl[start..];
            let body = &body[..body.find("\n}").unwrap()];
            let mut calls = std::collections::BTreeMap::<&str, usize>::new();
            for (at, _) in body.match_indices("(p,").chain(body.match_indices("(p)")) {
                let name = body[..at].rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap();
                if wgsl.contains(&format!("fn {name}(")) {
                    *calls.entry(name).or_default() += 1;
                }
            }
            for (name, n) in calls {
                assert_eq!(n, 1, "{key}: {name} is inlined {n} times");
            }
        }
    }

    #[test]
    fn going_up_from_the_first_level_leaves_the_ladder() {
        let mut s = AppState::new();
        open(&mut s, 0);
        deeper(&mut s);
        assert_eq!(s.body.zoom.level, 1);
        up(&mut s);
        assert_eq!(s.body.zoom.level, 0);
        assert!(s.body.zoom.active);
        up(&mut s);
        assert!(!s.body.zoom.active);
    }

    /// The text of every step names structures that the picture of this step labels.
    #[test]
    fn mesh_guides_label_every_structure_their_text_names() {
        for chain in chains().iter().filter(|c| c.mesh.is_some()) {
            assert_eq!(guide::request(chain), Ok(true), "{}", chain.key);
            let script = guide::script(chain).unwrap();
            for level in chain.levels {
                let step = &script.steps[script.step(level.key).unwrap()];
                for p in &level.parts {
                    assert!(step.labels.iter().any(|l| l.key == p.material), "{} {}: no label {}", chain.key, level.key, p.material);
                }
            }
        }
    }

    /// The case labels of WGSL function `func` (`fn sdf`, `fn paint`), and whether it has a
    /// `default` arm.
    fn cases(wgsl: &str, func: &str) -> (Vec<i32>, bool) {
        let Some(start) = wgsl.find(&format!("fn {func}(")) else {
            return (Vec::new(), false);
        };
        let body = &wgsl[start..];
        let body = &body[..body[1..].find("\nfn ").map_or(body.len(), |i| i + 1)];
        let mut ids: Vec<i32> = body
            .split("case ")
            .skip(1)
            .flat_map(|c| c.split(':').next().unwrap_or("").split(','))
            .filter_map(|c| c.trim().parse().ok())
            .collect();
        ids.sort_unstable();
        (ids, body.contains("default:"))
    }

    /// Every chain in the packs resolves: its shader's WGSL exists and knows every scene and
    /// material the levels name, and the diagram it links to exists.
    #[test]
    fn the_explore_chains_resolve_against_their_shaders() {
        assert_eq!(oculum_content::Registry::embedded().check(), vec![]);
        assert!(
            catalogue::<ChainDef>().errors().is_empty(),
            "{:?}",
            catalogue::<ChainDef>().errors()
        );
        assert!(
            catalogue::<ShaderDef>().errors().is_empty(),
            "{:?}",
            catalogue::<ShaderDef>().errors()
        );
        assert_eq!(
            chains().len(),
            catalogue::<ChainDef>().len(),
            "every chain resolves"
        );
        for shader in catalogue::<ShaderDef>() {
            let wgsl = SHADERS
                .iter()
                .find(|(k, _)| *k == shader.key)
                .unwrap_or_else(|| panic!("no WGSL for {}", shader.key))
                .1;
            let (scenes, default) = cases(wgsl, "sdf");
            assert!(
                scenes
                    .iter()
                    .all(|&id| id >= 0 && (id as usize) < shader.scenes.len()),
                "{}: scene numbering",
                shader.key
            );
            assert_eq!(
                shader.scenes.len(),
                scenes.len() + usize::from(default),
                "{}: one name per sdf scene",
                shader.key
            );
            assert_eq!(
                shader
                    .scenes
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
                shader.scenes.len()
            );
            let (paints, _) = cases(wgsl, "paint");
            let paint = wgsl
                .split("fn paint(")
                .nth(1)
                .expect("material function")
                .replace(' ', "");
            let mut keys = std::collections::HashSet::new();
            for m in &shader.materials {
                assert!(
                    keys.insert(&m.key),
                    "{}: duplicate material {}",
                    shader.key,
                    m.key
                );
                assert!(
                    m.id > 0
                        && (paints.contains(&m.id)
                            || paint.contains(&format!("id=={}", m.id))
                            || wgsl.split(|ch:char| !ch.is_ascii_digit() && ch!='.')
                                .any(|tok|tok.parse::<f32>()==Ok(m.id as f32))),
                    "{}: paint does not reference {} ({})",
                    shader.key,
                    m.id,
                    m.key
                );
            }
        }
        for def in catalogue::<ChainDef>() {
            let shader = catalogue::<ShaderDef>().get(&def.shader);
            assert!(shader.is_some() != def.mesh_scene.is_some(), "{}: one source of pictures", def.key);
            let i = chain_index(&def.key).expect("chain should resolve");
            let chain = &chains()[i];
            assert_eq!(chain.levels.len(), def.levels.len());
            fn visit(chain:&Chain, trail:&mut Vec<&'static str>) {
                assert!(!trail.contains(&chain.key),"branch cycle at {}",chain.key);
                trail.push(chain.key);
                for key in chain.branches {
                    visit(&chains()[chain_index(key).expect("missing branch")],trail);
                }
                trail.pop();
            }
            visit(chain,&mut Vec::new());
            assert!(def.sites.keys().all(|key|chain.levels.iter().any(|l|l.key==key)));
            if chain.guide {
                assert!(chain.levels.iter().all(|l| l.detail.is_some_and(|text| text.len() > 80)));
            }
            if chain.levels.iter().any(|l| l.cut.is_some()) {
                assert!(!chain.cut_parts.is_empty(), "{}: empty cut", def.key);
            }
            let name = def.target.stems.first().map_or("", String::as_str);
            assert_eq!(
                atlas::explore_target("", name, def.target.layer, 1),
                Some((atlas::Explore::Ladder(i), chain.levels[0].title)),
                "{}: unreachable target",
                def.key
            );
            if let Some(d) = &def.diagram {
                assert!(
                    super::super::micro::group_index(&d.diagram).is_some(),
                    "{}: diagram {}",
                    def.key,
                    d.diagram
                );
            }
            let mut keys: Vec<&str> = def.levels.iter().map(|l| l.key.as_str()).collect();
            keys.sort();
            keys.dedup();
            assert_eq!(
                keys.len(),
                def.levels.len(),
                "{}: level keys are unique",
                def.key
            );
            // A mesh guide brings its own keys (see the next test).
            let Some(shader) = shader else { continue };
            for lv in &def.levels {
                assert!(
                    shader.scenes.contains(&lv.scene),
                    "{} {}: scene {}",
                    def.key,
                    lv.key,
                    lv.scene
                );
                for p in &lv.parts {
                    assert!(
                        shader.materials.iter().any(|m| m.key == p.material),
                        "{} {}: material {}",
                        def.key,
                        lv.key,
                        p.material
                    );
                }
            }
        }
        assert_eq!(
            (chains()[0].key, chains()[0].levels.len(), chains()[0].organ),
            ("heart", 9, "Heart")
        );
        let heart = &chains()[0].cut_parts;
        let vessels = material::view("heart").unwrap().additions().collect::<Vec<_>>();
        assert_eq!(heart.len(), 19 + vessels.len());
        assert!(vessels.iter().all(|i| heart.contains(i)));
        assert_eq!(
            chains()[0]
                .levels
                .iter()
                .map(|l| l.scene)
                .collect::<Vec<_>>(),
            [0, 0, 1, 2, 3, 4, 5, 6, 7]
        );
        assert_eq!(
            chains()[0].diagram.map(|d| d.0),
            super::super::micro::group_index("heart")
        );
        assert_eq!(
            chains()[0]
                .levels
                .iter()
                .filter(|l| l.cut.is_some())
                .count(),
            2,
            "two sections, then ray-marched scenes"
        );
    }
}
