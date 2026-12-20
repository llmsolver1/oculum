//! Sparse progress by lesson/mesh ID. Restoration never needs the current curriculum or meshes.
use super::Ledger;

#[cfg(any(target_arch = "wasm32", test))]
const CURRENT: &str = "oculum.anatomy.path.v3";

// Frozen from the original ledgers, in slot order. Never regenerate from an edited path.
#[cfg(any(target_arch = "wasm32", test))]
const LEGACY: &str = include_str!("../../../../../apps/web/packs/learning/legacy-progress.json");

#[cfg(any(target_arch = "wasm32", test))]
#[derive(serde::Deserialize)]
struct Legacy {
    v1: Vec<String>,
    v2: Vec<String>,
}

#[cfg(any(target_arch = "wasm32", test))]
fn restore(read: impl Fn(&str) -> Option<String>, save: impl FnOnce(&Ledger)) -> Ledger {
    if let Some(data) = read(CURRENT).and_then(|raw| serde_json::from_str(&raw).ok()) {
        return data;
    }
    const V2: &str = "oculum.anatomy.path.v2";
    for key in [V2, "oculum.anatomy.path.v1"] {
        let Some(old) =
            read(key).and_then(|raw| serde_json::from_str::<Vec<super::Progress>>(&raw).ok())
        else {
            continue;
        };
        let Ok(slots) = serde_json::from_str::<Legacy>(LEGACY) else {
            break;
        };
        let keys = if key == V2 { slots.v2 } else { slots.v1 };
        if keys.len() != old.len() {
            continue;
        }
        let ledger = keys.into_iter().zip(old).collect();
        save(&ledger);
        return ledger;
    }
    Ledger::new()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn load() -> Ledger {
    Ledger::new()
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<wasm_bindgen::JsValue> {
    js_sys::Reflect::get(web_sys::window()?.as_ref(), &"localStorage".into()).ok()
}

#[cfg(target_arch = "wasm32")]
pub(super) fn load() -> Ledger {
    restore(
        |key| {
            js_sys::Reflect::get(&storage()?, &key.into())
                .ok()?
                .as_string()
        },
        save,
    )
}

// Only write v3. Private browsing may deny storage; the in-memory ledger still works.
#[cfg(target_arch = "wasm32")]
pub(super) fn save(ledger: &Ledger) {
    if let (Some(store), Ok(raw)) = (storage(), serde_json::to_string(ledger)) {
        let _ = js_sys::Reflect::set(&store, &CURRENT.into(), &raw.into());
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Progress, path};
    use super::*;

    #[test]
    fn both_legacy_formats_migrate_every_slot_and_round_trip() {
        let slots: Legacy = serde_json::from_str(LEGACY).unwrap();
        let active: std::collections::HashSet<_> = path()
            .iter()
            .flat_map(|t| t.cards.iter().map(|c| &c.key))
            .collect();
        for (version, keys, count, original) in [
            (
                "oculum.anatomy.path.v1",
                slots.v1,
                112,
                0xe6951183ce87f353u64,
            ),
            ("oculum.anatomy.path.v2", slots.v2, 776, 0x3ab8fbc460c5205a),
        ] {
            assert_eq!(keys.len(), count);
            assert!(keys.iter().all(|key| active.contains(key)));
            // FNV-1a of NUL-separated mesh IDs from the two original positional ledgers.
            let fingerprint = keys
                .iter()
                .flat_map(|key| key.split_once('/').unwrap().1.bytes().chain([0]))
                .fold(0xcbf29ce484222325, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                });
            assert_eq!(fingerprint, original);
            let old: Vec<_> = (0..count)
                .map(|i| Progress {
                    seen: i & 1 != 0,
                    named: i & 2 != 0,
                    located: i & 4 != 0,
                    retry_name: i & 8 != 0,
                    retry_point: i & 16 != 0,
                })
                .collect();
            let mut saved = None;
            let ledger = restore(
                |k| (k == version).then(|| serde_json::to_string(&old).unwrap()),
                |data| saved = Some(serde_json::to_string(data).unwrap()),
            );
            assert_eq!(ledger.len(), count);
            for (key, progress) in keys.iter().zip(old) {
                assert_eq!(ledger[key], progress);
            }
            let loaded = restore(
                |k| {
                    assert_eq!(k, CURRENT);
                    saved.clone()
                },
                |_| panic!("migrated twice"),
            );
            assert_eq!(loaded, ledger);
        }
    }

    #[test]
    fn newest_valid_version_wins_and_unknown_cards_survive() {
        let raw =
            serde_json::to_string(&Ledger::from([("absent/mesh".into(), Progress::default())]))
                .unwrap();
        let old = |n| serde_json::to_string(&vec![Progress::default(); n]).unwrap();
        for (current, v2, expected) in
            [(raw.as_str(), 776, 1), ("bad", 776, 776), ("bad", 775, 112)]
        {
            let ledger = restore(
                |k| {
                    Some(match k {
                        CURRENT => current.into(),
                        "oculum.anatomy.path.v2" => old(v2),
                        "oculum.anatomy.path.v1" => old(112),
                        _ => unreachable!(),
                    })
                },
                |_| {},
            );
            assert_eq!(ledger.len(), expected);
            assert_eq!(ledger.contains_key("absent/mesh"), expected == 1);
        }
        assert!(restore(|_| Some("[]".into()), |_| panic!("invalid ledger")).is_empty());
    }
}
