//! The operation plan. Every cut, guide, implant and measurement in the scene comes from here.
use super::bones::Bones;
use super::tissue::Tissue;
use crate::import;
use crate::solid::{Plane, Solid};
use oculum_scene::math::{Quat, Rigid, V3, v3};

/// Implant and cement dimensions in mm.
pub mod size {
    /// Metal at the distal and posterior condyles.
    pub const FEMORAL_METAL: f32 = 9.;
    pub const ANTERIOR_METAL: f32 = 6.;
    /// Radius of the condyles of the femoral component at the back.
    pub const ROUND: f32 = 21.;
    pub const CEMENT: f32 = 1.;
    /// Bone removed from the distal femur, cartilage included.
    pub const DISTAL_CUT: f32 = FEMORAL_METAL + CEMENT;
    /// Below the unworn lateral plateau, cartilage included.
    pub const TIBIAL_CUT: f32 = 10.;
    pub const TRAY: f32 = 2.5;
    pub const PATELLA_LEFT: f32 = 14.5;
    pub const BUTTON: f32 = 8.5;
    /// External rotation of the femoral component to the posterior condylar line, degrees.
    pub const EXTERNAL_ROTATION: f32 = 3.;
    pub const BOX_HALF: f32 = 9.5;
    pub const BOX_HEIGHT: f32 = 15.;
    pub const SAW: f32 = 1.27;
}

