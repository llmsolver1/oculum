//! Bone chips and droplets thrown from a tool. Each one is worked out from the time alone, so the
//! same moment always gives the same picture and nothing has to be remembered.
use crate::format::Scene;
use crate::math::{Quat, V3, v3};
use crate::script::{Script, Step};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spray {
    /// The joint it comes from. For a saw that is usually the bone, at the mouth of the cut: the tip
    /// of the blade is inside the bone and hides the pieces. Where a guide block covers the mouth,
    /// start in front of the block's slot.
    pub joint: String,
    /// Where it comes from and where to, in the rest pose. It moves with the joint.
    pub at: V3,
    pub dir: V3,
    pub kind: SprayKind,
    /// Seconds.
    pub from: f32,
    pub to: f32,
    /// Pieces per second.
    pub rate: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SprayKind {
    BoneDust,
    Drops,
}
/// One piece in the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mote {
    pub kind: SprayKind,
    pub at: V3,
    /// mm per second.
    pub velocity: V3,
    /// Radius in mm.
    pub size: f32,
    /// Chooses its shape; the same for the whole flight.
    pub seed: f32,
    pub age: f32,
}
/// Most pieces in one picture. The oldest sprays in the list win.
pub const MAX_MOTES: usize = 512;

struct Flight {
    speed: f32,
    /// Half angle of the cone as a tangent.
    spread: f32,
    /// How fast the air stops it, per second.
    drag: f32,
    life: f32,
    size: [f32; 2],
}
/// Weaker than real gravity: tools move slowly in a guide, and at full speed nobody would see the
/// pieces fall. Together with a short life it keeps the cloud near the cut.
const FALL: f32 = 900.;
impl SprayKind {
    /// Longest time in seconds that a piece is in the air.
    pub fn life(self) -> f32 {
        self.flight().life
    }
    fn flight(self) -> Flight {
        match self {
            SprayKind::BoneDust => Flight { speed: 200., spread: 0.75, drag: 3.2, life: 0.55, size: [0.22, 0.95] },
            SprayKind::Drops => Flight { speed: 200., spread: 0.45, drag: 0.7, life: 0.6, size: [0.25, 0.75] },
        }
    }
}
fn random(spray: usize, piece: u32, salt: u32) -> f32 {
    let mut h = piece.wrapping_mul(0x9e37_79b1) ^ (spray as u32 + 1).wrapping_mul(0x85eb_ca77) ^ salt.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 0xff_ffff) as f32 / 16_777_216.
}

/// The pieces in the air at `t`. In a loop, those thrown shortly before its end are still falling
/// when it starts again.
pub fn motes(script: &Script, scene: &Scene, step: usize, t: f32) -> Vec<Mote> {
    let s: &Step = &script.steps[step];
    let mut out = vec![];
    for (n, spray) in s.sprays.iter().enumerate() {
        let Some(joint) = scene.joint(&spray.joint) else { continue };
        let flight = spray.kind.flight();
        let laps: &[f32] = if s.once || s.seconds <= 0. { &[0.] } else { &[0., 1.] };
        for lap in laps {
            let now = t + lap * s.seconds;
            let first = ((now - flight.life - spray.from) * spray.rate).floor().max(0.) as u32;
            let last = ((now.min(spray.to) - spray.from) * spray.rate).ceil().max(0.) as u32;
            for k in first..last {
                let pick = |salt| random(n, k, salt);
                let born = spray.from + (k as f32 + pick(0)) / spray.rate;
                let age = now - born;
                if !(0. ..flight.life).contains(&age) || born > spray.to || out.len() >= MAX_MOTES {
                    continue;
                }
                let tool = script.joint_at(scene, step, born, joint);
                let forward = tool.direction(spray.dir).unit();
                let side = forward.cross(if forward.y.abs() < 0.9 { V3::Y } else { V3::X }).unit();
                let turn = Quat { v: forward * (pick(1) * std::f32::consts::PI).sin(), w: (pick(1) * std::f32::consts::PI).cos() };
                let aim = forward + turn.rotate(side) * (flight.spread * pick(2).sqrt());
                let throw = aim.unit() * (flight.speed * (0.35 + 0.95 * pick(3)));
                // Drag, then falling.
                let slowed = (-flight.drag * age).exp();
                let at = tool.apply(spray.at) + throw * ((1. - slowed) / flight.drag) - V3::Y * (0.5 * FALL * age * age);
                // Many small, few large; they vanish by shrinking.
                let size = flight.size[0] + (flight.size[1] - flight.size[0]) * pick(4).powi(2);
                let leave = ((flight.life - age) / (flight.life * 0.25)).min(1.);
                out.push(Mote {
                    kind: spray.kind,
                    at,
                    velocity: throw * slowed - v3(0., FALL * age, 0.),
                    size: size * leave,
                    seed: pick(5),
                    age,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::tests::tetrahedron;
    fn sprayed(once: bool) -> Script {
        let json = r#"{"schema":1,"scene":"t.osc","steps":[{"key":"cut","show":["tet"],"seconds":4,
            "camera":{"eye":[0,0,500],"target":[0,0,0],"fov":24},
            "motion":[{"joint":"tibia","keys":[{"t":0},{"t":2,"shift":[0,40,0]},{"t":4}]}],
            "sprays":[{"joint":"tibia","at":[0,5,0],"dir":[1,0,0],"kind":"bone-dust","from":1,"to":3.9,"rate":80}]}]}"#;
        let mut s = Script::parse(json).unwrap();
        s.steps[0].once = once;
        s
    }
    #[test]
    fn pieces_leave_the_tool_fall_and_vanish() {
        let (s, scene) = (sprayed(true), tetrahedron());
        assert_eq!(s.problems(&scene), Vec::<String>::new());
        let at = |t| s.frame(&scene, 0, t, None).motes;
        assert!(at(0.99).is_empty() && at(4.).len() > 30);
        let air = at(2.);
        assert!((38..=50).contains(&air.len()), "{}", air.len());
        let young = air.iter().min_by(|a, b| a.age.total_cmp(&b.age)).unwrap();
        // The tool has risen by about 40 mm by then.
        assert!((young.at - v3(0., 45., 0.)).len() < 8. && young.velocity.x > 0., "{young:?}");
        assert!(air.iter().filter(|m| m.age > 0.4).all(|m| m.velocity.y < 0.));
        let far = air.iter().filter(|m| (m.at - v3(0., 45., 0.)).len() > 150.).count();
        assert!(far * 8 < air.len(), "{far} pieces far from the tool");
        assert_eq!(at(2.), at(2.), "the same moment, the same picture");
        assert!(air.iter().all(|m| m.size > 0. && m.size < 1.));
    }
    #[test]
    fn a_piece_follows_a_smooth_path_through_the_restart() {
        let (s, scene) = (sprayed(false), tetrahedron());
        let near = |t: f32, seed: f32| s.frame(&scene, 0, t, None).motes.into_iter().find(|m| m.seed == seed);
        let last = s.frame(&scene, 0, 3.9999, None).motes;
        assert!(last.len() > 30);
        for m in last.iter().filter(|m| m.age < 0.5) {
            let next = near(0.0001, m.seed).expect("still in the air after the restart");
            assert!((next.at - m.at).len() < 0.5);
        }
    }
}
