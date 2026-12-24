//! A scene made ready on a thread that draws nothing: unpacked, checked and measured. The thread that
//! draws gets the facts, and the vertices and indices as plain bytes that it only passes on.
use super::plan::{FLUID, HIDDEN, SOLID};
use super::pose::{Reach, reach};
use crate::format::Scene;
use crate::script::{Frame, Script};
use serde::{Deserialize, Serialize};

/// A way a surface is drawn: its kind, open at a cut, see-through. Each has a pipeline of its own.
pub type Look = (u32, bool, bool);

/// Moments of a step that are looked at for its [`Look`]s. One that is missed is compiled when it comes.
const MOMENTS: usize = 24;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prepared {
    /// Without its vertices and indices.
    pub scene: Scene,
    /// Bytes of both.
    pub sizes: [usize; 2],
    pub(super) reaches: Vec<Reach>,
    /// For each step of the script.
    looks: Vec<Vec<Look>>,
}
impl Prepared {
    /// Reads a scene file. The bytes of its vertices, and its indices, come beside it.
    pub fn read(file: &[u8], script: &Script) -> Result<(Prepared, Vec<u8>, Vec<u32>), String> {
        let mut scene = Scene::read(file)?;
        let reaches = (0..scene.parts.len()).map(|i| reach(&scene, i)).collect();
        let (vertices, indices) = (std::mem::take(&mut scene.vertices), std::mem::take(&mut scene.indices));
        let looks = (0..script.steps.len()).map(|i| looks(&scene, script, i)).collect();
        Ok((Prepared { sizes: [vertices.len(), indices.len() * 4], scene, reaches, looks }, vertices, indices))
    }
    /// How surfaces are drawn on the way from one step to another. What comes or goes is see-through for a
    /// moment, whatever it is in the steps themselves.
    pub fn way(&self, script: &Script, from: usize, to: usize) -> Vec<Look> {
        let mut out = vec![];
        if from == to || from >= script.steps.len() || to >= script.steps.len() {
            return out;
        }
        let left = script.steps[from].still;
        for progress in [0.05, 0.3, 0.6, 0.95] {
            add(&self.scene, &script.frame(&self.scene, to, 0., Some((from, left, progress))), &mut out);
        }
        out
    }
    /// How the surfaces of a step are drawn.
    pub fn looks(&self, step: usize) -> &[Look] {
        self.looks.get(step).map_or(&[], Vec::as_slice)
    }
}

fn add(scene: &Scene, frame: &Frame, out: &mut Vec<Look>) {
    for (i, part) in scene.parts.iter().enumerate() {
        let opacity = frame.opacity.get(i).copied().unwrap_or(0.);
        if opacity < HIDDEN || part.indices == 0 {
            continue;
        }
        let kind = scene.materials[part.material as usize].surface as u32;
        let cut = frame.cut.get(i).is_some_and(|&c| (c as usize) < frame.cuts.len());
        let look = (kind, cut, opacity < SOLID || kind == FLUID);
        if !out.contains(&look) {
            out.push(look);
        }
    }
}
fn looks(scene: &Scene, script: &Script, step: usize) -> Vec<Look> {
    let s = &script.steps[step];
    let times = (0..=MOMENTS).map(|i| s.seconds * i as f32 / MOMENTS as f32 * 0.9999).chain([s.still]);
    let mut out: Vec<Look> = vec![];
    for t in times {
        add(scene, &script.frame(scene, step, t, None), &mut out);
        if s.seconds <= 0. {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is made ready is the whole scene, and a step asks only for the pipelines it draws with.
    #[test]
    fn a_scene_is_made_ready_whole() {
        let scene = crate::format::tests::tetrahedron();
        let script = Script::parse(r#"{"schema":1,"scene":"test","steps":[
            {"key":"a","show":["tet"],"camera":{"eye":[0,0,90],"target":[0,0,0],"fov":30}},
            {"key":"b","show":[],"ghost":[{"parts":["tet"],"opacity":0.4}],"camera":{"eye":[0,0,90],"target":[0,0,0],"fov":30}}]}"#);
        let Ok(script) = script else { panic!("{script:?}") };
        let (ready, vertices, indices) = Prepared::read(&scene.write(), &script).unwrap();
        assert_eq!((&vertices, &indices), (&scene.vertices, &scene.indices));
        assert_eq!(ready.sizes, [vertices.len(), indices.len() * 4]);
        assert_eq!(ready.reaches[0], reach(&scene, 0));
        assert_eq!(ready.looks(0), [(1, false, false)]);
        assert_eq!(ready.looks(1), [(1, false, true)]);
        // The part turns to glass on the way, and is that already before the step is there.
        assert!(ready.way(&script, 0, 1).contains(&(1, false, true)));
        assert!(ready.way(&script, 1, 1).is_empty());
        let sent = serde_json::to_string(&ready).unwrap();
        assert_eq!(serde_json::from_str::<Prepared>(&sent).unwrap(), ready);
    }
}
