use super::*;
use std::time::Duration;
const SPEEDS: [(f32, &str); 4] = [(1., "1×"), (0.5, "0.5×"), (0.25, "0.25×"), (0.1, "0.1×")];
const GAIT: &str = "gluteus maximus|gluteus medius|vastus|rectus femoris|biceps femoris|semitendinosus|semimembranosus|soleus|gastrocnemius|tibialis anterior|iliacus|psoas major";
const PRESS: &str = "pectoralis major|triceps brachii|clavicular part of deltoid|serratus anterior";
pub(super) const GROUPS: [&str; 8] = [
    "Locomotion",
    "Strength training",
    "Shoulder",
    "Elbow",
    "Wrist",
    "Hip",
    "Knee",
    "Ankle",
];
// Display ranges are teaching examples, not clinical targets. The ID is shared
// with the procedural joint hierarchy in body/model.wgsl.
pub(super) const MOTIONS: [(usize, &str, f32, &str); 35] = [
    (0, "Walking", 0., GAIT),
    (0, "Running", 0., GAIT),
    (
        0,
        "Vertical jump",
        0.,
        "gluteus maximus|rectus femoris|vastus|biceps femoris|semitendinosus|semimembranosus|gastrocnemius|soleus",
    ),
    (
        1,
        "Squat",
        0.,
        "gluteus maximus|rectus femoris|vastus|biceps femoris|semitendinosus|semimembranosus|gastrocnemius|soleus|gluteus medius",
    ),
    (1, "Push-ups", 0., PRESS),
    (1, "Dips", 0., PRESS),
    (
        2,
        "Abduction",
        180.,
        "acromial part of deltoid|supraspinatus|trapezius|serratus anterior",
    ),
    (
        2,
        "Adduction",
        30.,
        "pectoralis major|latissimus dorsi|teres major",
    ),
    (
        2,
        "Flexion",
        180.,
        "clavicular part of deltoid|coracobrachialis|pectoralis major",
    ),
    (
        2,
        "Extension",
        50.,
        "latissimus dorsi|teres major|scapular spinal part of deltoid",
    ),
    (2, "Lateral rotation", 80., "infraspinatus|teres minor"),
    (
        2,
        "Medial rotation",
        95.,
        "subscapularis|teres major|pectoralis major",
    ),
    (
        3,
        "Flexion",
        140.,
        " brachialis|biceps brachii|brachioradialis",
    ),
    (3, "Extension", 130., "triceps brachii|anconeus"),
    (3, "Pronation", 85., "pronator"),
    (3, "Supination", 90., "supinator|biceps brachii"),
    (
        3,
        "Dumbbell curl",
        130.,
        "biceps brachii| brachialis|brachioradialis",
    ),
    (
        4,
        "Palmar flexion",
        80.,
        "flexor carpi radialis|flexor carpi ulnaris|palmaris longus",
    ),
    (4, "Dorsal extension", 70., "extensor carpi"),
    (4, "Radial deviation", 20., "carpi radialis"),
    (4, "Ulnar deviation", 35., "carpi ulnaris"),
    (
        5,
        "Flexion",
        120.,
        "iliacus|psoas major|rectus femoris|sartorius",
    ),
    (
        5,
        "Extension",
        20.,
        "gluteus maximus|semitendinosus|semimembranosus|long head of biceps femoris",
    ),
    (
        5,
        "Abduction",
        45.,
        "gluteus medius|gluteus minimus|tensor fasciae",
    ),
    (
        5,
        "Adduction",
        30.,
        "adductor magnus|adductor brevis|adductor longus|gracilis",
    ),
    (
        5,
        "Lateral rotation",
        45.,
        "piriformis|gemellus|obturator|quadratus femoris",
    ),
    (5, "Medial rotation", 35., "gluteus minimus|tensor fasciae"),
    (
        6,
        "Flexion",
        130.,
        "biceps femoris|semitendinosus|semimembranosus|gastrocnemius",
    ),
    (6, "Extension", 130., "vastus|rectus femoris"),
    (6, "Lateral rotation", 40., "biceps femoris"),
    (
        6,
        "Medial rotation",
        30.,
        "popliteus|semitendinosus|semimembranosus",
    ),
    (
        7,
        "Dorsiflexion",
        20.,
        "tibialis anterior|extensor hallucis longus|extensor digitorum longus|fibularis tertius",
    ),
    (7, "Plantar flexion", 50., "soleus|gastrocnemius"),
    (7, "Inversion", 30., "tibialis anterior|tibialis posterior"),
    (7, "Eversion", 15., "fibularis longus|fibularis brevis"),
];
fn antagonist(i: usize) -> &'static str {
    match i {
        12 | 16 => "triceps brachii",
        13 => "biceps brachii",
        14 => "supinator",
        15 => "pronator quadratus",
        17 => "extensor carpi radialis longus",
        18 => "flexor carpi radialis",
        19 => "flexor carpi ulnaris",
        20 => "flexor carpi radialis",
        21 => "gluteus maximus",
        22 => "iliacus",
        23 => "adductor longus",
        24 => "gluteus medius",
        25 => "tensor fasciae",
        26 => "piriformis",
        27 => "rectus femoris",
        28 | 30 => "biceps femoris",
        29 => "semitendinosus",
        31 => "soleus",
        32 => "tibialis anterior",
        33 => "fibularis longus",
        34 => "tibialis posterior",
        _ => "",
    }
}

