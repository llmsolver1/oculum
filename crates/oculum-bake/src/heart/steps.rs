//! The steps of the blood flow guide: one slowed beat, seen from different places.
use super::parts::Heart;
use super::rig::Rig;
use oculum_physiology::{CardiacCycle, HeartSide, Phase, Valve};
use oculum_scene::format::Joint;
use oculum_scene::math::{V3, v3};
use oculum_scene::script::{Camera, FLOW_PERIOD, Flow, Label, Script, Step, Track};
use std::collections::BTreeMap;

/// A beat is shown this many times slower than it is.
pub const SLOWER: f32 = 3.5;
const MOMENTS: usize = 60;

pub fn script(h: &Heart, rig: &Rig, cycle: &CardiacCycle) -> (Vec<Joint>, Script) {
    let period = cycle.period_s();
    let seconds = period as f32 * SLOWER;
    let joints = rig.joints();
    let mut keys: BTreeMap<&'static str, Vec<_>> = BTreeMap::new();
    let mut flows: Vec<(&str, Vec<[f32; 2]>)> = [("blood-right-in", 9.), ("blood-right-cava", 7.), ("blood-right-out", 9.), ("blood-left-in", 9.), ("blood-left-out", 10.)].map(|(k, _)| (k, vec![])).to_vec();
    for i in 0..=MOMENTS {
        let u = i as f64 / MOMENTS as f64;
        // Just before the end, not the first moment of the next beat.
        let s = cycle.at(period * u.min(1. - 1e-6));
        let t = seconds * u as f32;
        for (joint, k) in rig.keys(&joints, cycle, period * u.min(1. - 1e-6), t) {
            keys.entry(joint).or_default().push(k);
        }
        let gone = |v: Valve| (s.passed(v) / s.stroke_ml()) as f32;
        let share = [gone(Valve::Tricuspid), u as f32, gone(Valve::Pulmonary), gone(Valve::Mitral), gone(Valve::Aortic)];
        for (f, (g, turns)) in flows.iter_mut().zip(share.into_iter().zip([9., 6., 9., 9., 10.])) {
            f.1.push([t, g * turns * FLOW_PERIOD]);
        }
    }
    // The loop closes exactly.
    for v in keys.values_mut() {
        let first = v[0];
        *v.last_mut().unwrap() = oculum_scene::script::Key { t: seconds, ..first };
    }
    for (f, turns) in flows.iter_mut().zip([9., 6., 9., 9., 10.]) {
        f.1.last_mut().unwrap()[1] = turns * FLOW_PERIOD;
    }
    let motion: Vec<Track> = keys.into_iter().map(|(joint, keys)| Track { joint: joint.into(), keys }).collect();
    let flow: Vec<Flow> = flows.into_iter().map(|(p, keys)| Flow { parts: vec![p.into()], keys }).collect();
    let label = |key: &str, parts: &[&str]| Label { key: key.into(), parts: parts.iter().map(|p| (*p).to_string()).collect() };
    let cam = |eye: V3, target: V3, fov: f32| Camera { eye, target, fov, up: V3::Y };
    let still = |p: Phase| cycle.still(p) as f32 * SLOWER;
    let venous = label("deoxygenated-red-cell", &["blood-right-*"]);
    let arterial = label("oxygenated-red-cell", &["blood-left-*"]);
    let valves = [("tricuspid-leaflet", "tricuspid-*"), ("mitral-leaflet", "mitral-*"), ("pulmonary-cusp", "pulmonary-left"), ("aortic-cusp", "aortic-front")].map(|(k, p)| label(k, &[p]));
    let muscle = label("myocardium", &["ventricles-cut", "left-atrium-cut", "right-atrium-cut"]);
    let step = |key: &str, camera: Camera, at: Phase, labels: Vec<Label>| Step {
        key: key.into(), show: vec!["*".into()], camera, seconds, still: still(at), motion: motion.clone(), flow: flow.clone(), labels, ..Default::default()
    };
    let _ = HeartSide::Left;
    let [tri, mit, pul, aor] = valves;
    let near = |r: super::parts::Ring, d: V3, far: f32| cam(r.at + r.out * 8. + d.unit() * far, r.at + r.out * 8., 26.);
    let steps = vec![
        step("blood-route", cam(v3(30., 16., 430.), v3(2., 8., 0.), 25.), Phase::Ejection, vec![venous.clone(), arterial.clone(), tri.clone(), mit.clone(), pul.clone(), aor.clone()]),
        step("blood-right-fill", near(h.tricuspid, v3(0.05, 0.12, 1.), 220.), Phase::RapidFilling, vec![venous.clone(), tri.clone(), muscle.clone()]),
        step("blood-right-eject", near(h.pulmonary, v3(0.1, -0.12, 1.), 230.), Phase::Ejection, vec![venous.clone(), pul.clone(), muscle.clone()]),
        step("blood-left-fill", near(h.mitral, v3(0.45, 0.02, 1.), 230.), Phase::RapidFilling, vec![arterial.clone(), mit.clone(), muscle.clone()]),
        step("blood-left-eject", near(h.aortic, v3(0.35, -0.1, 1.), 250.), Phase::Ejection, vec![arterial.clone(), aor.clone(), muscle]),
        step("blood-cycle", cam(v3(60., 30., 440.), v3(4., 6., 0.), 25.), Phase::RapidFilling, vec![venous, arterial, tri, mit, pul, aor]),
    ];
    (joints, Script { schema: 1, scene: "heart.osc".into(), steps })
}
