//! One in-flight download and one validated, decoded result per MRI file.
use crate::{state::AppState, theme::*};
use rune::{El, RetainedRegion, col, el};
use std::{cell::OnceCell, rc::Rc};

pub(crate) struct Asset<T> {
    result: OnceCell<Result<Rc<T>, ()>>,
    status: RetainedRegion,
}

impl<T: 'static> Asset<T> {
    pub(crate) fn request(
        slot: &mut Option<Rc<Self>>,
        #[cfg(all(target_arch = "wasm32", not(test)))] url: &'static str,
        #[cfg(any(not(target_arch = "wasm32"), test))] bytes: &'static [u8],
        decode: impl FnOnce(Vec<u8>) -> Option<T> + 'static,
    ) -> Rc<Self> {
        if let Some(asset) = slot
            && !matches!(asset.result.get(), Some(Err(())))
        {
            return asset.clone();
        }
        let asset = Rc::new(Self {
            result: OnceCell::new(),
            status: RetainedRegion::new(),
        });
        *slot = Some(asset.clone());
        #[cfg(any(not(target_arch = "wasm32"), test))]
        let _ = asset
            .result
            .set(decode(bytes.to_vec()).map(Rc::new).ok_or(()));
        #[cfg(all(target_arch = "wasm32", not(test)))]
        {
            let target = asset.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = fetch(url)
                    .await
                    .ok()
                    .and_then(decode)
                    .map(Rc::new)
                    .ok_or(());
                let _ = target.result.set(result);
                target.status.invalidate();
            });
        }
        asset
    }

    pub(crate) fn ready(&self) -> Option<Rc<T>> {
        self.result.get()?.as_ref().ok().cloned()
    }

    // Re-enter the selection action with mutable app state only while this
    // loading view is mounted. A late response cannot reopen a closed viewer.
    pub(crate) fn loading(
        self: &Rc<Self>,
        name: &'static str,
        resume: fn(&mut AppState),
        exit: fn(&mut AppState),
    ) -> El {
        let asset = self.clone();
        self.status
            .view("mri-download", move |_: &AppState, _| {
                let mut panel = col().w_full().h_full().fill(BG).center().gap(12.);
                panel = match asset.result.get() {
                    None => panel.child(txt(format!("Loading {name}…"), 14., 600., TEXT)),
                    Some(Err(())) => panel
                        .child(txt(format!("Could not load {name}."), 14., 600., TEXT))
                        .child(button("Retry", true, resume).size(140., 38.)),
                    Some(Ok(_)) => return el().key("mri-ready").on_mount(move |s, _| resume(s)),
                };
                panel.child(button("Exit", false, exit).size(140., 38.))
            })
            .w_full()
            .h_full()
    }
}

#[cfg(all(target_arch = "wasm32", not(test)))]
async fn fetch(url: &str) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or("Missing window")?;
    let response = JsFuture::from(window.fetch_with_str(url))
        .await?
        .dyn_into::<web_sys::Response>()?;
    if !response.ok() {
        return Err("MRI unavailable".into());
    }
    let buffer = JsFuture::from(response.array_buffer()?).await?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

#[cfg(test)]
#[test]
fn completion_resumes_the_mounted_view_without_user_input() {
    use super::{Study, Volume};
    use rune::{Env, Runtime};
    let asset = Rc::new(Asset {
        result: OnceCell::new(),
        status: RetainedRegion::new(),
    });
    let mut state = AppState::new();
    state.mri = Some(Study {
        female: true,
        isolated: 4,
        pending: Some(asset.clone()),
        viewer: None,
    });
    let mut runtime = Runtime::new(
        state,
        |s, _| {
            let study = s.mri.as_ref().unwrap();
            if let Some(asset) = &study.pending {
                asset.loading("MRI", |s| s.mri.as_mut().unwrap().load(), |_| {})
            } else {
                let viewer = study.viewer.as_ref().unwrap();
                assert_eq!(viewer.volume.sample(viewer.cursor).1, 4);
                el().key("loaded")
            }
        },
        (400., 400.),
        Env::new(true, 1.),
    );
    runtime.frame(0.);
    assert!(
        asset
            .result
            .set(Ok(Volume::request(true).ready().unwrap()))
            .is_ok()
    );
    assert!(asset.status.invalidate());
    runtime.frame(0.1);
    runtime.frame(0.2);
    assert!(
        runtime
            .elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("loaded"))
    );
}
