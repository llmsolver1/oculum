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
mod physiology;
pub(super) mod photo;
pub(super) mod location;
#[cfg(target_arch = "wasm32")]
mod stream;
#[cfg(target_arch="wasm32")]
pub(super) mod tiles;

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
    /// Key of its [`ShaderDef`].
    pub shader: String,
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
    /// Scene name in the chain's shader.
    pub scene: String,
    pub camera: Orbit,
    /// The point the camera dives towards on the way to the next level (scene units).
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
    /// Phase of the heartbeat shown without motion: "filling" or "ejection".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<String>,
    /// Height of the resting view in metres, for the scale bar.
    pub span_m: f32,
    pub parts: Vec<PartDef>,
    /// Shown as a real section through the atlas meshes instead of the ray-marched scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<CutDef>,
}

/// Resting camera: yaw, pitch (radians), distance and the point looked at (scene units).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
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
    /// Material name in the chain's shader (highlighted when the part is chosen).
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

include!(concat!(env!("OUT_DIR"), "/shaders.rs"));

/// A named part of a scene: material id in the shader (highlighted when chosen) and a note.
#[derive(Debug)]
pub(crate) struct Part {
    pub name: &'static str,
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
    /// Phase of the heartbeat shown without motion.
    pub still: oculum_physiology::Phase,
    /// Height of the resting view in metres, for the scale bar.
    pub span: f32,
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
    /// Never empty.
    pub levels: &'static [Level],
    /// An illustrated diagram (`micro` group and link text) offered from the first level.
    pub diagram: Option<(usize, &'static str)>,
    /// The atlas parts its cut levels show.
    pub cut_parts: Vec<usize>,
}

/// Stands in when the packs define no usable chain, so lookups never fail.
static EMPTY_LEVEL: Level = Level {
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
    still: oculum_physiology::Phase::SlowFilling,
    span: 1.0,
    parts: Vec::new(),
    cut: None,
};
static EMPTY: Chain = Chain {
    key: "",
    organ: "",
    branches: &[],
    guide: false,
    sources: None,
    shader: "",
    target: &Target {
        layer: usize::MAX,
        also: Vec::new(),
        exclude: Vec::new(),
        priority: 0,
        stems: Vec::new(),
    },
    wgsl: "",
    levels: std::slice::from_ref(&EMPTY_LEVEL),
    diagram: None,
    cut_parts: Vec::new(),
};

/// The chains of every loaded pack, resolved once per registry version.
struct ChainTable(Vec<Chain>);

pub(super) fn chains() -> &'static [Chain] {
    &oculum_content::derive(|reg| {
        // Legacy atlas actions address the heart by index zero, even when e.g. an
        // alphabetically earlier pack is added.
        let mut chains: Vec<_> = catalogue::<ChainDef>()
            .iter()
            .filter_map(|c| resolve(reg, c))
            .collect();
        chains.sort_by_key(|c| c.key != "heart");
        ChainTable(chains)
    })
    .0
}

