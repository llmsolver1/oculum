//! What each surface of a guide looks like, one function per surface. Kept simple on purpose: this
//! file is the only place that knows tissue, so another description of it can take its place.
use super::{math::*, noise::Noise};
use oculum_scene::{Surface, V3, format::Material, math::v3};

/// What a surface function knows about the place it colours. Vectors are in the rest pose, lengths
/// in mm.
pub struct Point {
    pub p: V3,
    pub n: V3,
    /// Along the fibres, and across them.
    pub t: V3,
    pub b: V3,
    /// Middle of the part.
    pub home: V3,
    /// Size of a pixel there: detail finer than this must fade out.
    pub px: f32,
    /// Baked: light that reaches the place (0 to 1), tissue behind it in mm, and the mask that each
    /// material uses in its own way.
    pub open: f32,
    pub thick: f32,
    pub wear: f32,
    /// How far moving blood has travelled along `t`.
    pub flow: f32,
    /// Cosine between surface and view.
    pub slant: f32,
}
/// What it decides. The renderer lights this and knows nothing else about tissue.
#[derive(Clone, Debug)]
pub struct Look {
    /// Linear.
    pub albedo: C,
    pub rough: f32,
    pub metal: f32,
    /// Clear film of fluid, 0 dry to 1 wet.
    pub wet: f32,
    /// Rise of the relief in mm per mm, in the rest pose.
    pub slope: V3,
    /// How much of the relief shows through the fluid.
    pub film: f32,
    /// How far light spreads inside, in mm.
    pub scatter: C,
    /// Light that reaches into the relief, 1 open.
    pub cavity: f32,
    /// Added towards the edge of the form.
    pub sheen: C,
    /// Reflects only the small bright lamps, not the large soft ones.
    pub calm: bool,
    /// Not lit at all.
    pub glow: bool,
}
impl Look {
    /// The material without any pattern.
    pub fn plain(m: &Material) -> Self {
        Look {
            albedo: m.albedo,
            rough: m.roughness,
            metal: m.metal,
            wet: m.wet,
            slope: V3::ZERO,
            film: 0.45,
            scatter: m.scatter,
            cavity: 1.,
            sheen: [0.; 3],
            calm: false,
            glow: false,
        }
    }
}
/// How much of a pattern of this size is still visible.
fn seen(feature: f32, px: f32) -> f32 {
    1. - step(0.22, 0.75, px / feature)
}
/// Noise drawn out along `t` into fibres up to `long` features long.
fn fibres(noise: &Noise, r: &Point, t: V3, feature: f32, long: f32, seed: f32) -> (f32, V3) {
    let tooth = (long * 1.6).min((if long > 70. { 48. } else { 22. } / feature).max(14.));
    let along = (r.p - r.home).dot(t) / (feature * tooth) + seed;
    let keep = (1. - 1. / long) * tooth;
    let q = r.p * (1. / feature) + v3(seed, seed, seed);
    let f1 = along - along.floor();
    let f2 = (along + 0.5) - (along + 0.5).floor();
    let w1 = 1. - (f1 * 2. - 1.).abs();
    let w2 = 1. - w1;
    let (a, sa) = noise.at(q - t * ((f1 - 0.5) * keep));
    let (b, sb) = noise.at(q - t * ((f2 - 0.5) * keep) + v3(3.7, 3.7, 3.7));
    let k = 1. / (w1 * w1 + w2 * w2).sqrt();
    let s = (sa * w1 + sb * w2) * k;
    ((a * w1 + b * w2) * k, s - t * (s.dot(t) * (1. - 1. / long)))
}
/// Blood on a surface.
fn stain(l: &mut Look, amount: f32) {
    let a = sat(amount);
    l.albedo = mix3(l.albedo, [0.24, 0.012, 0.010], a * 0.85);
    l.wet = mix(l.wet, 1., a);
}
/// A place on a surface with the noise to colour it.
struct Spot<'a> {
    noise: &'a Noise,
    r: &'a Point,
    m: &'a Material,
}
impl Spot<'_> {
    /// Smooth noise with features of this many mm.
    fn flow(&self, size: f32, seed: f32) -> (f32, V3) {
        self.noise.at(self.r.p * (1. / size) + v3(seed, seed, seed))
    }
    /// Fibres of this size, faded out where they are finer than `most` allows.
    fn layer(&self, size: f32, long: f32, seed: f32, most: f32) -> (f32, V3) {
        let s = seen(most, self.r.px);
        if s <= 0. {
            return (0., V3::ZERO);
        }
        let v = fibres(self.noise, self.r, self.r.t, size, long, seed);
        (v.0 * s, v.1 * s)
    }
}

