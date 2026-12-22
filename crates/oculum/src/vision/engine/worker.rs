use super::*;
use js_sys::{Array, Float64Array, Uint8Array};
use std::cell::Cell;
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{MessageEvent, Worker, WorkerOptions, WorkerType};

enum Job {
    Base(VisionScene),
    Field(Key, u64),
}

impl Job {
    fn params(&self, need_maps: bool) -> Float64Array {
        match self {
            Self::Base(scene) => Float64Array::from(&[scene.idx() as f64][..]),
            Self::Field(k, _) => {
                let m = k.model;
                Float64Array::from(
                    &[
                        ScenarioId::ALL
                            .iter()
                            .position(|&id| id == m.scenario)
                            .unwrap() as f64,
                        m.t,
                        (m.aura == AuraMode::Tia) as u8 as f64,
                        (m.side == Side::Left) as u8 as f64,
                        (m.affected == MonocularEye::OS) as u8 as f64,
                        Eye::ALL.iter().position(|&eye| eye == k.eye).unwrap() as f64,
                        k.fov as f64,
                        need_maps as u8 as f64,
                        k.shimmer,
                    ][..],
                )
            }
        }
    }
}

#[wasm_bindgen]
pub fn vision_job(p: Vec<f64>) -> Array {
    let reply = Array::new();
    let plane = |bytes: Vec<u8>| reply.push(&Uint8Array::from(bytes.as_slice()).buffer());
    if p.len() == 1 {
        plane(raster::render_scene_base(VisionScene::ALL[p[0] as usize]));
        return reply;
    }
    let key = Key {
        model: Model {
            scenario: ScenarioId::ALL[p[0] as usize],
            t: p[1],
            aura: if p[2] == 0. {
                AuraMode::Aura
            } else {
                AuraMode::Tia
            },
            side: if p[3] == 0. { Side::Right } else { Side::Left },
            affected: if p[4] == 0. {
                MonocularEye::OD
            } else {
                MonocularEye::OS
            },
        },
        eye: Eye::ALL[p[5] as usize],
        fov: p[6] as i32,
        shimmer: p[8],
    };
    let (field, maps) = key.compute(p[7] != 0.);
    plane(field);
    if let Some(maps) = maps {
        plane(maps.od);
        plane(maps.os);
        reply.push(&maps.caption.into());
        reply.push(&maps.time.into());
        for m in [maps.metrics.0, maps.metrics.1, maps.metrics.2] {
            reply.push(&Float64Array::from(
                &[
                    m.central30_loss_pct,
                    m.full_field_loss_pct,
                    m.lesion_count as f64,
                    m.affected_area_deg2,
                    m.mean_glow,
                    m.peak_glow,
                ][..],
            ));
        }
    }
    reply
}

fn accept(s: &mut AppState, job: Job, a: Array) -> Option<()> {
    let plane = |i, w, h| {
        let bytes = Uint8Array::new(&a.get(i));
        (bytes.length() as usize == w * h * 4).then(|| bytes.to_vec())
    };
    let metrics = |i| {
        let v = a.get(i).dyn_into::<Float64Array>().ok()?;
        (v.length() == 6).then(|| FieldMetrics {
            central30_loss_pct: v.get_index(0),
            full_field_loss_pct: v.get_index(1),
            lesion_count: v.get_index(2) as usize,
            affected_area_deg2: v.get_index(3),
            mean_glow: v.get_index(4),
            peak_glow: v.get_index(5),
        })
    };
    match job {
        Job::Base(scene) => {
            let (w, h) = (2 * SCENE_W, 2 * SCENE_H);
            s.caches.scene_base[scene.idx()].set(w as u32, h as u32, plane(0, w, h)?);
        }
        Job::Field(key, sequence) => {
            let field = plane(0, FIELD_N, FIELD_N)?;
            let maps = if a.length() == 1 {
                s.vision.maps(key)?
            } else {
                Maps {
                    od: plane(1, PERIM_W * 2, PERIM_H * 2)?,
                    os: plane(2, PERIM_W * 2, PERIM_H * 2)?,
                    caption: a.get(3).as_string()?,
                    time: a.get(4).as_string()?,
                    metrics: (metrics(5)?, metrics(6)?, metrics(7)?),
                }
                .upload()
            };
            s.vision.insert(key, sequence, field, maps);
        }
    }
    Some(())
}

