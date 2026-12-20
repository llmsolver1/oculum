//! One fetch and one Rune shader per source, shared by every level using it.
use super::{COMMON, Chain, SHADER_BYTES, ShaderSpec};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
};
use wasm_bindgen_futures::{JsFuture, spawn_local};

enum State {
    Pending { requested: bool },
    Ready(ShaderSpec),
    Failed,
}
thread_local! {
    static SCENES: RefCell<HashMap<&'static str,State>>=RefCell::default();
    static DIRTY: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    static QUEUE: RefCell<VecDeque<&'static Chain>> = RefCell::default();
    static WARMING: Cell<u8> = const { Cell::new(0) };
    static PIPELINES: RefCell<VecDeque<&'static str>> = RefCell::default();
    static SENT: RefCell<std::collections::BTreeSet<&'static str>> = RefCell::default();
    static LAST_COMPILE: Cell<f64> = const {Cell::new(0.)};
}

pub(super) fn waiting(key: &str) -> bool {
    DIRTY.replace(false)
        || SCENES.with_borrow(|s| matches!(s.get(key), Some(State::Pending { requested: true })))
}

pub(super) fn retry(key: &str) {
    SCENES.with_borrow_mut(|s| {
        if matches!(s.get(key), Some(State::Failed)) {
            s.remove(key);
        }
    });
}

async fn download(url: &str, expected: usize) -> Option<ShaderSpec> {
    for (attempt, delay) in [0, 350, 1000].into_iter().enumerate() {
        if delay > 0 {
            crate::web::sleep(delay).await;
        }
        let path = if attempt == 0 {
            url.to_owned()
        } else {
            format!("{url}?attempt={attempt}")
        };
        let Some(resp) = crate::web::asset_response(&path, 30000).await else {
            continue;
        };
        if resp.status() != 200 {
            continue;
        }
        let Ok(body) = resp.text() else {
            continue;
        };
        let Ok(body) = JsFuture::from(body).await else {
            continue;
        };
        let Some(source) = body.as_string() else {
            continue;
        };
        if source.len() == expected && source.contains("fn sdf(") && source.contains("fn paint(") {
            return Some(ShaderSpec::new(format!("{COMMON}\n{source}")));
        }
    }
    None
}

/// Replace queued work on navigation. A direct click can always start a fetch
/// immediately, or attach to a warm-up already in flight.
pub(super) fn preload(priority: &[usize], all: &'static [Chain]) {
    let mut queue = VecDeque::new();
    for &i in priority {
        if let Some(c) = all.get(i) {
            queue.push_back(c);
        }
    }
    // Request GPU compilation for the active rail only. Unrelated sources
    // can download cheaply without evicting the reader's pipelines.
    PIPELINES.set(queue.iter().map(|chain| chain.shader).collect());
    if !crate::web::save_data() {
        queue.extend(
            all.iter()
                .enumerate()
                .filter(|(i, _)| !priority.contains(i))
                .map(|(_, c)| c),
        );
    }
    QUEUE.set(queue);
    pump();
}

pub(super) fn prepare_next(tx: &mut rune::Tx) {
    let now = crate::perf::now();
    if PIPELINES.with_borrow(VecDeque::is_empty) {
        return;
    }
    if now - LAST_COMPILE.get() < 180. {
        tx.wake_after(std::time::Duration::from_millis(180));
        return;
    }
    while let Some(key) = PIPELINES.with_borrow_mut(VecDeque::pop_front) {
        if SENT.with_borrow(|seen| seen.contains(key)) {
            continue;
        }
        let pending = SCENES.with_borrow(|scenes| match scenes.get(key) {
            Some(State::Ready(spec)) => {
                tx.prewarm_shader(spec.clone());
                SENT.with_borrow_mut(|seen| seen.insert(key));
                LAST_COMPILE.set(now);
                crate::perf::mark("scene-prewarmed", 1.);
                false
            }
            Some(State::Pending { .. }) => true,
            _ => false,
        });
        if pending {
            PIPELINES.with_borrow_mut(|q| q.push_front(key));
        }
        if !PIPELINES.with_borrow(VecDeque::is_empty) {
            tx.wake_after(std::time::Duration::from_millis(if pending {
                50
            } else {
                180
            }));
        }
        break;
    }
}

fn pump() {
    while WARMING.get() < 2 {
        let Some(c) = QUEUE.with_borrow_mut(VecDeque::pop_front) else {
            break;
        };
        if SCENES.with_borrow(|s| s.contains_key(c.shader)) {
            continue;
        }
        start(c, false);
    }
}

fn start(c: &'static Chain, requested: bool) {
    let Some(&(_, expected)) = SHADER_BYTES.iter().find(|(key, _)| *key == c.shader) else {
        SCENES.with_borrow_mut(|s| s.insert(c.shader, State::Failed));
        return;
    };
    SCENES.with_borrow_mut(|s| s.insert(c.shader, State::Pending { requested }));
    if !requested {
        WARMING.set(WARMING.get() + 1);
    }
    spawn_local(async move {
        let spec = download(c.wgsl, expected).await;
        SCENES.with_borrow_mut(|s| {
            let active = matches!(s.remove(c.shader), Some(State::Pending { requested: true }));
            if let Some(spec) = spec {
                s.insert(c.shader, State::Ready(spec));
            } else if active {
                // A failed speculative fetch must never poison the first click.
                s.insert(c.shader, State::Failed);
            }
            if active {
                DIRTY.set(true);
            }
        });
        if !requested {
            WARMING.set(WARMING.get() - 1);
            pump();
        }
    });
}

pub(super) fn request(c: &'static Chain) -> Result<Option<ShaderSpec>, ()> {
    let state = SCENES.with_borrow_mut(|s| match s.get_mut(c.shader) {
        Some(State::Ready(spec)) => Some(Ok(Some(spec.clone()))),
        Some(State::Failed) => Some(Err(())),
        Some(State::Pending { requested }) => {
            *requested = true;
            Some(Ok(None))
        }
        None => None,
    });
    if let Some(result) = state {
        return result;
    }
    start(c, true);
    Ok(None)
}