/// Right-handed frame: `x` medial (patient's left), `y` up the mechanical axis, `z` front.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
impl Frame {
    /// `front` is made square to `up`.
    pub fn new(o: V3, up: V3, front: V3) -> Frame {
        let y = up.unit();
        let z = (front - y * front.dot(y)).unit();
        Frame { o, x: y.cross(z), y, z }
    }
    pub fn local(&self, p: V3) -> V3 {
        let d = p - self.o;
        v3(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }
    pub fn world(&self, p: V3) -> V3 {
        self.o + self.dir(p)
    }
    pub fn dir(&self, p: V3) -> V3 {
        self.x * p.x + self.y * p.y + self.z * p.z
    }
    /// Moves a solid modelled in this frame into the scene.
    pub fn place(&self, s: Solid) -> Solid {
        s.placed(self.rigid())
    }
    pub fn rigid(&self) -> Rigid {
        // Rotation matrix to quaternion; the largest component keeps it stable.
        let m = [[self.x.x, self.y.x, self.z.x], [self.x.y, self.y.y, self.z.y], [self.x.z, self.y.z, self.z.z]];
        let t = m[0][0] + m[1][1] + m[2][2];
        let q = if t > 0. {
            let s = (t + 1.).sqrt() * 2.;
            [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, 0.25 * s]
        } else {
            let i = (0..3).max_by(|&a, &b| m[a][a].total_cmp(&m[b][b])).unwrap();
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let s = (1. + m[i][i] - m[j][j] - m[k][k]).sqrt() * 2.;
            let mut q = [0.; 4];
            q[i] = 0.25 * s;
            q[j] = (m[j][i] + m[i][j]) / s;
            q[k] = (m[k][i] + m[i][k]) / s;
            q[3] = (m[k][j] - m[j][k]) / s;
            q
        };
        Rigid { q: Quat::from(q), p: self.o }
    }
}

pub struct Plan {
    pub hip: V3,
    pub knee: V3,
    pub ankle: V3,
    /// On the distal cut, centred between the condyles, rotated for the component.
    pub femur: Frame,
    /// On the tibial cut, centred on the plateau, turned to the tubercle.
    pub tibia: Frame,
    /// On the patellar cut; `z` points to the front of the bone.
    pub patella: Frame,
    // Femoral cuts in the femoral frame, measured from the distal cut plane.
    pub anterior: f32,
    pub posterior: f32,
    pub distal_femur: Plane,
    pub anterior_femur: Plane,
    pub posterior_femur: Plane,
    pub anterior_chamfer: Plane,
    pub posterior_chamfer: Plane,
    pub tibial: Plane,
    pub patellar: Plane,
    /// Axis through the centres of the posterior condyles, medial then lateral.
    pub flexion: [V3; 2],
    pub epicondyles: [V3; 2],
    pub notes: Vec<(String, f32)>,
}

/// Point of `points` furthest along `dir`.
fn extreme(points: &[V3], dir: V3) -> V3 {
    *points.iter().max_by(|a, b| a.dot(dir).total_cmp(&b.dot(dir))).unwrap()
}
/// Least-squares sphere through points.
fn sphere(points: &[V3]) -> (V3, f32) {
    let c0 = points.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / points.len() as f32);
    let mut a = [[0f64; 5]; 4];
    for &p in points {
        let d = p - c0;
        let r = [f64::from(d.x), f64::from(d.y), f64::from(d.z), 1.];
        let b = f64::from(d.dot(d));
        for i in 0..4 {
            for j in 0..4 {
                a[i][j] += r[i] * r[j];
            }
            a[i][4] += r[i] * b;
        }
    }
    for i in 0..4 {
        let p = (i..4).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs())).unwrap();
        a.swap(i, p);
        for j in 0..4 {
            if j != i {
                let f = a[j][i] / a[i][i];
                for k in i..5 {
                    a[j][k] -= f * a[i][k];
                }
            }
        }
    }
    let s: [f64; 4] = std::array::from_fn(|i| a[i][4] / a[i][i]);
    let c = v3(s[0] as f32 * 0.5, s[1] as f32 * 0.5, s[2] as f32 * 0.5);
    (c0 + c, (s[3] as f32 + c.dot(c)).sqrt())
}
/// Circle in the YZ plane that drops outliers.
fn circle(points: &[V3], keep: f32) -> (V3, f32) {
    // A sphere needs depth; mirrored copies at two depths make the plane case solvable.
    let mut p = points.to_vec();
    let mut s = (V3::ZERO, 0.);
    for _ in 0..8 {
        let both: Vec<V3> = p.iter().flat_map(|q| [v3(-1., q.y, q.z), v3(1., q.y, q.z)]).collect();
        let (c, r) = sphere(&both);
        s = (c, (r * r - 1.).max(0.).sqrt());
        let mut d: Vec<f32> = p.iter().map(|q| ((*q - v3(0., s.0.y, s.0.z)).len() - s.1).abs()).collect();
        d.sort_by(f32::total_cmp);
        let limit = d[((d.len() - 1) as f32 * keep) as usize].max(0.4);
        p.retain(|q| ((*q - v3(0., s.0.y, s.0.z)).len() - s.1).abs() <= limit);
        if p.len() < 12 {
            break;
        }
    }
    s
}
/// Sphere fit that drops outliers.
fn round_part(points: &[V3], keep: f32) -> (V3, f32) {
    let mut p = points.to_vec();
    let mut s = sphere(&p);
    for _ in 0..8 {
        let mut d: Vec<f32> = p.iter().map(|q| ((*q - s.0).len() - s.1).abs()).collect();
        d.sort_by(f32::total_cmp);
        let limit = d[((d.len() - 1) as f32 * keep) as usize].max(0.25);
        p.retain(|q| ((*q - s.0).len() - s.1).abs() <= limit);
        if p.len() < 12 {
            break;
        }
        s = sphere(&p);
    }
    s
}

impl Plan {
    pub fn new(bones: &Bones, t: &Tissue, body: &str) -> Plan {
        use size::*;
        let mut notes = vec![];
        let mut note = |k: &str, v: f32| notes.push((k.to_string(), v));
        let long = |n: &str| import::obj(format!("{body}/right-leg/bone--{n}.r.obj"));
        // Hip: centre of the femoral head.
        let head: Vec<V3> = long("femur").v.into_iter().filter(|p| p.y > 845. && p.x > -76.).collect();
        let (hip, r) = round_part(&head, 0.85);
        let hip = bones.thigh.apply(hip);
        note("femoral head diameter", 2. * r * bones.thigh.scale);
        // Ankle: middle of the lower tibial joint surface.
        let low: Vec<V3> = long("tibia").v.into_iter().filter(|p| p.y > 84. && p.y < 100.).collect();
        let ankle = bones.leg.apply(low.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / low.len() as f32));