// One request in flight. Intermediate slider positions never enter the worker queue.
pub(super) struct Client {
    port: Worker,
    pending: Option<(Job, f64)>,
    reply: Rc<Cell<Option<Result<Array, ()>>>>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.port.set_onmessage(None);
        self.port.set_onerror(None);
        self.port.terminate();
    }
}

impl Client {
    fn open() -> Result<Self, JsValue> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        options.set_name("OCULUM Vision Lab");
        let port = Worker::new_with_options("./vision.js", &options)?;
        let reply = Rc::new(Cell::new(None));
        let slot = reply.clone();
        let message = Closure::new(move |e: MessageEvent| {
            slot.set(Some(e.data().dyn_into::<Array>().map_err(|_| ())));
        });
        let slot = reply.clone();
        let error = Closure::new(move |e: web_sys::Event| {
            e.prevent_default();
            slot.set(Some(Err(())));
        });
        let client = Self {
            port,
            pending: None,
            reply,
            _message: message,
            _error: error,
        };
        client
            .port
            .set_onmessage(Some(client._message.as_ref().unchecked_ref()));
        client
            .port
            .set_onerror(Some(client._error.as_ref().unchecked_ref()));
        client.port.post_message(&wasm_bindgen::module())?;
        Ok(client)
    }
}

fn update(s: &mut AppState, t: f64, tx: &mut Tx) -> Option<bool> {
    let mut changed = false;
    if let Some(client) = &mut s.vision.client {
        if let Some(reply) = client.reply.take() {
            let (job, _) = client.pending.take()?;
            accept(s, job, reply.ok()?)?;
            changed = true;
        } else if let Some((_, start)) = &client.pending {
            if t - start > 30. {
                return None;
            }
            tx.wake_after(std::time::Duration::from_millis(32));
            return Some(
                s.mode == Mode::Vision
                    && (visible(s).is_none()
                        || s.caches.scene_base[s.vision_scene.idx()].size().0 < 2),
            );
        }
    }
    let scene = if s.mode == Mode::Simulation {
        VisionScene::Night
    } else {
        s.vision_scene
    };
    let job = if s.caches.scene_base[scene.idx()].size().0 < 2 {
        Job::Base(scene)
    } else if s.mode == Mode::Simulation {
        return Some(changed);
    } else {
        let key = Key::current(s);
        if s.vision.select(key) {
            return Some(changed | std::mem::take(&mut s.vision_dirty));
        }
        if visible(s).is_some() && t - s.last_vision_refresh < 0.25 {
            tx.wake_after(std::time::Duration::from_millis(32));
            return Some(changed);
        }
        s.last_vision_refresh = t;
        Job::Field(key, s.vision.sequence)
    };
    let params = job.params(s.vision.maps(Key::current(s)).is_none());
    if s.vision.client.is_none() {
        s.vision.client = Some(Client::open().ok()?);
    }
    let client = s.vision.client.as_mut()?;
    client.port.post_message(&params).ok()?;
    client.pending = Some((job, t));
    tx.wake_after(std::time::Duration::from_millis(32));
    Some(true)
}

pub(crate) fn poll(s: &mut AppState, t: f64, tx: &mut Tx) -> bool {
    if !matches!(s.mode, Mode::Vision | Mode::Simulation) || s.vision.failed {
        return false;
    }
    update(s, t, tx).unwrap_or_else(|| {
        s.vision.client = None;
        s.vision.failed = true;
        true
    })
}
