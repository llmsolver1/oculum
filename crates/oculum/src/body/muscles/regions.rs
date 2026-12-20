use super::*;
pub(super) const REGIONAL: [(&str, &[(&str, &str)]); 5] = [
    (
        "Head and neck",
        &[
            ("Overview", ""),
            (
                "Facial expression",
                "frontalis|orbicularis|zygomaticus|nasalis|procerus|bucinator|mentalis|anguli|labii|risorius|supercilii|occipitalis|temporoparietalis|septi nasi|nasolabialis",
            ),
            ("Mastication", "masseter|temporalis muscle|pterygoid"),
            (
                "Suprahyoid muscles",
                "geniohyoid|mylohyoid|stylohyoid|digastric",
            ),
            (
                "Infrahyoid muscles",
                "omohyoid|sternohyoid|sternothyroid|thyrohyoid",
            ),
            (
                "Eye",
                "trochlea|rectus muscle|superior oblique|inferior oblique|tarsus|tendinous ring|levator palpebrae",
            ),
            (
                "Neck",
                "longus capitis|longus colli|rectus anterior capitis|rectus lateralis capitis|scalenus|sternocleidomastoid|platysma",
            ),
            (
                "Larynx",
                "arytenoid|ary-epiglottic|cricothyroid|thyro-epiglottic",
            ),
            ("Tongue and pharynx", "glossus|pharynge"),
        ],
    ),
    (
        "Thorax and back",
        &[
            ("Overview", ""),
            (
                "Superficial back",
                "trapezius|latissimus|rhomboid|levator scapulae|serratus posterior",
            ),
            (
                "Erector spinae",
                "longissimus|iliocostalis|spinalis|multifidus|splenius|interspinales|rotatores|intertransversarii",
            ),
            (
                "Thoracic wall",
                "pectoralis|intercostal|serratus anterior|subclavius|transversus thoracis",
            ),
            (
                "Suboccipital muscles",
                "posterior major capitis|posterior minor capitis|obliquus",
            ),
        ],
    ),
    (
        "Abdomen and pelvis",
        &[
            ("Overview", ""),
            (
                "Anterolateral wall",
                "abdominal oblique|abdominis|pyramidalis|linea alba",
            ),
            ("Posterior wall", "quadratus lumborum|iliacus|psoas"),
            ("Diaphragm", "diaphragm"),
            (
                "Pelvic floor",
                "coccygeus|levator ani|anal sphincter|pubo-analis",
            ),
        ],
    ),
    (
        "Upper limb",
        &[
            ("Overview", ""),
            (
                "Rotator cuff",
                "supraspinatus|infraspinatus|subscapularis|teres minor",
            ),
            (
                "Shoulder and girdle",
                "deltoid|pectoralis|teres major|teres minor|spinatus|subscapularis|serratus anterior|trapezius|rhomboid|subclavius|levator scapulae",
            ),
            ("Anterior arm", "biceps brachii|brachialis"),
            ("Posterior arm", "triceps brachii|anconeus"),
            (
                "Anterior forearm",
                "flexor carpi|flexor digitorum superficialis|profundus|pronator|palmaris|flexor pollicis longus",
            ),
            (
                "Posterior forearm",
                "extensor carpi|extensor digitorum|supinator|extensor pollicis|brachioradialis|extensor indicis|abductor pollicis longus|extensor digiti minimi|anconeus",
            ),
            (
                "Palmar interossei and extensor hoods",
                "palmar interosse|dorsal interossei muscles of hand",
            ),
            (
                "Hand",
                "of hand|pollicis brevis|adductor pollicis|opponens pollicis|palmar interosse|wrist",
            ),
        ],
    ),
    (
        "Lower limb",
        &[
            ("Overview", ""),
            (
                "Gluteals",
                "gluteus|piriformis|gemellus|obturator|quadratus femoris|tensor fasciae",
            ),
            (
                "Anterior thigh",
                "rectus femoris|sartorius|vastus|quadriceps|patellar|iliacus|psoas major|articularis genus",
            ),
            (
                "Adductors",
                "adductor magnus|adductor brevis|adductor longus|adductor minimus|gracilis|pectineus|obturator externus",
            ),
            (
                "Hamstrings",
                "biceps femoris|semitendinosus|semimembranosus",
            ),
            (
                "Anterior leg",
                "tibialis anterior|extensor digitorum longus|extensor hallucis longus|fibularis tertius|extensor retinaculum of ankle",
            ),
            (
                "Lateral leg",
                "fibularis longus|fibularis brevis|fibular retinaculum",
            ),
            (
                "Posterior leg",
                "soleus|gastrocnemius|plantaris|tibialis posterior|popliteus|flexor hallucis longus|flexor digitorum longus|calcaneal tendon|flexor retinaculum of ankle",
            ),
            ("Plantar aponeurosis", "plantar aponeurosis"),
            (
                "Foot",
                "plantar aponeurosis|abductor hallucis|abductor digiti minimi of foot|flexor digitorum brevis",
            ),
        ],
    ),
];

