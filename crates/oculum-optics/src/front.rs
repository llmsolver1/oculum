//! Shape of the front of the eye: cornea, chamber, lens, iris, ciliary ring and zonule.
//!
//! The ray trace, the 3D view, its labels and its picking all take their numbers from here.
//! Millimetres in the frame of the 3D view: z along the axis, positive to the front, 0 at the
//! centre of the globe; r is the distance from the axis.
//!
//! The four optical surfaces come from [`SchematicEye`]. Sources of the other sizes:
//! - Lens width and volume at rest: 8.94 ± 0.27 mm and 147 ± 12 mm³, 19 young eyes, 3D OCT
//!   (Martinez-Enriquez 2017, doi:10.1364/BOE.8.000918). The volume does not change with
//!   accommodation there, so here the width follows from the thickness and the two radii.
//! - Ciliary ring: 11.07 ± 0.47 mm at rest, 38 young adults, MRI (Khan 2018,
//!   doi:10.1364/BOE.9.001272); 0.105 mm narrower for each dioptre at every age (Richdale 2013,
//!   doi:10.1167/iovs.12-10619).
//! - Scleral spur to scleral spur 11.5 to 11.7 mm (doi:10.1371/journal.pone.0251990 and
//!   doi:10.3390/medicina59050899); front of the lens 0.39 ± 0.27 mm before the angle (PMC1784115).
//! - Iris: mean thickness 0.37 ± 0.05 mm (PMC8131156); forward bow 0.07 ± 0.10 mm (PMC1722484) to
//!   0.25 ± 0.09 mm (PMC11621357).
//! - Processes and fibres: PMC13150937. Meshwork and canal: read in abstracts only.
//!
//! Our own choices, not measured: where the root of the iris and the fibres attach, how the
//! outline of the lens runs outside the central 6 mm, and the form of a slack fibre.

use crate::eye::{REFERENCE_AGE, SchematicEye};
use crate::readout::amplitude_of_accommodation;

/// Front of the cornea.
pub const CORNEAL_APEX_Z: f64 = 12.83;
/// Width of the relaxed lens.
const LENS_DIAMETER_MM: f64 = 8.8;
/// Part of the lens thickness in front of its widest plane (0.36 in MRI, 0.43 in OCT).
const LENS_FRONT_SHARE: f64 = 0.42;
/// Fuller front outline towards the edge, as in the measured hyperbolic front surface.
pub const LENS_FRONT_FULLNESS: f64 = 0.3;
const RING_RADIUS_MM: f64 = 11.07 / 2.0;
const RING_RADIUS_PER_D: f64 = 0.105 / 2.0;

pub const SCLERAL_SPUR: [f64; 2] = [5.80, 8.95];
/// Front end of the meshwork, on the back surface of the cornea.
pub const SCHWALBE_LINE: [f64; 2] = [5.45, 9.32];
/// Back surface of the iris where it leaves the ciliary body.
pub const IRIS_ROOT: [f64; 2] = [5.62, 8.05];
/// Start and end of the pars plana.
pub const PARS_PLANA: [[f64; 2]; 2] = [[7.77, 7.58], [10.08, 4.62]];
pub const PROCESSES: u32 = 72;
/// How far the processes reach inwards from the ciliary ring.
pub const PROCESS_REACH_MM: f64 = 0.55;

/// At the edges, and what the middle has more.
const IRIS_THICKNESS_MM: [f64; 2] = [0.20, 0.22];
const IRIS_LENS_GAP_MM: f64 = 0.01;
const IRIS_FIBRE_GAP_MM: f64 = 0.05;
const IRIS_BOW_MM: f64 = 0.16;
/// The margin of the pupil never lies further back than this much before the root.
const IRIS_RISE_MM: f64 = 0.06;
/// Distance along the capsule from the equator to the ends of the fibres, in front and behind. In
/// front there is no more room under the margin of an 8 mm pupil.
const FIBRE_ARC_MM: [f64; 2] = [0.65, 0.85];

/// Outline: height = half · √(1 − x²) · (1 + c·x² + d·x⁴), with x = r / equator radius. c gives the
/// apex the radius of the optical surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub apex_z: f64,
    pub thickness: f64,
    pub front_radius: f64,
    pub back_radius: f64,
    pub equator_radius: f64,
}

