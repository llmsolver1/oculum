use super::*;
use std::f32::consts::FRAC_PI_3;

type Pt = [f32; 2];
const AIR: u32 = 0xffedcd;
const WALL: u32 = 0xce646e;
const ROSE: u32 = 0xffab97;
const ARTERY: u32 = 0x397bd1;
const VEIN: u32 = 0xdf4059;
const LYMPH: u32 = 0x24b58a;
const MATRIX: u32 = 0xffd26f;
const NUCLEUS: u32 = 0x733e78;

/// The drawings this module paints, by the name diagram pages use.
pub(super) const DRAWINGS: &[(&str, fn(&mut Diagram))] = &[
    ("lung.lobules", lobules),
    ("lung.centre", centre),
    ("lung.acinus", acinus),
    ("lung.septa", septa),
    ("lung.pedicle", pedicle),
    ("lung.sac", sac),
    ("lung.barrier", barrier),
    ("lung.layers", layers),
];

fn polar([x, y]: Pt, r: f32, angle: f32) -> Pt {
    [x + r * angle.cos(), y + r * angle.sin()]
}

fn disc(d: &mut Diagram, p: Pt, r: f32, color: u32) {
    d.ellipse(p, [r, r], color);
}

fn tube(d: &mut Diagram, points: &[Pt], w: f32, outer: u32, inner: u32) {
    d.path(points, w, outer);
    d.path(points, w * 0.62, inner);
}

fn flow(d: &mut Diagram, a: Pt, b: Pt, phase: f32, color: u32) {
    let t = (d.time * 0.38 + phase).fract();
    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    disc(d, p, 4., color);
}

// Small air spaces in sections of the surrounding parenchyma.
fn spaces(d: &mut Diagram, [x, y]: Pt, cols: i32, rows: i32, size: f32) {
    for j in 0..rows {
        for i in 0..cols {
            let k = (j * 17 + i * 7) as f32;
            let p = [
                x + (i as f32 + 0.45 * (j % 2) as f32) * size,
                y + (j as f32 * 0.85 + 0.08 * k.sin()) * size,
            ];
            let r = size * (0.51 + 0.035 * (k + d.time * 1.5).sin());
            disc(d, p, r, WALL);
            disc(d, p, r * 0.84, ROSE);
            disc(d, p, r * 0.68, AIR);
        }
    }
}

fn lobules(d: &mut Diagram) {
    // Staggered rows share septal borders. One lobule is opened to its core.
    for row in -1..=1 {
        let y = 210. + row as f32 * 111.;
        let n = if row == 0 { 3 } else { 4 };
        for col in 0..n {
            let x = 320. + (col as f32 - (n - 1) as f32 / 2.) * 128.;
            let c = [x, y];
            let mut rim = [[0.; 2]; 7];
            for (i, p) in rim.iter_mut().enumerate() {
                *p = polar(c, 74., (i as f32 + 0.5) * FRAC_PI_3);
            }
            disc(d, c, 64., ROSE);
            for j in 0..6 {
                let a = j as f32 * FRAC_PI_3;
                let end = polar(c, 41., a);
                for k in 0..5 {
                    let p = polar(end, 12., k as f32 * 1.257 + a);
                    disc(d, p, 10., WALL);
                    disc(d, p, 8.3, AIR);
                }
                d.line(c, end, 8., WALL);
                d.line(c, end, 5., AIR);
                d.line(polar(c, 10., a + 0.6), polar(c, 35., a + 0.25), 3., ARTERY);
            }
            disc(d, c, 14., WALL);
            disc(d, c, 10., AIR);
            disc(d, [x + 14., y - 10.], 7., ARTERY);
            tube(d, &rim, 8., 0xba7988, 0xffd8bb);
        }
    }
    let vein = [
        [128., 25.],
        [192., 62.],
        [192., 136.],
        [256., 173.],
        [256., 247.],
        [320., 284.],
        [320., 358.],
        [384., 395.],
    ];
    tube(d, &vein, 9., 0xad3557, VEIN);
    for pair in vein.windows(2) {
        flow(d, pair[0], pair[1], 0., 0xffb5aa);
    }
    d.point([320., 210.], "secondary-pulmonary-lobule");
    d.point([448., 210.], "lobular-bronchiole");
    d.point([360., 99.], "acinus");
    d.point([256., 237.], "interlobular-vein");
    d.point([448., 317.], "interlobular-septum");
}

