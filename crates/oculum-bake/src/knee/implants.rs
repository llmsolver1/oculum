//! A cemented, posterior-stabilised knee: femoral component, tibial tray, polyethylene insert
//! and patellar button. Generic shapes sized from the plan, not a manufacturer's design.
use super::plan::{Plan, size::*};
use crate::field::{Bounds, Field, smax, smin};
use crate::solid::Solid;
use oculum_scene::math::{V3, smooth, v3};

/// Signed distance to a convex polygon given by half-planes `(normal y, normal z, offset)`.
fn poly(planes: &[[f32; 3]], y: f32, z: f32) -> f32 {
    planes.iter().map(|p| p[0] * y + p[1] * z - p[2]).fold(f32::MIN, f32::max)
}

pub struct Implants {
    pub femoral: Solid,
    pub tray: Solid,
    pub insert: Solid,
    pub button: Solid,
    pub cement_femur: Solid,
    pub cement_tibia: Solid,
    pub cement_patella: Solid,
    /// What the femoral box removes from the bone, in the scene.
    pub box_cut: Solid,
    /// Hole for the keel in the tibia, in the scene.
    pub keel_hole: Solid,
    pub peg_holes: Solid,
    /// Two holes for the pegs of the femoral component, in the scene.
    pub femur_holes: Solid,
    /// Distance between the bone cuts in extension with the implant in place.
    pub gap: f32,
    /// Femoral frame Z over the lowest point of the dish in full extension.
    pub contact_z: [f32; 2],
    /// Height and depth of the cam in the femoral frame.
    pub cam: [f32; 2],
    /// Least bone around the keel in mm.
    pub keel_cover: f32,
}

/// Half-spacing of the condyles.
const CONDYLE: f32 = 23.;
/// Radius of the condyles seen from the front.
const CORONAL: f32 = 42.;
const POST: V3 = v3(7.2, 0., 6.2);

/// How far the articular surface lies inside the outer profile at `x`.
fn crown(x: f32) -> f32 {
    let d = x.abs() - CONDYLE;
    CORONAL - (CORONAL * CORONAL - d * d).max(1.).sqrt()
}

