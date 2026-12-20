use super::*;

type Pt = [f32; 2];
const BLOOD: u32 = 0xe74559;
const VEIN: u32 = 0x438de3;
const GOLD: u32 = 0xf6a440;
const AQUA: u32 = 0x29bdbb;
const DUCT: u32 = 0xac85ea;
const MILK: u32 = 0xfff5c2;

/// The drawings this module paints, by the name diagram pages use.
pub(super) const DRAWINGS: &[(&str, fn(&mut Diagram))] = &[
    ("kidney.section", section),
    ("kidney.overview", overview),
    ("kidney.cortical", cortical),
    ("kidney.juxtamedullary", juxtamedullary),
    ("kidney.corpuscle", corpuscle),
    ("kidney.transport", transport),
    ("kidney.vessels", vessels),
];

fn overview(d: &mut Diagram) {
    nephron(d, 1);
}

fn cortical(d: &mut Diagram) {
    nephron(d, 2);
}

fn juxtamedullary(d: &mut Diagram) {
    nephron(d, 3);
}

fn mix(a: Pt, b: Pt, t: f32) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

// Cut corners twice, preserving the junctions at the ends of each branch.
fn curve(points: &[Pt]) -> Vec<Pt> {
    let mut p = points.to_vec();
    for _ in 0..2 {
        let mut next = vec![p[0]];
        for pair in p.windows(2) {
            next.push(mix(pair[0], pair[1], 0.25));
            next.push(mix(pair[0], pair[1], 0.75));
        }
        next.push(p[p.len() - 1]);
        p = next;
    }
    p
}

fn stream(d: &mut Diagram, p: &[Pt], radius: f32, color: u32) {
    let mut distance = 46.0 * d.time.rem_euclid(1.0);
    for pair in p.windows(2) {
        let [x, y] = pair[0];
        let len = (pair[1][0] - x).hypot(pair[1][1] - y);
        while distance < len {
            d.ellipse(mix(pair[0], pair[1], distance / len), [radius; 2], color);
            distance += 46.0;
        }
        distance -= len;
    }
}

fn tube(d: &mut Diagram, points: &[Pt], w: f32, color: u32) {
    let p = curve(points);
    let shine = match color {
        BLOOD => 0xff8890,
        VEIN => 0x8bcaff,
        GOLD => 0xffd371,
        AQUA => 0x73e7d8,
        _ => 0xd6b7ff,
    };
    d.path(&p, w + 3.0, 0x422a44);
    d.path(&p, w, color);
    d.path(&p, w * 0.52, shine);
    stream(d, &p, w.min(16.0) * 0.2, MILK);
}

fn section(d: &mut Diagram) {
    // A fan of adjacent lobes, from the fibrous capsule to the calyces.
    let arch = |x: f32| 35.0 + (x - 320.0).powi(2) * 0.00086;
    let arc: Vec<_> = (0..=50)
        .map(|i| {
            let x = 70.0 + i as f32 * 10.0;
            [x, arch(x)]
        })
        .collect();
    d.path(&arc, 17.0, 0xffc5aa);
    for i in 0..=100 {
        let x = 70.0 + i as f32 * 5.0;
        d.line(
            [x, arch(x)],
            [320.0 + (x - 320.0) * 0.68, 242.0 + arch(x) * 0.6],
            7.0,
            0xbd5360,
        );
    }
    for i in 0..44 {
        let x = 85.0 + i as f32 * 10.9;
        let y = arch(x) + 10.0 + (i * 31 % 58) as f32;
        d.ellipse([x, y], [4.5; 2], 0x943751);
        d.ellipse([x, y], [2.6; 2], 0xff9880);
    }
    tube(d, &[[320., 350.], [345., 369.], [377., 391.]], 31., GOLD);
    for lobe in -1..=1 {
        let k = lobe as f32;
        let base = 320.0 + k * 153.0;
        let tip = [320.0 + k * 105.0, 279.0 + k.abs() * 15.0];
        let cup = [tip[0], tip[1] + 19.0];
        tube(d, &[cup, [cup[0], 350.], [320., 350.]], 20., GOLD);
        d.ellipse(cup, [36., 24.], GOLD);
        d.ellipse([cup[0], cup[1] - 7.], [30., 22.], MILK);
        let mut boundary = vec![];
        for i in -16..=16 {
            let t = i as f32 / 16.0;
            let x = base + 63.0 * t;
            let start = [x, arch(x) + 89.0 + t * t * 13.0];
            boundary.push(start);
            d.line(start, [tip[0] + t * 13., tip[1] - t * t * 6.], 7., 0x81395a);
        }
        for i in (0..33).step_by(2) {
            let t = i as f32 / 16.0 - 1.;
            let end = [tip[0] + t * 13., tip[1] - t * t * 6.];
            d.line(boundary[i], end, 2.5, 0xe98083);
            if i % 8 == 0 {
                stream(d, &[boundary[i], end], 1.8, MILK);
            }
        }
        d.path(&boundary, 6., 0x722f42);
        d.path(&boundary, 3., 0xff6859);
    }
    d.point([321., 33.], "renal-capsule");
    d.point([166., 95.], "cortex");
    d.point([320., 178.], "medullary-pyramid");
    d.point([254., 218.], "renal-column");
    d.point([425., 292.], "renal-papilla");
    d.point([215., 321.], "minor-calyx");
}

