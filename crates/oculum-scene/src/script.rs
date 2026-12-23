//! What a guide shows at each step, as data. `Script::frame` is a pure function of the step and
//! time, so the browser, the native preview and the tests always agree.
use crate::format::{MAX_JOINTS, Scene};
use crate::math::{Affine, Quat, Stretch, V3, smooth, v3};
use crate::spray::{Mote, Spray, motes};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub schema: u32,
    /// File name of the scene, next to this script.
    pub scene: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub key: String,
    /// Part keys. A trailing `*` matches a prefix.
    pub show: Vec<String>,
    /// Parts removed again from `show`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    /// See-through context.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ghost: Vec<Ghost>,
    pub camera: Camera,
    /// The camera moves through these; without any it stays at `camera`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<Shot>,
    /// Length of the loop in seconds. 0 is a still.
    #[serde(default)]
    pub seconds: f32,
    /// Plays once and holds the last moment, for a procedure. Otherwise the motion repeats.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// The moment shown when motion is off. It must show what the text describes.
    #[serde(default)]
    pub still: f32,
    /// Key of an earlier step whose `motion` and `flow` this one shares. They are stored once and
    /// copied by [`Script::parse`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moves_like: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motion: Vec<Track>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<Cut>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flow: Vec<Flow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fades: Vec<Fade>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprays: Vec<Spray>,
    /// Named groups for labels, highlighting and picking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ghost {
    pub parts: Vec<String>,
    pub opacity: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub key: String,
    pub parts: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub eye: V3,
    pub target: V3,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Direction that points up on screen.
    #[serde(default = "up")]
    pub up: V3,
}
fn up() -> V3 {
    V3::Y
}
impl Default for Camera {
    fn default() -> Self {
        Camera { eye: v3(0., 0., 500.), target: V3::ZERO, fov: 24., up: V3::Y }
    }
}

/// Movement of one joint, relative to its rest pose and its parent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub joint: String,
    /// In order of time. One key is a fixed pose.
    pub keys: Vec<Key>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    #[serde(default)]
    pub t: f32,
    /// Rotation about the joint's pivot: axis x, y, z and degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<[f32; 4]>,
    /// Movement in mm.
    #[serde(default)]
    pub shift: V3,
    /// Factors along the joint's own axes, about its pivot, before it turns and moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stretch: Option<[f32; 3]>,
    /// Move at constant speed to this key instead of easing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linear: bool,
}

/// A saw cut that advances through parts. The pieces are already separate surfaces; this opens
/// the gap between them as the blade passes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub parts: Vec<String>,
    /// The plane: `dot(normal, p) = offset` in rest-pose mm.
    pub normal: V3,
    pub offset: f32,
    /// Direction the blade advances in the plane.
    pub toward: V3,
    /// Width of the gap in mm.
    pub width: f32,
    /// `(time, position)`: material before `position` along `toward` is cut.
    pub progress: Vec<[f32; 2]>,
}

/// How far the pattern on moving blood has travelled along the tangents.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub parts: Vec<String>,
    /// `(time, mm)`, in order of time.
    pub keys: Vec<[f32; 2]>,
}
/// Where the camera is at one moment of a step.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub t: f32,
    pub eye: V3,
    pub target: V3,
    /// Vertical field of view in degrees.
    pub fov: f32,
    #[serde(default = "up")]
    pub up: V3,
}
/// Shown parts that dissolve and come back within a step.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fade {
    pub parts: Vec<String>,
    /// `(time, opacity)`, in order of time, 0 gone to 1 solid. Eased between keys. It multiplies
    /// the opacity from `show` or `ghost`.
    pub keys: Vec<[f32; 2]>,
}
/// The travelling pattern looks the same after this many mm. A loop that travels a whole number of
/// them restarts without a jump.
pub const FLOW_PERIOD: f32 = 20.;

