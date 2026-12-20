use super::*;

/// The drawings this module paints, by the name diagram pages use.
pub(super) const DRAWINGS: &[(&str, fn(&mut Diagram))] = &[
    ("tooth.molar", molar_crown),
    ("tooth.pulp", molar_pulp),
    ("heart.conduction", conduction),
];

fn molar_crown(d: &mut Diagram) {
    molar(d, false);
}

fn molar_pulp(d: &mut Diagram) {
    molar(d, true);
}

// Interpolate between successive stations on a vessel or conduction pathway.
fn at(stations: &[[f32; 2]], t: f32) -> [f32; 2] {
    let u = t * (stations.len() - 1) as f32;
    let i = (u as usize).min(stations.len() - 2);
    let [x, y] = stations[i];
    let [a, b] = stations[i + 1];
    [x + (a - x) * (u - i as f32), y + (b - y) * (u - i as f32)]
}

fn socket(d: &mut Diagram) {
    d.rect([63., 206., 514., 166.], 36., 0xbb755b);
    d.rect([70., 212., 500., 153.], 32., 0xe9aa78);
    for row in 0..6 {
        for col in 0..15 {
            let x = 89. + col as f32 * 32. + (row % 2) as f32 * 12.;
            let y = 229. + row as f32 * 24.;
            let r = 7. + 3. * (x + y).sin();
            d.ellipse([x, y], [r + 3., 9.], 0xffc88b);
            d.ellipse([x, y], [r, 6.], 0xbe795e);
        }
    }
    for s in [-1., 1.] {
        let gum = [
            [320. + s * 247., 195.],
            [320. + s * 193., 192.],
            [320. + s * 140., 177.],
            [320. + s * 107., 178.],
        ];
        d.path(&gum, 52., 0xb83f5c);
        d.path(&gum, 40., 0xec6877);
        d.path(&gum.map(|[x, y]| [x, y - 11.]), 6., 0xff9c98);
    }
}

