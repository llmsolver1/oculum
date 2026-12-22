//! One fetch and one Rune shader per source, shared by every level using it.
use super::{COMMON, Chain, SHADER_BYTES, ShaderSpec};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
use wasm_bindgen_futures::spawn_local;

enum State {
    Pending,
    Ready(ShaderSpec),
    Failed,
}
thread_local! {
    static SCENES: RefCell<HashMap<&'static str,State>>=RefCell::default();
    static DIRTY: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn waiting(key: &str) -> bool {
    DIRTY.replace(false)
        || SCENES.with_borrow(|s| matches!(s.get(key), Some(State::Pending)))
}

pub(super) fn retry(key: &str) {
    SCENES.with_borrow_mut(|s| {
        if matches!(s.get(key), Some(State::Failed)) {
            s.remove(key);
        }
    });
}

async fn download(url: &str, expected: usize) -> Option<ShaderSpec> {
    let file = crate::downloads::open(url, crate::downloads::Kind::Raw).await.ok()?;
    let source = String::from_utf8(file.bytes).ok()?;
    (source.len() == expected && source.contains("fn sdf(") && source.contains("fn paint("))
        .then(|| ShaderSpec::new(format!("{COMMON}\n{source}")))
}

fn start(c: &'static Chain) {
    let Some(&(_, expected)) = SHADER_BYTES.iter().find(|(key, _)| *key == c.shader) else {
        SCENES.with_borrow_mut(|s| s.insert(c.shader, State::Failed));
        return;
    };
    SCENES.with_borrow_mut(|s| s.insert(c.shader, State::Pending));
    spawn_local(async move {
        let state = download(c.wgsl, expected).await.map_or(State::Failed, State::Ready);
        SCENES.with_borrow_mut(|s| s.insert(c.shader, state));
        DIRTY.set(true);
    });
}

pub(super) fn request(c: &'static Chain) -> Result<Option<ShaderSpec>, ()> {
    let state = SCENES.with_borrow(|s| match s.get(c.shader) {
        Some(State::Ready(spec)) => Some(Ok(Some(spec.clone()))),
        Some(State::Failed) => Some(Err(())),
        Some(State::Pending) => Some(Ok(None)),
        None => None,
    });
    if let Some(result) = state {
        return result;
    }
    start(c);
    Ok(None)
}