pub(super) fn views(name: &str) -> &'static [&'static str] {
    match name {
        "Mastication" => &["Lateral", "Pterygoids"],
        "Eye" => &["Lateral", "Medial"],
        "Neck" | "Anterior arm" | "Anterior forearm" | "Posterior forearm" | "Gluteals"
        | "Adductors" => &["Overview", "Deep plane"],
        "Larynx" => &["Posterior", "Lateral"],
        "Superficial back" => &["Overview", "Under trapezius"],
        "Erector spinae" => &["Overview", "Erectors"],
        "Thoracic wall" => &["Overview", "Intercostals"],
        "Anterolateral wall" => &["Superficial", "Internal", "Transverse"],
        "Diaphragm" => &["Inferior", "Passages"],
        "Pelvic floor" => &["Superior", "Inferior"],
        "Rotator cuff" => &["Posterior", "Anterior"],
        "Shoulder and girdle" => &["Anterior", "Posterior"],
        "Hand" => &["Palm", "Dorsum"],
        "Anterior thigh" => &["Overview", "Quadriceps"],
        "Anterior leg" => &["Anterior", "Ankle"],
        "Lateral leg" => &["Lateral", "Ankle"],
        "Posterior leg" => &["Overview", "Deep plane", "Ankle"],
        "Foot" => &["Sole", "Deep", "Dorsum", "Sheaths"],
        _ => &[],
    }
}

