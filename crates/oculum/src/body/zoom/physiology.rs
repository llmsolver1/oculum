//! Hands the shared heart and breathing clock to the scene shaders (slots 39 to 54 of
//! `common.wgsl`). The shaders draw these numbers and have no cycle of their own.

use super::{Ladder, calm};
use oculum_physiology::{BloodRoute, Breath, CardiacCycle, CardiacState, HeartSide, Phase, Valve};

pub(super) const SLOTS: usize = 16;

/// Phase named in a pack's level (`"still"`), for the picture that level shows without motion.
pub(super) fn still_phase(name: Option<&str>) -> Option<Phase> {
    Some(match name {
        None => Phase::SlowFilling,
        Some("ejection") => Phase::Ejection,
        Some("filling") => Phase::RapidFilling,
        Some(_) => return None,
    })
}

/// The moment a scene shows: its clock, or without motion the phase its text describes.
pub(super) fn moment(z: &Ladder) -> f64 {
    if calm() { CardiacCycle::RESTING.still(z.current().still) } else { f64::from(z.time) }
}

pub(super) fn slots(seconds: f64) -> [f32; SLOTS] {
    let heart = CardiacCycle::RESTING.at(seconds);
    pack(&heart, Breath::RESTING.at(seconds).fullness)
}

fn pack(heart: &CardiacState, breath: f64) -> [f32; SLOTS] {
    let [left, right] = [HeartSide::Left, HeartSide::Right].map(|side| heart.wall(side));
    [
        heart.beat,
        breath,
        heart.opening(Valve::Mitral),
        heart.opening(Valve::Aortic),
        // Both sides pass the same volume at the same moment, so one shift serves both lines.
        BloodRoute::HEART.shift(heart, HeartSide::Left),
        heart.contraction(),
        left.ventricle.radial,
        left.ventricle.long,
        left.wall_mm,
        right.ventricle.radial,
        right.ventricle.long,
        right.wall_mm,
        left.atrium.radial,
        left.atrium.long,
        right.atrium.radial,
        right.atrium.long,
    ]
    .map(|v| v as f32)
}

#[cfg(test)]
mod tests {
    use super::super::{chain_index, chains, shader};
    use super::*;
    use oculum_physiology::{Chamber, Place};

    const HEART: &str = include_str!("../../../../../apps/web/packs/explore/scenes/heart.wgsl");

    /// Numbers of a WGSL constant: one for a float, three for a vector.
    fn constant(name: &str) -> Vec<f64> {
        let line = HEART.lines().find(|l| l.starts_with(&format!("const {name}")) && l.contains('=')).unwrap();
        let value = line.split_once('=').unwrap().1.split(';').next().unwrap();
        if let Some(inner) = value.trim().strip_prefix("vec3f(") {
            return inner.trim_end_matches(')').split(',').map(|v| v.trim().parse().unwrap()).collect();
        }
        let product: Vec<f64> = value.split('/').map(|v| v.trim().parse().unwrap()).collect();
        vec![product[1..].iter().fold(product[0], |a, b| a / b)]
    }

    fn scene_values(z: &Ladder) -> Vec<f32> {
        let element = shader(z, 1.6, 1.0, 0.0, [0.0; 4]).unwrap().unwrap();
        element.uniform_data().resolve().0.iter().flatten().copied().collect()
    }

    #[test]
    fn the_scene_receives_the_shared_state() {
        let chain = chain_index("heart-flow").unwrap();
        for time in [0.0_f32, 0.12, 0.35, 0.5, 0.77, 3.9] {
            let z = Ladder { active: true, chain, time, ..Default::default() };
            let u = scene_values(&z);
            let heart = CardiacCycle::RESTING.at(f64::from(time));
            let near = |slot: usize, value: f64| assert!((f64::from(u[slot]) - value).abs() < 1e-5, "slot {slot} at {time}");
            near(39, heart.beat);
            near(40, Breath::RESTING.at(f64::from(time)).fullness);
            near(41, heart.opening(Valve::Tricuspid));
            near(42, heart.opening(Valve::Pulmonary));
            near(44, heart.contraction());
            // The shader rebuilds the volumes from the shape.
            let volume = |full: f64, r: usize| full * f64::from(u[r] * u[r] * u[r + 1]);
            for (full, slot, chamber) in [
                (130.0, 45, Chamber::LeftVentricle),
                (150.0, 48, Chamber::RightVentricle),
                (72.0, 51, Chamber::LeftAtrium),
                (65.0, 53, Chamber::RightAtrium),
            ] {
                assert!((volume(full, slot) - heart.volume(chamber)).abs() < 0.01, "{chamber:?}");
            }
        }
    }