impl Lens {
    fn new(apex_z: f64, thickness: f64, front_radius: f64, back_radius: f64, volume: f64) -> Self {
        // The volume of the outline is π·s·(p − q·s), with s the square of the equator radius.
        let (p, q) = Self::volume_terms(thickness, front_radius, back_radius);
        let s = (p - (p * p - 4.0 * q * volume / std::f64::consts::PI).max(0.0).sqrt()) / (2.0 * q);
        Self { apex_z, thickness, front_radius, back_radius, equator_radius: s.sqrt() }
    }

    fn volume_terms(thickness: f64, front_radius: f64, back_radius: f64) -> (f64, f64) {
        (
            thickness * (0.8 + 16.0 / 105.0 * LENS_FRONT_FULLNESS * LENS_FRONT_SHARE),
            2.0 / 15.0 * (1.0 / front_radius + 1.0 / back_radius),
        )
    }

    pub fn volume(&self) -> f64 {
        let (p, q) = Self::volume_terms(self.thickness, self.front_radius, self.back_radius);
        let s = self.equator_radius * self.equator_radius;
        std::f64::consts::PI * s * (p - q * s)
    }

    pub fn equator_z(&self) -> f64 {
        self.apex_z - LENS_FRONT_SHARE * self.thickness
    }

    /// Front (`true`) or back surface at distance r from the axis; the equator outside the lens.
    pub fn surface_z(&self, r: f64, front: bool) -> f64 {
        let (half, radius, fullness, sign) = if front {
            (LENS_FRONT_SHARE * self.thickness, self.front_radius, LENS_FRONT_FULLNESS, 1.0)
        } else {
            ((1.0 - LENS_FRONT_SHARE) * self.thickness, self.back_radius, 0.0, -1.0)
        };
        let s = self.equator_radius * self.equator_radius;
        let x = (r * r / s).min(1.0);
        let c = 0.5 * (1.0 - s / (half * radius));
        self.equator_z() + sign * half * (1.0 - x).sqrt() * (1.0 + x * (c + fullness * x))
    }

    /// Point on the capsule at `arc` mm from the equator.
    fn on_capsule(&self, arc: f64, front: bool) -> [f64; 2] {
        let mut at = [self.equator_radius, self.equator_z()];
        let mut length = 0.0;
        for i in 1..2000 {
            let r = self.equator_radius * (f64::from(i) * 5e-4).cos();
            let next = [r, self.surface_z(r, front)];
            length += (next[0] - at[0]).hypot(next[1] - at[1]);
            at = next;
            if length >= arc {
                break;
            }
        }
        at
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iris {
    pub pupil_radius: f64,
    /// Back surface at the margin of the pupil.
    pub margin_z: f64,
    /// Greatest height of the back surface over the straight line from margin to root.
    pub bow: f64,
}

impl Iris {
    fn new(pupil_radius: f64, lens: &Lens, front_fibre: &Fibre) -> Self {
        // A pupil almost as wide as the lens lies over the front fibres.
        let Fibre { capsule: from, middle: to, .. } = front_fibre;
        let t = (pupil_radius - from[0]) / (to[0] - from[0]);
        let over_fibre = if t > 0.0 { from[1] + t.min(1.0) * (to[1] - from[1]) + IRIS_FIBRE_GAP_MM } else { f64::MIN };
        let margin_z = (lens.surface_z(pupil_radius, true) + IRIS_LENS_GAP_MM)
            .max(IRIS_ROOT[1] + IRIS_RISE_MM)
            .max(over_fibre);
        let mut iris = Self { pupil_radius, margin_z, bow: 0.0 };
        // Just enough bow to pass over the lens, and never less than that of a normal eye.
        let needed = (1..40).map(|i| f64::from(i) / 40.0).map(|u| {
            let r = pupil_radius + u * (IRIS_ROOT[0] - pupil_radius);
            let over = if r < lens.equator_radius { lens.surface_z(r, true) + IRIS_LENS_GAP_MM } else { f64::MIN };
            (over - iris.back_z(r)) / (4.0 * u * (1.0 - u))
        });
        iris.bow = needed.fold(IRIS_BOW_MM, f64::max);
        iris
    }

    /// 0 at the margin of the pupil, 1 at the root.
    fn along(&self, r: f64) -> f64 {
        ((r - self.pupil_radius) / (IRIS_ROOT[0] - self.pupil_radius)).clamp(0.0, 1.0)
    }

    pub fn back_z(&self, r: f64) -> f64 {
        let u = self.along(r);
        self.margin_z + u * (IRIS_ROOT[1] - self.margin_z) + 4.0 * self.bow * u * (1.0 - u)
    }

    /// Even over the sphincter and the dilator, thin at the margin and the root.
    pub fn thickness(&self, r: f64) -> f64 {
        IRIS_THICKNESS_MM[0] + IRIS_THICKNESS_MM[1] * (1.0 - (2.0 * self.along(r) - 1.0).powi(4))
    }

    pub fn front_z(&self, r: f64) -> f64 {
        self.back_z(r) + self.thickness(r)
    }
}

/// One sheet of fibres in the plane of a meridian: a parabola from the ciliary body through its
/// lowest point in the middle to the lens capsule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fibre {
    pub ciliary: [f64; 2],
    pub middle: [f64; 2],
    pub capsule: [f64; 2],
}

impl Fibre {
    pub fn chord(&self) -> f64 {
        (self.ciliary[0] - self.capsule[0]).hypot(self.ciliary[1] - self.capsule[1])
    }

