//! Exact meridional ray trace through the schematic eye's four conic surfaces with vector Snell's
//! law. z = 0 at the corneal apex, increasing towards the retina; x is the height above the axis.

use crate::eye::SchematicEye;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub z: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceName {
    CorneaAnterior,
    CorneaPosterior,
    LensAnterior,
    LensPosterior,
}

#[derive(Clone, Copy, Debug)]
pub struct RaySurface {
    pub name: SurfaceName,
    /// Vertex position behind the corneal apex, mm.
    pub z: f64,
    /// Vertex radius, mm: positive when the centre of curvature lies behind the vertex.
    pub radius: f64,
    /// Conic constant Q: 0 sphere, −1 parabola, below −1 hyperbola.
    pub conic: f64,
    pub n_before: f64,
    pub n_after: f64,
    /// Clear semi-aperture, mm.
    pub aperture: f64,
}

impl RaySurface {
    /// Depth of the surface at height x (z of the point on the surface).
    pub fn z_at(&self, x: f64) -> f64 {
        let inside = (1.0 - (1.0 + self.conic) * x * x / (self.radius * self.radius)).max(0.0);
        self.z + x * x / (self.radius * (1.0 + inside.sqrt()))
    }

    /// First point where the ray meets the vertex sheet of x² + (1 + Q)·ζ² − 2·R·ζ = 0.
    fn hit(&self, from: Vec2, dir: Vec2) -> Option<Vec2> {
        let k = 1.0 + self.conic;
        let zeta = from.z - self.z;
        let a = dir.x * dir.x + k * dir.z * dir.z;
        let half_b = from.x * dir.x + k * zeta * dir.z - self.radius * dir.z;
        let c = from.x * from.x + k * zeta * zeta - 2.0 * self.radius * zeta;
        let root = half_b * half_b - a * c;
        if root < 0.0 {
            return None;
        }
        // Solved for 1/t, so a parabola (a → 0) needs no special case.
        [root.sqrt(), -root.sqrt()]
            .into_iter()
            .map(|s| c / (s - half_b))
            .filter(|t| t.is_finite() && *t > 1e-9)
            .map(|t| Vec2 { x: from.x + t * dir.x, z: from.z + t * dir.z })
            .filter(|p| (self.radius - k * (p.z - self.z)) * self.radius > 0.0)
            .min_by(|p, q| p.z.total_cmp(&q.z))
    }