fn zones(d: &mut Diagram, border: f32) {
    d.rect([47., 19., 546., 382.], 22., 0x422e50);
    d.rect([47., 19., 546., border - 19.], 20., 0x743c51);
    d.rect([47., border - 22., 546., 22.], 0., 0x743c51);
    for i in 0..28 {
        let x = 65. + i as f32 * 19.;
        d.line([x, border + 9.], [x, 382.], 2., 0x563855);
        for j in 0..4 {
            let y = 33. + (border - 51.) * ((i * 17 + j * 25) % 100) as f32 / 100.;
            d.ellipse([x, y], [3.; 2], 0x91495a);
        }
    }
    d.line([50., border], [590., border], 2., 0xc36a76);
}

fn tuft(d: &mut Diagram, x: f32, y: f32) {
    d.ellipse([x, y], [40.; 2], 0x56293c);
    d.ellipse([x, y], [37.; 2], GOLD);
    d.ellipse([x, y], [31.; 2], MILK);
    for i in 0..6 {
        let a = i as f32 * 1.047;
        let p = [x - 6. + a.cos() * 13., y + a.sin() * 14.];
        d.ellipse(p, [13., 12.], 0x992f50);
        d.ellipse(p, [10., 9.], BLOOD);
        d.ellipse(p, [5., 4.], 0xff9092);
    }
    d.ellipse([x - 5., y], [10.; 2], BLOOD);
}

fn hairpin(x: f32, y: f32, bottom: f32, gap: f32) -> [Pt; 6] {
    [
        [x, y],
        [x, bottom - 25.],
        [x, bottom],
        [x + gap, bottom],
        [x + gap, bottom - 25.],
        [x + gap, y],
    ]
}

fn nephron(d: &mut Diagram, page: usize) {
    let (y, border, bottom) = match page {
        2 => (102., 226., 286.),
        3 => (138., 210., 378.),
        _ => (101., 195., 343.),
    };
    zones(d, border);
    if page == 3 {
        tube(
            d,
            &[
                [71., y - 28.],
                [60., y - 28.],
                [60., border - 8.],
                [351., border - 8.],
            ],
            6.,
            BLOOD,
        );
        tube(d, &[[367., border - 1.], [71., border - 1.]], 6., VEIN);
        for x in [219., 246., 351.] {
            let v = hairpin(x, border - 8., bottom - 13., 16.);
            d.path(&v[..4], 5., BLOOD);
            d.path(&v[3..], 5., VEIN);
            stream(d, &v, 1.6, MILK);
        }
    }
    tube(d, &[[68., y + 18.], [105., y + 18.], [145., y]], 13., BLOOD);
    tube(d, &[[145., y], [104., y - 28.], [71., y - 28.]], 9., BLOOD);
    if page == 2 {
        for i in 0..4 {
            let x = 213. + i as f32 * 64.;
            let p = curve(&[
                [71., y - 28.],
                [82., 32.],
                [x, 31.],
                [x + 30., 103.],
                [x - 24., 149.],
                [x + 22., 207.],
                [88., 207.],
            ]);
            let mid = p.len() / 2;
            d.path(&p[..=mid], 4., BLOOD);
            d.path(&p[mid..], 4., VEIN);
            stream(d, &p, 1.5, MILK);
        }
    }
    tube(d, &[[444., 43.], [444., 93.], [505., 126.]], 12., DUCT);
    tube(d, &[[564., 74.], [555., 143.], [505., 166.]], 12., DUCT);
    tube(d, &[[505., 33.], [505., 378.]], 21., DUCT);
    // The ascending limb comes back to the vascular pole before the distal coils.
    tube(
        d,
        &[
            [329., border + 2.],
            [329., y + 52.],
            [120., y + 52.],
            [105., y - 9.],
            [113., 37.],
            [375., 37.],
            [375., 109.],
            [416., 109.],
            [413., 148.],
            [464., 148.],
            [462., 88.],
            [505., 89.],
        ],
        13.,
        AQUA,
    );
    let bend = hairpin(285., border + 2., bottom, 44.);
    tube(d, &bend, 8., GOLD);
    tube(
        d,
        &[
            [177., y],
            [210., y],
            [210., y - 41.],
            [265., y - 41.],
            [266., y + 24.],
            [306., y + 24.],
            [306., y - 40.],
            [351., y - 40.],
            [351., y + 33.],
            [285., y + 33.],
            [285., border + 4.],
        ],
        17.,
        GOLD,
    );
    tuft(d, 150., y);
    d.point([150., y], "renal-corpuscle");
    d.point([246., y - 38.], "proximal-tubule");
    d.point([307., bottom], "loop-of-henle");
    d.point([416., 132.], "distal-tubule");
    d.point([505., 258.], "collecting-duct");
    match page {
        2 => d.point([185., 207.], "peritubular-capillaries"),
        3 => d.point([367., 317.], "vasa-recta"),
        _ => d.point([87., 119.], "afferent-arteriole"),
    }
}

