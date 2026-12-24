//! Mesh-derived study volumes. IDs in the runs index the atlas catalogue.
use super::{AppState, Cx, El, LAYERS, Pixels, catalog};
use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
};

mod render;
mod ui;
pub(super) use ui::view;

const MODELS: [(&str, &str); 6] = [
    ("Abdomen", "abdomen"),
    ("Thorax", "thorax"),
    ("Lungs", "lungs"),
    ("Brain", "brain"),
    ("Left knee", "knee"),
    ("Skeleton", "skeleton"),
];
const SKELETON: usize = 5;
static GROUPS: std::sync::LazyLock<[(&str, u32); 30]> = std::sync::LazyLock::new(|| {
    let mut groups = [("", 0); 30];
    let mut i = 0;
    while i < 16 {
        groups[i] = (LAYERS[i].1, LAYERS[i].2);
        i += 1;
    }
    groups[7] = ("Airways", 0xa3dacf);
    groups[16] = ("Lung segments", 0xf4afa5);
    groups[17] = ("Skull & jaw", 0xffdfa8);
    groups[18] = ("Spine", 0xa5ccdd);
    groups[19] = ("Thoracic cage", 0xe6b397);
    groups[20] = ("Upper limbs", 0xbadcc9);
    groups[21] = ("Hands", 0xf4c59f);
    groups[22] = ("Pelvis & legs", 0xf0d4ac);
    groups[23] = ("Feet", 0x99ccce);
    groups[24] = ("Cerebral cortex", 0xe9aa96);
    groups[25] = ("White matter", 0xffebce);
    groups[26] = ("Deep nuclei", 0xa39edf);
    groups[27] = ("Ventricles", 0x77c8dc);
    // Coloured by their blood, like the vessels of the body.
    groups[28] = ("Pulmonary arteries", LAYERS[4].2);
    groups[29] = ("Pulmonary veins", LAYERS[3].2);
    groups
});