        // Unworn joint surface: bone plus cartilage, sampled as points.
        let covered = |bone: &Solid, carts: &[&str]| -> Vec<V3> {
            let c: Vec<Solid> = carts.iter().map(|k| t.cartilage[k].solid.clone()).collect();
            let s = Solid::all(std::iter::once(bone.clone()).chain(c));
            let mut b = bone.b;
            b.min.y = b.min.y.max(-60.);
            b.max.y = b.max.y.min(60.);
            s.within(b).dual(1.2).v
        };
        let fem = covered(&bones.femur, &["femur"]);
        let tib = covered(&bones.tibia, &["tibia-medial", "tibia-lateral"]);
        let side = |v: &[V3], medial: bool, f: &dyn Fn(V3) -> bool| -> Vec<V3> { v.iter().copied().filter(|&p| (p.x > 2.) == medial && f(p)).collect() };

        // Knee centre between the condyles at the joint; mechanical axis from there to the hip.
        let first_up = (hip - v3(1., 0., 0.)).unit();
        // The slopes into the notch do not count.
        let lowest = |down: V3| [true, false].map(|m| extreme(&side(&fem, m, &|p| p.y < 5. && (p.x - 2.).abs() > 11.), down));
        let ends = lowest(-first_up);
        // Side to side it is the middle of the notch, not of the lowest points.
        let notch = {
            let level = (ends[0] + ends[1]) * 0.5;
            let mut mid = vec![];
            for i in 0..6 {
                for j in 0..5 {
                    let q = |x: f32| v3(x, level.y + 6. + i as f32 * 2., -14. + j as f32 * 3.);
                    let wall = |s: f32| (0..56).map(|k| k as f32 * 0.5 * s).find(|&x| bones.femur.at(q(x)) < 0.);
                    if let (Some(a), Some(b)) = (wall(1.), wall(-1.)) && a - b > 8. {
                        mid.push((a + b) * 0.5);
                    }
                }
            }
            assert!(mid.len() > 8, "the notch was not found");
            mid.sort_by(f32::total_cmp);
            mid[mid.len() / 2]
        };
        let knee = V3 { x: notch, ..(ends[0] + ends[1]) * 0.5 } + first_up * 8.;
        let up = (hip - knee).unit();
        let ends = lowest(-up);
        let posterior = [true, false].map(|m| extreme(&side(&fem, m, &|p| p.y < 22.), v3(0., 0., -1.)));
        let line = (posterior[0] - posterior[1]).unit();
        // Turned outward (lateral side back) from the posterior condylar line. In a right knee
        // seen from the front, medial is +X, so this is a positive turn about the upward axis.
        let front0 = line.cross(up);
        let front = Quat::axis_deg(up, -EXTERNAL_ROTATION).rotate(front0);
        let deepest = ends.iter().map(|p| (*p - knee).dot(-up)).fold(f32::MIN, f32::max);
        let mut o = knee - up * (deepest - DISTAL_CUT);
        let f0 = Frame::new(o, up, front);
        // Centre on the bone between the condyles.
        let xs: Vec<f32> = fem.iter().map(|&p| f0.local(p)).filter(|p| p.y.abs() < 6.).map(|p| p.x).collect();
        let (lo, hi) = xs.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        // The component covers the bone, but stays within 3 mm of the notch.
        o = f0.world(v3(((lo + hi) * 0.5).clamp(-3., 3.), 0., 0.));
        note("bone centre beside the notch", (lo + hi) * 0.5);
        for (name, e) in ["medial", "lateral"].into_iter().zip(ends) {
            note(&format!("distal bone removed, {name}"), -f0.local(e).y);
            note(&format!("lowest point from the middle, {name}"), f0.local(e).x);
        }
        let femur = Frame { o, ..f0 };
        note("femur width at the distal cut", hi - lo);
        // Posterior cut: metal plus cement in front of the average posterior condyle.
        let back = posterior.map(|p| femur.local(p).z);
        let posterior_z = (back[0] + back[1]) * 0.5 + FEMORAL_METAL + CEMENT;
        note("posterior bone removed, medial", posterior_z - back[0]);
        note("posterior bone removed, lateral", posterior_z - back[1]);
        // Anterior cut: just in front of the shaft's front cortex, so the bone is not notched.
        let cortex = fem.iter().map(|&p| femur.local(p)).filter(|p| p.y > 38. && p.y < 48.).map(|p| p.z).fold(f32::MIN, f32::max);
        let anterior_z = cortex + 0.8;
        note("front to back between the cuts", anterior_z - posterior_z);
        let plane = |p: V3, n: V3| Plane::through(femur.world(p), femur.dir(n));
        let (ca, cp) = (9.5, 10.5);

