//! Exact 2D meridional ray tracer through four spherical refracting surfaces with vector
//! Snell's law. Axial coordinate z = 0 at the corneal apex, increasing toward the retina.
//! Radial coordinate x is signed height from the optical axis.
//!
//! Surfaces: corneal anterior (R +7.8, n 1.000→1.376), corneal posterior (R +6.5,
//! 1.376→1.336), lens anterior (R +10 → steeper with accommodation, 1.336→1.42), lens
//! posterior (R −6 → steeper with accommodation, 1.42→1.336), then the retina plane at z =
//! axial length. With default values the paraxial focus lands ≈ 24.07 mm (emmetrope).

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

impl SurfaceName {
    pub const fn id(self) -> &'static str {
        match self {
            SurfaceName::CorneaAnterior => "cornea-anterior",
            SurfaceName::CorneaPosterior => "cornea-posterior",
            SurfaceName::LensAnterior => "lens-anterior",
            SurfaceName::LensPosterior => "lens-posterior",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RaySurface {
    /// Vertex z position, mm from corneal apex.
    pub z: f64,
    /// Signed radius of curvature, mm: positive when the centre of curvature lies behind the vertex.
    pub radius: f64,
    pub n_before: f64,
    pub n_after: f64,
    /// Clear semi-aperture radius, mm.
    pub aperture: f64,
    pub name: SurfaceName,
}

#[derive(Clone, Copy, Debug)]
pub struct TraceOptions {
    pub axial_length_mm: f64,
    /// 0 = relaxed for distance, 1 = maximum modelled accommodation.
    pub accommodation: f64,
    /// Half-height of the marginal fan, mm (pupil radius).
    pub pupil_radius_mm: f64,
    pub ray_count: Option<usize>,
}

impl TraceOptions {
    pub fn new(axial_length_mm: f64, accommodation: f64, pupil_radius_mm: f64) -> Self {
        Self {
            axial_length_mm,
            accommodation,
            pupil_radius_mm,
            ray_count: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayError {
    Tir,
    Miss,
}

#[derive(Clone, Debug)]
pub struct RayPath {
    /// Polyline from the entry point through each surface hit to the retina.
    pub points: Vec<Vec2>,
    /// Final direction after the last refracted surface.
    pub dir: Vec2,
    /// Height where the ray meets the retina plane (positive above axis).
    pub x_at_retina: f64,
    /// Axial position where the ray (linearly extrapolated) crosses x = 0.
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
    pub surfaces: Vec<RaySurface>,
    pub arcs: Vec<SurfaceGeometry>,
    pub rays: Vec<RayPath>,
    /// Paraxial focus (from a 0.02 mm height ray), mm.
    pub paraxial_focus_z: f64,
    /// RMS spot radius at the retina over the traced fan, mm.
    pub retinal_rms_spot_mm: f64,
    pub max_retinal_spot_mm: f64,
    /// Focus of the marginal ray, mm.
    pub marginal_focus_z: f64,
    pub retina_z: f64,
    /// Distance from paraxial focus to retina: positive = focus in front of retina (myopic).
    pub defocus_mm: f64,
}

pub fn build_surfaces(accommodation: f64) -> Vec<RaySurface> {
    let a = accommodation.clamp(0.0, 1.0);
    // Accommodation: lens rounds and moves slightly forward; surfaces steepen.
    let lens_anterior_z = 3.6 - 0.22 * a;
    let lens_thickness = 3.8 + 0.22 * a;
    let lens_anterior_r = 10.0 - 2.6 * a;
    let lens_posterior_r = -(6.0 + 1.1 * a);
    vec![
        RaySurface {
            name: SurfaceName::CorneaAnterior,
            z: 0.0,
            radius: 7.8,
            n_before: 1.0,
            n_after: 1.376,
            aperture: 5.75,
        },
        RaySurface {
            name: SurfaceName::CorneaPosterior,
            z: 0.55,
            radius: 6.5,
            n_before: 1.376,
            n_after: 1.336,
            aperture: 5.75,
        },
        RaySurface {
            name: SurfaceName::LensAnterior,
            z: lens_anterior_z,
            radius: lens_anterior_r,
            n_before: 1.336,
            n_after: 1.42,
            aperture: 4.75,
        },
        RaySurface {
            name: SurfaceName::LensPosterior,
            z: lens_anterior_z + lens_thickness,
            radius: lens_posterior_r,
            n_before: 1.42,
            n_after: 1.336,
            aperture: 4.75,
        },
    ]
}

/// Point on a spherical surface arc at radial height x.
pub fn surface_z_at(surface: &RaySurface, x: f64) -> f64 {
    let r = surface.radius;
    let abs_r = r.abs();
    let inside = abs_r * abs_r - x * x;
    if inside < 0.0 {
        return surface.z;
    }
    surface.z + r - r.signum() * inside.sqrt()
}

#[inline]
fn dot(a: Vec2, b: Vec2) -> f64 {
    a.x * b.x + a.z * b.z
}

/// Intersect a ray with a spherical surface (sphere centred at (0, z + R), radius |R|).
fn intersect_sphere(origin: Vec2, dir: Vec2, surface: &RaySurface) -> Option<(Vec2, f64)> {
    let zc = surface.z + surface.radius;
    let r = surface.radius.abs();
    let ox = origin.x;
    let oz = origin.z - zc;
    let b = 2.0 * (ox * dir.x + oz * dir.z);
    let c = ox * ox + oz * oz - r * r;
    let disc = b * b - 4.0 * c;
    if disc < 0.0 {
        return None;
    }
    let sq = disc.sqrt();
    let t1 = (-b - sq) / 2.0;
    let t2 = (-b + sq) / 2.0;
    let mut t = f64::INFINITY;
    if t1 > 1e-7 {
        t = t.min(t1);
    }
    if t2 > 1e-7 {
        t = t.min(t2);
    }
    if !t.is_finite() {
        return None;
    }
    let point = Vec2 {
        x: origin.x + t * dir.x,
        z: origin.z + t * dir.z,
    };
    if point.x.abs() > surface.aperture {
        return None;
    }
    Some((point, t))
}

struct Refraction {
    refracted: Vec2,
    reflected: Vec2,
    tir: bool,
}

fn refract(dir: Vec2, point: Vec2, surface: &RaySurface) -> Refraction {
    let zc = surface.z + surface.radius;
    let abs_r = surface.radius.abs();
    let sg = surface.radius.signum();
    // Front-facing normal (points back toward the incoming medium).
    let mut nx = (point.x / abs_r) * sg;
    let mut nz = ((point.z - zc) / abs_r) * sg;
    let nl = nx.hypot(nz);
    let nl = if nl == 0.0 { 1.0 } else { nl };
    nx /= nl;
    nz /= nl;
    let mut normal = Vec2 { x: nx, z: nz };
    let mut cos_i = -dot(normal, dir);
    if cos_i < 0.0 {
        normal = Vec2 {
            x: -normal.x,
            z: -normal.z,
        };
        cos_i = -cos_i;
    }
    let eta = surface.n_before / surface.n_after;
    let k = 1.0 - eta * eta * (1.0 - cos_i * cos_i);
    let reflected = Vec2 {
        x: dir.x + 2.0 * cos_i * normal.x,
        z: dir.z + 2.0 * cos_i * normal.z,
    };
    if k < 0.0 {
        return Refraction {
            refracted: reflected,
            reflected,
            tir: true,
        };
    }
    let fac = eta * cos_i - k.sqrt();
    let mut rx = eta * dir.x + fac * normal.x;
    let mut rz = eta * dir.z + fac * normal.z;
    let rl = rx.hypot(rz);
    let rl = if rl == 0.0 { 1.0 } else { rl };
    rx /= rl;
    rz /= rl;
    Refraction {
        refracted: Vec2 { x: rx, z: rz },
        reflected,
        tir: false,
    }
}

fn trace_single(height: f64, opts: &TraceOptions) -> RayPath {
    let surfaces = build_surfaces(opts.accommodation);
    let mut point = Vec2 { x: height, z: -2.0 };
    let mut dir = Vec2 { x: 0.0, z: 1.0 };
    let mut points = vec![point];
    for surface in &surfaces {
        if point.z >= surface.z + surface.radius.abs() {
            continue;
        }
        let hit = intersect_sphere(point, dir, surface);
        let Some((hit_point, _t)) = hit else {
            if point.x.abs() > surface.aperture {
                continue; // passed outside the lens/cornea aperture
            }
            return RayPath {
                points,
                dir,
                x_at_retina: point.x + ((opts.axial_length_mm - point.z) / dir.z) * dir.x,
                focus_z: f64::INFINITY,
                error: Some(RayError::Miss),
            };
        };
        let refr = refract(dir, hit_point, surface);
        points.push(hit_point);
        point = hit_point;
        if refr.tir {
            return RayPath {
                points,
                dir: refr.reflected,
                x_at_retina: f64::NAN,
                focus_z: f64::INFINITY,
                error: Some(RayError::Tir),
            };
        }
        dir = refr.refracted;
    }
    let t_retina = (opts.axial_length_mm - point.z) / dir.z;
    let retina_point = Vec2 {
        x: point.x + t_retina * dir.x,
        z: opts.axial_length_mm,
    };
    let x_at_retina = retina_point.x;
    points.push(retina_point);
    let focus_z = if dir.x.abs() > 1e-9 {
        point.z + (-point.x / dir.x) * dir.z
    } else {
        f64::INFINITY
    };
    RayPath {
        points,
        dir,
        x_at_retina,
        focus_z,
        error: None,
    }
}

pub fn trace_fan(opts: &TraceOptions) -> RayTraceResult {
    let surfaces = build_surfaces(opts.accommodation);
    let arcs: Vec<SurfaceGeometry> = surfaces
        .iter()
        .map(|surface| {
            let n = 48;
            let mut pts = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let x = -surface.aperture + (2.0 * surface.aperture * i as f64) / n as f64;
                pts.push(Vec2 {
                    x,
                    z: surface_z_at(surface, x),
                });
            }
            SurfaceGeometry {
                surface: *surface,
                arc: pts,
            }
        })
        .collect();

    let ray_count = opts.ray_count.unwrap_or(11).max(3);
    let mut heights = Vec::with_capacity(ray_count);
    for i in 0..ray_count {
        let u = -1.0 + (2.0 * i as f64) / (ray_count - 1) as f64;
        heights.push(u * opts.pupil_radius_mm);
    }
    let rays: Vec<RayPath> = heights
        .iter()
        .map(|&h| trace_single(h, opts))
        .collect();

    let paraxial = trace_single(0.02, opts);
    let valid: Vec<&RayPath> = rays
        .iter()
        .filter(|r| r.error.is_none() && r.x_at_retina.is_finite())
        .collect();
    let sq = if valid.is_empty() {
        0.0
    } else {
        valid.iter().map(|r| r.x_at_retina * r.x_at_retina).sum::<f64>() / valid.len() as f64
    };
    let max_spot = valid
        .iter()
        .map(|r| r.x_at_retina.abs())
        .fold(0.0_f64, f64::max);
    let marginal = rays.last();
    let marginal_focus = marginal
        .filter(|m| m.focus_z.is_finite())
        .map_or(f64::NAN, |m| m.focus_z);
    RayTraceResult {
        surfaces,
        arcs,
        rays,
        paraxial_focus_z: paraxial.focus_z,
        retinal_rms_spot_mm: sq.sqrt(),
        max_retinal_spot_mm: max_spot,
        marginal_focus_z: marginal_focus,
        retina_z: opts.axial_length_mm,
        defocus_mm: opts.axial_length_mm - paraxial.focus_z,
    }
}

/// Sample the retina-plane blur (on-axis) for a single ray.
pub fn trace_ray(height_mm: f64, opts: &TraceOptions) -> RayPath {
    trace_single(height_mm, opts)
}

pub const CAUSTIC_HEIGHTS: [f64; 8] = [0.05, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reduced::EMMETROPE;

    #[test]
    fn emmetrope_focuses_near_the_retina() {
        let t = trace_fan(&TraceOptions::new(24.0, 0.0, 2.0));
        assert!((t.paraxial_focus_z - 24.0).abs() < 0.4);
        assert!(t.retinal_rms_spot_mm < 0.1);
        assert_eq!(t.rays.len(), 11);
        for r in &t.rays {
            assert!(r.error.is_none());
            assert!(r.x_at_retina.is_finite());
        }
    }

    #[test]
    fn axial_lengthening_leaves_focus_in_front_of_retina() {
        let emmetrope = trace_fan(&TraceOptions::new(24.0, 0.0, 3.0));
        let myope = trace_fan(&TraceOptions::new(25.5, 0.0, 3.0));
        assert!((myope.paraxial_focus_z - emmetrope.paraxial_focus_z).abs() < 1e-5);
        assert!(myope.defocus_mm > 1.0);
        assert!(myope.retinal_rms_spot_mm > emmetrope.retinal_rms_spot_mm);
        let hyperope = trace_fan(&TraceOptions::new(22.5, 0.0, 2.0));
        assert!(hyperope.defocus_mm < 0.0);
        assert!(hyperope.defocus_mm < emmetrope.defocus_mm);
    }

    #[test]
    fn accommodation_steepens_the_lens_and_moves_focus_anteriorly() {
        let relaxed = trace_fan(&TraceOptions::new(24.0, 0.0, 2.0));
        let near = trace_fan(&TraceOptions::new(24.0, 1.0, 2.0));
        assert!(near.paraxial_focus_z < relaxed.paraxial_focus_z - 0.2);
        assert!(near.surfaces[2].radius < relaxed.surfaces[2].radius);
        assert!(near.surfaces[3].radius.abs() > relaxed.surfaces[3].radius.abs());
    }

    #[test]
    fn optics_are_deterministic_and_reduced_eye_emmetrope() {
        let a = trace_fan(&TraceOptions::new(24.3, 0.4, 2.5));
        let b = trace_fan(&TraceOptions::new(24.3, 0.4, 2.5));
        assert_eq!(a.paraxial_focus_z, b.paraxial_focus_z);
        let ev = crate::evaluate_reduced_eye(&EMMETROPE);
        assert_eq!(ev.classification.label(), "emmetropic");
        assert_eq!(ev.acuity.snellen, "20/20");
    }
}