    /// The shader's copy of the route puts every cell where the engine puts it.
    #[test]
    fn cells_stand_where_the_engine_says() {
        let route = BloodRoute::HEART;
        assert!((constant("LINE_ML")[0] - route.spacing_ml(&CardiacCycle::RESTING.at(0.0))).abs() < 1e-9);
        assert_eq!((constant("VEIN_ML")[0], constant("ARTERY_ML")[0]), (route.vein_ml, route.artery_ml));
        assert!(HEART.contains("select(150.0 * U(48u) * U(48u) * U(49u), 130.0 * U(45u) * U(45u) * U(46u), left)"));
        assert!(HEART.contains("select(65.0 * U(53u) * U(53u) * U(54u), 72.0 * U(51u) * U(51u) * U(52u), left)"));
        assert!(HEART.contains("return ((3.0 * f - 4.5) * f + 2.5) * f;"));
        assert!(HEART.contains("let queue = (moved - first + j) * LINE_ML;"));
        for i in 0..40 {
            let heart = CardiacCycle::RESTING.at(f64::from(i) * 0.0213);
            for (side, atrium, ventricle) in [
                (HeartSide::Right, Chamber::RightAtrium, Chamber::RightVentricle),
                (HeartSide::Left, Chamber::LeftAtrium, Chamber::LeftVentricle),
            ] {
                let moved = route.shift(&heart, side);
                // From the artery back to the veins, as the engine lists them.
                let drawn: Vec<(Place, f64)> = (0..24)
                    .rev()
                    .filter_map(|k| {
                        let queue = (moved.fract() + f64::from(k) - 9.0) * route.spacing_ml(&heart);
                        let (atrium, ventricle) = (heart.volume(atrium), heart.volume(ventricle));
                        let (place, f) = if queue >= ventricle {
                            (Place::Artery, (queue - ventricle) / route.artery_ml)
                        } else if queue >= 0.0 {
                            (Place::Ventricle, queue / ventricle)
                        } else if -queue <= atrium {
                            (Place::Atrium, 1.0 + queue / atrium)
                        } else {
                            (Place::Vein, 1.0 + (queue + atrium) / route.vein_ml)
                        };
                        (0.0..=1.0).contains(&f).then_some((place, f))
                    })
                    .collect();
                let cells = route.cells(&heart, side);
                assert_eq!(drawn.len(), cells.len(), "24 places are enough");
                for (d, c) in drawn.iter().zip(&cells) {
                    assert!(d.0 == c.place && (d.1 - c.along).abs() < 1e-6, "{d:?} {c:?}");
                }
            }
        }
    }

    /// SCENES-24 and DOCS-28: without motion, both "ejects" steps showed the valves of filling.
    #[test]
    fn a_still_picture_shows_the_phase_the_step_is_about() {
        // The guide shows the same beat more slowly, one beat per step.
        let script = include_str!("../../../../../apps/web/packs/zoom-heart-flow/beat.json");
        let script = oculum_scene::script::Script::parse(script).unwrap();
        let mut seen = 0;
        for level in chains()[chain_index("heart-flow").unwrap()].levels {
            let step = &script.steps[script.step(level.key).unwrap()];
            let heart = CardiacCycle::RESTING.at(f64::from(step.still / step.seconds) * CardiacCycle::RESTING.period_s());
            let (inlet, outlet) = (heart.opening(Valve::Mitral), heart.opening(Valve::Aortic));
            match level.key {
                "blood-right-fill" | "blood-left-fill" => assert!(inlet > 0.9 && outlet == 0.0, "{}", level.key),
                "blood-right-eject" | "blood-left-eject" => assert!(inlet == 0.0 && outlet > 0.9, "{}", level.key),
                _ => continue,
            }
            seen += 1;
        }
        assert_eq!(seen, 4);
        assert!(still_phase(Some("upside-down")).is_none(), "an unknown phase is an error in the pack");
    }

