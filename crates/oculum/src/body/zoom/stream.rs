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
}

pub(super) fn waiting(key: &str) -> bool {
    DIRTY.replace(false)
        || SCENES.with_borrow(|s| matches!(s.get(key), Some(State::Pending { requested: true })))
}

/// The shader, if it has been fetched.
pub(super) fn ready(key: &str) -> Option<ShaderSpec> {
    SCENES.with_borrow(|s| match s.get(key) {
        Some(State::Ready(spec)) => Some(spec.clone()),
        _ => None,
    })
}

pub(super) fn retry(key: &str) {
    SCENES.with_borrow_mut(|s| {
        if matches!(s.get(key), Some(State::Failed)) {
            s.remove(key);
        }
    });
}

/// A text file, once it passes `valid`. Three attempts.
pub(super) async fn text(url: &str, valid: impl Fn(&str) -> bool) -> Option<String> {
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
        if valid(&source) {
            return Some(source);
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

fn pump() {
    while WARMING.get() < 2 {
        let Some(c) = QUEUE.with_borrow_mut(VecDeque::pop_front) else {
            break;
        };
        if c.mesh.is_some() {
            // Only its script; the scene is large and waits until the guide is opened.
            let _ = super::guide::request(c);
            continue;
        }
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
        let valid = |s: &str| s.len() == expected && s.contains("fn sdf(") && s.contains("fn paint(");
        let spec = text(c.wgsl, valid).await.map(|source| ShaderSpec::new(format!("{COMMON}\n{source}")));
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
