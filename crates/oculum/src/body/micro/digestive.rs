use super::*;

/// The drawings this module paints, by the name diagram pages use.
pub(super) const DRAWINGS: &[(&str, fn(&mut Diagram))] = &[
    ("gut.layers", layers),
    ("gut.folds", folds),
    ("gut.plexuses", plexuses),
    ("gut.innervation", innervation),
    ("liver.lobules", lobules),
    ("liver.plates", plates),
    ("liver.bile", bile),
    ("liver.classic", classic),
    ("liver.portal", portal),
    ("liver.acinus", acinus),
    ("liver.sinusoid", sinusoid),
];

type Pos = [f32; 2];
const GOLD: u32 = 0xffca54;
const CREAM: u32 = 0xffedb5;
const RED: u32 = 0xe24355;
const BLUE: u32 = 0x4278cd;
const GREEN: u32 = 0x44da9f;
const PEACH: u32 = 0xffaf85;
const PLUM: u32 = 0x873f61;
const ROSE: u32 = 0xe57679;
const VEIN: u32 = 0x523e7a;

fn mix(a: Pos, b: Pos, t: f32) -> Pos {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn radial([x, y]: Pos, radius: f32, angle: f32) -> Pos {
    [x + radius * angle.cos(), y + radius * angle.sin()]
}

fn flow(d: &mut Diagram, a: Pos, b: Pos, phase: f32, r: f32, color: u32) {
    let t = (d.time * 0.42 + phase).fract();
    d.ellipse(mix(a, b, t), [r, r], color);
}

fn villus(d: &mut Diagram, base: Pos, tip: Pos, w: f32) {
    d.line(base, tip, w, PLUM);
    d.ellipse(tip, [w * 0.5; 2], PLUM);
    d.line(base, tip, w * 0.83, ROSE);
    d.ellipse(tip, [w * 0.41; 2], ROSE);
    d.line(base, tip, w * 0.48, CREAM);
    d.line(base, mix(base, tip, 0.82), w * 0.13, 0x52af92);
}

fn muscle(d: &mut Diagram, y: f32, h: f32, circular: bool) {
    d.rect([60., y, 520., h], 9., PLUM);
    let count = if circular { 32 } else { (h / 12.) as usize };
    for i in 0..count {
        let t = (i as f32 + 0.5) / count as f32;
        let (a, b) = if circular {
            let x = 68. + t * 502.;
            ([x - 5., y + 9.], [x + 5., y + h - 9.])
        } else {
            ([70., y + t * h], [570., y + t * h])
        };
        d.line(a, b, if circular { 13. } else { 10. }, ROSE);
        d.line(a, b, 3., 0xff9989);
        let p = mix(a, b, 0.24 + (i * 7 % 13) as f32 * 0.04);
        d.ellipse(p, if circular { [2., 6.] } else { [11., 2.] }, PLUM);
    }
}

fn layers(d: &mut Diagram) {
    d.rect([57., 347., 526., 32.], 13., 0x64b7bc);
    d.rect([62., 361., 516., 10.], 5., 0xaaf1e1);
    muscle(d, 302., 56., false);
    muscle(d, 222., 80., true);
    d.rect([60., 150., 520., 73.], 10., 0xf6c694);
    for (y, c) in [(187., RED), (207., BLUE)] {
        d.line([78., y], [563., y], 9., c);
        for i in 0..5 {
            let x = 95. + 106. * i as f32;
            d.line([x, y], [x + 19., 156.], 4., c);
            flow(d, [x, y], [x + 95., y], 0., 2.5, CREAM);
        }
    }
    d.rect([60., 112., 520., 56.], 8., PLUM);
    d.rect([63., 114., 514., 44.], 6., PEACH);
    for i in 0..16 {
        let x = 80. + i as f32 * 32.;
        villus(d, [x, 131.], [x, 55. + 11. * (x * 0.1).sin()], 29.);
        d.ellipse([x, 143.], [9., 5.], ROSE);
    }
    d.point([240., 92.], "mucosa");
    d.point([401., 191.], "submucosa");
    d.point([172., 258.], "circular-muscle");
    d.point([354., 329.], "longitudinal-muscle");
    d.point([509., 366.], "serosa");
}

fn folds(d: &mut Diagram) {
    d.rect([41., 307., 558., 69.], 14., PLUM);
    d.rect([41., 315., 558., 38.], 8., ROSE);
    d.rect([41., 280., 558., 40.], 7., CREAM);
    for x in [140., 320., 500.] {
        // The submucosal core rises with each fold but stops below the villi.
        let top = if x == 320. { 96. } else { 141. };
        d.rect([x - 58., top, 116., 312. - top], 55., CREAM);
        for s in [-1., 1.] {
            d.line(
                [x + s * 19., 302.],
                [x + s * 19., top + 50.],
                7.,
                if s < 0. { RED } else { BLUE },
            );
            for i in 0..4 {
                let y = top + 65. + i as f32 * 35.;
                d.line([x + s * 19., y], [x + s * 52., y - 16.], 3., RED);
            }
        }
        let center = [x, top + 56.];
        for i in 0..11 {
            let a = core::f32::consts::PI * (1. + i as f32 / 10.);
            villus(d, radial(center, 46., a), radial(center, 91., a), 17.);
        }
        for s in [-1., 1.] {
            for i in 1..=if x == 320. { 7 } else { 5 } {
                let y = center[1] + i as f32 * 17.;
                villus(d, [x + s * 49., y], [x + s * 79., y - 5.], 16.);
            }
        }
    }
    for i in 0..10 {
        let x = 44. + 550. * (d.time * 0.085 + i as f32 / 10.).fract();
        let y = 81. - 38. * (-((x - 320.) / 86.).powi(2)).exp() + 8. * (x / 20.).sin();
        d.ellipse([x, y], [5., 4.], GOLD);
    }
    d.point([320., 197.], "circular-fold");
    d.point([141., 106.], "villi");
    d.point([518., 231.], "submucosal-core");
    d.point([225., 336.], "muscularis-externa");
}

fn nerve_net(d: &mut Diagram, y: f32, color: u32) {
    for i in 0..7 {
        let x = 86. + i as f32 * 78.;
        let p = [x, y + if i % 2 == 0 { -7. } else { 7. }];
        if i < 6 {
            let q = [x + 78., 2. * y - p[1]];
            d.line(p, q, 4., color);
            d.path(&[p, [x + 41., y - 24.], q], 2., color);
            flow(d, p, q, i as f32 / 3., 4., 0xffffff);
        }
        for a in 0..6 {
            d.line(p, radial(p, 26., a as f32 * 1.047), 2., color);
        }
        d.ellipse(p, [13., 9.], color);
        d.ellipse(p, [5., 4.], PLUM);
    }
}

fn plexuses(d: &mut Diagram) {
    d.rect([60., 46., 520., 100.], 12., 0x85506a);
    for i in 0..26 {
        let x = 70. + 20. * i as f32;
        d.rect([x - 8., 35., 16., 45.], 7., PEACH);
        d.ellipse([x, 65.], [4., 7.], PLUM);
    }
    muscle(d, 146., 98., true);
    d.rect([60., 244., 520., 64.], 6., 0x673556);
    muscle(d, 308., 72., false);
    for x in [164., 320., 476.] {
        d.path(&[[x, 111.], [x - 19., 71.], [x - 26., 49.]], 3., GREEN);
        d.path(&[[x, 277.], [x + 20., 227.], [x + 16., 184.]], 3., GOLD);
        d.line([x, 277.], [x - 36., 347.], 3., GOLD);
    }
    nerve_net(d, 112., GREEN);
    nerve_net(d, 276., GOLD);
    d.point([242., 108.], "submucosal-plexus");
    d.point([433., 190.], "circular-layer");
    d.point([320., 281.], "myenteric-plexus");
    d.point([174., 345.], "longitudinal-layer");
}

fn innervation(d: &mut Diagram) {
    // Oral end at left; the narrowing follows the bolus.
    let x = 320. + 42. * (d.time * 1.4).sin();
    d.rect([48., 100., 544., 220.], 23., 0x673556);
    for i in 0..90 {
        let u = 53. + i as f32 * 6.;
        let h = 63. - 46. * (-((u - x + 104.) / 43.).powi(2)).exp()
            + 22. * (-((u - x - 60.) / 90.).powi(2)).exp();
        for s in [-1., 1.] {
            d.line([u, 210. + s * 102.], [u, 210. + s * h], 6., ROSE);
            d.line([u, 210. + s * h], [u, 210. + s * (h - 11.)], 7., PEACH);
        }
    }
    d.ellipse([x, 210.], [65., 50.], 0xd98942);
    for i in 0..32 {
        let a = i as f32;
        d.ellipse(radial([x, 210.], 7. * a.sqrt(), a * 2.4), [6., 4.], GOLD);
    }
    nerve_net(d, 72., GOLD);
    nerve_net(d, 348., GOLD);
    for y in [72.0_f32, 348.] {
        let s = (210. - y).signum();
        let receptor = [x, y + s * 68.];
        d.line(receptor, [320., y], 4., CREAM);
        flow(d, receptor, [320., y], 0., 5., 0xffffff);
        for (u, color) in [(164., GOLD), (476., GREEN)] {
            let end = [u, y + s * 51.];
            d.path(&[[320., y], [u, y], end], 5., color);
            flow(d, [320., y], [u, y], 0., 5., 0xffffff);
            for j in -2..=2 {
                d.line(end, [u + j as f32 * 13., end[1] + s * 13.], 3., color);
            }
        }
    }
    d.point([320., 138.], "stretch-sensing");
    d.point([168., 159.], "ascending-excitation");
    d.point([476., 123.], "descending-inhibition");
    d.point([316., 349.], "local-reflex-circuit");
}

fn cell(d: &mut Diagram, [x, y]: Pos, r: f32) {
    d.rect([x - r, y - r, 2. * r, 2. * r], r * 0.68, PLUM);
    d.rect(
        [x - r * 0.92, y - r * 0.92, r * 1.84, r * 1.84],
        r * 0.62,
        PEACH,
    );
    d.ellipse([x + r * 0.12, y], [r * 0.41; 2], PLUM);
    d.ellipse([x + r * 0.19, y - r * 0.09], [r * 0.16; 2], 0xd88da9);
}

fn triad(d: &mut Diagram, [x, y]: Pos, r: f32) {
    d.ellipse([x, y], [r * 1.23, r], CREAM);
    d.ellipse([x - r * 0.41, y], [r * 0.63, r * 0.69], BLUE);
    d.ellipse([x + r * 0.53, y - r * 0.36], [r * 0.36; 2], RED);
    d.ellipse([x + r * 0.53, y + r * 0.43], [r * 0.39; 2], 0x218466);
    d.ellipse([x + r * 0.53, y + r * 0.43], [r * 0.23; 2], GREEN);
}

fn central(d: &mut Diagram, p: Pos, r: f32) {
    d.ellipse(p, [r; 2], 0xb8c9ff);
    d.ellipse(p, [r * 0.79; 2], VEIN);
}

fn vertex(c: Pos, r: f32, i: usize) -> Pos {
    radial(c, r, i as f32 * core::f32::consts::FRAC_PI_3)
}

fn lobule(d: &mut Diagram, c: Pos, r: f32) {
    for i in 0..6 {
        let a = vertex(c, r, i);
        let b = vertex(c, r, i + 1);
        d.line(a, b, 3., PEACH);
        for j in 0..4 {
            let p = mix(a, b, j as f32 / 4.);
            d.line(c, mix(c, p, 0.93), r * 0.114, ROSE);
            for t in [0.45, 0.68, 0.86] {
                d.ellipse(mix(c, p, t), [r * 0.029; 2], PLUM);
            }
        }
        d.line(c, a, r * 0.045, BLUE);
        flow(d, a, c, i as f32 * 0.17, r * 0.035, 0xf5c1e0);
    }
    central(d, c, r * 0.18);
}

fn lobules(d: &mut Diagram) {
    let c = [320., 210.];
    let r = 76.;
    for i in -1..=1 {
        for j in -1..=1 {
            let p = [c[0] + 1.5 * r * i as f32, c[1] + 131.64 * j as f32];
            if i == 0 {
                lobule(d, p, r);
            } else if j != 1 {
                lobule(d, [p[0], p[1] + 65.82], r);
            }
        }
    }
    for i in 0..6 {
        triad(d, vertex(c, r, i), 13.);
        triad(d, vertex(c, r * 2., i), 11.);
    }
    d.point([320., 210.], "central-vein");
    d.point([396., 210.], "shared-portal-tract");
    d.point([206., 276.], "classic-lobule");
    d.point([320., 144.], "lobular-boundary");
}

fn plates(d: &mut Diagram) {
    d.rect([53., 47., 535., 326.], 25., VEIN);
    for row in 0..4 {
        let y = 77. + row as f32 * 89.;
        for i in 0..10 {
            if (row == 1 && i == 4) || (row == 2 && i == 7) {
                continue;
            }
            let x = 90. + i as f32 * 51.;
            cell(d, [x, y], 26.);
            d.line([x + 25., y - 13.], [x + 25., y + 13.], 3., GREEN);
        }
        if row == 3 {
            break;
        }
        for i in 0..9 {
            let p = mix(
                [72., y + 44.],
                [562., y + 44.],
                (d.time * 0.14 + i as f32 / 9.).fract(),
            );
            d.ellipse(p, [13., 8.], RED);
            d.ellipse(p, [7., 4.], 0xff9388);
        }
    }
    for x in [294., 447.] {
        let y = if x == 294. { 166. } else { 255. };
        flow(d, [x, y - 44.], [x, y + 44.], 0., 9., RED);
    }
    d.point([191., 78.], "hepatic-plate");
    d.point([421., 121.], "sinusoid");
    d.point([294., 166.], "connected-channels");
    d.point([166., 255.], "bile-canaliculus");
}

fn bile(d: &mut Diagram) {
    for i in 0..5 {
        let x = 80. + i as f32 * 68.;
        for y in [69., 137., 211., 279.] {
            cell(d, [x, y], 34.);
        }
        if i < 4 {
            for (y, end) in [(49., 103.), (155., 103.), (192., 245.), (304., 245.)] {
                let p = [x + 34., y];
                let q = [x + 34., end];
                d.line(p, q, 5., GREEN);
                flow(d, p, q, i as f32 * 0.25, 3., CREAM);
            }
        }
    }
    for y in [103., 245.] {
        let joint = [451., 174.];
        d.path(&[[63., y], [394., y], joint], 9., GREEN);
        for i in 0..5 {
            flow(d, [63., y], [394., y], i as f32 / 5., 4., CREAM);
        }
        flow(d, [394., y], joint, 0., 4., CREAM);
    }
    d.line([451., 174.], [578., 174.], 49., 0x258475);
    for i in 0..6 {
        for y in [154., 194.] {
            let x = 461. + i as f32 * 22.;
            d.rect([x - 10., y - 11., 20., 22.], 5., 0x91e5c4);
            d.ellipse([x, y], [5., 5.], VEIN);
        }
    }
    d.line([451., 174.], [590., 174.], 17., GREEN);
    flow(d, [451., 174.], [590., 174.], 0., 6., CREAM);
    d.line([54., 352.], [488., 352.], 40., VEIN);
    for i in 0..9 {
        flow(d, [480., 352.], [62., 352.], i as f32 / 9., 9., RED);
    }
    d.point([182., 103.], "bile-canaliculi");
    d.point([426., 141.], "canal-of-hering");
    d.point([538., 195.], "interlobular-bile-duct");
    d.point([307., 352.], "opposing-flows");
}

fn classic(d: &mut Diagram) {
    let c = [320., 210.];
    lobule(d, c, 190.);
    for i in 0..6 {
        let p = vertex(c, 190., i);
        let q = mix(c, p, 0.27);
        d.line(p, q, 8., BLUE);
        for j in 0..4 {
            flow(d, p, q, j as f32 / 4., 4., 0xff9aab);
        }
        triad(d, p, 23.);
    }
    d.point(c, "central-vein");
    d.point([510., 210.], "portal-tract");
    d.point([258., 103.], "centripetal-flow");
    d.point([321., 375.], "classic-boundary");
}

fn portal(d: &mut Diagram) {
    let c = [320., 210.];
    let corners = [[127., 210.], [416.5, 42.85], [416.5, 377.15]];
    for i in 0..3 {
        let p = corners[i];
        let q = corners[(i + 1) % 3];
        d.line(p, q, 4., CREAM);
        let seam = mix(p, q, 0.5);
        d.line(c, seam, 4., PLUM);
        for j in 0..6 {
            let start = mix(p, q, (j as f32 + 0.5) / 6.);
            let end = mix(start, c, 0.88);
            d.line(start, end, 10., ROSE);
            for t in [0.14, 0.36, 0.58] {
                d.ellipse(mix(start, end, t), [4.; 2], PLUM);
            }
            let a = mix(p, q, j as f32 / 6.);
            d.line(a, c, 3., GREEN);
            flow(d, mix(a, c, 0.15), c, j as f32 * 0.21, 3.5, CREAM);
        }
        central(d, p, 21.);
    }
    triad(d, c, 31.);
    d.point([337., 223.], "shared-bile-duct");
    d.point([127., 210.], "central-veins");
    d.point([416., 290.], "drainage-boundary");
    d.point([310., 131.], "bile-flow");
}

fn acinus(d: &mut Diagram) {
    let top = [320., 66.];
    let bottom = [320., 354.];
    for sign in [-1., 1.] {
        let end = [320. + sign * 249., 210.];
        for i in 0..25 {
            let t = (i as f32 + 0.5) / 25.;
            let a = mix(top, end, t);
            let b = mix(bottom, end, t);
            let color = if t < 0.33 {
                0x49bdaf
            } else if t < 0.66 {
                0xecad58
            } else {
                0xbd688d
            };
            d.line(a, b, 10.5, color);
            for j in 0..((1. - t) * 12.) as usize {
                d.ellipse(
                    mix(a, b, (j as f32 + 0.5) / ((1. - t) * 12.).floor()),
                    [3.; 2],
                    PLUM,
                );
            }
        }
        for j in 0..7 {
            let p = mix(top, bottom, (j as f32 + 1.) / 8.);
            d.line(p, end, 3., VEIN);
            flow(d, p, end, j as f32 * 0.19, 4., 0xffdad4);
        }
        d.path(&[top, end, bottom], 3., CREAM);
        central(d, end, 22.);
    }
    d.line([314., 66.], [314., 354.], 8., BLUE);
    d.line([326., 66.], [326., 354.], 6., RED);
    triad(d, top, 24.);
    triad(d, bottom, 24.);
    d.point([320., 66.], "short-axis");
    d.point([365., 167.], "zone-1-periportal");
    d.point([199., 223.], "zone-2-intermediate");
    d.point([505., 211.], "zone-3-pericentral");
    d.point([71., 210.], "long-axis");
}

fn sinusoid(d: &mut Diagram) {
    d.rect([38., 43., 564., 143.], 28., VEIN);
    d.rect([38., 174., 564., 83.], 12., 0xf5cf9f);
    for i in 0..11 {
        let x = 70. + i as f32 * 49.;
        d.line([x - 22., 179.], [x + 15., 179.], 9., 0x56b6be);
        if i % 3 == 0 {
            d.ellipse([x, 176.], [15., 9.], 0x389297);
        }
        let p = mix(
            [64., 91.],
            [571., 91.],
            (d.time * 0.13 + i as f32 / 11.).fract(),
        );
        let pos = [p[0], p[1] + 22. * (i as f32 * 2.7).sin()];
        d.ellipse(pos, [18., 11.], RED);
        d.ellipse(pos, [10., 5.], 0xff978b);
        if i % 2 == 0 {
            flow(
                d,
                [x + 21., 147.],
                [x + 21., 229.],
                i as f32 * 0.1,
                3.,
                0x99f4ff,
            );
        }
    }
    for i in 0..5 {
        let x = 100. + i as f32 * 110.;
        cell(d, [x, 301.], 56.);
        for j in 0..10 {
            let u = x - 43. + j as f32 * 9.;
            d.line([u, 254.], [u + 2., 232. + 4. * (u * 0.2).sin()], 5., ROSE);
        }
        if i < 4 {
            d.line([x + 55., 289.], [x + 55., 328.], 10., GREEN);
            flow(d, [x + 55., 289.], [x + 55., 328.], 0., 3., CREAM);
        }
    }
    for i in 0..9 {
        d.line(
            [200., 145.],
            radial([200., 145.], 34., i as f32 * 0.7),
            7.,
            GOLD,
        );
        d.line(
            [439., 209.],
            radial([439., 209.], 25., i as f32 * 0.7),
            4.,
            0xc27751,
        );
    }
    d.ellipse([200., 145.], [26., 23.], GOLD);
    d.ellipse([196., 144.], [11., 14.], PLUM);
    d.ellipse([439., 209.], [19., 14.], 0xc27751);
    d.ellipse([434., 208.], [7., 7.], CREAM);
    d.point([200., 145.], "kupffer-cell");
    d.point([315., 177.], "fenestrated-endothelium");
    d.point([136., 212.], "space-of-disse");
    d.point([439., 209.], "stellate-cell");
    d.point([321., 300.], "hepatocyte");
    d.point([485., 309.], "bile-canaliculus");
}
