//! Instruments. Guides take their slots from the plan's cut planes; everything is modelled in
//! the scene frame at its working position.
use super::band::{Band, Station};
use super::bones::Bones;
use super::plan::{Frame, Plan, size::*};
use crate::field::{Bounds, smax};
use crate::solid::{Plane, Solid};
use oculum_scene::math::{Quat, Rigid, V3, smooth, v3};
use std::collections::HashMap;

/// A flat steel strip bent along `path`; `side` is its width direction.
fn strip(path: &[V3], side: V3, wide: &[f32], thin: f32) -> Solid {
    let mut s = vec![];
    for (i, w) in path.windows(2).enumerate() {
        for k in 0..6 {
            let t = k as f32 / 6.;
            s.push(Station { at: w[0].lerp(w[1], t), side, wide: wide[i] + (wide[i + 1] - wide[i]) * t, thin });
        }
    }
    s.push(Station { at: *path.last().unwrap(), side, wide: *wide.last().unwrap(), thin });
    let b = Band { s }.smoothed(5);
    Solid::new(b.bounds().grow(1.), move |p| b.at(p).0)
}
/// The slab a blade needs around a cut plane.
fn slot(p: Plane, width: f32) -> impl Fn(V3) -> f32 + Send + Sync + Clone {
    move |q| p.at(q).abs() - width * 0.5
}
/// A threaded pin from outside to inside the bone.
pub fn pin(from: V3, to: V3) -> Solid {
    let u = (to - from).unit();
    let len = (to - from).len();
    let shaft = Solid::cone(from, to, 1.6, 1.6, 0.2);
    let tip = Solid::cone(to - u * 0.5, to + u * 4., 1.6, 0.3, 0.1);
    let head = Solid::rod(from - u * 5., from, 3.2, 0.5);
    let (a, b) = (shaft.f.clone(), from);
    // Cutting thread on the last 18 mm.
    let side = u.cross(if u.y.abs() < 0.9 { V3::Y } else { V3::X }).unit();
    let up = u.cross(side);
    let thread = Solid::new(shaft.b.grow(0.6), move |p| {
        let d = p - b;
        let t = d.dot(u);
        let a0 = d.dot(up).atan2(d.dot(side));
        let turn = (t / 1.25 - a0 / std::f32::consts::TAU).rem_euclid(1.) - 0.5;
        smax(a(p) - 0.35 * (1. - 2. * turn.abs()), len - 18. - t, 0.3)
    });
    shaft.or(thread).or(tip).or(head)
}