fn muscle(group: usize, index: usize, view: usize, p: &Part) -> bool {
    let (name, filter) = REGIONAL[group].1[index];
    let n = p.name.to_ascii_lowercase();
    let [x, y, _] = center(p);
    if index == 0 {
        // Include muscles that cross the boundary, e.g. iliopsoas and the
        // rotator cuff, without bringing hand meshes into pelvic views.
        return match group {
            0 => {
                y > 1.405 && !n.contains("trapezius")
                    || matches(&n, "hyoid|sternothyroid|sternocleidomastoid")
            }
            1 => REGIONAL[1].1[1..4]
                .iter()
                .any(|(_, terms)| matches(&n, terms)),
            2 => {
                REGIONAL[2].1[1..]
                    .iter()
                    .any(|(_, terms)| matches(&n, terms))
                    && !n.contains("aponeurosis of external")
            }
            3 => (y > 0.58 && y < 1.43 && x.abs() > 0.157) || matches(&n, REGIONAL[3].1[2].1),
            _ => y < 0.92 && x.abs() < 0.16 || matches(&n, "psoas major|gluteus|iliacus"),
        };
    }
    if (group >= 3 || name == "Eye") && !n.starts_with("right ") {
        return false;
    }
    if group == 3 && y < 0.58 {
        return false;
    }
    if n.contains("bursa") || (n.contains("sheath") && name != "Foot") {
        return false;
    }
    let terms = match (name, view) {
        ("Mastication", 1) => "pterygoid",
        ("Erector spinae", 1) => "iliocostalis|longissimus| spinalis",
        ("Thoracic wall", 1) => "intercostal|transversus thoracis",
        ("Anterolateral wall", 1) => "internal abdominal|transversus abdominis|linea alba",
        ("Anterolateral wall", 2) => "transversus abdominis|linea alba",
        ("Anterior arm", 1) => " brachialis|coracobrachialis",
        ("Anterior forearm", 1) => "profundus|pronator quadratus|flexor pollicis longus",
        ("Posterior forearm", 1) => {
            "supinator|extensor pollicis|extensor indicis|abductor pollicis longus"
        }
        ("Anterior thigh", 1) => "rectus femoris|vastus|quadriceps|patellar",
        ("Adductors", 1) => "adductor magnus|adductor minimus|adductor brevis|obturator externus",
        ("Posterior leg", 1) => {
            "tibialis posterior|popliteus|flexor hallucis longus|flexor digitorum longus"
        }
        ("Foot", 1) => {
            "lumbrical muscle of foot|plantar interossei|quadratus plantae|flexor hallucis brevis|adductor hallucis|flexor digiti minimi of foot|opponens digiti minimi muscle of foot"
        }
        ("Foot", 2) => {
            "dorsal interossei muscles of foot|extensor digitorum brevis|extensor hallucis brevis|tendon of extensor digitorum longus"
        }
        ("Foot", 3) => "sheath|pulley",
        _ => filter,
    };
    let exclude = match (name, view) {
        ("Neck", 1) => "platysma|sternocleidomastoid",
        ("Superficial back", 1) => "trapezius|latissimus",
        ("Gluteals", 1) => "gluteus maximus|gluteus medius",
        ("Anterolateral wall", 0) => "aponeurosis of external",
        _ => return matches(&n, terms),
    };
    matches(&n, terms) && !matches(&n, exclude)
}

fn support(p: &Part, group: usize, index: usize) -> bool {
    let name = REGIONAL[group].1[index].0;
    let n = &p.name;
    if !p.detailed() || (index != 0 && (group >= 3 || name == "Eye") && n.starts_with("Left ")) {
        return false;
    }
    if name == "Eye" {
        return matches!(
            n.as_str(),
            "Right sclera"
                | "Right iris"
                | "Right vitreous body"
                | "Right optic nerve (II)"
                | "Frontal bone"
                | "Right maxilla"
                | "Sphenoid bone"
        );
    }
    if name == "Larynx" {
        return n == "Epiglottis";
    }
    if p.layer != 0 {
        return false;
    }
    match name {
        "Suboccipital muscles" => matches(n, "Occipital bone|Atlas (C1)|Axis (C2)"),
        "Pelvic floor" => matches(n, "hip bone|Sacrum|Coccyx"),
        "Posterior wall" => matches(n, "hip bone|Sacrum|Vertebra L|Vertebra T12|femur"),
        "Rotator cuff" => matches(n, "scapula|humerus"),
        "Anterior arm" | "Posterior arm" => matches(n, "scapula|humerus|radius|ulna"),
        "Gluteals" | "Adductors" | "Hamstrings" => matches(
            n,
            "hip bone|Sacrum|Coccyx|femur|patella|tibia|fibula|Vertebra L",
        ),
        _ => match group {
            1 | 2 => !matches!(segment(p), 2 | 3),
            3 if index >= 5 => matches!(segment(p), 1..=3),
            4 if index >= 5 => matches!(segment(p), 4..=6),
            4 => !matches!(segment(p), 1..=3),
            _ => true,
        },
    }
}