    /// Direction after the surface, or `None` for total internal reflection.
    fn refract(&self, dir: Vec2, at: Vec2) -> Option<Vec2> {
        let (nx, nz) = (at.x, (1.0 + self.conic) * (at.z - self.z) - self.radius);
        let length = -nx.hypot(nz) * (nx * dir.x + nz * dir.z).signum();
        let (nx, nz) = (nx / length, nz / length);
        let cos_i = -(nx * dir.x + nz * dir.z);
        let eta = self.n_before / self.n_after;
        let k = 1.0 - eta * eta * (1.0 - cos_i * cos_i);
        (k >= 0.0).then(|| {
            let f = eta * cos_i - k.sqrt();
            Vec2 { x: eta * dir.x + f * nx, z: eta * dir.z + f * nz }
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TraceOptions {
    pub eye: SchematicEye,
    /// Height of the marginal ray in front of the eye (entrance pupil radius), mm.
    pub pupil_radius_mm: f64,
    /// Rays drawn; the spot sizes do not depend on it.
    pub ray_count: usize,
}

impl TraceOptions {
    pub fn new(eye: SchematicEye, pupil_radius_mm: f64) -> Self {
        Self { eye, pupil_radius_mm, ray_count: 11 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayError {
    TotalReflection,
    /// The ray passes outside a surface's clear aperture and never reaches the retina as an image ray.
    Vignetted,
}

#[derive(Clone, Debug)]
pub struct RayPath {
    /// Polyline from the entry point through each surface hit to the retina.
    pub points: Vec<Vec2>,
    /// Height where the ray meets the retina plane (NaN if it does not).
    pub x_at_retina: f64,
    /// Axial position where the ray, extended straight, crosses the axis (infinite if it does not).
    pub focus_z: f64,
    pub error: Option<RayError>,
}

#[derive(Clone, Debug)]
pub struct SurfaceGeometry {
    pub surface: RaySurface,
    /// Points along the meridional arc from −aperture to +aperture.
    pub arc: Vec<Vec2>,
}

#[derive(Clone, Debug)]
pub struct RayTraceResult {
    pub arcs: Vec<SurfaceGeometry>,
    pub rays: Vec<RayPath>,
    /// Focus of rays close to the axis.
    pub paraxial_focus_z: f64,
    pub retina_z: f64,
    /// Distance from the focus to the retina: positive = focus in front.
    pub defocus_mm: f64,
    /// Root-mean-square radius of the retinal spot over the whole pupil area.
    pub retinal_rms_spot_mm: f64,
    /// Diameter of the retinal spot, spherical aberration included.
    pub retinal_spot_mm: f64,
}

/// Trace one ray that enters parallel to the axis at `height` mm.
pub fn trace_ray(height: f64, eye: &SchematicEye) -> RayPath {
    let mut at = Vec2 { x: height, z: -2.0 };
    let mut dir = Vec2 { x: 0.0, z: 1.0 };
    let mut points = vec![at];
    for surface in &eye.surfaces() {
        let hit = surface.hit(at, dir).filter(|p| p.x.abs() <= surface.aperture);
        let next = hit.ok_or(RayError::Vignetted).and_then(|p| {
            points.push(p);
            surface.refract(dir, p).map(|d| (p, d)).ok_or(RayError::TotalReflection)
        });
        match next {
            Ok(step) => (at, dir) = step,
            Err(error) => return RayPath { points, x_at_retina: f64::NAN, focus_z: f64::INFINITY, error: Some(error) },
        }
    }
    let x_at_retina = at.x + (eye.axial_length_mm - at.z) / dir.z * dir.x;
    points.push(Vec2 { x: x_at_retina, z: eye.axial_length_mm });
    let focus_z = if dir.x.abs() > 1e-12 { at.z - at.x / dir.x * dir.z } else { f64::INFINITY };
    RayPath { points, x_at_retina, focus_z, error: None }
}

pub fn trace_fan(opts: &TraceOptions) -> RayTraceResult {
    let eye = &opts.eye;
    let arcs = eye
        .surfaces()
        .into_iter()
        .map(|surface| {
            let arc = (0..=48)
                .map(|i| surface.aperture * (f64::from(i) / 24.0 - 1.0))
                .map(|x| Vec2 { x, z: surface.z_at(x) })
                .collect();
            SurfaceGeometry { surface, arc }
        })
        .collect();
    let n = opts.ray_count.max(3);
    let rays: Vec<RayPath> = (0..n)
        .map(|i| 2.0 * i as f64 / (n - 1) as f64 - 1.0)
        .map(|u| trace_ray(u * opts.pupil_radius_mm, eye))
        .collect();

    // A ring of the pupil at height h holds light in proportion to h.
    const RINGS: usize = 64;
    let (mut weight, mut square, mut widest) = (0.0, 0.0, 0.0_f64);
    for i in 0..RINGS {
        let h = (i as f64 + 0.5) / RINGS as f64 * opts.pupil_radius_mm;
        let x = trace_ray(h, eye).x_at_retina;
        if x.is_finite() {
            weight += h;
            square += h * x * x;
            widest = widest.max(x.abs());
        }
    }
    let marginal = trace_ray(opts.pupil_radius_mm, eye).x_at_retina;
    if marginal.is_finite() {
        widest = widest.max(marginal.abs());
    }
    let paraxial_focus_z = trace_ray(0.01, eye).focus_z;
    RayTraceResult {
        arcs,
        rays,
        paraxial_focus_z,
        retina_z: eye.axial_length_mm,
        defocus_mm: eye.axial_length_mm - paraxial_focus_z,
        retinal_rms_spot_mm: if weight > 0.0 { (square / weight).sqrt() } else { 0.0 },
        retinal_spot_mm: 2.0 * widest,
    }
}