fn plane(i: usize) -> &'static str {
    match i {
        6 | 7 | 19 | 20 | 23 | 24 => "Frontal plane · front-to-back axis",
        10 | 11 | 25 | 26 | 29 | 30 => "Transverse plane · longitudinal axis",
        14 | 15 => "Rotation around the long axis of the forearm",
        33 | 34 => "Mainly frontal plane · oblique subtalar axis",
        _ => "Sagittal plane · side-to-side axis",
    }
}
fn action(i: usize) -> &'static str {
    match i {
        6 => {
            "The deltoid and supraspinatus lift the arm away from the trunk. Trapezius and serratus anterior turn the scapula upward."
        }
        7 => {
            "Pectoralis major, latissimus dorsi and teres major draw the arm back toward the trunk."
        }
        8 => {
            "The front of the deltoid and the clavicular head of pectoralis major raise the arm forward."
        }
        9 => {
            "Latissimus dorsi, teres major and the back of the deltoid draw the arm behind the trunk."
        }
        10 => {
            "Infraspinatus and teres minor turn the humerus outward. Watch the forearm swing away from the trunk."
        }
        11 => "Subscapularis, teres major and pectoralis major turn the humerus inward.",
        12 | 16 => {
            "Brachialis bends the elbow. Biceps brachii assists especially with the palm up, and brachioradialis helps with the thumb up."
        }
        13 => "Triceps brachii pulls on the olecranon to straighten the elbow. Anconeus assists.",
        14 => {
            "Pronator teres and pronator quadratus turn the palm down as the radius crosses the ulna."
        }
        15 => {
            "Supinator and biceps brachii turn the palm up, bringing the forearm bones toward parallel."
        }
        17 => {
            "The radial and ulnar wrist flexors bend the palm toward the forearm. Their side pulls balance one another."
        }
        18 => "The wrist extensors bring the back of the hand toward the forearm.",
        19 => {
            "The radial wrist flexor and extensors work together to draw the hand toward the thumb side."
        }
        20 => "Flexor and extensor carpi ulnaris draw the hand toward the little finger.",
        21 => {
            "Iliacus and psoas major lift the thigh toward the trunk. Rectus femoris and sartorius assist."
        }
        22 => "Gluteus maximus and the hamstrings draw the thigh behind the pelvis.",
        23 => {
            "Gluteus medius and minimus move the thigh away from the midline. They also steady the pelvis during single-leg stance."
        }
        24 => "The adductors draw the thigh toward the midline. Gracilis also crosses the knee.",
        25 => "The deep lateral rotators turn the thigh outward in this hip position.",
        26 => {
            "The anterior fibres of gluteus minimus and tensor fasciae latae turn the thigh inward."
        }
        27 => {
            "The hamstrings bend the knee. Gastrocnemius assists because it crosses the back of the knee."
        }
        28 => {
            "The quadriceps straighten the knee by pulling through the patella and patellar tendon."
        }
        29 => {
            "Biceps femoris pulls on the fibular head, turning the lower leg outward with the knee bent."
        }
        30 => "Popliteus and the medial hamstrings turn the lower leg inward with the knee bent.",
        31 => {
            "The muscles in front of the shin lift the forefoot toward the leg, helping the toes clear the ground."
        }
        32 => {
            "Gastrocnemius and soleus pull through the calcaneal tendon to point the foot downward."
        }
        33 => "Tibialis anterior and posterior turn the sole toward the midline.",
        _ => {
            "Fibularis longus and brevis pull from the outside of the leg to turn the sole outward."
        }
    }
}
pub(super) fn phases(i: usize) -> &'static [(f32, &'static str, &'static str)] {
    match i {
        0 => &[
            (
                0.,
                "Initial contact",
                "The right heel meets the ground. Tibialis anterior holds the forefoot up.",
            ),
            (
                0.03,
                "Loading response",
                "The quadriceps control knee flexion as weight shifts to the right leg.",
            ),
            (
                0.1,
                "Midstance",
                "Gluteus medius steadies the pelvis over the supporting leg.",
            ),
            (
                0.3,
                "Terminal stance",
                "The calf muscles control the forward movement of the shin.",
            ),
            (
                0.5,
                "Pre-swing",
                "The heel rises and the calf helps push the foot off the ground.",
            ),
            (
                0.6,
                "Initial swing",
                "The hip and knee flex to clear the foot.",
            ),
            (
                0.73,
                "Mid-swing",
                "Tibialis anterior keeps the toes clear as the knee straightens.",
            ),
            (
                0.87,
                "Terminal swing",
                "The hamstrings slow knee extension before the next contact.",
            ),
        ],
        1 => &[
            (
                0.,
                "Shock absorption",
                "The gluteals, quadriceps and calf control loading on contact.",
            ),
            (
                0.16,
                "Propulsion",
                "The quadriceps and calf help drive the body forward.",
            ),
            (
                0.36,
                "First flight phase",
                "Iliopsoas starts bringing the thigh forward after toe-off.",
            ),
            (
                0.50,
                "Leg recovery",
                "The hip flexes and tibialis anterior lifts the forefoot.",
            ),
            (
                0.86,
                "Second flight phase",
                "The hamstrings slow the leg before the next contact.",
            ),
        ],
        2 => &[
            (
                0.,
                "Countermovement",
                "Hip and knee extensors control the downward movement.",
            ),
            (
                0.24,
                "Take-off",
                "Hip, knee and ankle extensors accelerate the body upward.",
            ),
            (
                0.38,
                "Flight",
                "The feet clear the ground. There is no ground push in flight.",
            ),
            (
                0.62,
                "Landing",
                "Hip, knee and ankle muscles absorb the landing.",
            ),
            (
                0.73,
                "Recovery",
                "The gluteals and quadriceps return the body to standing.",
            ),
        ],
        3 => &[
            (
                0.,
                "Descent",
                "The extensors lengthen under load to control the descent.",
            ),
            (
                0.42,
                "Bottom position",
                "The calf controls shin position as hip and knee motion reverses.",
            ),
            (
                0.58,
                "Ascent",
                "The gluteus maximus and quadriceps straighten the hips and knees.",
            ),
        ],
        4 => &[
            (
                0.,
                "Hand support",
                "Triceps holds the elbows straight. Serratus steadies the shoulder blades.",
            ),
            (
                0.08,
                "Descent",
                "Pectoralis major and triceps control the descent.",
            ),
            (
                0.45,
                "Bottom position",
                "Pectoralis major and anterior deltoid control the shoulder at the bottom.",
            ),
            (
                0.55,
                "Pressing up",
                "The chest and anterior deltoid assist as triceps straightens the elbows.",
            ),
            (
                0.88,
                "End of the press",
                "Triceps finishes elbow extension and serratus draws the shoulder blades forward.",
            ),
        ],
        5 => &[
            (
                0.,
                "Bar support",
                "Triceps holds the elbows straight while serratus steadies the shoulder blades.",
            ),
            (
                0.09,
                "Descent",
                "The chest, anterior deltoid and triceps control the descent.",
            ),
            (
                0.45,
                "Bottom position",
                "Pectoralis major and anterior deltoid help reverse shoulder extension.",
            ),
            (
                0.55,
                "Ascent",
                "The chest and anterior deltoid assist as triceps extends the elbows.",
            ),
        ],
        _ => &[
            (0., "Prime movers", ""),
            (
                0.5,
                "Axis of motion",
                "Compare the moving segment with the bone above the joint. Rotate the model to view the movement along the axis.",
            ),
            (
                1.,
                "End of range",
                "Scrub back toward the start to compare the two positions. The angle describes this example, not a limit for every joint.",
            ),
        ],
    }
}