fn centre(d: &mut Diagram) {
    spaces(d, [72., 64.], 12, 9, 44.);
    d.ellipse([311., 210.], [220., 135.], 0xe99389);
    let c = [236., 203.];
    for (r, color) in [(116., 0xa64664), (109., 0xf28178), (94., WALL), (88., AIR)] {
        disc(d, c, r, color);
    }
    for i in 0..40 {
        let a = i as f32 * 0.15708;
        d.line(polar(c, 101., a), polar(c, 101., a + 0.08), 4., NUCLEUS);
        let r = 83. + 10. * (a * 8.).cos();
        let p = polar(c, r, a);
        d.line(polar(c, 93., a), p, 16., 0xffbd9c);
        disc(d, p, 4., NUCLEUS);
        d.line(polar(c, r - 9., a), polar(c, r - 15., a), 2., WALL);
    }
    let a = [439., 179.];
    for (r, color) in [
        (77., 0x614779),
        (71., 0xa68ac1),
        (58., ARTERY),
        (51., 0xb9e1ff),
    ] {
        disc(d, a, r, color);
    }
    for i in 0..9 {
        let p = polar(a, 33., i as f32 * 0.698 + d.time * 0.22);
        d.ellipse(p, [10., 7.], 0xa34069);
        d.ellipse(p, [6., 3.], 0xd27589);
    }
    d.ellipse([408., 287.], [63., 23.], LYMPH);
    d.ellipse([408., 287.], [57., 18.], 0xbff5cb);
    for i in 0..3 {
        flow(d, [361., 287.], [453., 287.], i as f32 / 3., LYMPH);
    }
    d.point(c, "bronchiolar-lumen");
    d.point([158., 146.], "smooth-muscle");
    d.point([283., 248.], "ciliated-epithelium");
    d.point(a, "pulmonary-artery-branch");
    d.point([408., 287.], "deep-lymphatic");
}

fn acinus(d: &mut Diagram) {
    let root = [320., 102.];
    tube(d, &[[320., 22.], root], 48., WALL, AIR);
    for side in [-1., 1.] {
        let fork = [320. + side * 131., 196.];
        tube(d, &[root, fork], 36., WALL, AIR);
        for i in 0..3 {
            let x = 320. + side * (58. + i as f32 * 30.);
            let y = 102. + (x - 320.).abs() * 0.72;
            let s = if i == 1 { -1. } else { 1. };
            let p = [x + side * s * 12., y - s * 17.];
            disc(d, p, 18., WALL);
            disc(d, p, 13., AIR);
            d.line([x, y], p, 13., AIR);
        }
        for branch in -1..=1 {
            let end = [
                fork[0] + branch as f32 * 94.,
                332. - branch as f32 * 18. * side,
            ];
            let angle = (end[1] - fork[1]).atan2(end[0] - fork[0]);
            tube(d, &[fork, end], 29., WALL, AIR);
            for j in 1..=4 {
                let t = j as f32 / 5.;
                let c = [
                    fork[0] + (end[0] - fork[0]) * t,
                    fork[1] + (end[1] - fork[1]) * t,
                ];
                for s in [-1., 1.] {
                    let p = polar(c, 18., angle + s * 1.57);
                    disc(d, p, 15., WALL);
                    disc(d, p, 11., AIR);
                    d.line(c, p, 11., AIR);
                }
            }
            for i in -3..=3 {
                let p = polar(end, 31., angle + i as f32 * 0.79);
                disc(d, p, 19. + (d.time * 2.).sin(), WALL);
                disc(d, p, 15., AIR);
                d.line(end, p, 15., AIR);
            }
            disc(d, end, 20., AIR);
            d.line(fork, end, 13., AIR);
            flow(d, fork, end, 0.33, 0x36afc6);
        }
        d.line(root, fork, 18., AIR);
        flow(d, root, fork, 0.66, 0x36afc6);
    }
    d.line([320., 22.], root, 28., AIR);
    flow(d, [320., 25.], root, 0., 0x36afc6);
    d.point([320., 55.], "terminal-bronchiole");
    d.point([241., 158.], "respiratory-bronchiole");
    d.point([451., 258.], "alveolar-duct");
    d.point([189., 332.], "alveolar-sac");
    d.point([576., 318.], "alveolus");
}

fn septa(d: &mut Diagram) {
    spaces(d, [69., 60.], 11, 8, 48.);
    let arms = [[80., 68.], [551., 66.], [320., 378.]];
    let hub = [320., 209.];
    for end in arms {
        d.line(end, hub, 72., 0xb66375);
    }
    for end in arms {
        d.line(end, hub, 64., 0xffd9b8);
    }
    for side in [-1., 1.] {
        let x = 320. + side * 229.;
        tube(
            d,
            &[[x, 84.], [305., 210.], [305., 378.]],
            23.,
            0xaa3457,
            VEIN,
        );
        tube(
            d,
            &[[x, 54.], [335., 192.], [335., 378.]],
            18.,
            0x12876d,
            LYMPH,
        );
        for j in 0..4 {
            let phase = j as f32 * 0.25;
            flow(d, [x, 84.], [305., 210.], phase, 0xffb3a5);
            flow(d, [x, 54.], [335., 192.], phase, 0xcaffc9);
        }
    }
    for y in [243., 298., 353.] {
        d.path(&[[327., y - 9.], [335., y], [343., y - 9.]], 3., 0xd4ffbf);
    }
    for j in 0..4 {
        flow(d, [335., 195.], [335., 375.], j as f32 * 0.25, 0xcaffc9);
        flow(d, [305., 213.], [305., 375.], j as f32 * 0.25, 0xffb3a5);
    }
    d.point([187., 125.], "interlobular-septum");
    d.point([450., 135.], "pulmonary-venule");
    d.point([335., 216.], "septal-lymphatic");
    d.point([335., 298.], "valve-leaflets");
    d.point([127., 298.], "alveolar-walls");
}