    /// SCENES-21 and SCENES-26: the drawn shapes hold the volumes the engine names.
    #[test]
    fn drawn_chambers_have_life_size() {
        let mm = constant("HEART_MM")[0];
        for (name, ml, tolerance) in [("LV_R", 130.0, 0.03), ("LA_R", 72.0, 0.05), ("RA_R", 65.0, 0.03), ("RV_R", 150.0, 0.08)] {
            let r = constant(name);
            let drawn = 4.0 / 3.0 * std::f64::consts::PI * r[0] * r[1] * r[2] * (mm / 10.0).powi(3);
            assert!((drawn / ml - 1.0).abs() < tolerance, "{name}: {drawn} ml");
        }
        // The length of the ventricle, which the engine uses for the descent of its base.
        assert!((2.0 * constant("LV_R")[1] * mm - 101.0).abs() < 1.0);
        assert!((2.0 * constant("RV_R")[1] * mm - 93.0).abs() < 1.0);
        // The ruler of every level that this scene draws.
        let guide = chains()[chain_index("heart-flow").unwrap()].levels.iter().filter(|l| l.key != "blood-lungs");
        let ventricle = chains()[chain_index("heart").unwrap()].levels.iter().filter(|l| l.key == "left-ventricle");
        for level in guide.chain(ventricle) {
            let height = f64::from(2.0 * level.dist * 17_f32.to_radians().tan()) * mm / 1000.0;
            assert!((height - f64::from(level.span)).abs() < 0.002, "{}: {height} m", level.key);
        }
    }

    /// SCENES-25: the great vessels were transposed. The picture is seen from the front, so the
    /// patient's left is at +x and the front at +z.
    #[test]
    fn the_pulmonary_trunk_crosses_in_front_of_the_aorta_to_the_left() {
        let [aortic, pulmonary, from, bend, trunk, end] =
            ["AORTIC", "PULMONARY", "OUTFLOW ", "OUTFLOW_BEND", "TRUNK ", "TRUNK_END"].map(|n| constant(n.trim_end()));
        assert!(pulmonary[2] > aortic[2] + 0.2, "the pulmonary valve lies in front");
        assert!(pulmonary[0] > aortic[0] && pulmonary[1] > aortic[1], "to the left of the aortic valve and above it");
        assert!(from[0] < aortic[0] && bend[2] > aortic[2] && trunk[0] > aortic[0] + 0.2, "it crosses from right to left");
        assert!(end[2] < pulmonary[2] - 0.2 && end[1] > pulmonary[1], "it climbs backwards to its division");
        // Chambers on their own side.
        assert!(constant("LV_AT")[0] > 0.0 && constant("LA_AT")[0] > 0.0 && constant("RV_AT")[0] < 0.0 && constant("RA_AT")[0] < 0.0);
        assert!(constant("MITRAL")[0] > constant("TRICUSPID")[0]);
    }

    /// The mesh heart of the atlas beats by two short curves instead of the slots. They have to
    /// stay close to the engine, or the atlas and the guide show different heartbeats.
    #[test]
    fn the_mesh_heart_follows_the_same_cycle() {
        let model = include_str!("../model.wgsl");
        for line in [
            "let phase=fract(t*camera.cardiac.w);",
            "let squeeze=smoothstep(0.03,0.34,phase)*(1.0-0.75*smoothstep(0.51,0.73,phase)-0.25*smoothstep(0.87,1.0,phase));",
            "let atrial=smoothstep(0.87,0.97,phase)+1.0-smoothstep(0.0,0.10,phase);",
        ] {
            assert!(model.contains(line), "update this test together with the shader: {line}");
        }
        let step = |a: f64, b: f64, x: f64| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let cycle = CardiacCycle::RESTING;
        for i in 0..200 {
            let phase = f64::from(i) / 200.0;
            let heart = cycle.at(phase * cycle.period_s());
            let squeeze = step(0.03, 0.34, phase) * (1.0 - 0.75 * step(0.51, 0.73, phase) - 0.25 * step(0.87, 1.0, phase));
            assert!((squeeze - heart.contraction()).abs() < 0.06, "{phase}: {squeeze} {}", heart.contraction());
            let atrial = step(0.87, 0.97, phase) + 1.0 - step(0.0, 0.10, phase);
            assert!(atrial < 0.02 || heart.phase == oculum_physiology::Phase::AtrialSystole || phase <= 0.10);
        }
    }

    /// No scene keeps a heartbeat of its own (STATE-15).
    #[test]
    fn scenes_have_no_cycle_of_their_own() {
        assert!(!HEART.contains("0.95)") || !HEART.contains("fract(T() / 0.95)"));
        for (key, source) in super::super::SHADERS {
            for old in ["T() / 0.95", "6.7*T()", "T() * 6.2832 / 4.5", "sin(5.2*T())"] {
                assert!(!source.contains(old), "{key} still has {old}");
            }
        }
        let common = super::super::COMMON;
        assert!(common.contains("fn pulse(") && common.contains("fn breathing("));
    }
}