pub(super) fn regional(b: &mut Body, group: usize, index: usize, view: usize) {
    let (name, _) = REGIONAL[group].1[index];
    let mut ids: Vec<_> = catalog()
        .parts
        .iter()
        .enumerate()
        .filter_map(|(id, p)| {
            (p.detailed() && p.layer == 1 && muscle(group, index, view, p)).then_some(id)
        })
        .collect();
    if ids.is_empty() {
        return;
    }
    let same = b.muscle.preset == Some((group, index));
    let labels = !same || b.muscle.labels;
    let opacity = b.bone_opacity;
    reset(b);
    b.region = [1, 3, 4, 6, 7][group];
    b.focus(&ids);
    b.muscle.scene = Some(if index == 0 { REGIONAL[group].0 } else { name });
    b.muscle.preset = Some((group, index));
    b.muscle.view = view;
    b.muscle.labels = labels;
    let option = views(name).get(view).copied().unwrap_or("");
    let rear = std::f32::consts::PI;
    b.angles = match (name, option) {
        ("Eye", "Medial") => [1.13, 0.28],
        ("Eye", _) => [-1.12, 0.28],
        ("Suprahyoid muscles", _) => [-1.27, -0.5],
        ("Mastication", "Pterygoids") => [1.36, -0.32],
        ("Mastication" | "Tongue and pharynx" | "Lateral leg", _) | ("Larynx", "Lateral") => {
            [-1.48, 0.06]
        }
        ("Facial expression" | "Neck" | "Anterior thigh", _) => [-0.48, 0.06],
        ("Diaphragm", "Passages") => [0., 1.4],
        ("Pelvic floor", "Superior") | ("Foot", "Dorsum") => [0., 1.48],
        ("Diaphragm" | "Pelvic floor" | "Plantar aponeurosis" | "Foot", _) => [0., -1.52],
        ("Adductors", _) => [1.36, 0.],
        ("Gluteals" | "Erector spinae" | "Posterior forearm" | "Posterior leg", _) => [-2.65, 0.08],
        (_, "Posterior" | "Dorsum")
        | ("Posterior arm" | "Superficial back" | "Suboccipital muscles" | "Hamstrings", _) => {
            [rear, 0.]
        }
        _ => [0.; 2],
    };
    // Keep a stable crop when peeling layers off the same region.
    if option == "Ankle" {
        b.pivot = [-0.09, 0.085, 0.01];
        b.half = 0.135;
    } else if name == "Foot" || name == "Plantar aponeurosis" {
        b.pivot = [-0.095, 0.032, 0.038];
        b.half = 0.155;
    } else if name == "Hand" {
        b.pivot = [-0.273, 0.765, 0.03];
        b.half = 0.135;
    } else if name == "Eye" {
        b.pivot = [-0.031, 1.595, 0.052];
        b.half = 0.038;
    } else if index == 0 {
        (b.pivot[1], b.half) = [
            (1.53, 0.263),
            (1.21, 0.435),
            (1.012, 0.345),
            (1.05, 0.54),
            (0.52, 0.68),
        ][group];
    } else if view != 0 {
        // The superficial muscles can be substantially longer than deep ones.
        let all: Vec<_> = catalog()
            .parts
            .iter()
            .enumerate()
            .filter_map(|(id, p)| {
                (p.detailed() && p.layer == 1 && muscle(group, index, 0, p)).then_some(id)
            })
            .collect();
        b.focus(&all);
    }
    b.bone_opacity = if same {
        opacity
    } else {
        match name {
            "Eye" => 0.1,
            "Tongue and pharynx" | "Diaphragm" | "Pelvic floor" => 0.2,
            "Overview" if group == 3 => 0.3,
            _ => 1.,
        }
    };
    if name == "Plantar aponeurosis" {
        b.selected = Some(ids[0]);
        b.phone = phone::Sheet::Detail;
    }
    for (id, p) in catalog().parts.iter().enumerate() {
        if (0..3)
            .all(|k| p.bounds[1][k] >= b.pivot[k] - b.half && p.bounds[0][k] <= b.pivot[k] + b.half)
            && support(p, group, index)
        {
            ids.push(id);
        }
    }
    b.tree.original = ids.clone();
    b.only = Some(ids);
}
