//! Interleaved normalized T1 and maximum-probability label, in RAS order.
use super::cache::Asset;
use std::{cell::RefCell, rc::Rc};

pub(super) const AXES: [[usize; 3]; 3] = [[0, 1, 2], [0, 2, 1], [1, 2, 0]];
pub(super) type Point = [usize; 3];

pub(crate) struct Volume {
    pub dims: Point,
    data: Vec<u8>,
    // Per-axis histograms allow the index to follow the cursor without rescanning the volume.
    counts: [Vec<[usize; 10]>; 3],
}

impl Volume {
    pub fn request(female: bool) -> Rc<Asset<Self>> {
        thread_local! {
            static TEMPLATES: RefCell<[Option<Rc<Asset<Volume>>>; 2]> = const { RefCell::new([None, None]) };
        }
        TEMPLATES.with_borrow_mut(|slots| {
            Asset::request(
                &mut slots[female as usize],
                #[cfg(all(target_arch = "wasm32", not(test)))]
                if female {
                    "anatomy/mr-female.bin"
                } else {
                    "anatomy/mr-male.bin"
                },
                #[cfg(any(not(target_arch = "wasm32"), test))]
                if female {
                    include_bytes!("../../../../../apps/web/anatomy/mr-female.bin")
                } else {
                    include_bytes!("../../../../../apps/web/anatomy/mr-male.bin")
                },
                move |data| Self::decode(female, data),
            )
        })
    }

    fn decode(female: bool, data: Vec<u8>) -> Option<Self> {
        let dims = if female { [77, 95, 94] } else { [61, 70, 68] };
        if data.len() != 2 * dims.iter().product::<usize>() {
            return None;
        }
        let mut counts = dims.map(|n| vec![[0; 10]; n]);
        for (i, pair) in data.chunks_exact(2).enumerate() {
            let id = pair[1] as usize;
            if id >= super::TISSUES.len() {
                return None;
            }
            if id != 0 {
                counts[0][i / (dims[1] * dims[2])][id] += 1;
                counts[1][i / dims[2] % dims[1]][id] += 1;
                counts[2][i % dims[2]][id] += 1;
            }
        }
        if (1..super::TISSUES.len()).any(|id| counts[0].iter().all(|row| row[id] == 0)) {
            return None;
        }
        Some(Self { dims, data, counts })
    }

    pub fn sample(&self, [x, y, z]: Point) -> (u8, usize) {
        let i = 2 * ((x * self.dims[1] + y) * self.dims[2] + z);
        (self.data[i], self.data[i + 1] as usize)
    }

    pub fn size(&self, plane: usize) -> Point {
        AXES[plane].map(|a| self.dims[a])
    }

    pub fn point(&self, plane: usize, x: usize, y: usize, slice: usize) -> Point {
        let [a, b, c] = AXES[plane];
        let mut p = [0; 3];
        p[a] = self.dims[a] - 1 - x;
        p[b] = self.dims[b] - 1 - y;
        p[c] = slice;
        p
    }

    pub fn range(&self, plane: usize, id: usize) -> (usize, usize) {
        let counts = &self.counts[AXES[plane][2]];
        let present = |row: &[usize; 10]| row[id] > 0;
        (
            counts.iter().position(present).unwrap(),
            counts.iter().rposition(present).unwrap(),
        )
    }

    pub fn area(&self, plane: usize, slice: usize, id: usize) -> usize {
        self.counts[AXES[plane][2]][slice][id]
    }

    /// Pick a real labelled voxel nearest the largest section's centroid. The
    /// centroid itself may lie outside a crescent-shaped or disconnected label.
    pub fn focus(&self, plane: usize, id: usize) -> Point {
        let [a, b, c] = AXES[plane];
        let slice = self.counts[c]
            .iter()
            .enumerate()
            .max_by_key(|(_, row)| row[id])
            .unwrap()
            .0;
        let mut points = Vec::new();
        let (mut sx, mut sy) = (0, 0);
        for y in 0..self.dims[b] {
            for x in 0..self.dims[a] {
                let p = self.point(plane, x, y, slice);
                if self.sample(p).1 == id {
                    sx += p[a];
                    sy += p[b];
                    points.push(p);
                }
            }
        }
        let n = points.len();
        points
            .into_iter()
            .min_by_key(|p| {
                let dx = (p[a] * n).abs_diff(sx) as u64;
                let dy = (p[b] * n).abs_diff(sy) as u64;
                dx * dx + dy * dy
            })
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_templates_have_nine_reachable_labels_in_all_views() {
        for female in [false, true] {
            let v = Volume::request(female).ready().unwrap();
            assert_eq!(v.data.len(), 2 * v.dims.iter().product::<usize>());
            for id in 1..=9 {
                for plane in 0..3 {
                    let p = v.focus(plane, id);
                    assert_eq!(v.sample(p).1, id);
                    let slice = p[AXES[plane][2]];
                    let (lo, hi) = v.range(plane, id);
                    assert!((lo..=hi).contains(&slice));
                    for i in 0..v.size(plane)[2] {
                        assert!(v.area(plane, i, id) <= v.area(plane, slice, id));
                    }
                    for (view, [a, b, c]) in AXES.into_iter().enumerate() {
                        let [w, h, _] = v.size(view);
                        assert_eq!(v.point(view, w - 1 - p[a], h - 1 - p[b], p[c]), p);
                    }
                }
            }
        }
    }
}
