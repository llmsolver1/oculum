//! The small pictures of the lists. They are made ahead of time (`scripts/lists.sh`): one sheet
//! for each system and body, in the order of its list, so that names and pictures appear together.
//! Nothing is drawn for them on the reader's device.
use super::*;
use oculum_soft::sheet;
#[cfg_attr(not(target_arch = "wasm32"), allow(unused_imports))]
use sheet::{CELL, COLUMNS, size};
use std::{cell::RefCell, collections::HashMap};

/// Side of a picture in points.
pub(super) const SIDE: f32 = 30.0;
/// How long a sheet takes to appear that arrives after its list, in seconds.
const FADE: f64 = 0.16;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
enum Sheet {
    /// On its way.
    Waiting,
    /// Here, but no frame has looked yet whether its list is open.
    Arrived(Vec<Pixels>),
    /// With the time at which it began to appear; `None`: it was there before its list.
    Ready(Vec<Pixels>, Option<f64>),
    Failed,
}
thread_local! {
    static SHEETS: RefCell<HashMap<(u8, usize), Sheet>> = RefCell::default();
    static NOW: std::cell::Cell<f64> = const { std::cell::Cell::new(0.) };
}

/// What stands in the place of a picture.
pub(super) enum Place {
    /// The picture and how far it has appeared.
    Picture(Pixels, f32),
    /// It comes: the place stays empty.
    Empty,
    /// There is none.
    Mark,
}
pub(super) fn get(variant: u8, system: usize, entry: usize) -> Place {
    SHEETS.with_borrow(|s| match s.get(&(variant.min(1), system)) {
        Some(Sheet::Ready(pictures, since)) => match pictures.get(entry) {
            Some(p) => Place::Picture(p.clone(), since.map_or(1., |t| ((NOW.get() - t) / FADE).clamp(0., 1.) as f32)),
            None => Place::Mark,
        },
        Some(Sheet::Failed) => Place::Mark,
        _ => Place::Empty,
    })
}
/// Changes whenever a list looks different: what has arrived, and how far it has appeared.
pub(super) fn version() -> u64 {
    SHEETS.with_borrow(|s| {
        s.iter().fold(0, |sum, (&(variant, system), sheet)| {
            let state = match sheet {
                Sheet::Waiting | Sheet::Arrived(_) => 0,
                Sheet::Failed => 1,
                Sheet::Ready(_, None) => 2,
                Sheet::Ready(_, Some(since)) => 2 + ((NOW.get() - since) / FADE * 64.).clamp(0., 64.) as u64,
            };
            sum + state * (1 + u64::from(variant) * 97 + system as u64 * 1009)
        })
    })
}

/// The file with the pictures of a system's list.
pub(super) fn path(variant: u8, system: usize) -> &'static str {
    thread_local! { static PATHS: RefCell<HashMap<(u8, usize), &'static str>> = RefCell::default(); }
    PATHS.with_borrow_mut(|p| {
        *p.entry((variant.min(1), system)).or_insert_with(|| {
            let body = if variant == 0 { "male" } else { "female" };
            Box::leak(format!("anatomy/lists/{}-{body}.avif", ATLAS_SYSTEMS[system].key).into_boxed_str())
        })
    })
}

#[cfg(target_arch = "wasm32")]
mod load {
    use super::*;
    use crate::downloads::{Kind, open};

    /// Gets the pictures of a list, unless they are here or on their way.
    pub(in crate::body) fn warm(variant: u8, system: usize) {
        let key = (variant.min(1), system);
        if wanted(key) {
            wasm_bindgen_futures::spawn_local(fetch(key));
        }
    }
    /// Notes that a sheet is on its way. `false`: it was already.
    fn wanted(key: (u8, usize)) -> bool {
        SHEETS.with_borrow_mut(|s| {
            let new = !s.contains_key(&key);
            if new {
                s.insert(key, Sheet::Waiting);
            }
            new
        })
    }
    async fn fetch(key: (u8, usize)) {
        let sheet = match open(path(key.0, key.1), Kind::Image).await {
            Ok(f) => cut(&f.bytes, f.size.map(|v| v as usize), atlas::system_entries(key.0, key.1).len()),
            Err(()) => None,
        };
        crate::perf::mark(if sheet.is_some() { "list-sheet" } else { "list-sheet-failed" }, crate::perf::now());
        SHEETS.with_borrow_mut(|s| s.insert(key, sheet.map_or(Sheet::Failed, Sheet::Arrived)));
        link::wake();
    }
    /// Gets the pictures of every list of this body, one file after another: about 200 KB.
    pub(in crate::body) fn ahead(variant: u8) {
        thread_local! { static DONE: std::cell::Cell<[bool; 2]> = const { std::cell::Cell::new([false; 2]) }; }
        let variant = variant.min(1);
        let mut done = DONE.get();
        if std::mem::replace(&mut done[variant as usize], true) || crate::web::saves_data() {
            return;
        }
        DONE.set(done);
        wasm_bindgen_futures::spawn_local(async move {
            for system in 0..ATLAS_SYSTEMS.len() {
                let key = (variant, system);
                if wanted(key) {
                    fetch(key).await;
                }
            }
        });
    }
    /// For each frame: a sheet that came after its list appears as a whole, any other is simply
    /// there. Returns whether a list looks different now. `open`: the list on the screen.
    pub(in crate::body) fn advance(open: Option<(u8, usize)>, t: f64, tx: &mut Tx) -> bool {
        let before = NOW.replace(t);
        SHEETS.with_borrow_mut(|s| {
            let mut changed = false;
            for (key, sheet) in s.iter_mut() {
                if let Sheet::Arrived(pictures) = sheet {
                    let since = (open == Some(*key)).then_some(t);
                    changed |= since.is_some();
                    *sheet = Sheet::Ready(std::mem::take(pictures), since);
                }
                if let Sheet::Ready(_, Some(start)) = *sheet {
                    changed |= before - start < FADE;
                    if t - start < FADE {
                        tx.wake_after(std::time::Duration::from_millis(16));
                    }
                }
            }
            changed
        })
    }
}
#[cfg(target_arch = "wasm32")]
pub(super) use load::{advance, ahead, warm};
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn warm(_variant: u8, _system: usize) {}