fn phase_at(i: usize, progress: f32) -> usize {
    phases(i)
        .partition_point(|step| step.0 <= progress)
        .saturating_sub(1)
}

// Teaching emphasis, not an EMG estimate. Stabilizers can contribute even
// when they aren't the focus of the current phase.
fn focus(i: usize, phase: usize) -> &'static str {
    match (i, phase) {
        (0, 0) | (1, 4) => {
            "gluteus maximus|biceps femoris|semitendinosus|semimembranosus|tibialis anterior"
        }
        (0, 1) => "gluteus maximus|gluteus medius|vastus|rectus femoris|tibialis anterior",
        (0, 2) => "gluteus medius|soleus|gastrocnemius",
        (0, 3) => "soleus|gastrocnemius",
        (0, 4) => "soleus|gastrocnemius|iliacus|psoas major",
        (0, 5) | (1, 3) => "iliacus|psoas major|tibialis anterior",
        (0, 6) => "tibialis anterior",
        (0, 7) => "biceps femoris|semitendinosus|semimembranosus|tibialis anterior",
        (1, 0) => "gluteus maximus|gluteus medius|vastus|rectus femoris|soleus|gastrocnemius",
        (1, 1) => "vastus|rectus femoris|soleus|gastrocnemius",
        (1, 2) => "iliacus|psoas major",
        (2, 2) => "",
        (2, 1 | 3) | (3, 1) => "gluteus maximus|rectus femoris|vastus|soleus|gastrocnemius",
        (2 | 3, _) => "gluteus maximus|rectus femoris|vastus",
        (4 | 5, 0) | (4, 4) => "triceps brachii|serratus anterior",
        (4, 1) => "pectoralis major|triceps brachii",
        (4 | 5, 2) => "pectoralis major|clavicular part of deltoid",
        (4 | 5, _) => "pectoralis major|triceps brachii|clavicular part of deltoid",
        _ => MOTIONS[i].3,
    }
}

