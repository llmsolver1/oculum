use super::*;

// Each target is a substring of the corresponding catalog name. Keep the
// selected structure tied to the mesh (including side and head), not the text.
pub(super) fn targets(name: &str, view: usize) -> &'static str {
    match (name, view) {
        ("Facial expression", _) => {
            "frontalis|orbicularis oculi|zygomaticus major|orbicularis oris"
        }
        ("Mastication", 0) => "temporalis muscle|superficial part of masseter",
        ("Mastication", _) => "medial pterygoid|lateral pterygoid",
        ("Suprahyoid muscles", _) => {
            "mylohyoid|stylohyoid|anterior belly of digastric|posterior belly of digastric"
        }
        ("Infrahyoid muscles", _) => "omohyoid|sternohyoid|thyrohyoid",
        ("Eye", 0) => "lateral rectus|superior rectus|levator palpebrae superioris",
        ("Eye", _) => "medial rectus|superior oblique muscle|optic nerve (II)",
        ("Larynx", _) => "posterior crico-arytenoid|Transverse arytenoid|lateral crico-arytenoid",
        ("Tongue and pharynx", _) => {
            "genioglossus|hyoglossus|superior pharyngeal constrictor|inferior pharyngeal constrictor"
        }
        ("Suboccipital muscles", _) => {
            "rectus posterior major capitis|rectus posterior minor capitis|obliquus superior capitis|obliquus inferior capitis"
        }
        ("Anterolateral wall", _) => {
            "external abdominal oblique|internal abdominal oblique|transversus abdominis|rectus abdominis|Linea alba"
        }
        ("Posterior wall", _) => "Vertebra T12|psoas major|quadratus lumborum|iliacus",
        ("Rotator cuff", 0) => "supraspinatus|infraspinatus|teres minor",
        ("Rotator cuff", _) => "subscapularis|supraspinatus",
        ("Anterior arm", _) => {
            "long head of biceps brachii|short head of biceps brachii|brachialis|coracobrachialis"
        }
        ("Posterior arm", _) => {
            "long head of triceps brachii|lateral head of triceps brachii|anconeus"
        }
        ("Hamstrings", _) => "semitendinosus|semimembranosus|long head of biceps femoris",
        ("Anterior leg", _) => {
            "tibialis anterior|extensor digitorum longus|extensor hallucis longus"
        }
        ("Lateral leg", _) => "fibularis brevis|fibularis longus|superior fibular retinaculum",
        ("Foot", 0) => "plantar aponeurosis|abductor hallucis|abductor digiti minimi",
        ("Foot", 1) => "quadratus plantae|adductor hallucis|plantar interossei",
        ("Foot", 2) => "extensor digitorum brevis|extensor hallucis brevis",
        ("Foot", _) => "plantar digital flexor sheath of hallux|tendon sheath of tibialis anterior",
        _ => "",
    }
}

// Anchor on visible pixels near the projected mesh centre. A bounds centre
// alone can fall on a different structure or in empty space between tendons.
fn anchor(b: &Body, id: usize, w: f32, h: f32) -> Option<(f32, f32)> {
    let [x, y, z] = center(&catalog().parts[id]);
    let (x, y, z) = (x - b.pivot[0], y - b.pivot[1], z - b.pivot[2]);
    let (sy, cy) = b.angles[0].sin_cos();
    let (sp, cp) = b.angles[1].sin_cos();
    let scale = h * 0.5 / b.half;
    let px = w * 0.5 * (1. + b.pan[0]) + scale * (x * cy - z * sy);
    let py = h * 0.5 * (1. - b.pan[1]) - scale * (y * cp - (x * sy + z * cy) * sp);
    for r in 0..=32 {
        for i in 0..(r * 4).max(1) {
            let (s, c) = (std::f32::consts::TAU * i as f32 / (r * 4).max(1) as f32).sin_cos();
            let x = px + c * r as f32 * 6.;
            let y = py + s * r as f32 * 6.;
            if y > 130. && y < h - 80. && b.hit(x, y, w, h) == Some(id) {
                return Some((x, y));
            }
        }
    }
    None
}

pub(in crate::body) fn labels(b: &Body, w: f32, h: f32) -> El {
    let Some((g, i)) = b.muscle.preset else {
        return el();
    };
    if !b.muscle.labels
        || b.dragging
        || b.flight.is_some()
        || b.plane != 0
        || b.selected.is_some()
        || b.resources
        || b.listing
        || b.ids.is_empty()
    {
        return el();
    }
    let targets = targets(REGIONAL[g].1[i].0, b.muscle.view);
    if targets.is_empty() {
        return el();
    }
    let mut layer = el().absolute(0., 0.).size(w, h);
    let mut lines = rune::Shape::new();
    let mut next = [138.; 2];
    let mut marks = Vec::new();
    for target in targets.split('|') {
        for &id in b.only.iter().flatten() {
            let n = &catalog().parts[id].name;
            if n.contains(target)
                && !n.contains("trochlea")
                && !(target == "brachialis" && n.contains("coracobrachialis"))
            {
                if let Some((x, y)) = anchor(b, id, w, h) {
                    marks.push((x, y, target, id));
                    break;
                }
            }
        }
    }
    marks.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (x, y, target, id) in marks {
        let right = x > w * 0.5;
        let left = if b.left { 310. } else { 30. };
        let end = if right { w - 190. } else { left + 160. };
        let ty = y.max(next[right as usize]);
        if ty > h - 65. || (end - x).abs() < 32. {
            continue;
        }
        next[right as usize] = ty + 44.;
        lines = lines
            .line([x, y], [end, ty], 1., rune::LineCap::Round, PANEL_TEXT)
            .rounded_rect([x - 3., y - 3., 6., 6.], 3., GOLD);
        layer = layer.child(
            el().absolute(if right { end } else { left }, ty - 16.)
                .w(160.)
                .padding(7.)
                .radius(8.)
                .fill(PANEL)
                .hover_fill(CARD_HI)
                .role("button")
                .label(target)
                .focusable(true)
                .child(txt(target, 10.6, 550., TEXT).w_full().wrap())
                .on_press(move |s: &mut AppState| s.body.selected = Some(id)),
        );
    }
    layer.child(rune::canvas(lines).absolute(0., 0.).size(w, h))
}
