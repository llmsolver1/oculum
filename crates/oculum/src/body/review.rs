//! Wasm-only QA bridge. One command at a time; render acknowledges only a
//! matching full-resolution frame. No navigation or controls in the DOM.
use super::*;
use js_sys::Reflect;
use serde_json::json;
use std::cell::Cell;
use wasm_bindgen::JsValue;

struct Case {
    group: &'static str,
    title: String,
    load: Box<dyn Fn(&mut Body) -> bool>,
}

#[derive(Default)]
pub(super) struct Cases(Vec<Case>);

impl Cases {
    pub(super) fn add(
        &mut self,
        group: &'static str,
        title: impl Into<String>,
        load: impl Fn(&mut Body) -> bool + 'static,
    ) {
        self.0.push(Case {
            group,
            title: title.into(),
            load: Box::new(load),
        });
    }

    fn collect() -> Self {
        let mut cases = Self::default();
        for (i, &(name, _, _)) in SYSTEMS.iter().enumerate() {
            cases.add("overview", name, move |b| {
                b.load_system(i);
                true
            });
        }
        tree::review(&mut cases);
        systems::review(&mut cases);
        muscles::review(&mut cases);
        plates::review(&mut cases);
        for (i, title) in [
            "Eye muscles",
            "Orbital blood supply",
            "Motor & sensory nerves",
            "Both eyes → chiasm",
            "MR male",
            "MR female",
        ]
        .into_iter()
        .enumerate()
        {
            cases.add("orbit", title, move |b| {
                let mut app = AppState::new();
                if i < 4 {
                    connections(&mut app, i);
                } else {
                    mri_model(&mut app, i == 5);
                }
                *b = app.body;
                b.only.is_some()
            });
        }
        for (i, &(name, _, _)) in REGIONS.iter().enumerate() {
            cases.add("regions", name, move |b| {
                b.region(i);
                b.layers = true;
                true
            });
        }
        for (i, &(_, title, _, _)) in LAYERS.iter().enumerate() {
            cases.add("layers", title, move |b| {
                b.layers = true;
                if i != 0 {
                    b.toggle(i);
                    b.toggle(0);
                }
                b.mask() == 1 << i
            });
        }
        // The legacy Scenes panel lists FMA concepts across systems.
        let mut names = std::collections::BTreeSet::new();
        for (_, _, terms) in SYSTEMS.iter() {
            names.extend(terms.iter().map(String::as_str));
        }
        for (_, concepts) in scene_groups() {
            names.extend(concepts.iter().map(String::as_str));
        }
        for name in names {
            if let Some(c) = catalog()
                .concepts
                .iter()
                .find(|c| c.name == name && !c.elements.is_empty())
            {
                cases.add("concepts", name, move |b| {
                    b.layers = true;
                    b.scenes = true;
                    b.isolate(c.elements.clone());
                    b.only.is_some()
                });
            }
        }
        for (i, p) in catalog().parts.iter().enumerate() {
            if landmarks::available(i) {
                cases.add("landmarks", &p.name, move |b| {
                    b.inspect(vec![i]);
                    b.pan[0] = -0.09;
                    if p.name.starts_with("Vertebra ")
                        || p.name.ends_with("(C1)")
                        || p.name.ends_with("(C2)")
                    {
                        b.angles = [2.72, 0.88];
                    } else if p.name.ends_with("of foot") || p.name.ends_with("metatarsal bone") {
                        b.angles = [0., 1.18];
                    }
                    b.landmarks = true;
                    true
                });
            }
        }
        cases
    }
}

thread_local! {
    static CASES: Cases = Cases::collect();
    static STARTED: Cell<bool> = const { Cell::new(false) };
    static PENDING: Cell<Option<(usize, bool)>> = const { Cell::new(None) };
}

fn publish(name: &str, data: serde_json::Value) {
    Reflect::set(&js_sys::global(), &name.into(), &data.to_string().into()).unwrap();
}

pub(super) fn poll(b: &mut Body, tx: &mut Tx) -> bool {
    tx.wake_after(std::time::Duration::from_millis(32));
    if let Some(error) = &b.error {
        if let Some((index, _)) = PENDING.take() {
            publish("__reviewResult", json!({ "index": index, "error": error }));
        } else if !STARTED.get() {
            publish("__reviewBootError", json!(error));
        }
    }
    let global = js_sys::global();
    let key = JsValue::from_str("__reviewCommand");
    let Some(index) = Reflect::get(&global, &key).ok().and_then(|v| v.as_f64()) else {
        return false;
    };
    Reflect::set(&global, &key, &JsValue::NULL).unwrap();
    let index = index as usize;
    CASES.with(|cases| {
        let Some(case) = cases.0.get(index) else {
            publish(
                "__reviewResult",
                json!({ "index": index, "error": "unknown scene" }),
            );
            return false;
        };
        // Reuse Rune's texture across the sweep and keep dimensions for plate fitting.
        let previous = std::mem::replace(b, Body::new());
        b.size = previous.size;
        b.stage = previous.stage;
        let loaded = (case.load)(b);
        b.pixels = previous.pixels;
        b.flight = None;
        PENDING.set(Some((index, loaded)));
        tx.instant();
        true
    })
}

pub(super) fn ready(b: &Body) {
    if !STARTED.replace(true) {
        CASES.with(|cases| {
            let list: Vec<_> = cases.0.iter().enumerate().map(|(index, case)| {
                json!({ "index": index, "group": case.group, "title": case.title })
            }).collect();
            publish("__reviewManifest", json!(list));
        });
    }
    let Some((index, loaded)) = PENDING.take() else {
        return;
    };
    let [w, h] = b.size;
    let mut expected = vec![false; catalog().parts.len() + 1];
    let visible = b.visible();
    for &i in &visible {
        expected[i + 1] = true;
    }
    let mut hits = vec![0u32; expected.len()];
    let (mut pixels, mut invalid) = (0, 0);
    let mut bounds = [w, h, 0, 0];
    for (offset, bytes) in b.ids.chunks_exact(4).enumerate() {
        let id = u32::from_le_bytes(bytes.try_into().unwrap()) as usize;
        if id == 0 {
            continue;
        }
        if !expected.get(id).copied().unwrap_or(false) {
            invalid += 1;
            continue;
        }
        hits[id] += 1;
        pixels += 1;
        let (x, y) = (offset as u32 % w, offset as u32 / w);
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x),
            bounds[3].max(y),
        ];
    }
    let ids: Vec<_> = hits
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .map(|(id, _)| id)
        .collect();
    let error = if !loaded {
        Some("scene loader did not resolve")
    } else if b.ids.len() != (w * h * 4) as usize {
        Some("incomplete GPU ID buffer")
    } else if invalid != 0 {
        Some("unexpected GPU IDs")
    } else if pixels == 0 {
        Some("blank GPU ID buffer")
    } else {
        None
    };
    publish(
        "__reviewResult",
        json!({
            "index": index, "error": error, "size": b.size, "expected": visible.len(),
            "pixels": pixels, "invalid": invalid, "ids": ids, "bounds": (pixels > 0).then_some(bounds),
            "key": format!("{:016x}", b.key)
        }),
    );
}