/// A chain ready to show, or `None` if it has no levels or its shader is unknown (the pack
/// tests report both).
fn resolve(reg: &'static oculum_content::Registry, def: &'static ChainDef) -> Option<Chain> {
    let wgsl = SHADERS.iter().find(|(k, _)| *k == def.shader)?.1;
    let shader = catalogue::<ShaderDef>().get(&def.shader)?;
    let scene = |name: &str| {
        shader
            .scenes
            .iter()
            .position(|n| n == name)
            .and_then(|i| u8::try_from(i).ok())
    };
    let material = |name: &str| {
        shader
            .materials
            .iter()
            .find(|m| m.key == name)
            .map(|m| m.id)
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
            scene: scene(&lv.scene)?,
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
            still: physiology::still_phase(lv.still.as_deref())?,
            span: lv.span_m,
            parts: lv
                .parts
                .iter()
                .map(|p| {
                    Some(Part {
                        name: text(&p.name),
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
        wgsl,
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
    /// Accumulated tissue time. Camera and input use the display clock.
    pending_time: f32,
    pub paused: bool,
    /// Orbit offsets from the level's resting camera; `zoom` is log distance.
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub drag_from: [f32; 2],
    pub pan: [f32;2],
    pub dragging: bool,
    /// The incoming illustration overlays a camera flight on the original mesh.
    pub entering_mesh: bool,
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
        z.entering_mesh=false;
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
        self.entering_mesh = false;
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
                pan=*offset;
            }
        } else {
            self.trail.clear();
        }
        // A Back press during a flight reverses its clock instead of
        // restarting the camera from the not-yet-reached destination.
        let mut start = 0.;
        if let Some(d) = self.dive.filter(|d| d.from==Some(level)) {
            start = 1.-d.t;
            dest = [d.yaw,d.pitch,d.zoom];
            pan=d.pan;
        }
        self.dive = motion.then_some(Dive {
            from: Some(self.level),
            t: start,
            up: level < self.level,
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            pan:self.pan,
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
    pub(crate) fn moving(&self) -> bool {
        self.dive.is_some() || self.dragging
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
    let field=s.body.zoom.field_guide().then_some(s.body.zoom.field);
    let parent = Bookmark::capture(&s.body.zoom).map(Box::new);
    open_at(s, chain, level);
    let z = &mut s.body.zoom;
    if let Some(field)=field && z.field_guide(){z.field=field;}
    z.entry = z.level;
    z.parent = parent;
}

/// Opens a chain at `level` (the card's link opens the first, a rail link any), arriving with
/// the usual dive.
pub(crate) fn open_at(s: &mut AppState, chain: usize, level: usize) {
    let Some(c) = chains().get(chain) else { return };
    station::back(&mut s.body);
    let motion = !calm() && c.levels[level.min(c.levels.len()-1)].photograph.is_none();
    let b = &mut s.body;
    let entering_mesh = motion && level == 0 && !b.zoom.active && b.only.is_some()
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
        entering_mesh,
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
    });
    b.phone = phone::Sheet::None;
    b.hover = None;
    b.spotlight = None;
    b.flight=None;
    b.dragging=false;
    if entering_mesh {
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
    s.body.zoom.go(level, !calm());
    sync(&mut s.body);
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
    b.zoom.visited.pop();
    b.zoom.go(level, !calm());
    b.zoom.visited.pop();
    sync(b);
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
pub(super) enum Exit {
    Section { plane:i32, at:f32, span:f32, initial:f32 },
    Scene(Box<Ladder>),
}

impl Exit {
    pub(super) fn section(&self,t:f32)->Option<(i32,f32)> {
        let Self::Section{plane,at,span,initial}=*self else {return None;};
        Some((plane,at+initial+(span-initial)*ease(t)))
    }

    pub(super) fn advance(&mut self,t:f32) {
        if let Self::Scene(z)=self && let Some(d)=z.dive.as_mut() {
            d.t=1.-t.clamp(0.,1.);
        }
    }
}

/// Closes the ladder, putting back the atlas view it was opened from.
pub(crate) fn leave(b: &mut Body) {
    b.focused = None;
    let exit = if calm() || b.ids.is_empty() || b.zoom.level!=0
        || !b.zoom.saved.as_ref().is_some_and(|s|s.only.is_some() && s.plane==0) {
        None
    } else if let Some(cut)=&b.zoom.current().cut {
        Some(Exit::Section {
            plane:cut.plane,at:cut.at,span:cut.plane.signum() as f32 * cut.half * 1.35,
            initial:plane_offset(&b.zoom),
        })
    } else if !b.zoom.chain().guide {
        let z=&b.zoom;
        Some(Exit::Scene(Box::new(Ladder {
            active:true, chain:z.chain, level:z.level, time:z.time, yaw:z.yaw,pitch:z.pitch,zoom:z.zoom,
            entering_mesh:true,
            dive:Some(Dive{from:None,t:1.,up:true,yaw:z.yaw,pitch:z.pitch,zoom:z.zoom,pan:[0.;2]}),
            pan:z.pan,
            ..Default::default()
        })))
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
        b.key = 0;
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
    b.key = 0;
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

/// The body stage is part of the picture: a cut level, or a dive leaving or reaching one.
pub(crate) fn uses_mesh(z: &Ladder) -> bool {
    let levels = z.chain().levels;
    (z.entering_mesh && z.dive.is_some()) || z.current().cut.is_some()
        || z.dive
            .and_then(|d| d.from)
            .is_some_and(|i| levels[i.min(levels.len() - 1)].cut.is_some())
}

/// Opacity of the ray-marched layer over the body stage.
pub(crate) fn overlay(z: &Ladder) -> f32 {
    if z.entering_mesh && let Some(d) = z.dive {
        return smooth(0.16, 0.65, d.t);
    }
    let levels = z.chain().levels;
    let here = z.current().cut.is_none();
    let from = z.dive.and_then(|d| {
        d.from
            .map(|i| (d, levels[i.min(levels.len() - 1)].cut.is_none()))
    });
    match (here, from) {
        // From a section into a scene: the scene fades in as it arrives.
        (true, Some((d, false))) => smooth(0.29, 0.6, d.t),
        // From a scene back out to a section: it fades as it shrinks away.
        (false, Some((d, true))) => 1.0 - smooth(0.35, 0.85, d.t),
        (true, _) => 1.0,
        (false, _) => 0.0,
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    ease((x - a) / (b - a))
}

pub(super) fn advance(b: &mut Body, t: f64, tx: &mut Tx, reading:bool) -> bool {
    let z = &mut b.zoom;
    let dt = if z.last > 0.0 {
        (t - z.last).clamp(0.0, 1.) as f32
    } else {
        0.0
    };
    z.last = t;
    if z.current().photograph.is_some() {
        return photo::advance(tx);
    }
    #[cfg(target_arch = "wasm32")]
    if stream::waiting(z.chain().shader) {
        tx.wake_after(std::time::Duration::from_millis(50));
        return true;
    }
    let mut changed = false;
    #[cfg(target_arch="wasm32")]
    {changed |= tiles::poll(tx);}
    let short = z.dive.and_then(|d| d.from).is_some_and(|i| {
        i.abs_diff(z.level) != 1 || z.chain().levels[i.min(z.level)].crossfade
    });
    let duration = if short || (z.chain().guide && dive_target(z)[0]==0.) { 0.29 } else { DIVE_S };
    if let Some(d) = &mut z.dive {
        d.t += dt / duration;
        #[cfg(target_arch="wasm32")]
        crate::perf::mark("dive-progress",f64::from(d.t.min(1.)));
        if d.t >= 1.0 {
            z.dive = None;
        }
        changed = true;
    }
    let live = !reading && !z.paused && !calm();
    let interval = if z.moving() {12} else {quality::interval_ms(false)};
    // Dynamic pacing: if presented frames are sustained-slow (or the adapter
    // is a genuine software fallback) stop advancing the scene clock, keep the
    // last sharp frame, and pulse cheaply so the pace can recover and resume.
    let animating = quality::animation_ok() && {
        #[cfg(target_arch="wasm32")]
        { tiles::animation_ok() }
        #[cfg(not(target_arch="wasm32"))]
        { true }
    };
    if live {
        #[cfg(target_arch="wasm32")]
        if !z.moving() && tiles::pending() {
            // The readback wakes us when this phase is ready. Accumulate
            // elapsed time without queuing another full-screen redraw.
            z.pending_time=(z.pending_time+dt.min(0.25)).min(0.25);
            return changed;
        }
        if animating {
            z.pending_time += dt.min(0.25);
            if z.pending_time>=interval as f32 * 0.001 {
                z.time += z.pending_time;
                b.anim_t += f64::from(z.pending_time);
                z.pending_time=0.;
                changed=true;
            }
        } else {
            z.pending_time=0.;
        }
    }
    if live || z.dive.is_some() {
        // Camera transitions always run at the motion cadence; only the
        // automatic tissue/scene clock pauses when rendering is slow.
        let moving_camera = z.moving() || z.dive.is_some();
        let wait = if !moving_camera && live && !animating {
            #[cfg(target_arch="wasm32")]
            { if super::gpu::software() { 250 } else { 600 } }
            #[cfg(not(target_arch="wasm32"))]
            { 600 }
        } else { interval };
        tx.wake_after(std::time::Duration::from_millis(wait));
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
    let leave = ease(p / 0.7);
    if b.cut.is_some() {
        // Back out to a section: only the scene being left is drawn, shrinking away.
        let a = rest(from, d.yaw, d.pitch, d.zoom, 1.0 + 3.0 * leave, from.look);
        return (a, a, 0.0);
    }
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
    #[cfg(target_arch = "wasm32")]
    stream::retry(z.chain().shader);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = z;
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
            // Slot 38 is set by the tiles.
            .chain([0.]).chain(physiology::slots(z))
            .fold(uniforms(z, aspect, quality, offset), |u, v| u.f32(v));
        ElementShader::new(s).uniforms(params)
    }))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn preload(priority: &[usize]) {
    stream::preload(priority, chains());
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
                assert!(lv.dist > 0.5 && lv.span > 0.0, "{}: {}", c.key, lv.title);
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
        s.body.ids=vec![0;4];
        s.body.only=Some(vec![2,3,4]);
        open(&mut s,chain_index("heart").unwrap());
        s.body.flight=None;
        s.body.zoom.dive=None;
        let plane=s.body.zoom.current().cut.as_ref().unwrap();
        up(&mut s);
        assert_eq!(s.body.plane,0);
        assert!(!s.body.zoom.active);
        let exit=s.body.flight.as_ref().unwrap().exit.as_ref().unwrap();
        assert_eq!(exit.section(0.),Some((plane.plane,plane.at)));
        assert!(exit.section(1.).unwrap().1>plane.at+plane.half);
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
    /// body stage, the cavity casts stay hidden, the scene layer fades in on the way to the
    /// wall, and leaving puts the organ view back as it was.
    #[test]
    fn section_levels_cut_the_atlas_heart_and_restore_it() {
        let mut s = AppState::new();
        s.body.only = Some(vec![1, 2, 3]);
        s.body.half = 0.2;
        open(&mut s, 0);
        let b = &s.body;
        assert!(uses_mesh(&b.zoom) && overlay(&b.zoom) == 0.0);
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
        assert!(uses_mesh(z), "the section stays under the arriving scene");
        z.dive.as_mut().unwrap().t = 0.02;
        assert!(overlay(z) < 0.05);
        z.dive.as_mut().unwrap().t = 0.6;
        assert!(overlay(z) > 0.99);
        z.dive = None;
        assert!(!uses_mesh(z) && overlay(z) == 1.0);
        for _ in 0..3 {
            up(&mut s);
        }
        assert!(!s.body.zoom.active);
        assert_eq!(s.body.only, Some(vec![1, 2, 3]));
        assert_eq!((s.body.plane, s.body.half), (0, 0.2));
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
            let shader = catalogue::<ShaderDef>()
                .get(&def.shader)
                .unwrap_or_else(|| panic!("{}: shader {}", def.key, def.shader));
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