fn corpuscle(d: &mut Diagram) {
    let center = [294., 209.];
    d.ellipse(center, [172., 170.], 0xb36545);
    d.ellipse(center, [167., 165.], GOLD);
    d.ellipse(center, [151., 149.], 0xffedbc);
    tube(
        d,
        &[[437., 209.], [510., 209.], [510., 285.], [586., 285.]],
        59.,
        GOLD,
    );
    d.line([411., 209.], [483., 209.], 31., 0xffedbc);
    for i in 0..32 {
        let a = i as f32 * std::f32::consts::TAU / 32.;
        if a.sin().abs() > 0.31 {
            d.ellipse(
                [294. + 158. * a.cos(), 209. + 156. * a.sin()],
                [4., 4.],
                0xad5052,
            );
        }
    }
    tube(d, &[[40., 257.], [133., 257.], [219., 213.]], 33., BLOOD);
    tube(d, &[[224., 198.], [133., 149.], [40., 149.]], 21., BLOOD);
    for i in 0..7 {
        let a = -1.62 + i as f32 * 0.54;
        let local = |r: f32, s: f32| {
            [
                254. + r * a.cos() - s * a.sin(),
                208. + r * a.sin() + s * a.cos(),
            ]
        };
        let r = 106. + 42. * a.cos();
        let p = curve(&[
            [207., 222.],
            local(68., -19.),
            local(r, -39.),
            local(r + 9., 1.),
            local(r, 37.),
            local(73., 16.),
            [207., 190.],
        ]);
        d.path(&p, 27., 0x982e51);
        d.path(&p, 21., BLOOD);
        d.path(&p, 10., 0xff777b);
        stream(d, &p, 3.8, 0xb42444);
        let cell = local(r + 10., 0.);
        d.ellipse(cell, [11., 9.], 0x8963b6);
        d.ellipse(cell, [5.; 2], 0x503672);
        for j in [-1., 1.] {
            d.path(
                &[cell, local(r + 17., j * 14.), local(r + 6., j * 25.)],
                4.,
                0x8963b6,
            );
        }
        let t = (d.time * 0.68 + i as f32 * 0.33).fract();
        d.ellipse(local(r + 4. + t * 29., -11.), [3.5; 2], 0x209ea9);
    }
    stream(d, &[[418., 209.], [480., 209.]], 4., 0x209ea9);
    d.point([90., 257.], "afferent-arteriole");
    d.point([90., 149.], "efferent-arteriole");
    d.point([284., 210.], "glomerulus");
    d.point([370., 134.], "podocyte");
    d.point([296., 343.], "capsular-space");
    d.point([508., 241.], "proximal-tubule");
}