impl Implants {
    pub fn build(p: &Plan, tibia: &Solid) -> Implants {
        let (za, zp) = (p.anterior, p.posterior);
        // Pegs stand in front of the middle, 21 mm to either side.
        let (peg_x, peg_z) = (21f32, (zp + za) * 0.5 + 7.);
        let (ca, cp) = (9.5f32, 10.5f32);
        let r2 = std::f32::consts::FRAC_1_SQRT_2;
        // Bone outline in the femoral frame: distal, anterior, posterior and chamfer faces.
        let bone = [
            [-1., 0., 0.],
            [0., 1., za],
            [0., -1., -zp],
            [-r2, r2, (za - ca) * r2],
            [-r2, -r2, (-zp - cp) * r2],
        ];
        // Outer profile: metal added to every face, then rounded with a large radius.
        let outer = [
            [-1., 0., FEMORAL_METAL + CEMENT],
            [0., 1., za + ANTERIOR_METAL + CEMENT],
            [0., -1., -zp + FEMORAL_METAL + CEMENT],
            [1., 0., 46.],
        ];
        let round = ROUND;
        let half_width = 35.5f32;
        let shape = move |q: V3| -> f32 {
            let (x, y, z) = (q.x, q.y, q.z);
            let shrunk = outer.map(|p| [p[0], p[1], p[2] - round]);
            // Distance to the shrunk outline; exact outside a convex polygon only near its faces,
            // so corners are rounded by combining neighbouring faces.
            let d: Vec<f32> = shrunk.iter().map(|p| p[0] * y + p[1] * z - p[2]).collect();
            let (v, h) = (d[0].max(d[3]), d[1].max(d[2]));
            let profile = v.max(0.).hypot(h.max(0.)) + v.max(h).min(0.) - round;
            // Trochlear groove at the front, blending into the two condyles behind.
            let front = smooth((z - (za - 30.)) / 22.) * smooth((y + 12.) / 16.).max(smooth((z - za + 12.) / 12.));
            let groove_x = x + 0.07 * (y + 4.).max(0.);
            let groove = 4.4 * (-(groove_x / 11.5).powi(2)).exp() + 0.0035 * (groove_x.abs() - 14.).max(0.).powi(2);
            let relief = crown(x) * (1. - front) + groove * front;
            let least = poly(&bone, y, z) - CEMENT - 2.4;
            let mut o = smin(profile + relief * 0.94, least, 1.5);
            // Outline from the front: wide at the condyles, narrower at the top of the flange.
            let w = half_width - 7.5 * smooth((y - 6.) / 34.) - 1.5 * smooth((zp + 14. - z) / 16.);
            // Like the bone, it narrows towards the front, more so on the inner side.
            // The inner front corner is the narrowest: there the skin lies close to the bone.
            let w = w - (if x > 0. { 14. } else { 5. }) * smooth((z - (za - 26.)) / 30.) * (1. - 0.6 * smooth((y - 6.) / 34.));
            o = smax(o, x.abs() - w, if x > 0. { 4. + 3. * smooth((z - (za - 26.)) / 20.) } else { 4. });
            // Rounded top edge of the flange and of the posterior condyles.
            let top = if z > 0. { 41. - 0.012 * x * x } else { 24. };
            smax(o, y - top, 3.)
        };
        let inner = move |q: V3| poly(&bone, q.y, q.z);
        // In front of the post, which stands over the middle of the tray.
        let gap_front = (za + zp) * 0.5 + 9.5;
        // The cam lies high at the back, so that in flexion it comes down behind the post.
        let centre_y = round - (FEMORAL_METAL + CEMENT);
        let (cam_y, cam_z) = (centre_y + 5., zp + 3.);
        // Space between the condyles for the post, open behind.
        let notch = move |q: V3| smax(q.x.abs() - (BOX_HALF - 1.6), q.z - gap_front, 5.).max((q.y - BOX_HEIGHT + 1.6).min((q.y - cam_y - 9.).max(q.z - cam_z - 6.)));
        let box_out = move |q: V3| {
            let main = (q.z - gap_front - 2.).max(q.y - BOX_HEIGHT);
            let pocket = (q.z - cam_z - 7.5).max(q.y - cam_y - 6.5);
            (q.x.abs() - BOX_HALF).max(main.min(pocket)).max(-q.y - 14.)
        };
        let b = Bounds::new(v3(-half_width, -13., zp - 12.), v3(half_width, 43., za + 9.));
        let fz = move |q: V3| {
            let metal = shape(q).max(-(inner(q) - CEMENT));
            let house = shape(q).max(box_out(q)).max(-q.y - 6.);
            // Cam bar across the back of the box: the post meets it as the knee bends.
            let cam = {
                let (y, z) = (q.y - cam_y, q.z - cam_z);
                smax(y.hypot(z) - 4.5, q.x.abs() - BOX_HALF, 0.3)
            };
            let peg = |x: f32| {
                let r = (q.x - x).hypot(q.z - peg_z);
                smax(r - 3., (q.y - 5.).abs() - 8., 0.8)
            };
            let body = metal.min(house).min(peg(peg_x)).min(peg(-peg_x));
            smax(body, -notch(q), 0.8).min(cam)
        };
        let femoral = p.femur.place(Solid::new(b, fz));

        // ---- tibia: tray outline follows the cut bone, 1.5 mm inside its edge
        let (tf, t) = (p.tibia, tibia.clone());
        let flat = Field::from_fn(Bounds::new(v3(-48., -1., -36.), v3(48., 1., 40.)), 1., |q| t.at(tf.world(v3(q.x, 0., q.z)))).redistance();
        // Opening and closing with 7 mm removes bumps; the notch at the back stays.
        let flat = flat.map(|_, d| d + 8.5).redistance().map(|_, d| d - 7.).blur(1.2);
        let outline = std::sync::Arc::new(flat);
        let o = outline.clone();
        let edge = move |q: V3| o.at(v3(q.x, 0., q.z));
        let e = edge.clone();
        let tb = Bounds::new(v3(-44., -46., -32.), v3(44., CEMENT + TRAY + 4., 34.));
        // The keel goes where the bone around it is thickest.
        let clear = |x: f32, z: f32| (4..36).step_by(2).map(|d| -tibia.at(tf.world(v3(x, -(d as f32), z)))).fold(f32::MAX, f32::min);
        let (mut kx, mut kz, mut best) = (0f32, 0f32, f32::MIN);
        for i in -6..=6 {
            for k in -8..=16 {
                let c = clear(i as f32, k as f32);
                if c > best {
                    (kx, kz, best) = (i as f32, k as f32, c);
                }
            }
        }
        let keel_cover = best - 6.6;
        let keel = move |q: V3, grow: f32| {
            // Stem with two fins, tapering down.
            let q = v3(q.x - kx, q.y, q.z - kz);
            let r = q.x.hypot(q.z);
            let depth = -q.y;
            let stem = smax(r - (6.6 - 0.05 * depth) - grow, (depth - 17.).abs() - 18. - grow, 2.);
            let fin = |s: f32| {
                let (x, z) = (q.x * s, q.z);
                let along = x * 0.94 - z * 0.34;
                let across = x * 0.34 + z * 0.94;
                smax(across.abs() - 1.6 - grow, along.max(-along - 2.) - (18. - 0.75 * depth.max(0.)) - grow, 0.6).max((depth - 11.).abs() - 12. - grow)
            };
            smin(stem, fin(1.).min(fin(-1.)), 2.)
        };
        let tray = Solid::new(tb, move |q| {
            let y0 = CEMENT;
            let plate = smax(e(q), (q.y - y0 - TRAY * 0.5).abs() - TRAY * 0.5, 0.7);
            // Rim that locks the insert, open at the back.
            let rim = smax((e(q) + 1.1).abs() - 1.1, (q.y - y0 - TRAY - 1.1).abs() - 1.1, 0.4).max(-14. - q.z);
            plate.min(rim).min(keel(q, 0.).max(q.y - y0 - 0.5))
        });
        // Lowest point of the femoral component in extension sits FEMORAL_METAL + CEMENT below
        // the femoral cut. With the tray, the insert replaces about the bone that was removed.
        let insert_mm = 6.5;
        let gap = FEMORAL_METAL + 2. * CEMENT + TRAY + insert_mm;
        let e = edge.clone();
        let seat = CEMENT + TRAY;
        let (sag_r, dish_z) = (44f32, -1f32);
        // In a straight knee the condyles touch slightly behind the middle of the component.
        let contact = (za + zp) * 0.5 - 5.;
        let insert = Solid::new(Bounds::new(v3(-44., seat - 0.1, -32.), v3(44., seat + insert_mm + 24., 34.)), move |q| {
            let wall = e(q) + 2.4;
            // Two shallow dishes that match the condyles, deeper towards the front lip.
            let fx = crown(q.x) * 0.9;
            let dz = q.z - dish_z;
            let along = sag_r - (sag_r * sag_r - dz * dz).max(4.).sqrt();
            let top = seat + insert_mm + fx + along;
            let top = top.min(seat + insert_mm + 6.);
            let body = smax(wall, smax((q.y - top) * 0.93, seat - q.y, 0.3), 1.6);
            // The post between the condyles, leaning slightly back.
            let c = v3(q.x, q.y - (seat + insert_mm), q.z - 1.5 + 0.08 * (q.y - seat));
            let post = {
                let d = v3(c.x.abs() - POST.x + 2.2, 0., c.z.abs() - POST.z + 2.2);
                let side = d.x.max(0.).hypot(d.z.max(0.)) + d.x.max(d.z).min(0.) - 2.2;
                smax(side, c.y - 19. + 0.035 * c.z * c.z, 2.5).max(seat - q.y)
            };
            // Shaped by the femoral component in its extension position.
            let seated = fz(v3(q.x, q.y - gap, q.z + contact - dish_z));
            smax(smin(body, post, 2.5), 0.08 - seated, 0.2)
        });

        // ---- patella: a domed button with two pegs, set slightly medially
        let button = Solid::new(Bounds::new(v3(-20., -20., -10.), v3(20., 20., 8.)), |q| {
            let r = q.x.hypot(q.y);
            // `z` points forward into the bone; the dome faces back.
            let back = -q.z - CEMENT;
            let dome = 34. - (34f32 * 34. - r * r).max(1.).sqrt();
            let disc = smax(smax(r - 16.5, back - (BUTTON - CEMENT) + dome, 1.2), -back, 0.4);
            let peg = |y: f32| smax(q.x.hypot(q.y - y) - 2.6, (q.z - 1.5).abs() - 4., 0.5);
            disc.min(peg(8.5)).min(peg(-8.5))
        }).moved(v3(2.5, 0., 0.));

        // ---- cement fills the space between bone and implant
        let femur_cement = Solid::new(b, move |q| {
            let layer = (inner(q) - CEMENT).max(-inner(q));
            // It ends just inside the metal, with the excess removed.
            let sheet = smax(layer, shape(q) + 0.8, 0.5).max(-box_out(q));
            // It also fills the space around the pegs.
            let r = (q.x.abs() - peg_x).hypot(q.z - peg_z);
            sheet.min((r - 3.55).max(3.05 - r).max(q.y - 13.2).max(-q.y - 0.5))
        });
        let femur_holes = Solid::rod(v3(peg_x, -3., peg_z), v3(peg_x, 13.8, peg_z), 3.7, 0.4).or(Solid::rod(v3(-peg_x, -3., peg_z), v3(-peg_x, 13.8, peg_z), 3.7, 0.4));
        let e = edge.clone();
        let tibia_cement = Solid::new(tb, move |q| {
            let layer = smax(e(q) + 0.5, (q.y - CEMENT * 0.5).abs() - CEMENT * 0.5, 0.3);
            let around = keel(q, 1.2).max(-keel(q, 0.)).max(q.y).max(-q.y - 22.);
            layer.min(around)
        });
        let patella_cement = Solid::rod(v3(2.5, 0., -CEMENT), v3(2.5, 0., 0.), 15.9, 0.3);
        let keel_hole = Solid::new(tb, move |q| keel(q, 1.2).max(q.y - 1.));
        let holes = Solid::rod(v3(2.5, 8.5, -1.), v3(2.5, 8.5, 6.2), 3., 0.2).or(Solid::rod(v3(2.5, -8.5, -1.), v3(2.5, -8.5, 6.2), 3., 0.2));
        let box_cut = Solid::new(Bounds::new(v3(-12., -15., zp - 20.), v3(12., cam_y + 8., gap_front + 3.)), move |q| {
            box_out(q) - 0.8
        });
        Implants {
            femoral,
            tray: p.tibia.place(tray),
            insert: p.tibia.place(insert),
            button: p.patella.place(button),
            cement_femur: p.femur.place(femur_cement),
            cement_tibia: p.tibia.place(tibia_cement),
            cement_patella: p.patella.place(patella_cement),
            box_cut: p.femur.place(box_cut),
            keel_hole: p.tibia.place(keel_hole),
            peg_holes: p.patella.place(holes),
            femur_holes: p.femur.place(femur_holes),
            gap,
            contact_z: [contact, dish_z],
            cam: [cam_y, cam_z],
            keel_cover,
        }
    }
}
