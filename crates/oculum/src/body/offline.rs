//! The offline copy: a button with its size, progress, cancel and the result. Used by the
//! Offline workspace and the sheet of the same name. It starts only when the reader presses it.
use super::*;
use crate::downloads::{self, CopyState};

pub(super) fn open(s: &mut AppState) {
    s.body.offline = true;
    s.body.phone = phone::Sheet::None;
}

pub(crate) fn megabytes(bytes: u64) -> String {
    match bytes as f64 / 1e6 {
        mb if mb >= 10. => format!("{mb:.0} MB"),
        mb => format!("{mb:.1} MB"),
    }
}

/// What the copy is doing, in one or two sentences.
fn message(c: &downloads::Copy) -> String {
    let size = megabytes(c.progress.of_bytes);
    let known = c.progress.of_bytes > 0;
    match c.state {
        _ if !c.possible => "This browser cannot keep an offline copy here. Private windows and pages without HTTPS do not allow it.".into(),
        CopyState::None if c.outdated => "The atlas has changed since you saved it. Update the copy to use it offline. Only changed files are downloaded.".into(),
        CopyState::None if known => format!("Save the whole atlas in this browser: the app, all models, scans and historical plates. {size}. Files you have already opened are not downloaded again."),
        CopyState::None => "Save the whole atlas in this browser: the app, all models, scans and historical plates.".into(),
        CopyState::Running => format!("{} of {size} · {} of {} files", megabytes(c.progress.bytes), c.progress.files, c.progress.of_files),
        CopyState::Done => {
            let lasting = match c.lasting {
                Some(false) => " The browser may remove it when it runs low on storage.",
                _ => "",
            };
            format!("The whole atlas is saved. It opens in this browser without a connection.{lasting}")
        }
        CopyState::Incomplete => format!("Some files could not be downloaded: {} of {} are saved. Check the connection and continue.", c.progress.files, c.progress.of_files),
        CopyState::Full => format!("The browser has no room for more. {} of {size} are saved. Free some storage and continue.", megabytes(c.progress.bytes)),
    }
}

fn action(c: &downloads::Copy) -> &'static str {
    match c.state {
        CopyState::Running => "Cancel",
        CopyState::Done => "Check the files",
        CopyState::Incomplete | CopyState::Full => "Continue",
        CopyState::None if c.outdated => "Update the copy",
        CopyState::None => "Save for offline use",
    }
}

thread_local! {
    /// The state the card showed last.
    static SHOWN: std::cell::Cell<Option<CopyState>> = const { std::cell::Cell::new(None) };
}

/// Message, progress and button.
pub(crate) fn card(w: f32) -> El {
    let c = downloads::copy();
    SHOWN.set(Some(c.state));
    let running = c.state == CopyState::Running;
    let mut card = col().w(w).gap(12.).child(lead(message(&c)));
    if running || matches!(c.state, CopyState::Incomplete | CopyState::Full) {
        card = card.child(crate::shell::cards::progress_line(c.progress.fraction(), w, 4., GOLD));
    }
    if c.possible {
        card = card.child(row().child(chip(action(&c), !running, move |_| {
            if running { downloads::cancel_copy() } else { downloads::start_copy() }
        })));
    }
    card.child(para(
        "Links to other sites still need a connection. Clearing this site's data removes the copy.",
        11.,
        MUTED,
    ))
}

/// The card shows something that is no longer true, or soon will not be.
pub(crate) fn changing() -> bool {
    stale(&downloads::copy(), SHOWN.get())
}

/// The last file ends the run between two looks, so the state on the card counts too.
fn stale(c: &downloads::Copy, shown: Option<CopyState>) -> bool {
    c.state == CopyState::Running || (c.possible && c.progress.of_bytes == 0) || shown != Some(c.state)
}

pub(super) fn panel(w: f32, h: f32, cx: &mut Cx<AppState>) -> El {
    if changing() {
        cx.wake_at_unix(cx.unix_ms() + 250);
    }
    let width = (w - 32.).min(430.);
    el().w_full().h_full().fill(BG).center().child(
        col().w(width).max_h(h - 16.).padding(18.).gap(14.).fill(PANEL).radius(15.)
            .child(heading("OFFLINE COPY", |s| s.body.offline = false))
            .child(card(width - 36.))
            .child(chip("Back to Explore", false, |s| s.body.offline = false)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::{Copy, Progress};

    #[test]
    fn every_state_says_what_happened_and_what_to_do() {
        let progress = Progress { files: 12, of_files: 270, bytes: 41_000_000, of_bytes: 291_000_000, fetched: 0 };
        let at = |state, outdated, possible| Copy { state, progress, outdated, lasting: Some(false), possible };
        let text = |c: &Copy| (message(c), action(c));
        assert!(text(&at(CopyState::None, false, true)).0.contains("291 MB"));
        assert_eq!(text(&at(CopyState::None, true, true)).1, "Update the copy");
        assert_eq!(text(&at(CopyState::Running, false, true)), ("41 MB of 291 MB · 12 of 270 files".into(), "Cancel"));
        assert!(text(&at(CopyState::Done, false, true)).0.contains("may remove it"));
        assert_eq!(text(&at(CopyState::Incomplete, false, true)).1, "Continue");
        assert!(text(&at(CopyState::Full, false, true)).0.contains("no room"));
        assert!(text(&at(CopyState::None, false, false)).0.contains("cannot keep"));
        // The end of a run is drawn once more, and then the card rests.
        for end in [CopyState::Done, CopyState::Incomplete, CopyState::Full] {
            assert!(stale(&at(end, false, true), Some(CopyState::Running)));
            assert!(!stale(&at(end, false, true), Some(end)));
        }
    }
}
