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
    // Part and lengths of the pattern that pass in a beat.
    const FLOWS: [(&str, f32); 7] = [("blood-right-cava", 7.), ("blood-right-atrium", 8.), ("blood-right-ventricle", 14.), ("blood-right-artery", 9.), ("blood-left-atrium", 8.), ("blood-left-ventricle", 14.), ("blood-left-aorta", 10.)];
    let mut flows: Vec<(&str, Vec<[f32; 2]>)> = FLOWS.map(|(k, _)| (k, vec![])).to_vec();
    for i in 0..=MOMENTS {
        let u = i as f64 / MOMENTS as f64;
        // Just before the end, not the first moment of the next beat.
        let s = cycle.at(period * u.min(1. - 1e-6));
        let t = seconds * u as f32;
        for (joint, k) in rig.keys(&joints, cycle, period * u.min(1. - 1e-6), t) {
            keys.entry(joint).or_default().push(k);
        }
        let gone = |v: Valve| (s.passed(v) / s.stroke_ml()) as f32;
        // Blood keeps coming back into the atria while the inlet valves are shut.
        let back = |side: HeartSide| ((s.returned(side) - cycle.at(0.).returned(side)) / s.stroke_ml()) as f32;
        let (right, left) = (back(HeartSide::Right), back(HeartSide::Left));
        // In a ventricle it moves while one of the two valves is open.
        let through = |a: Valve, b: Valve| (gone(a) + gone(b)) * 0.5;
        let share = [right, right, through(Valve::Tricuspid, Valve::Pulmonary), gone(Valve::Pulmonary), left, through(Valve::Mitral, Valve::Aortic), gone(Valve::Aortic)];
        for (f, (g, (_, turns))) in flows.iter_mut().zip(share.into_iter().zip(FLOWS)) {
            f.1.push([t, g * turns * FLOW_PERIOD]);
        }
    }
    // The loop closes exactly.
    for v in keys.values_mut() {
        let first = v[0];
        *v.last_mut().unwrap() = oculum_scene::script::Key { t: seconds, ..first };
    }
    for (f, (_, turns)) in flows.iter_mut().zip(FLOWS) {
        f.1.last_mut().unwrap()[1] = turns * FLOW_PERIOD;
    }
    let motion: Vec<Track> = keys.into_iter().map(|(joint, keys)| Track { joint: joint.into(), keys }).collect();
    let flow: Vec<Flow> = flows.into_iter().map(|(p, keys)| Flow { parts: vec![p.into()], keys }).collect();
    let label = |key: &str, parts: &[&str]| Label { key: key.into(), parts: parts.iter().map(|p| (*p).to_string()).collect() };
    let cam = |eye: V3, target: V3, fov: f32| Camera { eye, target, fov, up: V3::Y };
    let still = |p: Phase| cycle.still(p) as f32 * SLOWER;
    let venous = label("deoxygenated-red-cell", &["blood-right-*"]);
    let arterial = label("oxygenated-red-cell", &["blood-left-*"]);
    let valves = [("tricuspid-leaflet", "tricuspid-*"), ("mitral-leaflet", "mitral-*"), ("pulmonary-cusp", "pulmonary-*")].map(|(k, p)| label(k, &[p]));
    let muscle = label("myocardium", &["ventricles-cut", "left-atrium-cut", "right-atrium-cut"]);
    let lung = ["cell-*", "oxygen-*", "dioxide-*", "alveolar-wall", "capillary-wall"];
    let list = |p: &[&str]| p.iter().map(|p| (*p).to_string()).collect::<Vec<String>>();
    // `long`: the left heart in its long axis.
    let step = |key: &str, long: bool, camera: Camera, at: Phase, labels: Vec<Label>| {
        let mut hide = list(&lung);
        if !long {
            hide.push("long-*".into());
        }
        let show = if long { list(&["long-*", "blood-left-*"]) } else { list(&["*"]) };
        let hide = if long { vec![] } else { hide };
        Step { key: key.into(), show, hide, camera, seconds, still: still(at), moves_like: (key != "blood-route").then(|| "blood-route".into()), motion: motion.clone(), flow: flow.clone(), labels, ..Default::default() }
    };
    let [tri, mit, pul] = valves;
    let near = |r: super::parts::Ring, d: V3, far: f32| cam(r.at + r.out * 8. + d.unit() * far, r.at + r.out * 8., 26.);
    // From the right and a little below, square to the cut.
    let axis = |far: f32, at: V3| cam(at + super::parts::LONG_AXIS * far, at, 26.);
    let long = |l: Label| Label { parts: l.parts.iter().map(|p| format!("long-{p}")).collect(), ..l };
    let wall = label("myocardium", &["long-ventricles-cut", "long-left-atrium-cut"]);
    let (exchange, fades) = super::lung::motion();
    let middle = super::lung::AT;
    let steps = vec![
        step("blood-route", false, cam(v3(30., 16., 430.), v3(2., 8., 0.), 25.), Phase::IsovolumicRelaxation, vec![venous.clone(), arterial.clone(), tri.clone(), mit.clone(), pul.clone()]),
        step("blood-right-fill", false, near(h.tricuspid, v3(0.05, 0.12, 1.), 220.), Phase::RapidFilling, vec![venous.clone(), tri.clone(), muscle.clone()]),
        step("blood-right-eject", false, near(h.pulmonary, v3(0.1, -0.12, 1.), 230.), Phase::Ejection, vec![venous.clone(), pul.clone(), muscle]),
        Step {
            key: "blood-lungs".into(),
            show: list(&lung),
            camera: cam(middle + v3(24., 14., 330.), middle + v3(0., 14., 0.), 26.),
            seconds: super::lung::SECONDS,
            still: 2.2,
            motion: exchange,
            fades,
            labels: vec![
                label("deoxygenated-red-cell", &["cell-0-dark", "cell-1-dark", "cell-2-dark"]), label("oxygenated-red-cell", &["cell-6-bright", "cell-7-bright", "cell-8-bright"]),
                label("alveolar-wall", &["alveolar-wall"]), label("capillary-wall", &["capillary-wall"]), label("oxygen", &["oxygen-*"]), label("carbon-dioxide", &["dioxide-*"]),
            ],
            ..Default::default()
        },
        step("blood-left-fill", true, axis(250., v3(8., -2., -14.)), Phase::RapidFilling, vec![arterial.clone(), long(mit.clone()), wall.clone()]),
        step("blood-left-eject", true, axis(270., v3(4., 10., -8.)), Phase::Ejection, vec![arterial.clone(), label("aortic-cusp", &["long-aortic-*"]), wall]),
        step("blood-cycle", false, cam(v3(60., 30., 440.), v3(4., 6., 0.), 25.), Phase::IsovolumicRelaxation, vec![venous, arterial, tri, mit, pul]),
    ];
    let mut joints = joints;
    joints.extend(super::lung::joints());
    (joints, Script { schema: 1, scene: "heart.osc".into(), steps })
}