        // Tibia: square to its own mechanical axis, no slope.
        let spine = side(&tib, true, &|p| p.y > -20. && p.x < 12.).into_iter().chain(side(&tib, false, &|p| p.y > -20. && p.x > -12.)).collect::<Vec<_>>();
        let top = spine.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / spine.len() as f32);
        let tib_up = (top - ankle).unit();
        let near = |m: bool| side(&tib, m, &|p| p.x.abs() > 14. && p.x.abs() < 28. && p.z.abs() < 14. && p.y > -28.);
        // Lowest point of the dish: the plateau level a stylus touches.
        let level = |m: bool| {
            let v = near(m);
            let mut h: Vec<f32> = v.iter().map(|p| p.dot(tib_up)).collect();
            h.sort_by(f32::total_cmp);
            // Upper surface only.
            let top = h[h.len() - 1];
            h.retain(|&x| x > top - 6.);
            h[h.len() / 5]
        };
        let lateral = level(false);
        note("lateral minus medial plateau height", lateral - level(true));
        let tibial_d = lateral - TIBIAL_CUT;
        let cut_points: Vec<V3> = tib.iter().copied().filter(|p| (p.dot(tib_up) - tibial_d).abs() < 1.2).collect();
        let c = cut_points.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / cut_points.len() as f32);
        let c = c + tib_up * (tibial_d - c.dot(tib_up));
        // Turned to the inner third of the tibial tubercle.
        let tubercle = extreme(&tib.iter().copied().filter(|p| p.y < -44. && p.y > -58.).collect::<Vec<_>>(), V3::Z) + v3(5., 0., 0.);
        let to_tubercle = tubercle - c;
        let front_t = (to_tubercle - tib_up * to_tubercle.dot(tib_up)).unit().lerp(front, 0.55);
        let tibia = Frame::new(c, tib_up, front_t);
        // Middle of the cut surface from side to side, moved up to 3 mm towards the axis.
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for i in -100..=100 {
            for k in -40..=40 {
                let x = i as f32 * 0.5;
                if bones.tibia.at(tibia.world(v3(x, -0.5, k as f32 * 0.75))) < 0. {
                    (lo, hi) = (lo.min(x), hi.max(x));
                }
            }
        }
        let middle = (lo + hi) * 0.5;
        let shift = middle + (tibia.local(ankle).x - middle).clamp(-3., 3.);
        note("shin width at the cut", hi - lo);
        note("middle of the shin beside the first guess", middle);
        let tibia = Frame { o: tibia.world(v3(shift, 0., 0.)), ..tibia };
        note("ankle from the axis of the tray", tibia.local(ankle).x);

        note("tray turned from the inner third of the tubercle, degrees", {
            let q = tibia.local(tubercle);
            q.x.atan2(q.z).to_degrees()
        });

        // Patella: flat cut parallel to its front surface.
        let pat = bones.patella.dual(1.);
        let (pc, axes) = super::band::principal(&pat.v);
        let mut n = axes[2].1;
        if n.z < 0. {
            n = -n;
        }
        let face = extreme(&pat.v, n).dot(n);
        let cart_back = t.cartilage["patella"].solid.dual(1.).v;
        note("patella thickness with cartilage", face - cart_back.iter().map(|p| p.dot(n)).fold(f32::MAX, f32::min));
        let pd = face - PATELLA_LEFT;
        let pc = pc + n * (pd - pc.dot(n));
        let patella = Frame::new(pc, Frame::new(pc, n, V3::Y).z, n);

        // Flexion axis: circles through the back of each condyle, seen from the side.
        let flexion = [true, false].map(|m| {
            let crest = femur.local(posterior[usize::from(!m)]).x;
            let v: Vec<V3> = side(&fem, m, &|p| {
                let q = femur.local(p);
                (q.x - crest).abs() < 3.5 && q.z < posterior_z + 14. && q.y < 30. && q.y > -12.
            }).into_iter().map(|p| femur.local(p)).map(|q| v3(0., q.y, q.z)).collect();
            let (c, r) = circle(&v, 0.8);
            note(if m { "medial posterior condyle radius" } else { "lateral posterior condyle radius" }, r);
            femur.world(v3(crest, c.y, c.z))
        });
        let epicondyles = [true, false].map(|m| extreme(&side(&fem, m, &|p| p.y > -2. && p.y < 30. && p.z.abs() < 22.), if m { femur.x } else { -femur.x }));
        let hka = {
            let (a, b) = ((hip - knee).unit(), (top - ankle).unit());
            // Seen from the front; positive is varus.
            (a.dot(femur.x).atan2(a.y) - b.dot(femur.x).atan2(b.y)).to_degrees()
        };
        note("hip-knee-ankle deviation, degrees", hka);
        note("thigh to leg gap at the cuts", (femur.o - tibia.o).dot(up));
        Plan {
            hip,
            knee,
            ankle,
            distal_femur: plane(V3::ZERO, -V3::Y),
            anterior_femur: plane(v3(0., 0., anterior_z), V3::Z),
            posterior_femur: plane(v3(0., 0., posterior_z), -V3::Z),
            anterior_chamfer: plane(v3(0., ca * 0.5, anterior_z - ca * 0.5), v3(0., -1., 1.)),
            posterior_chamfer: plane(v3(0., cp * 0.5, posterior_z + cp * 0.5), v3(0., -1., -1.)),
            tibial: Plane { n: tib_up, d: tibial_d },
            patellar: Plane { n: -n, d: -pd },
            femur,
            tibia,
            patella,
            anterior: anterior_z,
            posterior: posterior_z,
            flexion,
            epicondyles,
            notes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_frame_matches_its_rigid_motion() {
        let f = Frame::new(v3(3., -2., 5.), v3(0.1, 1., -0.05), v3(0.2, 0., 1.));
        let r = f.rigid();
        for p in [v3(1., 0., 0.), v3(0., 2., 0.), v3(0., 0., -4.), v3(5., 6., 7.)] {
            assert!((r.apply(p) - f.world(p)).len() < 1e-4);
            assert!((f.local(f.world(p)) - p).len() < 1e-4);
        }
        assert!((f.x.cross(f.y) - f.z).len() < 1e-5, "right-handed");
    }
    #[test]
    fn the_sphere_fit_ignores_outliers() {
        let mut p: Vec<V3> = (0..200).map(|i| {
            let (a, z) = (i as f32 * 2.4, 1. - i as f32 / 100.);
            let r = (1. - z * z).max(0.).sqrt();
            v3(10. + 22. * r * a.cos(), 22. * r * a.sin(), 22. * z - 4.)
        }).collect();
        p.extend([v3(60., 0., 0.), v3(50., 10., 0.), v3(10., 40., 0.)]);
        let (c, r) = round_part(&p, 0.9);
        assert!((c - v3(10., 0., -4.)).len() < 0.1 && (r - 22.).abs() < 0.1, "{c:?} {r}");
    }
}
