//! The noise every tissue pattern is made of.
use oculum_scene::{V3, math::v3};

const N: usize = 64;
/// Value and slope of smooth noise, 64 texels a side, 8 features wide.
pub struct Noise(Vec<[i8; 4]>);
impl Noise {
    pub(super) fn new() -> Self {
        let dir = |x: i32, y: i32, z: i32| {
            let mut h = (x.rem_euclid(8) as u32).wrapping_mul(73856093)
                ^ (y.rem_euclid(8) as u32).wrapping_mul(19349663)
                ^ (z.rem_euclid(8) as u32).wrapping_mul(83492791);
            let mut r = || {
                h = h.wrapping_mul(0x9e3779b1) ^ (h >> 15);
                h = h.wrapping_mul(0x85ebca6b) ^ (h >> 13);
                (h & 0xffff) as f32 / 32768. - 1.
            };
            v3(r(), r(), r()).unit()
        };
        let value = |p: V3| {
            let c = [p.x.floor(), p.y.floor(), p.z.floor()];
            let f = [p.x - c[0], p.y - c[1], p.z - c[2]];
            let w = f.map(|t| t * t * t * (t * (t * 6. - 15.) + 10.));
            let mut sum = 0.;
            for i in 0..8 {
                let o = [i & 1, i >> 1 & 1, i >> 2 & 1];
                let g = dir(c[0] as i32 + o[0], c[1] as i32 + o[1], c[2] as i32 + o[2]);
                let k: f32 = (0..3).map(|a| if o[a] == 1 { w[a] } else { 1. - w[a] }).product();
                sum += k * g.dot(v3(f[0] - o[0] as f32, f[1] - o[1] as f32, f[2] - o[2] as f32));
            }
            sum * 1.6
        };
        let plain: Vec<f32> = (0..N * N * N)
            .map(|i| value(v3((i % N) as f32, (i / N % N) as f32, (i / N / N) as f32) * (8. / N as f32)))
            .collect();
        let at = |x: usize, y: usize, z: usize| plain[(x % N) + (y % N) * N + (z % N) * N * N];
        Noise(
            (0..N * N * N)
                .map(|i| {
                    let (x, y, z) = (i % N, i / N % N, i / N / N);
                    let k = N as f32 / 16.;
                    let s = [
                        (at(x + 1, y, z) - at(x + N - 1, y, z)) * k,
                        (at(x, y + 1, z) - at(x, y + N - 1, z)) * k,
                        (at(x, y, z + 1) - at(x, y, z + N - 1)) * k,
                    ];
                    [plain[i], s[0] / 3., s[1] / 3., s[2] / 3.].map(|v| (v.clamp(-1., 1.) * 127.) as i8)
                })
                .collect(),
        )
    }
    /// Value and slope. `p` in features.
    #[inline]
    pub fn at(&self, p: V3) -> (f32, V3) {
        const S: [V3; 3] = [
            V3 {
                x: 0.651855,
                y: -0.370768,
                z: 0.661526,
            },
            V3 {
                x: 0.578202,
                y: 0.807431,
                z: -0.117206,
            },
            V3 {
                x: -0.490680,
                y: 0.458897,
                z: 0.740707,
            },
        ];
        let q = [S[0].dot(p), S[1].dot(p), S[2].dot(p)].map(|v| v * (N as f32 / 8.) + 4096. * N as f32);
        let i = q.map(|v| v as usize);
        let f: [f32; 3] = std::array::from_fn(|k| q[k] - i[k] as f32);
        let mut s = [0f32; 4];
        for k in 0..8 {
            let o = [k & 1, k >> 1 & 1, k >> 2 & 1];
            let w = (if o[0] == 1 { f[0] } else { 1. - f[0] })
                * (if o[1] == 1 { f[1] } else { 1. - f[1] })
                * (if o[2] == 1 { f[2] } else { 1. - f[2] });
            let t = self.0[((i[0] + o[0]) % N) + ((i[1] + o[1]) % N) * N + ((i[2] + o[2]) % N) * N * N];
            for a in 0..4 {
                s[a] += f32::from(t[a]) * w;
            }
        }
        let k = 3. / 127.;
        (s[0] / 127., (S[0] * s[1] + S[1] * s[2] + S[2] * s[3]) * k)
    }
}
