//! The worker owns persistent storage. Manual prefetch uses the same verified objects
//! as the renderer, with HTTP-cache fallback when the page has no controlling worker.
use std::cell::RefCell;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};

type Event = (usize, Result<(u32, bool), ()>);
thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

async fn prefetch(url: &str, expected: u32) -> Option<(u32, bool)> {
    let window = web_sys::window()?;
    let worker = crate::web::service_worker_active();
    let request = if worker {
        format!("offline-step?asset={}", js_sys::encode_uri_component(url))
    } else {
        url.to_owned()
    };
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str(&request))
        .await
        .ok()?
        .dyn_into()
        .ok()?;
    if !response.ok() {
        return None;
    }
    if worker {
        return (response.status() == 204).then_some((
            expected,
            response.headers().has("X-Atlas-Hit").unwrap_or(false),
        ));
    }
    let bytes = JsFuture::from(response.array_buffer().ok()?).await.ok()?;
    (js_sys::Uint8Array::new(&bytes).length() == expected).then_some((expected, false))
}

pub fn spawn(idx: usize, spec: &super::BlockSpec) {
    let (url, expected) = (spec.url, spec.bytes);
    spawn_local(async move {
        let result = prefetch(url, expected).await.ok_or(());
        EVENTS.with_borrow_mut(|q| q.push((idx, result)));
    });
}

pub fn drain() -> Vec<Event> {
    EVENTS.take()
}