/// Movement of a joint before its parent is applied.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Local {
    q: Quat,
    shift: V3,
    stretch: V3,
}
impl Default for Local {
    fn default() -> Self {
        Local { q: Quat::ID, shift: V3::ZERO, stretch: v3(1., 1., 1.) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameCut {
    pub normal: V3,
    pub offset: f32,
    pub toward: V3,
    pub position: f32,
    pub width: f32,
}

/// Everything the renderer needs for one picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Rest pose to world, one per scene joint.
    pub joints: Vec<Affine>,
    /// One per part: 0 hidden to 1 solid.
    pub opacity: Vec<f32>,
    /// One per part: 1 for see-through context, drawn as clear glass, 0 for a part that is solid or
    /// dissolving, which keeps its own colour.
    pub glass: Vec<f32>,
    /// One per part: index into `cuts`, or `u32::MAX`.
    pub cut: Vec<u32>,
    pub cuts: Vec<FrameCut>,
    /// One per part: mm travelled by its flow pattern.
    pub flow: Vec<f32>,
    /// One per part: speed of that pattern in mm per second.
    pub pace: Vec<f32>,
    /// Chips and droplets in the air.
    pub motes: Vec<Mote>,
    /// One per part: index into the step's labels plus one, or 0.
    pub label: Vec<u32>,
    pub camera: Camera,
}

/// `pattern` is a part key, or a prefix ending in `*`.
pub fn matches(pattern: &str, key: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => key.starts_with(prefix),
        None => pattern == key,
    }
}
fn any(patterns: &[String], key: &str) -> bool {
    patterns.iter().any(|p| matches(p, key))
}
fn sample(keys: &[[f32; 2]], t: f32) -> f32 {
    sample_with(keys, t, |u| u)
}
fn sample_with(keys: &[[f32; 2]], t: f32, ease: fn(f32) -> f32) -> f32 {
    match keys.iter().position(|k| k[0] > t) {
        Some(0) => keys[0][1],
        None => keys.last().map_or(f32::MIN, |k| k[1]),
        Some(i) => {
            let (a, b) = (keys[i - 1], keys[i]);
            a[1] + (b[1] - a[1]) * ease((t - a[0]) / (b[0] - a[0]).max(1e-6))
        }
    }
}
impl Local {
    /// The movement relative to the parent.
    fn affine(&self, joint: &crate::format::Joint) -> Affine {
        let none = self.stretch == v3(1., 1., 1.);
        let stretch = if none { Stretch::NONE } else { Stretch::along(joint.axes, self.stretch) };
        Affine::about(joint.pivot, self.q, stretch, self.shift)
    }
}
impl Track {
    /// Pose at a time of a joint that turns about `pivot`, without its stretch.
    pub fn pose(&self, pivot: V3, t: f32) -> crate::math::Rigid {
        let l = self.at(t);
        crate::math::Rigid::about(pivot, l.q, l.shift)
    }
    fn at(&self, t: f32) -> Local {
        let local = |k: &Key| Local {
            q: k.turn.map_or(Quat::ID, |[x, y, z, d]| Quat::axis_deg(v3(x, y, z), d)),
            shift: k.shift,
            // A factor of zero or less would turn the tissue inside out.
            stretch: k.stretch.map_or(v3(1., 1., 1.), |s| V3::from(s).max(v3(0.01, 0.01, 0.01))),
        };
        match self.keys.iter().position(|k| k.t > t) {
            Some(0) => local(&self.keys[0]),
            None => self.keys.last().map(local).unwrap_or_default(),
            Some(i) => {
                let (a, b) = (&self.keys[i - 1], &self.keys[i]);
                let u = (t - a.t) / (b.t - a.t).max(1e-6);
                blend(local(a), local(b), if b.linear { u } else { smooth(u) })
            }
        }
    }
}
/// JSON writes NaN and infinity as null.
fn has_null(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Null => true,
        serde_json::Value::Array(a) => a.iter().any(has_null),
        serde_json::Value::Object(o) => o.values().any(has_null),
        _ => false,
    }
}
fn blend(a: Local, b: Local, t: f32) -> Local {
    Local { q: a.q.slerp(b.q, t), shift: a.shift.lerp(b.shift, t), stretch: a.stretch.lerp(b.stretch, t) }
}