impl Explorer {
    // Extension starts flexed. The shader takes elapsed excursion, while the
    // scrubber and assistive technology report the remaining flexion angle.
    fn scrub_value(&self) -> f32 {
        let Some(i) = self.motion else {
            return 0.;
        };
        let value = if matches!(i, 13 | 28) {
            1. - self.progress
        } else {
            self.progress
        };
        value * if i < 6 { 100. } else { MOTIONS[i].2 }
    }
    fn scrub(&mut self, value: f32) {
        let Some(i) = self.motion else {
            return;
        };
        let fraction = value / if i < 6 { 100. } else { MOTIONS[i].2 };
        self.seek(if matches!(i, 13 | 28) {
            1. - fraction
        } else {
            fraction
        });
    }
    fn seek(&mut self, progress: f32) {
        self.playing = false;
        self.progress = progress;
        self.reverse = progress >= 1.;
    }
    pub fn focus_phases(&self) -> [usize; 2] {
        let Some(i) = self.motion else { return [0; 2] };
        let right = phase_at(i, self.progress);
        let left = if i < 2 {
            phase_at(i, (self.progress + 0.5).fract())
        } else {
            right
        };
        [right, left]
    }
    pub fn is_prime(&self, p: &Part) -> bool {
        let Some(i) = self.motion else {
            return false;
        };
        if p.layer != 1 {
            return false;
        }
        let phase = self.focus_phases()[usize::from(p.name.starts_with("Left "))];
        let terms = focus(i, phase);
        !terms.is_empty() && matches(&p.name, terms)
    }
    pub fn uniform(&self) -> [f32; 4] {
        let Some(i) = self.motion else { return [0.; 4] };
        let angle = MOTIONS[i].2 * self.progress;
        // The shader uses sin(phase) * side for stride. The right side
        // (-X) is forward at 3π/2, not at phase zero.
        let phase = if i < 2 {
            (self.progress + 0.75).fract()
        } else {
            self.progress
        };
        [(i + 1) as f32, phase, angle.to_radians(), 0.]
    }
    pub fn advance(&mut self, t: f64, tx: &mut Tx) -> bool {
        let dt = (t - self.last).clamp(0., 0.12) as f32;
        self.last = t;
        if !self.playing {
            return false;
        }
        tx.wake_after(Duration::from_millis(32));
        let duration = match self.motion {
            Some(0) => 1.2,
            Some(1) => 0.8,
            Some(2) => 2.,
            _ => 4.,
        };
        let delta = dt * SPEEDS[self.speed].0 / duration;
        if self.motion.is_some_and(|i| i < 6) {
            self.progress = (self.progress + delta).fract();
        } else {
            let t = if self.reverse {
                2. - self.progress
            } else {
                self.progress
            };
            let t = (t + delta) % 2.;
            self.reverse = t >= 1.;
            self.progress = 1. - (1. - t).abs();
        }
        true
    }
}
pub(super) fn movement(b: &mut Body, i: usize) {
    let same_group = b
        .muscle
        .motion
        .is_some_and(|j| MOTIONS[j].0 == MOTIONS[i].0);
    // Walking/running default to a right-side cycle; the jump and strength
    // exercises are bilateral. Preserve the user's choice within each set.
    let both = match b.muscle.motion {
        Some(j) if same_group && (j < 2) == (i < 2) => b.muscle.both,
        _ => (2..=5).contains(&i),
    };
    let speed = b.muscle.speed;
    reset(b);
    b.muscle.motion = Some(i);
    b.muscle.last = b.last_frame;
    b.muscle.speed = if same_group {
        speed
    } else if i < 2 {
        3
    } else {
        0
    };
    b.muscle.both = both;
    b.phone = phone::Sheet::Movement;
    b.muscle.playing = true;
    b.region = match MOTIONS[i].0 {
        2..=4 => 6,
        5.. => 7,
        _ => 0,
    };
    load_parts(b, i);
    reframe(b, i);
}
fn load_parts(b: &mut Body, i: usize) {
    let (group, _, _, terms) = MOTIONS[i];
    let mut ids = Vec::new();
    for (id, p) in catalog().parts.iter().enumerate() {
        if !p.detailed() || p.layer > 1 {
            continue;
        }
        let n = &p.name;
        let left = n.starts_with("Left ");
        let include = if p.layer == 1 {
            (!left || (group < 2 && b.muscle.both))
                && !matches(n, "sheath|bursa|tendon of")
                && (matches(n, terms) || (!antagonist(i).is_empty() && n.contains(antagonist(i))))
        } else {
            let seg = segment(p);
            match group {
                0 | 1 => true,
                2 => {
                    if seg == 0 {
                        center(p)[1] > 0.8
                    } else {
                        !left && seg <= 3
                    }
                }
                3 | 4 => !left && (matches!(seg, 1..=3) || (group == 3 && n.ends_with("scapula"))),
                5 | 6 => {
                    !left
                        && (matches!(seg, 4..=6) || matches(n, "hip bone|Sacrum|Vertebra L|Coccyx"))
                }
                _ => !left && (matches!(seg, 5 | 6) || n.ends_with("patella")),
            }
        };
        if include {
            ids.push(id);
        }
    }
    b.tree.original = ids.clone();
    b.only = Some(ids);
}
fn reframe(b: &mut Body, i: usize) {
    b.fly(0.);
    b.pan = [0.; 2];
    let group = MOTIONS[i].0;
    (b.pivot, b.half) = match group {
        0 | 1 => ([0., 0.87, 0.], if i == 2 { 1.28 } else { 1.14 }),
        2 if matches!(i, 6 | 8) => ([-0.18, 1.35, 0.], 0.95),
        2 => ([-0.14, 1.19, 0.], 0.71),
        3 => ([-0.23, 1.06, 0.12], 0.51),
        4 => ([-0.26, 1.0, 0.], 0.47),
        5 if i == 21 => ([-0.08, 0.79, 0.14], 0.53),
        5 | 6 => ([-0.08, 0.53, if group == 6 { -0.1 } else { 0. }], 0.72),
        _ => ([-0.08, 0.21, 0.03], 0.33),
    };
    b.angles = match i {
        6 | 7 | 19 | 20 | 23 | 24 | 33 | 34 => [0.; 2],
        10 | 11 | 25 | 26 | 29 | 30 => [-0.44, 0.6],
        14 | 15 => [-0.7, 0.38],
        3 | 31 | 32 => [-0.95, 0.09],
        _ => [-1.36, 0.04],
    };
}
pub(in crate::body) fn controller(b: &Body) -> El {
    let m = &b.muscle;
    let i = m.motion.unwrap();
    let (g, title, max, prime) = MOTIONS[i];
    let mut tabs = row().w_full().flex_wrap().gap(5.);
    for (j, entry) in MOTIONS.iter().enumerate().filter(|(_, r)| r.0 == g) {
        tabs = tabs.child(button(entry.1, i == j, move |s| movement(&mut s.body, j)));
    }
    let value = m.scrub_value();
    let readout = if max == 0. {
        format!("{value:.0}%")
    } else {
        format!("{value:.0}° / {max:.0}°")
    };
    let steps = phases(i);
    let current = if g < 2 {
        phase_at(i, m.progress)
    } else {
        m.lesson
    };
    let jump = move |b: &mut Body, index: usize| {
        b.muscle.lesson = index;
        b.muscle.seek(steps[index].0);
    };
    let (_, label, hint) = steps[current];
    let mut phases = row().gap(4.).w_full();
    for (j, &(_, name, _)) in steps.iter().enumerate() {
        phases = phases.child(
            el().role("button")
                .label(name)
                .focusable(true)
                .h(14.)
                .w(210. / steps.len() as f32 - 4.)
                .center_y()
                .child(el().w_full().h(4.).radius(2.).fill(if j == current {
                    GOLD
                } else {
                    BORDER
                }))
                .on_press(move |s: &mut AppState| jump(&mut s.body, j)),
        );
    }
    let mut speeds = row().gap(5.).flex_wrap().w_full();
    for (j, (_, label)) in SPEEDS.iter().enumerate().rev() {
        if j == 3 && g != 0 {
            continue;
        }
        speeds = speeds.child(button(*label, m.speed == j, move |s| {
            s.body.muscle.speed = j
        }));
    }
    let mut panel = col()
        .w_full()
        .gap(8.)
        .child(heading("MOVEMENTS", |s| {
            reset(&mut s.body);
            s.body.load_system(1);
            s.body.subsection = 1;
        }))
        .child(eyebrow(GROUPS[g]))
        .child(tabs)
        .child(section_title(title))
        .child(
            row()
                .w_full()
                .gap(6.)
                .center_y()
                .child(
                    chip("‹", false, move |s| {
                        let prev = if current == 0 && g < 2 {
                            steps.len() - 1
                        } else {
                            current.saturating_sub(1)
                        };
                        jump(&mut s.body, prev)
                    })
                    .w(34.)
                    .px(0.)
                    .key("phase-prev"),
                )
                .child(
                    txt(format!("{:02}  {label}", current + 1), 11., 600., TEXT)
                        .grow(1.)
                        .min_w(0.)
                        .single_line()
                        .align(rune::Align::Center),
                )
                .child(
                    chip("›", false, move |s| {
                        let next = if g < 2 {
                            (current + 1) % steps.len()
                        } else {
                            (current + 1).min(steps.len() - 1)
                        };
                        jump(&mut s.body, next)
                    })
                    .w(34.)
                    .px(0.)
                    .key("phase-next"),
                ),
        )
        .child(phases)
        .child(
            col().w_full().h(if g < 2 { 74. } else { 94. }).child(
                para(
                    if g >= 2 && current == 0 {
                        action(i)
                    } else {
                        hint
                    },
                    11.,
                    TEXT,
                )
                .key("phase-caption"),
            ),
        );
    if g >= 2 {
        panel = panel.child(para(plane(i), 10.5, MUTED));
    }
    panel = panel
        .child(speeds)
        .child(
            row()
                .w_full()
                .gap(4.)
                .flex_wrap()
                .child(button("Detailed replay", !b.live_motion, |s| {
                    s.body.live_motion = false
                }))
                .child(button("Live", b.live_motion, |s| s.body.live_motion = true)),
        )
        .child(
            row()
                .gap(6.)
                .child(
                    chip(if m.playing { "Pause" } else { "Play" }, true, |s| {
                        s.body.muscle.playing = !s.body.muscle.playing
                    })
                    .w(74.)
                    .key("motion-play"),
                )
                .child(chip("Reframe", false, move |s| reframe(&mut s.body, i))),
        )
        .child(stepped_slider(
            "joint-motion",
            if max == 0. {
                "Cycle"
            } else {
                "Range of motion"
            },
            value,
            0.,
            if max == 0. { 100. } else { max },
            readout,
            210.,
            1.,
            |s| s.body.muscle.scrub_value(),
            |s, t| s.body.muscle.scrub(t),
        ))
        .child(rule_line())
        .child(eyebrow(if g < 2 && (!m.both || (i < 2 && !m.expanded)) {
            "RIGHT SIDE · GOLD = IN FOCUS"
        } else {
            "MUSCLES · GOLD = IN FOCUS"
        }));
    let mut options = row().w_full().flex_wrap().gap(5.);
    if g < 2 {
        options = options.child(button("Both sides", m.both, move |s| {
            s.body.muscle.both = !s.body.muscle.both;
            load_parts(&mut s.body, i);
        }));
    }
    panel = panel.child(options.child(button("All muscles", m.expanded, |s| {
        s.body.muscle.expanded = !s.body.muscle.expanded
    })));
    let visible = b.visible();
    let mut rows = col().w_full().gap(3.);
    for muscle in prime
        .split('|')
        .chain(std::iter::once(antagonist(i)))
        .filter(|t| !t.is_empty())
    {
        let opposing = muscle == antagonist(i);
        // The compound exercises use phase-level muscle groups. Keep each
        // group in a fixed row; All muscles exposes the individual meshes.
        let group = if g < 2 && !m.expanded {
            match muscle {
                "vastus" => "Quadriceps",
                "biceps femoris" => "Hamstrings",
                "gastrocnemius" => "Triceps surae",
                "iliacus" => "Iliopsoas",
                "rectus femoris" | "semitendinosus" | "semimembranosus" | "soleus"
                | "psoas major" => continue,
                "clavicular part of deltoid" => "Anterior deltoid",
                "gluteus maximus" => "Gluteus maximus",
                "gluteus medius" => "Gluteus medius",
                "tibialis anterior" => "Tibialis anterior",
                "pectoralis major" => "Pectoralis major",
                "triceps brachii" => "Triceps brachii",
                "serratus anterior" => "Serratus anterior",
                _ => muscle,
            }
        } else {
            ""
        };
        for &id in visible
            .iter()
            .filter(|&&id| {
                let p = &catalog().parts[id];
                p.layer == 1
                    && p.name.contains(muscle)
                    && (m.expanded || !p.name.starts_with("Left "))
            })
            .take(if m.expanded { usize::MAX } else { 1 })
        {
            let p = &catalog().parts[id];
            let active = m.is_prime(p);
            let name = if group.is_empty() {
                p.name.as_str()
            } else {
                group
            };
            let title = format!(
                "{}  {}{}",
                if active { "●" } else { "○" },
                name,
                if opposing { " · antagonist" } else { "" }
            );
            rows = rows.child(
                txt(title, 10.6, 550., if active { GOLD } else { MUTED })
                    .w_full()
                    .wrap()
                    .radius(7.)
                    .fill(if active { GOLD_BG } else { CARD })
                    .px(8.)
                    .py(4.)
                    .role("button")
                    .focusable(true)
                    .label(name)
                    .on_press(move |s: &mut AppState| {
                        s.body.muscle.playing = false;
                        s.body.selected = Some(id);
                        s.body.phone = phone::Sheet::Detail;
                    }),
            );
        }
    }
    panel.child(rows).child(para("Gold marks the muscles featured in this phase. Motion and deformation are illustrative, not measured biomechanics.",10.0,MUTED))
}
