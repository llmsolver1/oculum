//! Material presets by key. Colours are linear; for metals `albedo` is the reflectance at normal
//! incidence. Lengths are in millimetres.
use crate::format::{Material, Surface};

type Rgb = [f32; 3];

fn base(key: &str, surface: Surface, albedo: Rgb, accent: Rgb, roughness: f32) -> Material {
    Material {
        key: key.into(),
        surface,
        albedo,
        accent,
        roughness,
        metal: 0.,
        wet: 0.,
        scatter: [0.; 3],
        relief: 0.,
        feature: 1.,
    }
}
fn metal(key: &str, surface: Surface, reflectance: Rgb, roughness: f32) -> Material {
    Material { metal: 1., relief: 0.002, feature: 0.12, ..base(key, surface, reflectance, reflectance, roughness) }
}
fn tissue(key: &str, surface: Surface, colours: [Rgb; 2], surface_look: [f32; 2], scatter: Rgb, detail: [f32; 2]) -> Material {
    let ([roughness, wet], [relief, feature]) = (surface_look, detail);
    Material { wet, scatter, relief, feature, ..base(key, surface, colours[0], colours[1], roughness) }
}

/// Every preset, in a fixed order.
pub fn all() -> Vec<Material> {
    use Surface::*;
    vec![
        tissue("skin", Skin, [[0.57, 0.345, 0.255], [0.48, 0.14, 0.11]], [0.44, 0.10], [2.8, 1.0, 0.55], [0.10, 0.8]),
        tissue("fat", Fat, [[0.80, 0.555, 0.19], [0.80, 0.64, 0.40]], [0.34, 0.9], [2.6, 1.5, 0.45], [0.60, 3.6]),
        tissue("muscle", Muscle, [[0.290, 0.050, 0.040], [0.62, 0.36, 0.30]], [0.40, 0.72], [1.5, 0.42, 0.30], [0.20, 1.7]),
        tissue("tendon", Tendon, [[0.60, 0.592, 0.565], [0.42, 0.27, 0.215]], [0.33, 0.55], [1.7, 1.3, 0.95], [0.060, 0.42]),
        tissue("ligament", Tendon, [[0.64, 0.575, 0.46], [0.45, 0.26, 0.18]], [0.40, 0.55], [1.5, 1.0, 0.6], [0.05, 0.55]),
        tissue("capsule", Membrane, [[0.66, 0.42, 0.34], [0.48, 0.075, 0.055]], [0.36, 0.7], [2.0, 0.8, 0.55], [0.10, 2.6]),
        tissue("periosteum", Membrane, [[0.70, 0.54, 0.41], [0.50, 0.14, 0.10]], [0.42, 0.5], [1.4, 0.7, 0.45], [0.06, 2.0]),
        tissue("cortical-bone", CorticalBone, [[0.76, 0.66, 0.49], [0.42, 0.20, 0.12]], [0.48, 0.3], [1.1, 0.75, 0.45], [0.04, 1.1]),
        tissue("cancellous-bone", CancellousBone, [[0.76, 0.62, 0.43], [0.150, 0.014, 0.012]], [0.46, 0.45], [0.9, 0.45, 0.25], [0.5, 2.1]),
        tissue("cartilage", Cartilage, [[0.57, 0.61, 0.635], [0.68, 0.54, 0.35]], [0.17, 0.8], [2.0, 1.9, 1.75], [0.05, 0.5]),
        tissue("meniscus", Meniscus, [[0.74, 0.65, 0.51], [0.58, 0.40, 0.29]], [0.32, 0.65], [1.9, 1.3, 0.8], [0.03, 0.5]),
        tissue("artery", Vessel, [[0.42, 0.050, 0.038], [0.60, 0.24, 0.19]], [0.30, 0.7], [1.8, 0.45, 0.30], [0.02, 0.6]),
        tissue("vein", Vessel, [[0.165, 0.085, 0.155], [0.32, 0.20, 0.27]], [0.30, 0.7], [1.0, 0.7, 0.9], [0.02, 0.6]),
        tissue("nerve", Nerve, [[0.80, 0.70, 0.43], [0.62, 0.45, 0.24]], [0.36, 0.55], [1.7, 1.2, 0.6], [0.03, 0.4]),
        tissue("blood-venous", Blood, [[0.105, 0.0045, 0.0095], [0.40, 0.030, 0.045]], [0.17, 1.], [0.8, 0.14, 0.12], [2.3, 9.]),
        tissue("blood-arterial", Blood, [[0.38, 0.0095, 0.0095], [0.82, 0.075, 0.050]], [0.17, 1.], [1.0, 0.16, 0.12], [2.3, 9.]),
        tissue("myocardium", HeartMuscle, [[0.290, 0.094, 0.108], [0.56, 0.33, 0.34]], [0.44, 0.55], [1.3, 0.55, 0.50], [0.060, 0.62]),
        tissue("endocardium", Membrane, [[0.35, 0.105, 0.108], [0.34, 0.045, 0.045]], [0.30, 0.85], [1.6, 0.6, 0.5], [0.22, 4.]),
        tissue("epicardium", Membrane, [[0.225, 0.052, 0.050], [0.20, 0.020, 0.035]], [0.30, 0.85], [1.4, 0.45, 0.38], [0.09, 3.2]),
        tissue("epicardial-fat", Fat, [[0.82, 0.60, 0.27], [0.80, 0.66, 0.42]], [0.34, 0.85], [2.6, 1.6, 0.6], [0.42, 2.6]),
        tissue("valve-leaflet", Leaflet, [[0.69, 0.615, 0.505], [0.36, 0.135, 0.105]], [0.32, 0.8], [3.2, 2.3, 1.6], [0.030, 0.32]),
        tissue("chorda", Tendon, [[0.70, 0.66, 0.595], [0.56, 0.42, 0.34]], [0.27, 0.7], [1.6, 1.4, 1.1], [0.015, 0.30]),
        tissue("aorta-wall", Vessel, [[0.64, 0.405, 0.385], [0.72, 0.52, 0.485]], [0.42, 0.34], [2.8, 1.2, 0.95], [0.005, 0.7]),
        Material {
            wet: 1.,
            relief: 0.5,
            feature: 5.,
            ..base("clear-fluid", Fluid, [0.05, 0.33, 0.48], [0.09, 0.60, 0.95], 0.12)
        },
        metal("cobalt-chrome", PolishedMetal, [0.66, 0.655, 0.645], 0.075),
        metal("titanium", BrushedMetal, [0.53, 0.495, 0.45], 0.36),
        Material { scatter: [2.6, 2.6, 2.6], ..base("polyethylene", Polymer, [0.84, 0.85, 0.83], [0.78, 0.80, 0.80], 0.30) },
        Material {
            relief: 0.12,
            feature: 1.3,
            scatter: [0.5, 0.5, 0.45],
            ..base("cement", Cement, [0.70, 0.68, 0.61], [0.45, 0.43, 0.38], 0.72)
        },
        metal("instrument-steel", BrushedMetal, [0.60, 0.59, 0.575], 0.27),
        base("instrument-black", Plain, [0.018, 0.019, 0.021], [0.03, 0.03, 0.03], 0.42),
        metal("saw-blade", BrushedMetal, [0.66, 0.65, 0.63], 0.19),
        Material { relief: 0.08, feature: 0.5, ..base("drape", Cloth, [0.028, 0.185, 0.235], [0.012, 0.09, 0.12], 0.88) },
        Material { relief: 0.12, feature: 0.8, ..base("tourniquet", Cloth, [0.022, 0.036, 0.075], [0.010, 0.016, 0.035], 0.8) },
        Material { scatter: [0.3, 0.6, 1.0], ..base("glove-blue", Plain, [0.055, 0.20, 0.50], [0.04, 0.15, 0.40], 0.40) },
        base("overlay-green", Overlay, [0.10, 0.85, 0.36], [0.10, 0.85, 0.36], 1.),
        base("overlay-blue", Overlay, [0.08, 0.52, 1.0], [0.08, 0.52, 1.0], 1.),
        base("overlay-amber", Overlay, [1.0, 0.50, 0.06], [1.0, 0.50, 0.06], 1.),
        metal("staple", BrushedMetal, [0.62, 0.61, 0.60], 0.20),
    ]
}

/// The preset called `key`.
pub fn material(key: &str) -> Option<Material> {
    all().into_iter().find(|m| m.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_are_plausible_and_unique() {
        let all = all();
        for (i, m) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|o| o.key != m.key), "{} twice", m.key);
            assert!(m.albedo.iter().chain(&m.accent).all(|c| (0. ..=1.).contains(c)), "{}", m.key);
            assert!((0.04..=1.).contains(&m.roughness) && m.feature > 0., "{}", m.key);
            // Nothing natural reflects more than about 90% of light diffusely.
            assert!(m.metal == 1. || m.surface == Surface::Overlay || m.albedo.iter().all(|&c| c < 0.9), "{}", m.key);
        }
        for key in "skin fat muscle tendon ligament capsule periosteum cortical-bone cancellous-bone cartilage \
            meniscus artery vein nerve cobalt-chrome titanium polyethylene cement instrument-steel instrument-black \
            saw-blade drape tourniquet glove-blue overlay-green overlay-blue overlay-amber staple \
            blood-venous blood-arterial myocardium endocardium epicardium epicardial-fat valve-leaflet chorda aorta-wall clear-fluid"
            .split_whitespace()
        {
            assert!(material(key).is_some(), "{key}");
        }
    }
}