    /// Point at t = 0 (capsule) to 1 (ciliary body).
    pub fn at(&self, t: f64) -> [f64; 2] {
        [0, 1].map(|i| {
            let straight = self.capsule[i] + t * (self.ciliary[i] - self.capsule[i]);
            straight + 4.0 * t * (1.0 - t) * (self.middle[i] - 0.5 * (self.capsule[i] + self.ciliary[i]))
        })
    }

    /// How far the middle hangs from the straight line.
    pub fn sag(&self) -> f64 {
        let straight = [0, 1].map(|i| 0.5 * (self.ciliary[i] + self.capsule[i]));
        (self.middle[0] - straight[0]).hypot(self.middle[1] - straight[1])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrontEye {
    pub eye: SchematicEye,
    pub accommodation_d: f64,
    pub lens: Lens,
    pub iris: Iris,
    /// Inner edge of the ciliary muscle, between the processes.
    pub ring_radius: f64,
    /// To the front of the capsule, to the equator and to the back.
    pub fibres: [Fibre; 3],
}

impl FrontEye {
    /// `accommodation_d` is limited to the mean amplitude of the age.
    pub fn new(accommodation_d: f64, pupil_radius_mm: f64, age: f64) -> Self {
        let at = |accommodation_d| {
            let eye = SchematicEye::at_age(24.0, accommodation_d, age);
            let [_, _, front, back] = eye.surfaces();
            (eye, CORNEAL_APEX_Z - front.z, back.z - front.z, front.radius, -back.radius)
        };
        let accommodation_d = accommodation_d.clamp(0.0, amplitude_of_accommodation(age).mean);
        let volume = {
            let (_, _, thickness, front, back) = at(0.0);
            let (p, q) = Lens::volume_terms(thickness, front, back);
            let s = LENS_DIAMETER_MM * LENS_DIAMETER_MM / 4.0;
            std::f64::consts::PI * s * (p - q * s)
        };
        let shape = |accommodation_d| {
            let (eye, apex_z, thickness, front, back) = at(accommodation_d);
            (eye, Lens::new(apex_z, thickness, front, back, volume))
        };
        let (eye, lens) = shape(accommodation_d);
        let ring_radius = RING_RADIUS_MM - RING_RADIUS_PER_D * accommodation_d;
        let ends = |lens: &Lens, ring_radius: f64| {
            let ciliary = Self::fibre_origin(ring_radius);
            [lens.on_capsule(FIBRE_ARC_MM[0], true), [lens.equator_radius, lens.equator_z()], lens.on_capsule(FIBRE_ARC_MM[1], false)]
                .map(|capsule| Fibre { ciliary, capsule, middle: [0, 1].map(|i| 0.5 * (ciliary[i] + capsule[i])) })
        };
        let taut = ends(&shape(0.0).1, RING_RADIUS_MM);
        let mut fibres = ends(&lens, ring_radius);
        for (fibre, taut) in fibres.iter_mut().zip(taut) {
            // The length stays that of the taut fibre; what is too long hangs backwards.
            let chord = fibre.chord();
            // Length of a flat parabola: chord + 8/3 · sag² / chord.
            let sag = (0.375 * chord * (taut.chord() - chord).max(0.0)).sqrt();
            let along = [0, 1].map(|i| (fibre.ciliary[i] - fibre.capsule[i]) / chord);
            fibre.middle = [fibre.middle[0] + sag * along[1], fibre.middle[1] - sag * along[0]];
        }
        Self { eye, accommodation_d, lens, iris: Iris::new(pupil_radius_mm, &lens, &fibres[0]), ring_radius, fibres }
    }

    /// The eye of the 3D view, with its accommodation slider from 0 to 1.
    pub fn of_view(accommodation: f64, pupil_radius_mm: f64) -> Self {
        let most = amplitude_of_accommodation(REFERENCE_AGE).mean;
        Self::new(accommodation.clamp(0.0, 1.0) * most, pupil_radius_mm, REFERENCE_AGE)
    }

    /// Crest of the ciliary muscle.
    pub fn ring(&self) -> [f64; 2] {
        Self::ring_at(self.ring_radius)
    }

    fn ring_at(ring_radius: f64) -> [f64; 2] {
        [ring_radius, 7.72 + 0.2 * (RING_RADIUS_MM - ring_radius)]
    }

    /// In the valleys between the processes.
    fn fibre_origin(ring_radius: f64) -> [f64; 2] {
        let ring = Self::ring_at(ring_radius);
        [0, 1].map(|i| ring[i] + 0.12 * (PARS_PLANA[0][i] - ring[i]))
    }

    /// Front (`true`) or back of the cornea at distance r from the axis.
    pub fn cornea_z(&self, r: f64, front: bool) -> f64 {
        CORNEAL_APEX_Z - self.eye.surfaces()[usize::from(!front)].z_at(r)
    }

    /// Back of the cornea to the front of the lens.
    pub fn chamber_depth(&self) -> f64 {
        self.cornea_z(0.0, false) - self.lens.apex_z
    }
}

/// Steps of the accommodation slider in the table of the shader.
const TABLE_STEPS: u32 = 16;

impl FrontEye {
    /// `OcFront` in `crates/oculum/src/eye/front.wgsl`.
    pub fn shader_values(&self) -> [[f64; 4]; 5] {
        let lens = &self.lens;
        let s = lens.equator_radius * lens.equator_radius;
        let [front, back] = [LENS_FRONT_SHARE * lens.thickness, (1.0 - LENS_FRONT_SHARE) * lens.thickness];
        let ring = self.ring();
        let [to_front, to_equator, to_back] = self.fibres;
        let pair = |a: [f64; 2], b: [f64; 2]| [a[0], a[1], b[0], b[1]];
        [
            [lens.equator_radius, lens.equator_z(), front, back],
            pair([0.5 * (1.0 - s / (front * lens.front_radius)), 0.5 * (1.0 - s / (back * lens.back_radius))], ring),
            pair(to_front.capsule, to_back.capsule),
            pair(to_front.middle, to_equator.middle),
            pair(to_back.middle, to_front.ciliary),
        ]
    }

    fn wgsl(&self) -> String {
        let columns = self.shader_values().map(|v| format!("vec4f({:.4}, {:.4}, {:.4}, {:.4})", v[0], v[1], v[2], v[3]));
        format!("OcFront({})", columns.join(", "))
    }
}

fn wgsl_sizes() -> String {
    let [front, back, ..] = SchematicEye::new(24.0, 0.0).surfaces();
    let mut out = String::new();
    let mut add = |name: &str, value: String| out += &format!("const {name} = {value};\n");
    let point = |p: [f64; 2]| format!("vec2f({:.3}, {:.3})", p[0], p[1]);
    // Apex z, front radius, 1 + conic constant, back radius.
    add("OC_CORNEA", format!("vec4f({:.3}, {:.3}, {:.3}, {:.3})", CORNEAL_APEX_Z, front.radius, 1.0 + front.conic, back.radius));
    add("OC_CORNEA_BACK_Z", format!("{:.3}", CORNEAL_APEX_Z - back.z));
    add("OC_LENS_FULLNESS", format!("{LENS_FRONT_FULLNESS:.3}"));
    add("OC_IRIS_ROOT", point(IRIS_ROOT));
    add("OC_IRIS_THICK", point(IRIS_THICKNESS_MM));
    add("OC_IRIS_GAP", format!("{IRIS_LENS_GAP_MM:.3}"));
    add("OC_IRIS_FIBRE_GAP", format!("{IRIS_FIBRE_GAP_MM:.3}"));
    add("OC_IRIS_RISE", format!("{IRIS_RISE_MM:.3}"));
    add("OC_IRIS_BOW", format!("{IRIS_BOW_MM:.3}"));
    add("OC_SPUR", point(SCLERAL_SPUR));
    add("OC_SCHWALBE", point(SCHWALBE_LINE));
    add("OC_PLANA_FRONT", point(PARS_PLANA[0]));
    add("OC_PLANA_BACK", point(PARS_PLANA[1]));
    add("OC_RING_AT_REST", format!("{RING_RADIUS_MM:.3}"));
    add("OC_PROCESSES", format!("{PROCESSES}.0"));
    add("OC_PROCESS_REACH", format!("{PROCESS_REACH_MM:.3}"));
    out
}

/// Numbers of the eye model: sizes, and the moving parts over the accommodation slider.
pub fn wgsl_numbers() -> String {
    let rows = (0..=TABLE_STEPS).map(|i| format!("    {},\n", FrontEye::of_view(f64::from(i) / f64::from(TABLE_STEPS), 2.0).wgsl()));
    format!(
        "{}const OC_FRONT_STEPS = {TABLE_STEPS}.0;\nconst OC_FRONT_TABLE = array<OcFront, {}>(\n{});\n",
        wgsl_sizes(),
        TABLE_STEPS + 1,
        rows.collect::<String>()
    )
}

/// Numbers of a guide, which shows the relaxed eye.
pub fn wgsl_numbers_relaxed() -> String {
    // Height of a ray at the front of the lens, for 1 at the cornea.
    let eye = SchematicEye::new(24.0, 0.0);
    let ray = crate::raytrace::trace_ray(1.0, &eye);
    format!(
        "{}const OC_FRONT_LENS_Z = {:.3};\nconst OC_RAY_AT_LENS = {:.4};\nconst oc_f = {};\n",
        wgsl_sizes(),
        CORNEAL_APEX_Z - eye.surfaces()[2].z,
        ray.points[3].x,
        FrontEye::of_view(0.0, 2.0).wgsl()
    )
}

fn replace_block(text: &str, name: &str, block: &str) -> String {
    let [begin, end] = ["begin", "end"].map(|edge| format!("// @{name}-{edge}\n"));
    let (before, rest) = text.split_once(&begin).unwrap_or_else(|| panic!("no block {name}"));
    let (_, after) = rest.split_once(&end).unwrap_or_else(|| panic!("no end of block {name}"));
    format!("{before}{begin}{block}{end}{after}")
}

/// Every shader file that draws the front of the eye, with the text it should have.
#[doc(hidden)]
pub fn shaders() -> std::io::Result<Vec<(std::path::PathBuf, String)>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let model = root.join("crates/oculum/src/eye/front.wgsl");
    let text = std::fs::read_to_string(&model)?;
    let shape = text.split_once("// @shape-begin\n").and_then(|(_, rest)| rest.split_once("// @shape-end\n"));
    let shape = shape.expect("shape block in front.wgsl").0.to_owned();
    let mut out = vec![(model, replace_block(&text, "numbers", &wgsl_numbers()))];
    for pack in ["zoom-eye", "zoom-visual-clinic", "zoom-scotoma"] {
        let path = root.join("apps/web/packs").join(pack).join("scenes/model.wgsl");
        let text = std::fs::read_to_string(&path)?;
        let numbers = replace_block(&text, "numbers", &wgsl_numbers_relaxed());
        out.push((path, replace_block(&numbers, "shape", &shape)));
    }
    Ok(out)
}
