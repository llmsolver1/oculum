//! A scene made ready on a thread that draws nothing: unpacked, checked and measured. The thread that
//! draws gets the facts, and the vertices and indices as plain bytes that it only passes on.
use super::plan::{FLUID, HIDDEN, SOLID};
use super::pose::{Reach, reach};
use crate::format::Scene;
use crate::script::Script;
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
    /// How the surfaces of a step are drawn.
    pub fn looks(&self, step: usize) -> &[Look] {
        self.looks.get(step).map_or(&[], Vec::as_slice)
    }
    /// The same for the whole script, the steps nearest to `step` first.
    pub fn all_looks(&self, step: usize) -> Vec<Look> {
        let mut order: Vec<usize> = (0..self.looks.len()).collect();
        order.sort_by_key(|i| (i.abs_diff(step), *i < step));
        let mut out: Vec<Look> = vec![];
        for look in order.into_iter().flat_map(|i| &self.looks[i]) {
            if !out.contains(look) {
                out.push(*look);
            }
        }
        out
    }
}

fn looks(scene: &Scene, script: &Script, step: usize) -> Vec<Look> {
    let s = &script.steps[step];
    let times = (0..=MOMENTS).map(|i| s.seconds * i as f32 / MOMENTS as f32 * 0.9999).chain([s.still]);
    let mut out: Vec<Look> = vec![];
    for t in times {
        let frame = script.frame(scene, step, t, None);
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
        assert_eq!(ready.all_looks(1), [(1, false, true), (1, false, false)]);
        let sent = serde_json::to_string(&ready).unwrap();
        assert_eq!(serde_json::from_str::<Prepared>(&sent).unwrap(), ready);
    }
}
