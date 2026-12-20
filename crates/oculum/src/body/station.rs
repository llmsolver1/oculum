//! A named camera and selection inside a mesh view. Transient hover never overwrites it.
use super::{Body, material, thumbs};
use oculum_content::{Content, Text, catalogue, tr};

#[derive(serde::Deserialize)]
pub(super) struct Station {
    pub(super) key: String,
    title: Text,
    text: Text,
    groups: Vec<String>,
    #[serde(default)]
    layers: Vec<usize>,
    #[serde(default)]
    intact: bool,
    centre: Option<[f32; 3]>,
    angles: [f32; 2],
    half: f32,
}
impl Content for Station {
    const SECTION: &'static str = "mesh_stations";
    fn key(&self) -> &str {
        &self.key
    }
}

impl Station {
    pub fn title(&'static self) -> &'static str {
        tr(&self.title)
    }
    pub fn text(&'static self) -> &'static str {
        tr(&self.text)
    }
    pub(super) fn parts(&self) -> Vec<usize> {
        let mut ids: Vec<_> = self
            .groups
            .iter()
            .flat_map(|k| material::group(k))
            .copied()
            .filter(|&i| self.layers.is_empty() || self.layers.contains(&super::catalog().parts[i].layer))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

pub(super) struct Focus {
    pub station: &'static Station,
    pub ids: Vec<usize>,
    pub(super) origin: [f32; 8],
    plane: i32,
    cut: f32,
}

pub(super) fn get(key: &str) -> Option<&'static Station> {
    catalogue::<Station>().get(key)
}

pub(super) fn open(b: &mut Body, key: &str) {
    let Some(station) = get(key) else {
        return;
    };
    let ids = station.parts();
    let Some((centre, _)) = thumbs::framing(&ids) else {
        return;
    };
    if b.focused.as_ref().is_some_and(|f| f.station.key == key) {
        back(b);
        return;
    }
    let from = b.pose();
    // A user can select a station during the incoming organ flight. Back
    // should restore its destination, never an intermediate camera sample.
    b.flight = None;
    let (origin, cut, plane) = b
        .focused
        .as_ref()
        .map_or((b.pose(), b.cut,b.plane), |f| (f.origin, f.cut,f.plane));
    let previous = origin;
    b.plane=if station.intact {0}else{plane};
    b.cut=cut;
    b.pivot = station.centre.unwrap_or(centre);
    if b.plane == 3 {
        // Moving the camera must keep the original oblique section in the same place.
        let [a, c] = material::view("heart").map_or([0.; 2], |view| view.cut_slope);
        b.cut += 1000.
            * (previous[2] - b.pivot[2]
                + a * (previous[0] - b.pivot[0])
                + c * (previous[1] - b.pivot[1]));
    }
    b.half = station.half;
    b.angles = station.angles;
    b.pan = [0.; 2];
    b.key = 0;
    b.spotlight = None;
    b.focused = Some(Focus {
        station,
        ids,
        origin,
        plane,
        cut,
    });
    if !super::zoom::calm() {
        b.fly_from(from);
    }
}

pub(super) fn back(b: &mut Body) -> bool {
    let Some(focus) = b.focused.take() else {
        return false;
    };
    let from = b.pose();
    let [x, y, z, half, yaw, pitch, px, py] = focus.origin;
    b.pivot = [x, y, z];
    b.half = half;
    b.angles = [yaw, pitch];
    b.pan = [px, py];
    b.cut = focus.cut;
    b.plane=focus.plane;
    b.key = 0;
    b.spotlight = None;
    if !super::zoom::calm() {
        b.fly_from(from);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn station_round_trips_without_changing_parent_or_chamber_plane() {
        let mut app = crate::state::AppState::new();
        super::super::zoom::open_at(&mut app, 0, 0);
        let b = &mut app.body;
        b.flight = None;
        let original = b.pose();
        let cut = b.cut;
        let stations = catalogue::<Station>();
        assert!(stations.errors().is_empty() && stations.len() >= 9);
        for s in stations {
            assert!(!s.parts().is_empty() && !s.title().is_empty() && !s.text().is_empty());
            assert!(s.half > 0.0 && s.groups.iter().all(|key| !material::group(key).is_empty()));
            open(b, &s.key);
            assert_eq!(b.plane,if s.intact{0}else{3});
            assert_eq!(b.focused.as_ref().unwrap().station.key, s.key);
            assert!(back(b));
            assert_eq!(b.plane,3);
            b.flight = None;
            assert_eq!(original, b.pose());
            assert_eq!(cut, b.cut);
        }
    }
}