/// Smooth curve through all keys. It starts and ends at rest, slows down only where the movement
/// turns or stops, and never overshoots a key (Fritsch and Carlson's monotone cubic).
fn glide<const N: usize>(keys: &[(f32, [f32; N])], t: f32) -> [f32; N] {
    let last = keys.len() - 1;
    let Some(i) = keys.windows(2).position(|k| t < k[1].0) else {
        return keys[last].1;
    };
    if t <= keys[0].0 {
        return keys[0].1;
    }
    let gap = |i: usize| (keys[i + 1].0 - keys[i].0).max(1e-6);
    let slope = |i: usize, c: usize| (keys[i + 1].1[c] - keys[i].1[c]) / gap(i);
    let speed = |i: usize, c: usize| {
        if i == 0 || i == last {
            return 0.;
        }
        let (a, b) = (slope(i - 1, c), slope(i, c));
        if a * b <= 0. {
            return 0.;
        }
        let (wa, wb) = (2. * gap(i) + gap(i - 1), gap(i) + 2. * gap(i - 1));
        (wa + wb) / (wa / a + wb / b)
    };
    let h = gap(i);
    let u = (t - keys[i].0) / h;
    let (u2, u3) = (u * u, u * u * u);
    std::array::from_fn(|c| {
        (2. * u3 - 3. * u2 + 1.) * keys[i].1[c]
            + (u3 - 2. * u2 + u) * h * speed(i, c)
            + (3. * u2 - 2. * u3) * keys[i + 1].1[c]
            + (u3 - u2) * h * speed(i + 1, c)
    })
}
impl Step {
    /// The camera at `t` seconds into the step.
    pub fn camera_at(&self, t: f32) -> Camera {
        if self.shots.is_empty() {
            return self.camera;
        }
        // Target, direction and distance, so the camera swings around the subject.
        let keys: Vec<(f32, [f32; 11])> = self
            .shots
            .iter()
            .map(|s| {
                let back = s.eye - s.target;
                let (d, up, l) = (back.unit_or(V3::Z), s.up.unit(), back.len().max(1e-3).ln());
                let p = s.target;
                (s.t, [p.x, p.y, p.z, d.x, d.y, d.z, l, s.fov, up.x, up.y, up.z])
            })
            .collect();
        let v = glide(&keys, t);
        let target = v3(v[0], v[1], v[2]);
        let eye = target + v3(v[3], v[4], v[5]).unit_or(V3::Z) * v[6].exp();
        Camera { eye, target, fov: v[7], up: v3(v[8], v[9], v[10]).unit() }
    }
}

impl Camera {
    /// Moves around the target, keeping the distance, instead of cutting through the subject.
    fn blend(self, o: Camera, t: f32) -> Camera {
        let (a, b) = (self.eye - self.target, o.eye - o.target);
        let dir = a.unit_or(V3::Z).lerp(b.unit_or(V3::Z), t).unit_or(V3::Z);
        let target = self.target.lerp(o.target, t);
        let distance = a.len().max(1e-3).ln() * (1. - t) + b.len().max(1e-3).ln() * t;
        Camera {
            eye: target + dir * distance.exp(),
            target,
            fov: self.fov + (o.fov - self.fov) * t,
            up: self.up.lerp(o.up, t).unit(),
        }
    }
    /// Applies the user's orbit. `yaw` and `pitch` in radians, `zoom` a natural-log distance
    /// change, `pan` in fractions of the picture height.
    pub fn orbit(self, yaw: f32, pitch: f32, zoom: f32, pan: [f32; 2]) -> Camera {
        let back = self.eye - self.target;
        let up = self.up.unit();
        let turned = Quat::axis_deg(up, yaw.to_degrees()).rotate(back);
        let right = up.cross(turned).unit_or(V3::X);
        // Stop just short of the pole, where the horizon would flip.
        let now = (turned.dot(up) / turned.len().max(1e-6)).clamp(-1., 1.).asin();
        let pitch = (now + pitch).clamp(-1.48, 1.48) - now;
        let turned = Quat::axis_deg(right, -pitch.to_degrees()).rotate(turned) * zoom.exp();
        let height = 2. * turned.len() * (self.fov.to_radians() * 0.5).tan();
        let view_up = turned.cross(right).unit();
        let shift = right * (-pan[0] * height) + view_up * (pan[1] * height);
        Camera { eye: self.target + turned + shift, target: self.target + shift, ..self }
    }
}

fn shorten(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Number(n) if n.is_f64() => {
            let x = (n.as_f64().unwrap_or(0.) * 1e4).round() / 1e4;
            // Whole numbers without a decimal point.
            *v = if x.fract() == 0. && x.abs() < 1e9 { (x as i64).into() } else { x.into() };
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(shorten),
        serde_json::Value::Object(o) => o.values_mut().for_each(shorten),
        _ => {}
    }
}