/// The look of a material at a place.
pub fn look(noise: &Noise, r: &Point, m: &Material) -> Look {
    let mut l = Look::plain(m);
    let s = Spot { noise, r, m };
    match m.surface {
        Surface::Muscle => muscle(&s, &mut l),
        Surface::Tendon => tendon(&s, &mut l),
        Surface::HeartMuscle => heart_muscle(&s, &mut l),
        Surface::Blood => blood(&s, &mut l),
        Surface::CorticalBone => cortical_bone(&s, &mut l),
        Surface::CancellousBone => cancellous_bone(&s, &mut l),
        Surface::Cartilage => cartilage(&s, &mut l),
        Surface::Leaflet => leaflet(&s, &mut l),
        Surface::Fat => fat(&s, &mut l),
        Surface::Membrane | Surface::Vessel | Surface::Skin | Surface::Nerve | Surface::Meniscus => sheet(&s, &mut l),
        Surface::BrushedMetal => brushed_metal(&s, &mut l),
        Surface::Overlay => l.glow = true,
        _ => {}
    }
    l
}
fn muscle(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let f = s.m.feature;
    let rise = s.m.relief / s.m.feature;
    let (broad, _) = s.flow(21., 0.);
    let (belly, bundle, strand) = (
        s.layer(f * 3.4, 80., 3.3, f * 2.8),
        s.layer(f, 80., 0., f * 0.8),
        s.layer(f * 0.36, 60., 1.7, f * 0.30),
    );
    let gap = step(0.3, 0.8, -bundle.0);
    let mut red = mul(
        m.albedo,
        (1. + 0.2 * broad) * (1. + 0.44 * belly.0 + 0.42 * bundle.0 + 0.30 * strand.0),
    );
    let pale = step(0.15, 0.85, bundle.0 * 0.7 + strand.0 * 0.5 + belly.0 * 0.5);
    red = mix3(red, m.accent, pale * (0.20 + 0.14 * broad));
    let white = mul([0.575, 0.57, 0.555], 1. + 0.2 * belly.0 + 0.3 * bundle.0 + 0.22 * strand.0);
    let ragged = 0.42 * bundle.0 + 0.42 * belly.0 + 0.22 * strand.0 + 0.14 * broad;
    let share = step(0.22, 0.80, r.wear + ragged * sat(r.wear * 4.) * sat((1. - r.wear) * 4.));
    l.albedo = mix3(red, mix3(white, [0.42, 0.22, 0.18], gap * 0.45), share);
    l.slope = (belly.1 * 1.3 + bundle.1 * 1.7 + strand.1) * rise;
    l.cavity = 1. - 0.34 * gap * (1. - 0.5 * share);
    l.film = 0.66;
    l.sheen = mix3([0.035, 0.018, 0.016], [0.13, 0.14, 0.15], share);
    l.scatter = mix3(m.scatter, [1.7, 1.3, 0.95], share);
}
fn tendon(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let f = s.m.feature;
    let rise = s.m.relief / s.m.feature;
    let (broad, _) = s.flow(13., 0.);
    let (band, strand, fibre) = (
        s.layer(f * 9., 40., 4.9, f * 7.),
        s.layer(f * 3.2, 60., 0., f * 2.6),
        s.layer(f, 60., 2.3, f * 0.8),
    );
    let (gap, wide) = (step(0.35, 0.85, -strand.0), step(0.3, 0.85, -band.0));
    l.albedo = mul(m.albedo, 1. + 0.05 * broad + 0.13 * band.0 + 0.17 * strand.0 + 0.16 * fibre.0);
    l.albedo = mix3(l.albedo, m.accent, gap * 0.42 + wide * 0.34);
    let warm = [l.albedo[0] * 0.98, l.albedo[1] * 0.80, l.albedo[2] * 0.73];
    l.albedo = mix3(l.albedo, warm, sat(broad * 1.1) * 0.32);
    l.slope = (band.1 + strand.1 + fibre.1 * 1.1) * rise;
    l.cavity = 1. - 0.24 * gap - 0.18 * wide;
    l.film = 0.72;
    l.sheen = [0.115, 0.125, 0.135];
    stain(l, r.wear * (0.8 + 0.5 * broad));
}
fn heart_muscle(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let f = s.m.feature;
    let rise = s.m.relief / s.m.feature;
    let ((broad, _), (mottle, slope)) = (s.flow(14., 0.), s.flow(4.3, 0.));
    let (stroke, hair) = (s.layer(f, 7., 0., f * 0.8), s.layer(f * 0.42, 13., 2.9, f * 0.36));
    let here = step(-0.35, 0.55, mottle + broad * 0.8);
    l.albedo = mul(
        m.albedo,
        (1. + 0.16 * broad + 0.13 * mottle) * (1. + (0.2 * stroke.0 + 0.2 * hair.0) * mix(0.45, 1., here)),
    );
    l.albedo = mix3(
        l.albedo,
        m.accent,
        step(0.2, 0.85, stroke.0 * 0.75 + hair.0 * 0.55) * here * 0.42,
    );
    l.slope = (stroke.1 + hair.1 * 0.55) * rise + slope * 0.035;
    l.film = 0.5;
    stain(l, r.wear * (0.8 + 0.5 * mottle));
}
fn blood(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let f = s.m.feature;
    let rise = s.m.relief / s.m.feature;
    let q = r.p - r.t * (r.flow % 20.);
    let swell = s.noise.at(q * (1. / (f * 1.5)));
    let thread = s.noise.at(q * (1. / (f * 0.5)) + v3(4.3, 0., 0.));
    l.slope = (swell.1 * 1.05 + thread.1 * 0.05) * rise;
    let rim = (1. - r.slant).powf(1.7);
    l.albedo = mul(m.albedo, 1. + 0.3 * swell.0 + 0.4 * thread.0);
    l.albedo = mix3(
        l.albedo,
        m.accent,
        sat((-r.thick * 0.8).exp() * 0.45 + 0.1 * sat(swell.0)) * (1. - rim),
    );
    l.albedo = mul(l.albedo, 1. - 0.62 * rim);
    l.film = 1.;
    l.calm = true;
}
fn cortical_bone(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let ((broad, _), (mottle, slope)) = (s.flow(14., 0.), s.flow(4.2, 0.));
    l.albedo = mul(m.albedo, 1. + 0.08 * sat(0.5 + broad));
    let a = l.albedo;
    l.albedo = mix3(a, [a[0] * 0.93, a[1] * 0.80, a[2] * 0.68], sat(mottle * 1.2 + 0.15) * 0.55);
    l.slope = slope * 0.03;
    stain(l, r.wear * 1.2 - 0.2 + 0.3 * mottle * r.wear);
}
fn cancellous_bone(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let f = s.m.feature;
    let ((tone, _), (hole, slope)) = (s.flow(3.1, 0.), s.flow(f * 0.62, 1.3));
    let rim = step(0.55, 0.82, r.wear + tone * 0.06);
    let pit = step(0.02, 0.22, hole) * (1. - rim);
    let net = mix3(m.albedo, [0.74, 0.43, 0.31], sat(0.42 + 0.35 * tone));
    l.albedo = mix3(
        mix3(net, mul(m.albedo, 1.1), rim),
        mix3([0.40, 0.13, 0.08], m.accent, step(0.1, 0.5, hole)),
        pit,
    );
    l.slope = slope * (-0.35 * (1. - rim) * (1. - pit));
    l.cavity = 1. - 0.5 * pit;
}
fn cartilage(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let ((broad, _), (mottle, slope)) = (s.flow(9., 0.), s.flow(2.6, 0.));
    let loss = r.wear + (broad * 0.16 + mottle * 0.09) * step(0.03, 0.3, r.wear) * (1. - step(0.9, 1., r.wear));
    let (frayed, bare) = (step(0.22, 0.5, loss), step(0.6, 0.7, loss));
    l.albedo = mix3(
        mul(m.albedo, 1. + 0.05 * broad),
        [0.80, 0.70, 0.56],
        (-r.thick * 0.9).exp() * 0.45,
    );
    l.albedo = mix3(
        l.albedo,
        mix3([0.76, 0.66, 0.46], [0.62, 0.46, 0.30], sat(0.5 + mottle)),
        frayed * 0.85,
    );
    l.albedo = mix3(l.albedo, mul([0.80, 0.68, 0.47], 1. + 0.1 * mottle), bare);
    l.slope = slope * mix(0.006, 0.05, frayed * (1. - bare));
    l.film = 0.5;
}
fn leaflet(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let f = s.m.feature;
    let rise = s.m.relief / s.m.feature;
    let (broad, _) = s.flow(7., 0.);
    let (fold, strand) = (s.layer(f * 7., 12., 4.9, f * 5.), s.layer(f * 2.2, 40., 0., f * 1.8));
    l.albedo = mul(m.albedo, 1. + 0.1 * broad + 0.13 * fold.0 + 0.11 * strand.0);
    let sheer = (-r.thick * 0.9).exp() * (1. - r.wear) * sat(0.62 - 0.45 * fold.0 - 0.25 * strand.0);
    l.albedo = mix3(mix3(l.albedo, m.accent, sheer), mul(m.albedo, 1.14), sat(r.wear));
    l.slope = (fold.1 * 2.4 + strand.1 * 1.2) * rise;
    l.film = 0.75;
    l.sheen = [0.07, 0.065, 0.06];
}
fn fat(s: &Spot, l: &mut Look) {
    let m = s.m;
    let f = s.m.feature;
    let rise = s.m.relief / s.m.feature;
    let ((broad, _), (big, slope)) = (s.flow(15., 0.), s.flow(f, 0.));
    let valley = 1. - step(-0.35, 0.05, big);
    let a = mul(m.albedo, 1. + 0.1 * broad);
    l.albedo = mix3(
        [a[0], a[1], a[2] * 1.1],
        [a[0] * 0.95, a[1] * 0.78, a[2] * 0.55],
        valley * 0.6,
    );
    l.slope = slope * (rise * 2.);
    l.cavity = 1. - 0.25 * valley;
    l.film = 0.9;
}
fn sheet(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let f = s.m.feature;
    let rise = s.m.relief / s.m.feature;
    let ((broad, _), (fold, slope)) = (s.flow(13., 0.), s.flow(f.max(1.7) * 1.4, 0.));
    let strand = s.layer(0.9, 40., 1.3, 0.8);
    let coat = m.surface == Surface::Vessel;
    l.albedo = mul(
        m.albedo,
        1. + 0.12 * broad + 0.07 * fold + if coat { 0. } else { 0.1 * strand.0 },
    );
    if coat {
        l.albedo = mix3(
            mix3(l.albedo, m.accent, sat(0.18 + 0.3 * broad)),
            [0.74, 0.61, 0.49],
            sat(r.wear),
        );
        l.slope = slope * 0.03;
    } else {
        let a = l.albedo;
        l.albedo = mix3(a, [a[0] * 0.95, a[1] * 0.72, a[2] * 0.66], sat(broad + 0.25) * 0.55);
        l.albedo = mix3(l.albedo, [0.74, 0.62, 0.54], sat(strand.0 * 1.2 - 0.1) * 0.28);
        l.slope = slope * (rise * 1.1) + strand.1 * 0.045;
        stain(l, r.wear * (0.8 + 0.5 * broad));
    }
    l.film = 0.75;
}
fn brushed_metal(s: &Spot, l: &mut Look) {
    let r = s.r;
    let m = s.m;
    let (smear, _) = s.flow(5., 2.);
    let coarse = s.layer(1.1, 40., 1., 1.);
    l.rough = sat(m.roughness * (1. + 0.3 * smear + 0.16 * coarse.0));
    l.albedo = mul(l.albedo, 1. - 0.1 * sat(smear * 1.5) + 0.09 * coarse.0);
    l.slope = coarse.1 * 0.012;
    stain(l, r.wear);
}