pub struct Tools {
    pub solids: HashMap<&'static str, Solid>,
    /// Pins and how deep each one sits in bone, for the checks.
    pub pins: Vec<(&'static str, V3, V3)>,
    /// Where the mallet meets the impactor.
    pub strike: V3,
    /// Tip of each saw before its cut, in the frame of its bone: distal, tibial.
    pub tips: [V3; 2],
}

/// The saw: `tip` is the middle of the cutting edge, the blade runs back along `-forward`.
/// `long` is the free length of the blade: guide and bone together must fit on it.
fn saw(tip: V3, forward: V3, normal: V3, wide: f32, long: f32) -> (Solid, Solid) {
    let f = Frame::new(tip, normal, forward);
    let blade = Solid::new(Bounds::new(v3(-wide, -1., -long - 30.), v3(wide, 1., 1.5)), move |p| {
        // Offset teeth on the front edge.
        let tooth = ((p.x / 2.4).rem_euclid(1.) - 0.5).abs() * 2.;
        let w = wide - 0.028 * (-p.z).min(70.);
        let out = smax(p.x.abs() - w, (p.z - 0.2 + 1.5 * tooth).max(-p.z - long - 24.), 1.5);
        out.max(p.y.abs() - SAW * 0.5)
    });
    let hand = {
        let body = Solid::rod(v3(0., 0., -long - 16.), v3(0., 0., -long - 118.), 14., 6.);
        let nose = Solid::cone(v3(0., 0., -long), v3(0., 0., -long - 24.), 7.5, 13., 3.);
        let grip = Solid::block(v3(11.5, 44., 14.), 8.).placed(Rigid::about(V3::ZERO, Quat::axis_deg(V3::X, -12.), v3(0., -50., -long - 92.)));
        let trigger = Solid::block(v3(4., 8., 4.5), 2.5).moved(v3(0., -22., -long - 70.));
        nose.join(body, 5.).join(grip, 9.).or(trigger)
    };
    (f.place(blade), f.place(hand))
}

/// A tracker: two pins, a stem and four reflective balls.
fn tracker(p1: [V3; 2], p2: [V3; 2], out: V3, up: V3) -> (Solid, Solid) {
    let base = (p1[0] + p2[0]) * 0.5;
    let f = Frame::new(base, up, out);
    let clamp = Solid::block(v3(9., 13., 6.), 2.);
    let stem = Solid::rod(v3(0., 0., 4.), v3(0., 0., 34.), 3.2, 0.8);
    let pts = [v3(-27., 21., 38.), v3(31., 16., 38.), v3(-19., -25., 38.), v3(23., -31., 38.)];
    let arms = Solid::all(pts.map(|p| Solid::capsule(v3(0., 0., 38.), v3(p.x, p.y, 38.), 3.4)));
    let frame = Solid::new(arms.b, move |p| smax(arms.at(p), (p.z - 38.).abs() - 1.8, 0.6));
    let hub = Solid::rod(v3(0., 0., 34.), v3(0., 0., 41.), 7., 1.);
    let balls = Solid::all(pts.map(|p| Solid::ball(v3(p.x, p.y, 46.5), 5.7).or(Solid::rod(v3(p.x, p.y, 38.), v3(p.x, p.y, 43.), 2., 0.3))));
    let metal = clamp.or(stem).or(frame).or(hub);
    (f.place(metal).or(pin(p1[0], p1[1])).or(pin(p2[0], p2[1])), f.place(balls))
}

impl Tools {
    pub fn build(p: &Plan, bones: &Bones) -> Tools {
        let mut s: HashMap<&'static str, Solid> = HashMap::new();
        let mut pins: Vec<(&'static str, V3, V3)> = vec![];
        let (f, t, k) = (p.femur, p.tibia, p.patella);
        // First bone met when coming from `from` along `dir`.
        let touch = |bone: &Solid, from: V3, dir: V3| bone.hit(from, dir, 160.).expect("the bone is in line");

        // ---- distal femoral guide: lies on the front of the femur, slot on the cut plane
        // On the highest place under it, with 2 mm for the cartilage.
        let mut front = 0f32;
        for x in -12..=12 {
            for y in -4..=11 {
                if let Some(q) = bones.femur.hit(f.world(v3(x as f32 * 2., y as f32 * 2., 90.)), -f.z, 120.) {
                    front = front.max(f.local(q).z + 2.);
                }
            }
        }
        let z0 = front + 0.5;
        let cut = slot(p.distal_femur, SAW + 0.4);
        let block = f.place(Solid::block(v3(25., 13., 8.), 2.2).moved(v3(0., 9., z0 + 8.)));
        let foot = f.place(Solid::block(v3(25., 3., 8.), 1.5).moved(v3(0., -5.5, z0 + 8.)));
        let ends = f.place(Solid::block(v3(3., 9., 8.), 1.5).moved(v3(-24., 1., z0 + 8.)).or(Solid::block(v3(3., 9., 8.), 1.5).moved(v3(24., 1., z0 + 8.))));
        let window = f.place(Solid::block(v3(20.5, 40., 40.), 0.).moved(v3(0., 0., z0)));
        let body = block.join(foot, 1.).join(ends, 2.);
        let b = body.b;
        let mut guide = Solid::new(b, move |q| smax(body.at(q), -(cut(q).max(window.at(q))), 0.3));
        for (x, y) in [(-14., 15.), (14., 15.), (0., 18.)] {
            let hole = f.place(Solid::rod(v3(x, y, z0 - 5.), v3(x, y, z0 + 25.), 1.9, 0.));
            guide = guide.carve(&hole, 0.3);
            let (from, to) = (f.world(v3(x, y, z0 + 21.)), f.world(v3(x, y, front - 24.)));
            pins.push(("guide-distal", from, to));
        }
        s.insert("guide-distal", guide);
        s.insert("pins-distal", Solid::all(pins.iter().map(|(_, a, b)| pin(*a, *b))));

        // ---- four-in-one block: flat on the distal cut, one slot per remaining cut
        let (za, zp) = (p.anterior, p.posterior);
        let mid = (za + zp) * 0.5;
        let plate = Solid::block(v3(28., 9., (za - zp) * 0.5 + 8.), 3.).moved(v3(0., -9.4, mid));
        let faces = [p.anterior_femur, p.posterior_femur, p.anterior_chamfer, p.posterior_chamfer];
        let window = Solid::block(v3(21.5, 40., 60.), 0.);
        let plate = f.place(plate);
        let window = f.place(window);
        let slots: Vec<_> = faces.iter().map(|&q| slot(q, SAW + 0.4)).collect();
        // The chamfer slots stop before they cross each other.
        let centre = f;
        let block = Solid::new(plate.b, move |q| {
            let l = centre.local(q);
            let w = window.at(q);
            let mut d = plate.at(q);
            for (i, c) in slots.iter().enumerate() {
                let stop = if i < 2 { -1e3 } else { -16.5 - l.y };
                d = smax(d, -(c(q).max(w).max(stop)), 0.3);
            }
            d
        });
        let mut block = block;
        let first = pins.len();
        for x in [-24.8, 24.8] {
            block = block.carve(&f.place(Solid::rod(v3(x, -30., mid), v3(x, 5., mid), 1.9, 0.)), 0.3);
            pins.push(("guide-four", f.world(v3(x, -24., mid)), f.world(v3(x * 0.96, 24., mid))));
        }
        // The handle stands on the inner side: the patella lies on the outer one.
        let handle = f.place(Solid::rod(v3(27., -9.4, mid), v3(58., -9.4, mid), 3.5, 1.));
        s.insert("guide-four", block.join(handle, 1.));
        s.insert("pins-four", Solid::all(pins[first..].iter().map(|(_, a, b)| pin(*a, *b))));

        // ---- tibial guide: block against the front of the tibia, rod along its axis
        let first = pins.len();
        const ASIDE: f32 = 7.;
        const BOW: f32 = 0.014;
        // It touches the bone at its highest place, nowhere deeper.
        let mut z0 = 0f32;
        for i in -12..=12 {
            for k in 0..=12 {
                let (x, y) = (i as f32 * 2., 6. - k as f32 * 2.);
                if let Some(q) = bones.tibia.hit(t.world(v3(ASIDE + x, y, 90.)), -t.z, 120.) {
                    z0 = z0.max(t.local(q).z + BOW * x * x + 0.6);
                }
            }
        }
        let cut = slot(p.tibial, SAW + 0.4);
        // The front of the block is curved around the bone.
        let head = Solid::new(Bounds::new(v3(ASIDE - 26., -20., z0 - 14.), v3(ASIDE + 26., 7., z0 + 16.)), move |q| {
            let x = q.x - ASIDE;
            let bow = z0 - BOW * x * x;
            let d = v3(x.abs() - 25., (q.y + 6.5).abs() - 13., (q.z - bow - 6.5).abs() - 6.5) + v3(2., 2., 2.);
            d.max(V3::ZERO).len() + d.x.max(d.y).max(d.z).min(0.) - 2.
        });
        let head = t.place(head);
        let window = t.place(Solid::block(v3(20., 40., 60.), 0.).moved(v3(ASIDE, 0., z0)));
        let mut guide = Solid::new(head.b, move |q| smax(head.at(q), -(cut(q).max(window.at(q))), 0.3));
        for (x, y) in [(ASIDE - 12., -12.), (ASIDE + 10., -12.)] {
            let x2 = x - ASIDE;
            let zb = z0 - BOW * x2 * x2;
            guide = guide.carve(&t.place(Solid::rod(v3(x, y, zb - 20.), v3(x, y, zb + 30.), 1.9, 0.)), 0.3);
            pins.push(("guide-tibia", t.world(v3(x, y, zb + 19.)), t.world(v3(x * 0.35, y - 2., zb - 34.))));
        }
        // The rod runs along the shin to a clamp around the ankle, which sets its direction.
        let ankle = t.local(p.ankle);
        let (top, foot) = (v3(ASIDE, -14., z0 + 20.), v3(ankle.x, ankle.y + 26., ankle.z + 52.));
        let clamp = Solid::new(Bounds::new(foot - v3(60., 12., 110.), foot + v3(60., 12., 12.)), move |q| {
            // Two arms that reach around the ankle and stay open behind.
            let d = v3(q.x - ankle.x, 0., q.z - ankle.z);
            let ring = ((d.x / 0.9).hypot(d.z) - 46.).abs() - 1.6;
            smax(smax(ring, (q.y - foot.y).abs() - 7., 1.), -d.z - 22., 1.)
        });
        let rod = t.place(
            Solid::rod(top, foot, 5., 1.)
                .join(Solid::rod(v3(ASIDE, -14., z0 + 8.), v3(ASIDE, -14., z0 + 22.), 6., 1.), 2.)
                .or(Solid::rod(top.lerp(foot, 0.18), top.lerp(foot, 0.23), 8., 1.5))
                .or(clamp.or(Solid::block(v3(8., 9., 6.), 2.).moved(foot - v3(0., 0., 1.)))),
        );
        s.insert("guide-tibia", guide.or(rod));
        s.insert("pins-tibia", Solid::all(pins[first..].iter().map(|(_, a, b)| pin(*a, *b))));

        // ---- patellar saw guide: two jaws hold the bone, their upper faces are the cut plane
        let w = bones.patella.b;
        let half = ((w.max.x - w.min.x) * 0.5 + 1., (w.max.y - w.min.y) * 0.5);
        let jaw = |s: f32| {
            let arm = Solid::block(v3(5., 17., 4.), 1.5).moved(v3(s * (half.0 + 3.5), 0., 4.6));
            let teeth = Solid::all((-3..=3).map(|i| Solid::cone(v3(s * (half.0 + 0.5), i as f32 * 4.5, 4.6), v3(s * (half.0 - 4.5), i as f32 * 4.5, 4.6), 2., 0.4, 0.2)));
            let lid = Solid::block(v3(5., 17., 1.6), 1.).moved(v3(s * (half.0 + 3.5), 0., -3.2));
            let post = Solid::block(v3(2., 17., 5.), 1.).moved(v3(s * (half.0 + 7.5), 0., 0.6));
            let handle = Solid::capsule(v3(s * (half.0 + 6.), -14., 4.6), v3(s * 9., -96., 14.), 4.);
            arm.or(teeth).or(lid).or(post).join(handle, 3.)
        };
        s.insert("guide-patella", k.place(jaw(1.).or(jaw(-1.))));

        // ---- saws, each at the start of its cut
        let (b1, h1) = saw(f.world(v3(0., 0., front + 4.)), -f.z, f.y, 10.5, 98.);
        s.insert("saw-distal-blade", b1);
        s.insert("saw-distal", h1);
        let up4 = p.posterior_femur.n;
        let (b2, h2) = saw(f.world(v3(0., -14., zp)), f.y, up4, 10.5, 92.);
        s.insert("saw-four-blade", b2);
        s.insert("saw-four", h2);
        let (b3, h3) = saw(t.world(v3(ASIDE, 0., z0 + 4.)), -t.z, t.y, 10.5, 98.);
        s.insert("saw-tibia-blade", b3);
        s.insert("saw-tibia", h3);
        let (b4, h4) = saw(k.world(v3(half.0 + 12., 0., 0.)), -k.x, -k.z, 9., 76.);
        s.insert("saw-patella-blade", b4);
        s.insert("saw-patella", h4);

        // ---- knife: tip at the upper end of the skin incision, moved by its joint
        let blade = Solid::new(Bounds::new(v3(-0.4, -1., -4.), v3(0.4, 40., 9.)), |q| {
            // Curved belly like a number 10 blade; `y` runs back along the handle.
            let belly = (q.y - 20.).hypot(q.z + 13.) - 23.;
            let back = q.z - 6.2 + 0.02 * q.y;
            let edge = belly.max(back).max(q.y - 36.);
            let bevel = (q.x.abs() - 0.28 - 0.05 * (-belly).clamp(0., 3.)).max(-10.);
            edge.max(bevel)
        });
        let handle = Solid::new(Bounds::new(v3(-2.5, 26., -5.), v3(2.5, 135., 8.)), |q| {
            let w = 3.2 + 1.5 * ((q.y - 60.) / 40.).clamp(0., 1.);
            let d = v3(q.x.abs() - 1.8, (q.y - 80.).abs() - 53., (q.z - 1.5).abs() - w) + v3(1., 1., 1.);
            let grip = 0.25 * (q.y * 2.2).sin() * f32::from(q.y > 48. && q.y < 78.);
            d.max(V3::ZERO).len() + d.x.max(d.y).max(d.z).min(0.) - 1. - grip
        });
        s.insert("knife-blade", blade);
        s.insert("knife", handle);

        // ---- retractors. The side ones hook over the rim of the tibia: `z` leads up along the shin,
        // the origin lies on the bone at the joint line.
        let hohmann = |s: f32| {
            let path = [v3(s * 1.2, 0., -15.), v3(s * 1.0, 0., -7.), v3(s * 2.2, 0., 1.), v3(s * 9., 0., 8.), v3(s * 26., 1., 13.), v3(s * 62., 2., 17.), v3(s * 135., 3., 14.)];
            let blade = strip(&path, V3::Y, &[2., 5.5, 8., 8.5, 6.5, 6., 9.], 1.);
            // A grip with a hole at its end.
            let hole = Solid::rod(v3(s * 124., 3., -20.), v3(s * 124., 3., 50.), 4., 0.);
            blade.carve(&hole, 0.4)
        };
        s.insert("retractor-medial", hohmann(1.));
        s.insert("retractor-lateral", hohmann(-1.));
        // Behind the tibia, in its frame: the tip holds the back edge of the plateau, the blade comes up
        // through the notch of the femur, and the handle leads out in front.
        let fork = {
            let back = {
                let mut z = 0f32;
                for x in [-2., 3., 8.] {
                    if let Some(q) = bones.tibia.hit(t.world(v3(x, -6., -80.)), t.z, 90.) {
                        z = z.min(t.local(q).z);
                    }
                }
                z - 1.8
            };
            strip(&[v3(3., -11., back + 0.6), v3(3., -4., back), v3(3., 6., back - 0.5), v3(3., 14., back + 3.), v3(4., 24., back + 15.), v3(9., 44., back + 34.), v3(26., 150., back + 62.)], V3::X, &[3., 5.5, 6.5, 6.5, 6., 6., 9.], 1.2)
        };
        s.insert("retractor-posterior", fork);

        // ---- navigation
        // Middle of a bone at height `y` of a frame.
        let core = |bone: &Solid, fr: &Frame, y: f32| -> V3 {
            let (mut c, mut n) = (V3::ZERO, 0f32);
            for i in -45..=45 {
                for k in -45..=45 {
                    let q = v3(i as f32, y, k as f32);
                    if bone.at(fr.world(q)) < 0. {
                        c = c + q;
                        n += 1.;
                    }
                }
            }
            assert!(n > 20., "no bone at {y}");
            c * (1. / n)
        };
        let bone_pins = |bone: &Solid, fr: &Frame, a: f32, b: f32, dir: V3| {
            let run = |y: f32| {
                let d = fr.dir(dir).unit();
                let start = fr.world(core(bone, fr, y)) - d * 70.;
                let hit = touch(bone, start, d);
                // Through the near cortex and into the far one.
                let mut q = hit + d * 2.;
                while bone.at(q) < -0.3 && (q - hit).len() < 60. {
                    q = q + d * 0.5;
                }
                [hit - d * 30., q]
            };
            [run(a), run(b)]
        };
        let fp = bone_pins(&bones.femur, &f, 78., 98., v3(-0.72, 0., -0.7));
        let (m, o) = tracker(fp[0], fp[1], f.dir(v3(0.72, 0., 0.7)), f.y);
        s.insert("tracker-femur", m);
        s.insert("tracker-femur-balls", o);
        let tp = bone_pins(&bones.tibia, &t, -62., -82., v3(-0.6, 0., -0.8));
        let (m, o) = tracker(tp[0], tp[1], t.dir(v3(0.6, 0., 0.8)), t.y);
        s.insert("tracker-tibia", m);
        s.insert("tracker-tibia-balls", o);
        for (n, q) in [("tracker-femur", fp), ("tracker-tibia", tp)] {
            pins.extend(q.map(|q| (n, q[0] + (q[1] - q[0]).unit() * 30., q[1])));
        }
        // Pointer, tip at the origin, shaft along +Y; the rig carries it to each landmark.
        let shaft = Solid::cone(v3(0., 14., 0.), V3::ZERO, 1.6, 0.35, 0.1).or(Solid::rod(v3(0., 13., 0.), v3(0., 120., 0.), 2.6, 0.5)).or(Solid::rod(v3(0., 70., 0.), v3(0., 150., 0.), 6., 2.));
        let pts = [v3(0., 168., 0.), v3(0., 205., 0.), v3(24., 188., 0.), v3(-20., 192., 0.)];
        let arms = Solid::all(pts.map(|q| Solid::capsule(v3(0., 150., 0.), q, 2.)));
        s.insert("probe", shaft.or(arms));
        s.insert("probe-balls", Solid::all(pts.map(|q| Solid::ball(q + v3(0., 0., 7.), 5.7))));

        // ---- tensioner: two plates between the cut surfaces, modelled at the tibial frame
        let plate = |s: f32| Solid::block(v3(9.5, 1.4, 14.), 1.2).moved(v3(s * 16.5, 0., 0.));
        let bridge = Solid::block(v3(24., 1.4, 5.), 1.2).moved(v3(0., 0., 17.));
        let lower = plate(1.).or(plate(-1.)).or(bridge).join(Solid::block(v3(6., 1.4, 40.), 1.).moved(v3(0., 0., 56.)), 1.);
        s.insert("tensioner-lower", t.place(lower.clone().moved(v3(0., 1.6, 0.))));
        s.insert("tensioner-upper", t.place(lower.moved(v3(0., 5., 0.))));
        s.insert("tensioner-grip", t.place(Solid::rod(v3(0., 3.3, 92.), v3(0., 3.3, 170.), 9., 3.).or(Solid::rod(v3(0., -8., 84.), v3(0., 16., 84.), 4., 1.))));

        // ---- impactor for the femoral component, pushing along the femoral axis
        let head = Solid::block(v3(24., 7., 15.), 4.).moved(v3(0., -18., mid));
        let shaft = Solid::rod(v3(0., -24., mid), v3(0., -92., mid), 8., 2.);
        let cap = Solid::rod(v3(0., -88., mid), v3(0., -104., mid), 15., 3.);
        let strike = f.world(v3(0., -104., mid));
        s.insert("impactor", f.place(head.join(shaft, 4.).or(cap)));

        // ---- instruments that are placed by their joint: modelled at the origin
        // Bowl for removed bone, opening upwards.
        s.insert("bowl", Solid::new(Bounds::new(v3(-68., -36., -68.), v3(68., 4., 68.)), |q| {
            let r = q.x.hypot(q.z);
            // A flat base that curves into a flared wall.
            let wall = 40. + 22. * (1. - (1. - ((q.y + 34.) / 34.).clamp(0., 1.)).powi(3)).max(0.);
            let inside = smax(r - wall, -34. - q.y, 14.);
            let shell = smax(inside.abs() - 0.7, q.y, 0.3);
            shell.min((r - 62.6).hypot(q.y) - 1.7)
        }));
        // Mallet: the striking face is at the origin and hits along -Y. The grip leads along +X.
        let face = |y: f32| Solid::rod(v3(0., y, 0.), v3(0., y + 15., 0.), 18., 2.5);
        let head = face(0.).or(face(47.)).join(Solid::rod(v3(0., 8., 0.), v3(0., 54., 0.), 14.5, 2.), 2.);
        s.insert("mallet", head.join(Solid::cone(v3(8., 31., 0.), v3(96., 31., 0.), 7., 5.5, 1.), 3.));
        s.insert("mallet-grip", Solid::new(Bounds::new(v3(88., 18., -13.), v3(214., 44., 13.)), |q| {
            let r = (q.y - 31.).hypot(q.z);
            let swell = 9.6 + 1.8 * ((q.x - 90.) / 38.).sin().powi(2) - 0.5 * smax(((q.x / 5.).rem_euclid(1.) - 0.5).abs() - 0.2, 0., 0.05);
            smax(r - swell, (q.x - 151.).abs() - 60., 4.)
        }));
        // Needle holder: the jaws meet at the origin and the shanks lead along +Y.
        let shank = |d: f32| {
            let way = [v3(0.9 * d, 2., 0.), v3(1.7 * d, 26., 0.), v3(-3.2 * d, 44., 0.), v3(-9. * d, 96., 0.), v3(-14. * d, 128., 0.)];
            let arm = Solid::all(way.windows(2).enumerate().map(|(i, w)| Solid::cone(w[0], w[1], [1.5, 2.5, 2.8, 2.5][i], [2.5, 2.8, 2.5, 2.2][i], 0.4)));
            let ring = Solid::new(Bounds::new(v3(-32., 124., -3.), v3(32., 158., 3.)), move |q| {
                let r = ((q.x + 17. * d) / 0.8).hypot(q.y - 141.) - 12.5;
                r.hypot(q.z) - 2.3
            });
            arm.join(ring, 1.5)
        };
        s.insert("needle-holder", shank(1.).or(shank(-1.)).join(Solid::rod(v3(0., 36., -2.6), v3(0., 36., 2.6), 4.4, 0.5), 0.8));
        // Half a circle of needle with its thread.
        s.insert("needle", Solid::new(Bounds::new(v3(-1., -13., -13.), v3(1., 13., 13.)), |q| {
            let a = q.z.atan2(-q.y);
            let end = (a.abs() - 1.7).max(0.) * 10.;
            (q.y.hypot(q.z) - 11.).hypot(q.x).hypot(end) - 0.55 + 0.35 * smooth((a - 1.) / 0.7)
        }));
        // Cement gun: the nozzle ends at the origin and the barrel leads along +Y.
        s.insert("cement-gun-nozzle", Solid::cone(V3::ZERO, v3(0., 58., 0.), 3.4, 6., 0.6).or(Solid::cone(v3(0., 56., 0.), v3(0., 70., 0.), 6., 15., 1.)));
        let barrel = Solid::rod(v3(0., 68., 0.), v3(0., 176., 0.), 17., 2.);
        let grip = Solid::block(v3(9., 11., 42.), 6.).moved(v3(0., 172., -44.));
        s.insert("cement-gun", barrel.join(grip, 5.).join(Solid::rod(v3(0., 172., 0.), v3(0., 236., 0.), 4., 1.), 2.));
        Tools { solids: s, pins, strike, tips: [v3(0., 0., front + 4.), v3(ASIDE, 0., z0 + 4.)] }
    }
}