fn molar(d: &mut Diagram, pulp: bool) {
    if !pulp {
        socket(d);
    }
    let ivory = if pulp { 0xffdb9e } else { 0xffbb52 };
    let dentine = if pulp { 0xffedbe } else { 0xffd675 };
    let enamel = if pulp { 0xc3e0ee } else { 0xeffeff };
    let spread = if pulp { 1.16 } else { 1. };
    // Two divergent roots. Keep each coat continuous around the furcation.
    for (coat, color) in [(16., 0x753f50), (10., 0x57c6b3), (0., ivory)] {
        if pulp && coat > 10. {
            continue;
        }
        for s in [-spread, spread] {
            for i in 0..=32 {
                let t = i as f32 / 32.;
                let r = 51. - 43. * t + coat;
                let x = 320. + s * (52. + 56. * t + 7. * (std::f32::consts::PI * t).sin());
                d.ellipse([x, 165. + 197. * t], [r, r], color);
            }
        }
    }
    // The cervical enamel tapers towards the root surface.
    for (inset, color) in [(0., 0x83c9e6), (6., enamel), (27., ivory), (34., dentine)] {
        d.ellipse(
            [320., 132. + inset * 0.6],
            [128. * spread - inset, 81. - inset * 0.5],
            color,
        );
        for s in [-spread, spread] {
            d.ellipse(
                [320. + s * (69. - inset * 0.25), 102. + inset],
                [74. * spread - inset * 0.72, 79. - inset * 0.26],
                color,
            );
        }
    }
    for s in [-spread, spread] {
        let x = |offset: f32| 320. + s * offset;
        if !pulp {
            // Enamel rods and radiating dentinal tubules beneath each cusp.
            for i in -5..=6 {
                let angle = i as f32 * 0.22;
                let (a, b) = angle.sin_cos();
                d.line(
                    [x(69. + a * 53.), 102. - b * 51.],
                    [x(69. + a * 65.), 102. - b * 70.],
                    2.,
                    0xbde9f7,
                );
                let tube = [
                    [x(49. + a * 13.), 124. - b * 11.],
                    [x(55. + a * 30.), 124. - b * 34.],
                    [x(61. + a * 46.), 128. - b * 60.],
                ];
                d.path(&tube, 2., 0xe6a13d);
                let t = 0.5 + 0.44 * (d.time * 2.4 + angle).sin();
                d.ellipse(at(&tube, t), [2., 2.], 0xfff5ac);
            }
        }
        let canal = [
            [x(47.), 165.],
            [x(64.), 199.],
            [x(76.), 235.],
            [x(87.), 272.],
            [x(96.), 307.],
            [x(104.), 344.],
            [x(108.), 380.],
        ];
        let width = if pulp { 32. } else { 19. };
        for i in 0..6 {
            d.line(
                canal[i],
                canal[i + 1],
                width * (1. - i as f32 * 0.14),
                0x9c304d,
            );
        }
        d.path(
            &[[x(33.), 157.], [x(48.), 131.], [x(58.), 103.]],
            width,
            0xbc3654,
        );
    }
    d.ellipse(
        [320., 158.],
        [69. * spread, if pulp { 39. } else { 28. }],
        0xbc3654,
    );
    d.ellipse(
        [320., 153.],
        [61. * spread, if pulp { 29. } else { 21. }],
        0xf36b76,
    );
    if !pulp {
        d.point([236., 47.], "enamel");
        d.point([396., 104.], "dentine");
        d.point([445., 291.], "cementum");
        d.point([190., 267.], "periodontal-ligament");
        d.point([510., 320.], "alveolar-bone");
        return;
    }

    for s in [-spread, spread] {
        let x = |offset: f32| 320. + s * offset;
        for (shift, color) in [(-1., 0x2189d1), (1., 0xff3741), (0., 0xffdc50)] {
            let vessel = [
                [x(136. + shift * 14.), 406.],
                [x(108. + shift * 3.), 377.],
                [x(102. + shift * 4.), 336.],
                [x(94. + shift * 5.), 296.],
                [x(84. + shift * 6.), 256.],
                [x(72. + shift * 7.), 216.],
                [x(55. + shift * 8.), 177.],
                [x(43. + shift * 8.), 143.],
                [x(56. + shift * 5.), 106.],
            ];
            d.path(&vessel, if shift == 0. { 3. } else { 5. }, color);
            for i in 0..3 {
                let y = 136. + i as f32 * 14.;
                d.path(
                    &[
                        vessel[7],
                        [x(27.), y + shift * 4.],
                        [x(6.), y - 4. + shift * 4.],
                    ],
                    2.,
                    color,
                );
                if shift != 0. {
                    let t = (d.time * 0.32 * shift + i as f32 / 3.).rem_euclid(1.);
                    d.ellipse(at(&vessel, t), [2., 3.], 0xfff5e1);
                }
            }
        }
    }
    d.point([320., 156.], "pulp-chamber");
    d.point([387., 104.], "pulp-horn");
    d.point([227., 249.], "root-canal");
    d.point([430., 292.], "neurovascular-bundle");
    d.point([195., 376.], "apical-foramen");
}

fn signal(d: &mut Diagram, route: &[[f32; 2]], t: f32, width: f32) {
    d.path(route, width + 3., 0x792e52);
    d.path(route, width, 0xffbd44);
    if (0.0..=1.0).contains(&t) {
        let p = at(route, t);
        d.ellipse(p, [width + 3.; 2], 0xffed6a);
        d.ellipse(p, [width * 0.7; 2], 0xffffff);
    }
}