fn transport(d: &mut Diagram) {
    zones(d, 150.);
    tuft(d, 109., 82.);
    tube(
        d,
        &[
            [143., 82.],
            [182., 82.],
            [182., 43.],
            [238., 43.],
            [238., 115.],
            [200., 115.],
            [200., 157.],
        ],
        26.,
        GOLD,
    );
    tube(d, &hairpin(200., 155., 368., 175.), 13., GOLD);
    tube(
        d,
        &[
            [375., 310.],
            [375., 46.],
            [423., 46.],
            [423., 116.],
            [469., 116.],
            [469., 65.],
            [535., 65.],
        ],
        24.,
        AQUA,
    );
    tube(d, &[[535., 34.], [535., 378.]], 30., DUCT);
    for i in 0..6 {
        let y = 176. + i as f32 * 27.;
        let t = (d.time * 0.72 + i as f32 * 0.27).fract();
        for x in [200., 535.] {
            let dir = if i % 2 == 0 { 1. } else { -1. };
            d.ellipse([x + dir * (15. + t * 47.), y], [5., 6.], 0x6ddbff);
        }
        for sign in [-1., 1.] {
            let x = 375. + sign * (16. + t * 54.);
            d.rect([x - 4., y - 4., 8., 8.], 2., 0xffce61);
        }
        for j in 0..=i {
            d.ellipse(
                [258. + ((j * 19 + i * 11) % 56) as f32, y + 12.],
                [2.; 2],
                0xf3b080,
            );
        }
    }
    d.point([215., 44.], "proximal-tubule");
    d.point([200., 224.], "descending-limb");
    d.point([286., 368.], "hairpin-turn");
    d.point([375., 247.], "thick-ascending-limb");
    d.point([445., 114.], "distal-tubule");
    d.point([535., 257.], "collecting-duct");
}

fn vessels(d: &mut Diagram) {
    zones(d, 211.);
    tube(d, &[[67., 201.], [285., 201.], [567., 201.]], 16., BLOOD);
    tube(d, &[[567., 226.], [310., 226.], [67., 226.]], 17., VEIN);
    tube(d, &[[104., 201.], [104., 42.]], 16., BLOOD);
    tube(d, &[[555., 42.], [555., 226.]], 17., VEIN);
    tube(d, &[[104., 98.], [154., 98.], [198., 124.]], 14., BLOOD);
    tube(d, &[[104., 176.], [207., 176.], [276., 153.]], 13., BLOOD);
    tuft(d, 214., 112.);
    tuft(d, 294., 145.);
    tube(
        d,
        &[[192., 101.], [158., 66.], [205., 43.], [275., 58.]],
        10.,
        BLOOD,
    );
    for i in 0..4 {
        let y = 47. + i as f32 * 34.;
        let branch = curve(&[
            [275., 58.],
            [332., y],
            [374., y - 17.],
            [411., y + 26.],
            [473., y - 9.],
            [519., y + 16.],
            [555., y],
        ]);
        d.path(&branch[..10], 6., BLOOD);
        d.path(&branch[9..17], 6., 0xc269a6);
        d.path(&branch[16..], 6., VEIN);
        stream(d, &branch, 2., MILK);
    }
    for x in [376., 444., 501.] {
        d.path(
            &curve(&[[x, 42.], [x - 19., 81.], [x + 18., 121.], [x, 166.]]),
            4.,
            0xc269a6,
        );
    }
    tube(d, &[[268., 136.], [237., 164.], [239., 245.]], 9., BLOOD);
    tube(d, &[[239., 245.], [145., 245.]], 7., BLOOD);
    tube(d, &[[239., 245.], [405., 245.]], 7., BLOOD);
    tube(d, &[[176., 262.], [513., 262.], [513., 226.]], 10., VEIN);
    for i in 0..5 {
        let x = 145. + i as f32 * 65.;
        let y = 315. + (2 - (i - 2_i32).abs()) as f32 * 34.;
        let p = curve(&[
            [x, 245.],
            [x, y - 24.],
            [x, y],
            [x + 31., y],
            [x + 31., y - 24.],
            [x + 31., 262.],
        ]);
        let mid = p.len() / 2;
        d.path(&p[..=mid], 6., BLOOD);
        d.path(&p[mid..], 6., VEIN);
        stream(d, &p, 2., MILK);
    }
    d.point([104., 142.], "cortical-radiate-artery");
    d.point([151., 98.], "afferent-arteriole");
    d.point([204., 48.], "efferent-arteriole");
    d.point([415., 101.], "peritubular-network");
    d.point([291., 373.], "vasa-recta");
    d.point([477., 226.], "arcuate-vein");
}