fn group(model: usize, id: u16) -> usize {
    let part = &catalog().parts[id as usize - 1];
    if part.blood() != part.layer {
        return if part.layer == 3 { 28 } else { 29 };
    }
    if part.layer == 6 {
        let name = &part.name;
        if ["gyrus", "occipital lobe", "parietal lobule", "insula"]
            .iter()
            .any(|term| name.contains(term))
        {
            return 24;
        }
        if name.starts_with("White matter")
            || name == "Corpus callosum"
            || name.contains("internal capsule")
        {
            return 25;
        }
        if [
            "caudate nucleus",
            "putamen",
            "globus pallidus",
            "amygdala",
            " thalamus",
        ]
        .iter()
        .any(|term| name.ends_with(term))
        {
            return 26;
        }
        if name.contains("ventricle") {
            return 27;
        }
    }
    if model != SKELETON {
        return if part.layer == 7 && part.name.contains("segment of") {
            16
        } else {
            part.layer
        };
    }
    let [lo, hi] = part.bounds;
    let height = (lo[1] + hi[1]) * 0.5;
    let lateral = ((lo[0] + hi[0]) * 0.5).abs();
    if part.name.starts_with("Vertebra")
        || part.name.starts_with("Atlas (")
        || part.name.starts_with("Axis (")
    {
        18
    } else if height > 1.49 {
        17
    } else if lateral > 0.19 && height < 0.86 {
        21
    } else if lateral > 0.16 || part.name.contains("scapula") || part.name.contains("clavicle") {
        20
    } else if height < 0.1 {
        23
    } else if part.name.contains("rib")
        || part.name.contains("sternum")
        || part.name == "Xiphoid process"
        || part.name.contains("costal")
    {
        19
    } else if height < 0.99 && lateral > 0.03 {
        22
    } else {
        18
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Camera {
    angles: [f32; 2],
    pan: [f32; 2],
    zoom: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            angles: [0.33, 0.18],
            pan: [0.; 2],
            zoom: 1.,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tool {
    #[default]
    Explore,
    Dig,
    Cut,
    Pan,
}

#[derive(Clone, Copy)]
struct Block {
    pos: [u8; 3],
    part: u16,
    group: usize,
}

#[derive(Default)]
pub(super) struct Voxels {
    pub active: bool,
    /// The blocks are the male body's. The female one shows them without his organs.
    variant: u8,
    model: usize,
    viewer: Rc<OnceCell<Option<Viewer>>>,
}

impl Voxels {
    fn load(&mut self, model: usize) {
        self.active = true;
        self.model = model;
        self.viewer = Rc::default();
        let variant = self.variant;
        let path = format!("anatomy/voxels/{}.vox", MODELS[model].1);
        #[cfg(target_arch = "wasm32")]
        {
            // Switching models or leaving drops the old slot before a late response can publish.
            let slot = Rc::downgrade(&self.viewer);
            wasm_bindgen_futures::spawn_local(async move {
                let bytes = crate::downloads::open(&path, crate::downloads::Kind::Raw).await.ok().map(|f| f.bytes);
                if let Some(slot) = slot.upgrade() {
                    let _ = slot.set(bytes.and_then(|data| Viewer::decode(model, variant, data)));
                }
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = format!("{}/../../apps/web/{path}", env!("CARGO_MANIFEST_DIR"));
            let bytes = std::fs::read(path).ok();
            let _ = self
                .viewer
                .set(bytes.and_then(|data| Viewer::decode(model, variant, data)));
        }
    }

    fn edit(&mut self) -> Option<&mut Viewer> {
        // The fetch task releases its handle before the loaded controls become interactive.
        Rc::get_mut(&mut self.viewer)?.get_mut()?.as_mut()
    }
}

#[derive(Default)]
struct Viewer {
    model: usize,
    variant: u8,
    data: Vec<u8>,
    available: u32,
    enabled: u32,
    tool: Tool,
    cut: Option<usize>,
    slice: usize,
    reverse: bool,
    brush: u8,
    holes: Vec<([u8; 3], u8)>,
    surface: Vec<Block>,
    selected: u16,
    hover: u16,
    camera: Camera,
    start: Camera,
    image: Pixels,
    frame: RefCell<render::Frame>,
}

pub(super) fn open(s: &mut AppState) {
    s.body.interrupt();
    s.body.hover = None;
    s.body.voxels.variant = s.body.variant;
    s.body.voxels.load(0);
}

impl Viewer {
    fn decode(model: usize, variant: u8, data: Vec<u8>) -> Option<Self> {
        // Validate once before the interactive rebuilds use unchecked file offsets.
        let header = data.get(..4)?;
        if header.contains(&0) || data.len() == 4 {
            return None;
        }
        let mut tail = &data[4..];
        while !tail.is_empty() {
            let id = u16::from_le_bytes(tail.get(..2)?.try_into().ok()?);
            let count = u32::from_le_bytes(tail.get(2..6)?.try_into().ok()?) as usize;
            let (runs, rest) = tail[6..].split_at_checked(count.checked_mul(4)?)?;
            if id == 0
                || id as usize > catalog().parts.len()
                || runs.chunks_exact(4).any(|r| {
                    r[0] as usize + r[3] as usize > header[0] as usize
                        || r[1] >= header[1]
                        || r[2] >= header[2]
                        || r[3] == 0
                })
            {
                return None;
            }
            tail = rest;
        }
        let mut viewer = Self {
            model,
            variant,
            data,
            ..Default::default()
        };
        viewer.restore();
        Some(viewer)
    }

    fn restore(&mut self) {
        let (model, variant) = (self.model, self.variant);
        *self = Self {
            data: std::mem::take(&mut self.data),
            model,
            variant,
            brush: 4,
            enabled: u32::MAX,
            ..Default::default()
        };
        // Start with a clear view of the viscera / brain.
        if model == 0 || model == 1 {
            self.enabled &= !6;
        }
        if model == 3 {
            self.enabled &= !1;
        }
        self.rebuild();
    }

    fn shape(&self) -> [usize; 3] {
        let data = &self.data;
        [data[0], data[1], data[2]].map(usize::from)
    }

    fn rebuild(&mut self) {
        self.hover = 0;
        self.selected = 0;
        self.frame.get_mut().camera_reset();
        let [nx, ny, nz] = self.shape();
        // Empty border for six-neighbour lookups.
        let row = nx + 2;
        let plane = row * (ny + 2);
        let address = |x: usize, y: usize, z: usize| (z + 1) * plane + (y + 1) * row + x + 1;
        let mut grid = vec![0u16; plane * (nz + 2)];
        let mut groups = vec![0; catalog().parts.len() + 1];
        let mut data = &self.data[4..];
        while !data.is_empty() {
            let id = u16::from_le_bytes(data[..2].try_into().unwrap());
            let count = u32::from_le_bytes(data[2..6].try_into().unwrap()) as usize;
            let (runs, rest) = data[6..].split_at(4 * count);
            data = rest;
            if !catalog().parts[id as usize - 1].fits(self.variant) {
                continue;
            }
            let g = group(self.model, id);
            groups[id as usize] = g;
            self.available |= 1 << g;
            if self.enabled & (1 << g) == 0 {
                continue;
            }
            for run in runs.chunks_exact(4) {
                let [x, y, z, n] = [run[0], run[1], run[2], run[3]].map(usize::from);
                let start = address(x, y, z);
                grid[start..start + n].fill(id);
            }
        }
        for &(centre, radius) in &self.holes {
            let [cx, cy, cz] = centre.map(usize::from);
            let r = usize::from(radius);
            for z in cz.saturating_sub(r)..=(cz + r).min(nz - 1) {
                for y in cy.saturating_sub(r)..=(cy + r).min(ny - 1) {
                    for x in cx.saturating_sub(r)..=(cx + r).min(nx - 1) {
                        if x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2) + z.abs_diff(cz).pow(2)
                            <= r * r
                        {
                            grid[address(x, y, z)] = 0;
                        }
                    }
                }
            }
        }
        let mut low = [0; 3];
        let mut high = self.shape();
        if let Some(axis) = self.cut {
            if self.reverse {
                low[axis] = self.slice;
            } else {
                high[axis] = self.slice + 1;
            }
        }
        self.surface.clear();
        for z in low[2]..high[2] {
            for y in low[1]..high[1] {
                for x in low[0]..high[0] {
                    let j = address(x, y, z);
                    let part = grid[j];
                    if part == 0 {
                        continue;
                    }
                    if x == low[0]
                        || x + 1 == high[0]
                        || y == low[1]
                        || y + 1 == high[1]
                        || z == low[2]
                        || z + 1 == high[2]
                        || [1, row, plane]
                            .iter()
                            .any(|&d| grid[j - d] == 0 || grid[j + d] == 0)
                    {
                        self.surface.push(Block {
                            pos: [x as u8, y as u8, z as u8],
                            part,
                            group: groups[part as usize],
                        });
                    }
                }
            }
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<Block> {
        self.surface.get(self.frame.borrow().hit(x, y)?).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_support_picking_digging_and_cutting() {
        let mut explorer = Voxels::default();
        for model in 0..MODELS.len() {
            explorer.load(model);
            let v = explorer.edit().expect("model must load");
            v.frame.borrow_mut().paint(v, 320., 360.);
            let hit = (0..100)
                .find_map(|i| v.hit(i as f32 / 100., 0.5))
                .expect("model must intersect the middle scan line");
            let before = v.surface.len();
            v.holes.push((hit.pos, 4));
            v.rebuild();
            assert!(!v.surface.iter().any(|b| b.pos == hit.pos));
            v.holes.clear();
            v.rebuild();
            assert_eq!(v.surface.len(), before);
            for axis in 0..3 {
                v.cut = Some(axis);
                v.slice = v.shape()[axis] / 2;
                for reverse in [false, true] {
                    v.reverse = reverse;
                    v.rebuild();
                    assert!(!v.surface.is_empty());
                    assert!(v.surface.iter().all(|b| {
                        let coord = b.pos[axis] as usize;
                        if reverse {
                            coord >= v.slice
                        } else {
                            coord <= v.slice
                        }
                    }));
                }
            }
            v.enabled = 0;
            v.rebuild();
            assert!(v.surface.is_empty());
        }
    }
}