impl Script {
    pub fn parse(json: &str) -> Result<Script, String> {
        let mut s: Script = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if s.schema != 1 || s.steps.is_empty() {
            return Err("unsupported or empty script".into());
        }
        for i in 0..s.steps.len() {
            if let Some(key) = &s.steps[i].moves_like {
                let from = s.steps[..i].iter().find(|o| o.key == *key).ok_or(format!("{}: no earlier step `{key}`", s.steps[i].key))?;
                let (motion, flow) = (from.motion.clone(), from.flow.clone());
                (s.steps[i].motion, s.steps[i].flow) = (motion, flow);
            }
        }
        Ok(s)
    }
    /// JSON without what `moves_like` can restore, and with numbers of four decimals.
    pub fn write(&self) -> String {
        let mut s = self.clone();
        for step in s.steps.iter_mut().filter(|s| s.moves_like.is_some()) {
            (step.motion, step.flow) = (vec![], vec![]);
        }
        let mut v = serde_json::to_value(&s).expect("plain data");
        shorten(&mut v);
        v.to_string()
    }
    pub fn step(&self, key: &str) -> Option<usize> {
        self.steps.iter().position(|s| s.key == key)
    }
    /// Every name in the script that does not exist in the scene, and every broken loop.
    pub fn problems(&self, scene: &Scene) -> Vec<String> {
        let mut out = vec![];
        for s in &self.steps {
            let numbers = serde_json::to_value(s).unwrap_or_default();
            if has_null(&numbers) {
                out.push(format!("{}: a number is not finite", s.key));
            }
            let lists = s.ghost.iter().map(|g| &g.parts).chain(s.labels.iter().map(|l| &l.parts));
            for p in lists.chain(s.cuts.iter().map(|c| &c.parts)).chain(s.flow.iter().map(|f| &f.parts)).chain(s.fades.iter().map(|f| &f.parts)).chain([&s.show, &s.hide]).flatten() {
                if !scene.parts.iter().any(|q| matches(p, &q.key)) {
                    out.push(format!("{}: no part matches `{p}`", s.key));
                }
            }
            for l in &s.labels {
                let seen = scene.parts.iter().any(|q| {
                    any(&l.parts, &q.key) && any(&s.show, &q.key) && !any(&s.hide, &q.key)
                });
                if !seen {
                    out.push(format!("{}: label `{}` has no visible part", s.key, l.key));
                }
            }
            for p in &s.sprays {
                if scene.joint(&p.joint).is_none() {
                    out.push(format!("{}: spray from unknown joint `{}`", s.key, p.joint));
                }
                if p.rate <= 0. || p.to <= p.from {
                    out.push(format!("{}: spray from `{}` throws nothing", s.key, p.joint));
                }
            }
            for t in &s.motion {
                if scene.joint(&t.joint).is_none() {
                    out.push(format!("{}: unknown joint `{}`", s.key, t.joint));
                }
                if !t.keys.is_sorted_by(|a, b| a.t < b.t) || t.keys.is_empty() {
                    out.push(format!("{}: `{}` keys are not in order", s.key, t.joint));
                    continue;
                }
                let (a, b) = (t.at(0.), t.at(s.seconds));
                if !s.once && t.keys.len() > 1 && ((a.shift - b.shift).len() > 0.05 || (a.q.v - b.q.v).len() > 1e-3 || (a.stretch - b.stretch).len() > 1e-3) {
                    out.push(format!("{}: `{}` jumps when the loop restarts", s.key, t.joint));
                }
            }
            for f in &s.flow {
                if f.keys.is_empty() || !f.keys.is_sorted_by(|a, b| a[0] < b[0]) {
                    out.push(format!("{}: flow of `{}` is not in order", s.key, f.parts.join(" ")));
                } else if !s.once {
                    let travel = (sample(&f.keys, s.seconds) - sample(&f.keys, 0.)) / FLOW_PERIOD;
                    if (travel - travel.round()).abs() * FLOW_PERIOD > 0.2 {
                        out.push(format!(
                            "{}: flow of `{}` jumps when the loop restarts; it must travel a multiple of {FLOW_PERIOD} mm",
                            s.key,
                            f.parts.join(" ")
                        ));
                    }
                }
            }
            if !s.shots.is_sorted_by(|a, b| a.t < b.t) {
                out.push(format!("{}: shots are not in order", s.key));
            }
            let (a, b) = (s.camera_at(0.), s.camera_at(s.seconds));
            if !s.once && ((a.eye - b.eye).len() > 0.5 || (a.target - b.target).len() > 0.5) {
                out.push(format!("{}: the camera jumps when the loop restarts", s.key));
            }
            for f in &s.fades {
                if f.keys.is_empty() || !f.keys.is_sorted_by(|a, b| a[0] < b[0]) {
                    out.push(format!("{}: fade of `{}` is not in order", s.key, f.parts.join(" ")));
                } else if !s.once && (sample(&f.keys, 0.) - sample(&f.keys, s.seconds)).abs() > 0.01 {
                    out.push(format!("{}: fade of `{}` jumps when the loop restarts", s.key, f.parts.join(" ")));
                }
            }
            if s.still < 0. || s.still > s.seconds {
                out.push(format!("{}: `still` is outside the loop", s.key));
            }
        }
        out
    }
    fn locals(&self, scene: &Scene, step: usize, t: f32) -> Vec<Local> {
        let mut out = vec![Local::default(); scene.joints.len().min(MAX_JOINTS)];
        for track in &self.steps[step].motion {
            if let Some(j) = scene.joint(&track.joint) {
                out[j] = track.at(t);
            }
        }
        out
    }
    /// Where one joint is at any time, also outside the step's length in a loop.
    pub(crate) fn joint_at(&self, scene: &Scene, step: usize, t: f32, joint: usize) -> Affine {
        let t = self.local_time(step, t);
        let j = &scene.joints[joint];
        let track = self.steps[step].motion.iter().rfind(|track| track.joint == j.key);
        let own = track.map(|track| track.at(t)).unwrap_or_default().affine(j);
        j.parent.map_or(own, |p| self.joint_at(scene, step, t, p as usize).then_inner(own))
    }
    /// Opacity and glass of each part.
    fn shares(&self, scene: &Scene, step: usize, t: f32) -> Vec<[f32; 2]> {
        let s = &self.steps[step];
        scene
            .parts
            .iter()
            .map(|p| {
                let base = if let Some(g) = s.ghost.iter().find(|g| any(&g.parts, &p.key)) {
                    g.opacity
                } else if any(&s.show, &p.key) && !any(&s.hide, &p.key) {
                    1.
                } else {
                    0.
                };
                let fade = s.fades.iter().find(|f| any(&f.parts, &p.key));
                let opacity = base * fade.map_or(1., |f| sample_with(&f.keys, t, smooth).clamp(0., 1.));
                [opacity, f32::from(base > 0. && base < 1.)]
            })
            .collect()
    }
    /// Times of a step, in order, between which nothing in the picture changes. Pauses shorter than
    /// `least` seconds are left out.
    pub fn pauses(&self, step: usize, least: f32) -> Vec<[f32; 2]> {
        let s = &self.steps[step.min(self.steps.len() - 1)];
        // Every stretch of time in which something moves.
        let mut moves: Vec<[f32; 2]> = vec![];
        for track in &s.motion {
            moves.extend(track.keys.windows(2).filter(|k| track.at(k[0].t) != track.at(k[1].t)).map(|k| [k[0].t, k[1].t]));
        }
        let mut numbers = |keys: &[[f32; 2]], around: f32| {
            moves.extend(keys.windows(2).filter(|k| k[0][1] != k[1][1]).map(|k| [k[0][0] - around, k[1][0] + around]));
        };
        s.cuts.iter().for_each(|c| numbers(&c.progress, 0.));
        s.fades.iter().for_each(|f| numbers(&f.keys, 0.));
        // The speed of a stream is taken over a tenth of a second.
        s.flow.iter().for_each(|f| numbers(&f.keys, 0.05));
        moves.extend(s.shots.windows(2).filter(|k| Shot { t: k[1].t, ..k[0] } != k[1]).map(|k| [k[0].t, k[1].t]));
        for spray in &s.sprays {
            let until = spray.to + spray.kind.life();
            moves.push([spray.from, until]);
            if !s.once && until > s.seconds {
                moves.push([0., until - s.seconds]);
            }
        }
        moves.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let (mut out, mut free) = (vec![], 0f32);
        for [from, to] in moves.into_iter().chain([[s.seconds; 2]]) {
            if from.min(s.seconds) - free >= least {
                out.push([free, from.min(s.seconds)]);
            }
            free = free.max(to);
        }
        out
    }
    /// Time inside the loop.
    pub fn local_time(&self, step: usize, t: f32) -> f32 {
        let s = &self.steps[step];
        match (s.seconds > 0., s.once) {
            (false, _) => 0.,
            (true, true) => t.clamp(0., s.seconds),
            (true, false) => t.rem_euclid(s.seconds),
        }
    }
    /// The picture at `t` seconds into `step`. `from` is the previous step, the time it was left
    /// at, and the transition's progress from 0 to 1.
    pub fn frame(&self, scene: &Scene, step: usize, t: f32, from: Option<(usize, f32, f32)>) -> Frame {
        let step = step.min(self.steps.len() - 1);
        let s = &self.steps[step];
        let t = self.local_time(step, t);
        let mut locals = self.locals(scene, step, t);
        let mut shares = self.shares(scene, step, t);
        let mut camera = s.camera_at(t);
        if let Some((old, old_t, progress)) = from.filter(|f| f.0 < self.steps.len() && f.2 < 1.) {
            let u = smooth(progress);
            let before = self.locals(scene, old, self.local_time(old, old_t));
            for (now, was) in locals.iter_mut().zip(before) {
                *now = blend(was, *now, u);
            }
            for (now, was) in shares.iter_mut().zip(self.shares(scene, old, self.local_time(old, old_t))) {
                let (a, b) = (was[0] * (1. - u), now[0] * u);
                // Each step counts for what it adds, so a part that comes or goes keeps its look.
                *now = [a + b, (a * was[1] + b * now[1]) / (a + b).max(1e-6)];
            }
            camera = self.steps[old].camera_at(self.local_time(old, old_t)).blend(camera, u);
        }
        let mut joints: Vec<Affine> = Vec::with_capacity(locals.len());
        for (l, j) in locals.iter().zip(&scene.joints) {
            let own = l.affine(j);
            joints.push(j.parent.map_or(own, |p| joints[p as usize].then_inner(own)));
        }
        let cuts: Vec<FrameCut> = s
            .cuts
            .iter()
            .map(|c| FrameCut {
                normal: c.normal.unit(),
                offset: c.offset,
                toward: c.toward.unit(),
                position: sample(&c.progress, t),
                width: c.width,
            })
            .collect();
        let cut = scene
            .parts
            .iter()
            .map(|p| s.cuts.iter().position(|c| any(&c.parts, &p.key)).map_or(u32::MAX, |i| i as u32))
            .collect();
        let label = scene
            .parts
            .iter()
            .map(|p| s.labels.iter().position(|l| any(&l.parts, &p.key)).map_or(0, |i| i as u32 + 1))
            .collect();
        // Over a tenth of a second, so the steps between keys do not show.
        let pace = |f: &Flow| (sample(&f.keys, t + 0.05) - sample(&f.keys, t - 0.05)).abs() / 0.1;
        let streams = scene.parts.iter().map(|p| s.flow.iter().find(|f| any(&f.parts, &p.key)));
        let (flow, pace) = streams.map(|f| f.map_or((0., 0.), |f| (sample(&f.keys, t), pace(f)))).unzip();
        let motes = motes(self, scene, step, t);
        let (opacity, glass) = shares.into_iter().map(|[o, g]| (o, g)).unzip();
        Frame { joints, opacity, glass, cut, cuts, flow, pace, motes, label, camera }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::tests::tetrahedron;
    fn script() -> Script {
        Script::parse(
            r#"{"schema":1,"scene":"t.osc","steps":[
            {"key":"a","show":["tet"],"camera":{"eye":[0,0,500],"target":[0,0,0],"fov":24}},
            {"key":"b","show":["te*"],"camera":{"eye":[500,0,0],"target":[0,10,0],"fov":30},"seconds":4,"still":1,
             "motion":[{"joint":"tibia","keys":[{"t":0},{"t":2,"turn":[1,0,0,90]},{"t":4}]}],
             "labels":[{"key":"bone","parts":["tet"]}],
             "cuts":[{"parts":["tet"],"normal":[0,1,0],"offset":2,"toward":[0,0,-1],"width":1.2,"progress":[[0,-10],[4,10]]}]}]}"#,
        )
        .unwrap()
    }
    #[test]
    fn a_valid_script_has_no_problems_and_typos_are_found() {
        let (s, scene) = (script(), tetrahedron());
        assert_eq!(s.problems(&scene), Vec::<String>::new());
        let mut wild = s.clone();
        wild.steps[1].motion[0].keys[1].shift.x = f32::NAN;
        assert!(wild.problems(&scene).iter().any(|p| p.contains("not finite")));
        let mut bad = s.clone();
        bad.steps[1].show = vec!["tibia".into()];
        bad.steps[1].motion[0].keys.pop();
        let p = bad.problems(&scene);
        assert!(p.iter().any(|p| p.contains("no part matches")) && p.iter().any(|p| p.contains("jumps")), "{p:?}");
    }
    #[test]
    fn flexion_turns_about_the_joint_and_repeats() {
        let (s, scene) = (script(), tetrahedron());
        let f = s.frame(&scene, 1, 2., None);
        let pivot = scene.joints[1].pivot;
        assert!((f.joints[1].apply(pivot) - pivot).len() < 1e-4);
        assert!((f.joints[1].apply(pivot + V3::Y) - (pivot + V3::Z)).len() < 1e-4);
        assert_eq!(s.frame(&scene, 1, 1.25, None), s.frame(&scene, 1, 5.25, None));
        let mut once = s.clone();
        once.steps[1].once = true;
        assert_eq!(once.local_time(1, 99.), 4., "a procedure holds its result");
    }
    #[test]
    fn a_wall_squeezes_and_what_hangs_on_it_follows() {
        let (mut s, mut scene) = (script(), tetrahedron());
        let pivot = scene.joints[0].pivot;
        scene.joints[0].axes = Quat::axis_deg(V3::Z, 90.);
        s.steps[1].motion.push(Track {
            joint: scene.joints[0].key.clone(),
            keys: vec![
                Key::default(),
                Key { t: 2., stretch: Some([0.5, 1., 1.]), ..Default::default() },
                Key { t: 4., ..Default::default() },
            ],
        });
        assert_eq!(s.problems(&scene), Vec::<String>::new());
        let f = s.frame(&scene, 1, 2., None);
        // The joint's own x axis points along y here.
        assert!((f.joints[0].apply(pivot + V3::Y * 10.) - (pivot + V3::Y * 5.)).len() < 1e-4);
        assert!((f.joints[0].apply(pivot + V3::X * 10.) - (pivot + V3::X * 10.)).len() < 1e-4);
        let hinge = scene.joints[1].pivot;
        assert!((f.joints[1].apply(hinge) - f.joints[0].apply(hinge)).len() < 1e-4);
        // Halfway through the ease.
        let quarter = s.frame(&scene, 1, 1., None).joints[0].apply(pivot + V3::Y * 10.);
        assert!((quarter - (pivot + V3::Y * 7.5)).len() < 1e-4);
        s.steps[1].motion.last_mut().unwrap().keys.pop();
        assert!(s.problems(&scene).iter().any(|p| p.contains("jumps")));
    }
    #[test]
    fn flow_travels_with_time_and_must_close_its_loop() {
        let (mut s, scene) = (script(), tetrahedron());
        s.steps[1].flow = vec![Flow { parts: vec!["te*".into()], keys: vec![[0., 0.], [1., 0.], [4., 40.]] }];
        assert_eq!(s.problems(&scene), Vec::<String>::new());
        assert_eq!(s.frame(&scene, 1, 0.5, None).flow, [0.]);
        assert_eq!(s.frame(&scene, 1, 2.5, None).flow, [20.]);
        assert_eq!(s.frame(&scene, 1, 0.5, None).pace, [0.]);
        assert!((s.frame(&scene, 1, 2.5, None).pace[0] - 40. / 3.).abs() < 0.01);
        s.steps[1].flow[0].keys[2][1] = 47.;
        assert!(s.problems(&scene).iter().any(|p| p.contains("multiple of 20 mm")));
        s.steps[1].once = true;
        assert_eq!(s.problems(&scene), Vec::<String>::new(), "a run does not restart");
    }
    #[test]
    fn pauses_are_where_nothing_moves() {
        let (mut s, scene) = (script(), tetrahedron());
        let step = &mut s.steps[1];
        step.seconds = 10.;
        step.cuts[0].progress = vec![[0., 0.], [5., 0.], [6., 10.]];
        step.motion[0].keys = vec![Key::default(), Key { t: 2., turn: Some([1., 0., 0., 90.]), ..Default::default() }, Key { t: 7., turn: Some([1., 0., 0., 90.]), ..Default::default() }, Key { t: 7.2, ..Default::default() }];
        assert_eq!(s.pauses(1, 0.3), [[2., 5.], [6., 7.], [7.2, 10.]]);
        assert_eq!(s.pauses(1, 2.), [[2., 5.], [7.2, 10.]]);
        for [from, to] in s.pauses(1, 0.3) {
            let at = |u: f32| s.frame(&scene, 1, from + (to - from) * u, None);
            assert_eq!((at(0.3).joints, at(0.3).cuts), (at(0.9).joints, at(0.9).cuts));
        }
        let shot = |t, x| Shot { t, eye: v3(x, 0., 500.), target: V3::ZERO, fov: 24., up: V3::Y };
        s.steps[1].shots = vec![shot(0., 0.), shot(3., 0.), shot(4., 50.)];
        assert_eq!(s.pauses(1, 0.3)[0], [2., 3.], "the camera moves");
        assert_eq!(s.pauses(0, 0.3), Vec::<[f32; 2]>::new(), "a still has no time");
    }
    #[test]
    fn the_camera_glides_through_its_shots() {
        let (mut s, scene) = (script(), tetrahedron());
        let shot = |t, eye, target, fov| Shot { t, eye, target, fov, up: V3::Y };
        let shots = [
            shot(0., v3(0., 0., 500.), V3::ZERO, 24.),
            shot(1., v3(180., 40., 300.), v3(0., 10., 0.), 24.),
            shot(2., v3(260., 60., 120.), v3(0., 20., 0.), 20.),
            shot(3., v3(260., 60., 120.), v3(0., 20., 0.), 20.),
            shot(4., v3(0., 0., 500.), V3::ZERO, 24.),
        ];
        s.steps[1].shots = shots.to_vec();
        assert_eq!(s.problems(&scene), Vec::<String>::new());
        let at = |t: f32| s.frame(&scene, 1, t, None).camera;
        for k in &shots[..4] {
            assert!((at(k.t).eye - k.eye).len() < 0.01 && (at(k.t).target - k.target).len() < 0.01);
        }
        assert!((at(2.5).eye - at(2.).eye).len() < 0.01, "two equal shots hold still");
        // No sudden change of speed between sixtieths of a second. Easing over these distances needs
        // just under 1 mm; straight lines between the shots would jump by 8.
        let path: Vec<V3> = (0..=240).map(|i| at(i as f32 / 60.001).eye).collect();
        let speed: Vec<f32> = path.windows(2).map(|p| (p[1] - p[0]).len()).collect();
        let jerk = speed.windows(2).map(|v| (v[1] - v[0]).abs()).fold(0., f32::max);
        assert!(speed[0] < 0.5 && jerk < 1.2, "starts at {} mm, jumps by {jerk}", speed[0]);
        for i in 0..=40 {
            let c = at(i as f32 / 10.0001);
            assert!((19.99..=24.01).contains(&c.fov) && (-0.01..=20.01).contains(&c.target.y), "no overshoot");
        }
        s.steps[1].shots.pop();
        assert!(s.problems(&scene).iter().any(|p| p.contains("camera jumps")));
    }
    #[test]
    fn shared_movement_is_stored_once() {
        let mut s = script();
        let mut twin = s.steps[1].clone();
        (twin.key, twin.moves_like) = ("twin".into(), Some(s.steps[1].key.clone()));
        s.steps.push(twin);
        let text = s.write();
        assert_eq!(text.matches("\"motion\"").count(), s.steps[..2].iter().filter(|s| !s.motion.is_empty()).count());
        let back = Script::parse(&text).unwrap();
        assert_eq!(back.steps[2].motion, back.steps[1].motion);
        assert!(Script::parse(&text.replace("\"moves_like\":\"", "\"moves_like\":\"no-")).is_err());
    }
    #[test]
    fn a_part_dissolves_and_comes_back() {
        let (mut s, scene) = (script(), tetrahedron());
        s.steps[1].fades = vec![Fade { parts: vec!["tet".into()], keys: vec![[0., 1.], [1., 0.], [3., 0.], [4., 1.]] }];
        assert_eq!(s.problems(&scene), Vec::<String>::new());
        let at = |t: f32| s.frame(&scene, 1, t, None).opacity[0];
        assert_eq!([at(0.), at(0.5), at(2.)], [1., 0.5, 0.]);
        assert!(1. - at(0.02) < 0.002, "eased at the start");
        // Leaving in the middle of a fade starts the next step from what is on screen.
        assert_eq!(s.frame(&scene, 0, 0., Some((1, 2., 0.))).opacity[0], 0.);
        assert_eq!(s.frame(&scene, 1, 0.5, None).glass[0], 0., "a dissolving part is no glass");
        s.steps[1].fades[0].keys.pop();
        assert!(s.problems(&scene).iter().any(|p| p.contains("fade") && p.contains("jumps")));
    }
    #[test]
    fn a_transition_starts_and_ends_exactly_on_its_steps() {
        let (s, scene) = (script(), tetrahedron());
        let (a, b) = (s.frame(&scene, 0, 0., None), s.frame(&scene, 1, 0., None));
        let start = s.frame(&scene, 1, 0., Some((0, 0., 0.)));
        assert!((start.camera.eye - a.camera.eye).len() < 0.01);
        assert_eq!(s.frame(&scene, 1, 0., Some((0, 0., 1.))), b);
        // The camera swings around the subject; it never flies through it.
        let mid = s.frame(&scene, 1, 0., Some((0, 0., 0.5))).camera;
        assert!((mid.eye - mid.target).len() > 450.);
    }
    #[test]
    fn orbiting_keeps_the_distance_and_never_flips() {
        let c = Camera::default();
        for i in 0..50 {
            let o = c.orbit(i as f32 * 0.7, i as f32 * 0.3 - 7., 0., [0.; 2]);
            assert!(((o.eye - o.target).len() - 500.).abs() < 0.1);
            assert!((o.eye - o.target).unit().dot(V3::Y).abs() < 0.9999);
        }
        assert!(c.orbit(0., 0.3, 0., [0.; 2]).eye.y > 0., "positive pitch looks from above");
        assert!(c.orbit(0., 0., -0.5, [0.; 2]).eye.z < 500., "negative zoom moves closer");
    }
}