fn pedicle(d: &mut Diagram) {
    let trunk = [[109., 39.], [194., 139.], [302., 216.]];
    let branches = [[235., 368.], [445., 343.], [556., 181.]];
    for (offset, w, outer, inner) in [
        ([50., -45.], 34., 0x45478c, ARTERY),
        ([76., -68.], 11., 0x158974, LYMPH),
        ([-44., 33.], 8., 0xc77b35, MATRIX),
        ([0., 0.], 75., WALL, ROSE),
    ] {
        let shift = |p: Pt| [p[0] + offset[0], p[1] + offset[1]];
        let mut path = trunk.map(shift);
        path[0][1] = 38.;
        tube(d, &path, w, outer, inner);
        for end in branches {
            tube(d, &[path[2], shift(end)], w * 0.63, outer, inner);
        }
        if inner == ARTERY || inner == LYMPH {
            for pair in path.windows(2) {
                let (a, b) = if inner == ARTERY {
                    (pair[0], pair[1])
                } else {
                    (pair[1], pair[0])
                };
                flow(d, a, b, 0., 0xd7faff);
            }
        }
    }
    for pair in trunk.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
        for i in 1..=5 {
            let t = i as f32 / 6.;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            d.path(
                &[
                    polar(p, 34., angle - 1.57),
                    polar(p, 10., angle),
                    polar(p, 34., angle + 1.57),
                ],
                6.,
                WALL,
            );
        }
    }
    d.path(&trunk, 29., AIR);
    for end in branches {
        d.line(trunk[2], end, 20., AIR);
        flow(d, trunk[2], end, 0., 0x36afc6);
    }
    d.point([194., 139.], "lobular-bronchiole");
    d.point([271., 113.], "pulmonary-arteriole");
    d.point([369., 141.], "peribronchial-lymphatic");
    d.point([129., 147.], "autonomic-nerve-fibres");
    d.point([445., 343.], "conducting-branches");
}

fn sac(d: &mut Diagram) {
    let c = [355., 210.];
    let r = 108. + 4. * (d.time * 1.7).sin();
    let duct = [[44., 210.], c];
    tube(d, &duct, 98., WALL, ROSE);
    disc(d, c, 121., WALL);
    for i in -4..=4 {
        let a = i as f32 * 0.62;
        let p = polar(c, r, a);
        disc(d, p, 66., WALL);
        disc(d, p, 59., ROSE);
        disc(d, p, 49., AIR);
        d.line(c, p, 60., AIR);
        for j in -2..=2 {
            let q = polar(p, 54., a + j as f32 * 0.33);
            disc(d, q, 3.5, NUCLEUS);
        }
    }
    disc(d, c, 87., AIR);
    d.line(duct[0], c, 66., AIR);
    // A capillary plexus over the outer (right-hand) surface of the sac.
    for j in 0..=4 {
        let radius = r + 10. + j as f32 * 14.;
        for i in -6..6 {
            let a = i as f32 * 0.175;
            let color = match i {
                -6..=-3 => ARTERY,
                -2..=1 => 0x965796,
                _ => VEIN,
            };
            let p = polar(c, radius + 5. * (i as f32 * 2.).sin(), a);
            let q = polar(c, radius + 5. * ((i + 1) as f32 * 2.).sin(), a + 0.175);
            d.line(p, q, 6., color);
            if j < 4 && (i + j) % 2 == 0 {
                d.line(p, polar(p, 14., a), 5., color);
            }
        }
        let t = (d.time * 0.27 + j as f32 * 0.23).fract();
        disc(d, polar(c, radius, 2.1 * t - 1.05), 4., 0xffc7ba);
    }
    for i in 0..4 {
        flow(d, duct[0], c, i as f32 * 0.25, 0x45baca);
    }
    d.point([118., 210.], "alveolar-duct");
    d.point(c, "common-atrium");
    d.point([319., 97.], "alveolus");
    d.point([422., 295.], "interalveolar-septum");
    d.point([501., 210.], "capillary-plexus");
}