/// The pictures of a sheet, or `None` if it is not one for `count` entries.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn cut(rgba: &[u8], [w, h]: [usize; 2], count: usize) -> Option<Vec<Pixels>> {
    if [w, h] != size(count) || rgba.len() != w * h * 4 {
        return None;
    }
    let picture = |i: usize| {
        let (x, y) = (i % COLUMNS * CELL, i / COLUMNS * CELL);
        let rows = (y..y + CELL).flat_map(|y| rgba[(y * w + x) * 4..][..CELL * 4].iter().copied());
        let pixels = Pixels::new();
        pixels.set(CELL as u32, CELL as u32, rows.collect());
        pixels
    };
    Some((0..count).map(picture).collect())
}

/// Front-view camera framing `group`: centre and half-height with a margin.
pub(super) fn framing(group: &[usize]) -> Option<([f32; 3], f32)> {
    let parts = &catalog().parts;
    sheet::frame(group.iter().map(|&i| parts.get(i).map(|p| p.bounds)).collect::<Option<Vec<_>>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curated_rail_entry_can_be_framed() {
        for variant in 0..2u8 {
            for system in 0..ATLAS_SYSTEMS.len() {
                for (title, group) in atlas::system_entries(variant, system) {
                    let (centre, half) = framing(group).unwrap_or_else(|| panic!("{title}"));
                    assert!(centre.iter().all(|v| v.is_finite()), "{title}");
                    assert!(half > 0.0 && half < 2.0, "{title}: {half}");
                }
            }
        }
    }

    /// What stands in each picture and in which colour, one line for each. `oculum-lists` makes the
    /// sheets from it without the app.
    fn recipe() -> String {
        let mut out = String::from("[\n");
        for (n, (variant, system)) in (0..2u8).flat_map(|v| (0..ATLAS_SYSTEMS.len()).map(move |s| (v, s))).enumerate() {
            let pictures = atlas::system_entries(variant, system).iter().map(|(title, group)| {
                let parts = &catalog().parts;
                let mut colors = vec![0u32; parts.len() + 1];
                let mut ids = group.clone();
                ids.sort_unstable();
                ids.dedup();
                ids.iter().for_each(|&i| colors[i + 1] = part_color(&parts[i], false));
                let drawn: Vec<String> = ids.iter().map(|&i| format!("{} {:06x}", parts[i].id, colors[i + 1])).collect();
                let irises: Vec<&str> = material::irises(&colors).iter().map(|(id, _)| parts[id - 1].id.as_str()).collect();
                serde_json::json!({ "title": title, "parts": drawn, "irises": irises }).to_string()
            });
            let pictures = pictures.collect::<Vec<_>>().join(",\n");
            out += &format!("{}{{\"path\":\"{}\",\"female\":{},\"pictures\":[\n{pictures}\n]}}", if n > 0 { ",\n" } else { "" }, path(variant, system), variant == 1);
        }
        out + "\n]\n"
    }
    /// After a change of a list or a colour: `scripts/lists.sh --lists`. This test writes the wish,
    /// `oculum-lists` draws it, and only then it becomes `lists.json`.
    #[test]
    fn the_recipe_of_the_pictures_is_current() {
        let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web");
        let folder = web.join("anatomy/lists");
        let now = recipe();
        if std::env::var_os("OCULUM_WRITE").is_some() {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("lists.next.json"), &now).unwrap();
            return;
        }
        let help = "scripts/lists.sh --lists";
        assert!(!folder.join("lists.next.json").exists(), "a changed list whose pictures were not drawn: {help}");
        assert!(std::fs::read_to_string(folder.join("lists.json")).unwrap() == now, "a list or a colour has changed: {help}");
        // The files are those that were drawn from exactly these lists.
        let made: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("made.json")).unwrap()).unwrap();
        assert_eq!(sheet::sheets(&now).count(), made.as_object().unwrap().len());
        for (path, text) in sheet::sheets(&now) {
            assert_eq!(made[path]["list"], oculum_mesh::digest(text.as_bytes()), "{path}: old pictures: {help}");
            assert_eq!(made[path]["file"], oculum_mesh::digest(&std::fs::read(web.join(path)).unwrap()), "{path}: not the file that was drawn");
        }
    }

    #[test]
    fn a_sheet_is_cut_in_the_order_of_its_list() {
        let [w, h] = size(COLUMNS + 2);
        assert_eq!([w, h], [COLUMNS * CELL, 2 * CELL]);
        let sheet: Vec<u8> = (0..w * h).flat_map(|i| [(i % w / CELL) as u8, (i / w / CELL) as u8, 0, 255]).collect();
        assert_eq!(cut(&sheet, [w, h], COLUMNS + 2).map(|p| p.len()), Some(COLUMNS + 2));
        assert!(cut(&sheet, [w, h], COLUMNS).is_none(), "a sheet of another list");
        assert!(cut(&sheet[4..], [w, h], COLUMNS + 2).is_none());
    }
}