fn conduction(d: &mut Diagram) {
    // Frontal cutaway: the patient's right is on the viewer's left.
    for (vessel, color, light) in [
        (
            [[187., 28.], [187., 85.], [185., 142.], [156., 242.]],
            0x304d96,
            0x508acc,
        ),
        (
            [[321., 133.], [319., 56.], [379., 36.], [425., 95.]],
            0xad3352,
            0xf35c64,
        ),
        (
            [[301., 205.], [284., 117.], [335., 85.], [481., 70.]],
            0x355298,
            0x548dd4,
        ),
    ] {
        d.path(&vessel, 49., color);
        d.path(&vessel, 32., light);
    }
    for y in [114., 150.] {
        d.line([414., y], [510., y - 18.], 26., 0xdc5063);
    }
    for (center, radii, wall, inside) in [
        ([225., 138.], [102., 83.], 0xd35978, 0x493e80),
        ([400., 140.], [90., 69.], 0xf47679, 0x9e2949),
    ] {
        d.ellipse(center, radii, wall);
        d.ellipse(center, [radii[0] - 14., radii[1] - 14.], inside);
    }
    let rv = [[218., 240.], [253., 283.], [315., 320.], [377., 346.]];
    let lv = [[422., 242.], [429., 279.], [417., 320.], [397., 356.]];
    for (axis, width, color) in [
        (&rv[..], 129., 0xc64a66),
        (&lv[..], 124., 0xe85960),
        (&rv[..3], 89., 0x423668),
        (&lv[..3], 84., 0x932344),
    ] {
        for pair in axis.windows(2) {
            d.line(pair[0], pair[1], width, color);
        }
    }
    d.line([423., 310.], [397., 356.], 49., 0x932344);
    for x in [237., 412.] {
        for s in [-1., 1.] {
            d.path(
                &[
                    [x + s * 54., 187.],
                    [x + s * 28., 193.],
                    [x + s * 15., 221.],
                ],
                7.,
                0xffcfb8,
            );
        }
    }
    // Slow the cycle for teaching. Atrial spread precedes the AV nodal delay.
    let t = d.time.rem_euclid(3.6);
    let sa = [181., 88.];
    let av = [291., 171.];
    signal(d, &[sa, [223., 101.], [259., 130.], av], t / 0.8, 5.);
    signal(
        d,
        &[sa, [258., 84.], [330., 102.], [404., 113.], [449., 148.]],
        t / 0.9,
        4.,
    );
    signal(
        d,
        &[sa, [159., 124.], [170., 161.], [210., 180.]],
        t / 0.7,
        4.,
    );
    for (p, active) in [(sa, t < 0.28), (av, (0.8..1.55).contains(&t))] {
        d.ellipse(p, [16., 13.], 0x893755);
        d.ellipse(p, [13., 10.], if active { 0xffffb1 } else { 0xffac27 });
        if active {
            d.ellipse(p, [7., 6.], 0xffffff);
        }
    }
    let fork = [323., 218.];
    signal(d, &[av, [314., 190.], fork], (t - 1.55) / 0.23, 8.);
    for branch in [
        [fork, [320., 253.], [336., 290.], [350., 333.]],
        [fork, [351., 250.], [368., 296.], [384., 361.]],
    ] {
        signal(d, &branch, (t - 1.78) / 0.43, 6.);
    }
    for fan in [
        [
            [350., 333.],
            [292., 335.],
            [236., 303.],
            [196., 258.],
            [180., 215.],
        ],
        [
            [384., 361.],
            [422., 367.],
            [463., 324.],
            [475., 269.],
            [466., 212.],
        ],
    ] {
        let progress = (t - 2.21) / 0.65;
        signal(d, &fan, progress, 4.);
        for i in 1..4 {
            let [x, y] = fan[i];
            for s in [-1., 1.] {
                let dx = if x < 355. { -1. } else { 1. };
                let tip = [x + dx * (9. + s * 18.), y - 26. + s * 9.];
                signal(
                    d,
                    &[[x, y], tip, [tip[0] - 7., tip[1] - 12.]],
                    progress * 4. - i as f32,
                    2.,
                );
            }
        }
    }
    d.point(sa, "sinoatrial-sa-node");
    d.point(av, "atrioventricular-av-node");
    d.point([318., 203.], "bundle-of-his");
    d.point([320., 253.], "right-bundle-branch");
    d.point([368., 296.], "left-bundle-branch");
    d.point([463., 324.], "purkinje-fibres");
}