fn cell(d: &mut Diagram, [x, y]: Pt) {
    d.ellipse([x, y], [38., 20.], 0xaa234d);
    d.ellipse([x, y - 2.], [35., 16.], 0xf64e59);
    d.ellipse([x, y - 3.], [20., 8.], 0xc72d50);
    d.ellipse([x, y - 4.], [14., 4.], 0xff8476);
}

fn gases(d: &mut Diagram, top: f32, bottom: f32) {
    for (x, a, b, color) in [(265., top, bottom, 0x008fa8), (393., bottom, top, NUCLEUS)] {
        let s = (b - a).signum();
        d.line([x, a], [x, b], 3., color);
        d.path(
            &[[x - 9., b - 13. * s], [x, b], [x + 9., b - 13. * s]],
            4.,
            color,
        );
        for i in 0..4 {
            flow(d, [x, a], [x, b], i as f32 * 0.25, color);
        }
    }
}

fn barrier(d: &mut Diagram) {
    d.rect([42., 33., 556., 349.], 64., ROSE);
    d.rect([57., 47., 526., 199.], 56., AIR);
    d.rect([66., 191., 508., 166.], 77., 0x9b4671);
    d.rect([78., 206., 484., 138.], 68., 0xf9989c);
    let edge = [
        [81., 221.],
        [126., 184.],
        [179., 178.],
        [454., 178.],
        [510., 184.],
        [559., 221.],
    ];
    for (dy, w, color) in [
        (13., 19., 0xb378b2),
        (0., 9., MATRIX),
        (-11., 14., WALL),
        (-21., 5., 0x46c9bd),
    ] {
        d.path(&edge.map(|[x, y]| [x, y + dy]), w, color);
    }
    d.ellipse([465., 167.], [35., 15.], WALL);
    d.ellipse([465., 164.], [22., 8.], NUCLEUS);
    d.ellipse([193., 194.], [37., 14.], 0xb378b2);
    d.ellipse([193., 196.], [21., 7.], NUCLEUS);
    d.rect([99., 111., 81., 68.], 22., 0xf69768);
    disc(d, [136., 150.], 17., NUCLEUS);
    for i in 0..5 {
        let x = 114. + i as f32 * 13.;
        disc(d, [x, 123.], 5., MATRIX);
        flow(d, [x, 111.], [x + 66., 152.], i as f32 * 0.2, 0x46c9bd);
    }
    for i in 0..4 {
        let t = (d.time * 0.09 + i as f32 * 0.25).fract();
        cell(d, [127. + t * 386., 277. + 19. * (t * 12.56).sin()]);
    }
    gases(d, 81., 248.);
    d.point([136., 141.], "type-ii-pneumocyte");
    d.point([216., 157.], "surfactant-film");
    d.point([265., 100.], "oxygen-diffusion");
    d.point([393., 100.], "carbon-dioxide-diffusion");
    d.point([464., 164.], "type-i-pneumocyte");
    d.point([325., 299.], "pulmonary-capillary");
}

fn layers(d: &mut Diagram) {
    // Exploded view: the three sheets are apposed in vivo.
    d.rect([63., 25., 514., 56.], 25., AIR);
    d.rect([63., 335., 514., 66.], 30., 0xffafac);
    for i in 0..4 {
        cell(
            d,
            [
                107. + (d.time * 0.09 + i as f32 * 0.25).fract() * 426.,
                369.,
            ],
        );
    }
    for (y, outer, inner) in [
        (127., WALL, ROSE),
        (210., 0xcc833c, MATRIX),
        (293., 0x84497e, 0xd697c9),
    ] {
        let mut sheet = [[0.; 2]; 41];
        for (i, p) in sheet.iter_mut().enumerate() {
            *p = [79. + i as f32 * 12., y + 7. * (i as f32 * 0.25).sin()];
        }
        tube(d, &sheet, 30., outer, inner);
        if inner == MATRIX {
            for (i, &[x, h]) in sheet.iter().enumerate() {
                let s = if i % 2 == 0 { 1. } else { -1. };
                d.line([x - 6., h - 8. * s], [x + 6., h + 8. * s], 2., 0xd69949);
            }
        } else {
            let x = if inner == ROSE { 163. } else { 484. };
            d.ellipse([x, y + 6.], [51., 26.], outer);
            d.ellipse([x, y + 6.], [45., 21.], inner);
            d.ellipse([x, y + 6.], [30., 12.], NUCLEUS);
            disc(d, [x - 10., y + 5.], 5., 0xd497bc);
        }
    }
    gases(d, 51., 345.);
    d.point([163., 133.], "alveolar-epithelium");
    d.point([321., 206.], "fused-basal-laminae");
    d.point([484., 299.], "capillary-endothelium");
    d.point([486., 54.], "air-side");
    d.point([152., 367.], "blood-side");
}
