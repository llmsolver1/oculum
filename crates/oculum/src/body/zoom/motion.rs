//! What moves in a marched scene by itself, read from its shader. A scene that stands still, or
//! repeats with every heartbeat, can get sharper picture by picture; one that moves freely cannot.
//!
//! The answer errs on the side of moving: every function that the scene can reach counts.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
use oculum_physiology::{HEART_RATE_BPM, LOOP_SECONDS};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Motion {
    Still,
    /// Only the heart moves.
    Beat,
    /// Breathing, perhaps with the heart.
    Breath,
    Free,
}
impl Motion {
    /// Time after which the picture repeats.
    pub(super) fn period(self) -> Option<f32> {
        match self {
            Self::Beat => Some((60. / HEART_RATE_BPM) as f32),
            Self::Breath => Some(LOOP_SECONDS as f32),
            Self::Still | Self::Free => None,
        }
    }
}

/// The motion of scene number `scene` in `shader` (with `common.wgsl`).
pub(super) fn of(shader: &str, scene: i32) -> Motion {
    let code: String = shader.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    let functions = functions(&code);
    let Some(sdf) = functions.get("sdf") else { return Motion::Free };
    let mut most = Motion::Still;
    // The scene's own branch stands for `sdf`. `T` and `U` are what is looked for.
    let mut seen = HashSet::from(["sdf", "T", "U"]);
    let mut open = vec![branch(sdf, scene)];
    for name in ["render", "paint"] {
        seen.insert(name);
        open.extend(functions.get(name).map(|body| (*body).to_owned()));
    }
    while let Some(body) = open.pop() {
        for (name, rest) in calls(&body) {
            most = most.max(match name {
                "T" => Motion::Free,
                "U" => input(rest),
                _ => Motion::Still,
            });
            if let Some((name, body)) = functions.get_key_value(name)
                && seen.insert(name)
            {
                open.push((*body).to_owned());
            }
        }
    }
    most
}

/// What a uniform slot follows. See the list in `common.wgsl`.
fn input(rest: &str) -> Motion {
    match rest.split(')').next().unwrap_or("").trim().trim_end_matches('u').parse() {
        Ok(40) => Motion::Breath,
        Ok(39 | 41..=54) => Motion::Beat,
        Ok(1) | Err(_) => Motion::Free,
        Ok(_) => Motion::Still,
    }
}

/// Every `name(` in `body`, with the text after the bracket.
fn calls(body: &str) -> impl Iterator<Item = (&str, &str)> {
    body.match_indices('(').filter_map(move |(at, _)| {
        let head = body[..at].trim_end();
        let start = head.rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_').map_or(0, |i| i + 1);
        (start < head.len()).then(|| (&head[start..], &body[at + 1..]))
    })
}

/// The length of the block that starts with the first `{` of `code`, and where it starts.
fn block(code: &str) -> Option<(usize, usize)> {
    let start = code.find('{')?;
    let mut depth = 0;
    for (i, c) in code[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some((start, start + i + 1));
        }
    }
    None
}

fn functions(code: &str) -> HashMap<&str, &str> {
    let mut all = HashMap::new();
    for (at, _) in code.match_indices("fn ") {
        if code[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let rest = &code[at + 3..];
        if let (Some((name, _)), Some((start, end))) = (rest.split_once('('), block(rest)) {
            all.insert(name.trim(), &rest[start..end]);
        }
    }
    all
}

/// What `sdf` runs for one scene: the text around its `switch`, and the scene's own case. A case
/// that returns leaves out what follows.
fn branch(sdf: &str, scene: i32) -> String {
    let Some((before, switch)) = sdf.split_once("switch") else { return sdf.to_owned() };
    let Some((start, end)) = block(switch) else { return sdf.to_owned() };
    let (mut cases, after) = (&switch[start + 1..end - 1], &switch[end..]);
    let mut default = "";
    while let Some((from, to)) = block(cases) {
        let label = cases[..from].trim().trim_end_matches(':').trim();
        let body = &cases[from..to];
        cases = &cases[to..];
        let numbers = label.trim_start_matches("case").split(',').filter_map(|n| n.trim().parse::<i32>().ok());
        if numbers.into_iter().any(|n| n == scene) {
            return if body.contains("return") { format!("{before}{body}") } else { format!("{before}{body}{after}") };
        }
        if label.contains("default") {
            default = body;
        }
    }
    format!("{before}{default}{after}")
}

#[cfg(test)]
mod tests {
    use super::super::{COMMON, SHADERS};
    use super::*;

    const SHADER: &str = "
        fn T() -> f32 { return U(1u) * U(20u); }
        fn render() { let m = paint(1); sdf(p, 0); } // T() in a comment does not count
        fn paint(id: i32) -> f32 { return f32(id) * U(5u); }
        fn sway(x: f32) -> f32 { return x + T(); }
        fn wall(p: vec3f) -> vec2f { return vec2f(U(44u), 1.); }
        fn sdf(p: vec3f, scene: i32) -> vec2f {
            let q = p;
            switch scene {
                case 0: { return vec2f(length(q), 1.); }
                case 1, 2: { return wall(q); }
                case 3: { if (q.x > 0.) { return wall(q); } return vec2f(sway(q.x)); }
                case 4: { d = U(40u) + U(39u); }
                default: {}
            }
            return vec2f(length(q), 1.);
        }";

    #[test]
    fn each_scene_answers_for_its_own_branch() {
        let found: Vec<_> = (0..6).map(|i| of(SHADER, i)).collect();
        use Motion::*;
        assert_eq!(found, [Still, Beat, Beat, Free, Breath, Still]);
        // Whatever cannot be read moves.
        assert_eq!(of("fn main() {}", 0), Free);
        assert_eq!(of(&SHADER.replace("U(5u)", "U(slot)"), 0), Free);
        assert_eq!(of(&SHADER.replace("U(5u)", "sway(1.)"), 0), Free);
    }

    #[test]
    fn the_heart_repeats_with_every_beat_and_other_tissue_stands_still() {
        let motion = |key: &str, scene: i32| {
            let source = SHADERS.iter().find(|(k, _)| *k == key).unwrap().1;
            of(&format!("{COMMON}\n{source}"), scene)
        };
        for scene in [8, 9, 10, 12, 13, 14] {
            assert_eq!(motion("explore:heart", scene), Motion::Beat, "scene {scene}");
        }
        // Blood runs through the lungs by a clock of its own.
        assert_eq!(motion("explore:heart", 11), Motion::Free);
        // The pulp of the tooth has a pulse.
        assert_eq!([0, 1, 2].map(|i| motion("zoom-tooth:model", i)), [Motion::Beat, Motion::Still, Motion::Still]);
        assert_eq!(motion("zoom-bone:model", 3), Motion::Free);
        assert_eq!(Motion::Beat.period(), Some(0.8));
        assert_eq!(Motion::Breath.period(), Some(4.));
    }
}
