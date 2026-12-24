//! Minimal line icon set for the atlas shell. Paths are 24×24 outline strokes in the
//! current text colour, drawn as 1.5–1.8 px editorial line icons.

use rune::{Color, El, Icon, icon};

macro_rules! outline {
    ($name:ident, $path:literal) => {
        pub static $name: Icon = Icon {
            name: concat!("atlas-", stringify!($name)),
            view: 24.,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" d=""#,
                $path,
                r#""/>"#
            ),
        };
    };
}

outline!(SEARCH, "M11 4a7 7 0 1 0 0 14a7 7 0 1 0 0-14M16.5 16.5L21 21");
outline!(HELP, "M12 21a9 9 0 1 0 0-18a9 9 0 1 0 0 18M9.2 9a2.9 2.9 0 0 1 5.7 0c0 2-2.9 2.7-2.9 4.4M12 17h.01");
outline!(FULLSCREEN, "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5");
pub static MORE: Icon = Icon {
    name: "atlas-more",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2.7" stroke-linecap="round" d="M5 12h.01M12 12h.01M19 12h.01"/>"#,
};
outline!(LAYERS, "M12 3L3 8l9 5l9-5zM3 12l9 5l9-5M3 16l9 5l9-5");
outline!(BACK, "M14 6l-6 6l6 6M8 12h12");
outline!(ADJUST, "M4 8h9M17 8h3M13 8a2 2 0 1 0 4 0a2 2 0 1 0-4 0M4 16h3M11 16h9M7 16a2 2 0 1 0 4 0a2 2 0 1 0-4 0");
outline!(CHEVRON_DOWN, "M6 9l6 6l6-6");
outline!(CHEVRON_RIGHT, "M9 6l6 6l-6 6");
outline!(CHEVRON_UP, "M6 15l6-6l6 6");
outline!(ARROW_RIGHT, "M5 12h14M13 6l6 6l-6 6");
outline!(CLOSE, "M6 6l12 12M6 18L18 6");
outline!(SLIDERS, "M4 7h10M18 7h2M4 17h2M10 17h10M14 5v4M8 15v4");
outline!(TAG, "M3 12V4h8l9 9l-8 8zM8 8h.01");
outline!(LOCATOR, "M12 21s7-6.2 7-11.5A7 7 0 1 0 5 9.5C5 14.8 12 21 12 21zM12 11a2 2 0 1 0 0-4a2 2 0 0 0 0 4");
outline!(PULSE, "M3 12h4l2.5-6l4 12l2.5-6H21");
outline!(SOUND, "M4 10v4h3l4 4V6l-4 4H4zM16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11");
outline!(IMAGE, "M4 4h16v16H4zM4 15l5-5l4 4l2-2l5 5M9 9h.01");
outline!(BOOK, "M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2zM6 17h13M8 7h8M8 11h6");
outline!(BOOKMARK, "M6 3h12v18l-6-4l-6 4z");
outline!(TRASH, "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6");
outline!(REPLAY, "M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4");
outline!(RESTORE, "M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4M12 8v4l3 2");
outline!(SHIELD, "M12 3l8 3v6c0 4.5-3.2 7.6-8 9c-4.8-1.4-8-4.5-8-9V6zM9 12l2 2l4-4");
outline!(COMPASS, "M12 21a9 9 0 1 0 0-18a9 9 0 1 0 0 18M15.5 8.5l-2 5l-5 2l2-5z");
outline!(EYE, "M2 12s4-6 10-6s10 6 10 6s-4 6-10 6S2 12 2 12zM12 15a3 3 0 1 0 0-6a3 3 0 0 0 0 6");
outline!(CLEAN, "M4 4h16v16H4zM4 9h16M4 15h16M9 4v16M15 4v16");
outline!(INFO, "M12 21a9 9 0 1 0 0-18a9 9 0 1 0 0 18M12 11v6M12 7h.01");
outline!(SPARK, "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z");
outline!(PLUS, "M12 5v14M5 12h14");
outline!(MINUS, "M5 12h14");
outline!(DOWNLOAD, "M12 4v11M7 11l5 5l5-5M4 20h16");
outline!(REFERENCE, "M5 5h14v14H5zM8 9h8M8 13h5");
outline!(SYSTEMS, "M4 6h7v6H4zM13 6h7v6h-7zM4 14h7v6H4zM13 14h7v6h-7z");
outline!(PAUSE, "M9 6v12M15 6v12");
outline!(PLAY, "M8 5.5v13l10.5-6.5z");

pub fn ic(icon_: &'static Icon, size: f32, color: Color) -> El {
    icon(icon_, size).color(color)
}

// Reference-atlas additions: brand emblem, panel collapse and 14 organ/system glyphs.
pub static BRAND: Icon = Icon {
    name: "atlas-brand",
    view: 24.,
    // An open eye (oculus): two lid arcs that stop short of the corners, the iris and pupil.
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><path d="M2.4 12.6C5.5 7.3 9 5.5 12 5.5s6.5 1.8 9.6 7.1"/><path d="M4.2 13.9c2.6 3.1 5.2 4.6 7.8 4.6s5.2-1.5 7.8-4.6"/><circle cx="12" cy="12.1" r="3.9"/></g><circle cx="12" cy="12.1" r="1.6" fill="currentColor"/>"#,
};
outline!(SIDE_PANEL, "M3 4h18v16H3zM14.5 4v16");
outline!(HEART_ORGAN, "M12 20.5C8.8 18.3 4 14.6 4 10.2A4 4 0 0 1 12 7a4 4 0 0 1 8 3.2c0 4.4-4.8 8.1-8 10.3z");
outline!(LUNG_ORGAN, "M12 3v10m0 0c0 4-3 7-5.5 7C4.5 20 4 18 4 15.5V9c0-2 1.5-3 3.5-2.3C9.5 7.4 10.8 9.2 12 13Zm0 0c0 4 3 7 5.5 7 2 0 2.5-2 2.5-4.5V9c0-2-1.5-3-3.5-2.3C14.5 7.4 13.2 9.2 12 13Z");
outline!(BRAIN_ORGAN, "M9 5a3 3 0 0 0-3 3 3 3 0 0 0-2 5 3 3 0 0 0 4 3 3 3 0 0 0 4-1V6a3 3 0 0 0-3-1Zm6 0a3 3 0 0 1 3 3 3 3 0 0 1 2 5 3 3 0 0 1-4 3 3 3 0 0 1-4-1V6a3 3 0 0 1 3-1Z");
outline!(MUSCLE_ORGAN, "M5 6c3-2 5 0 5 4s2 8 9 8M8 4c-2 3-2 6 0 9M15 20c3-1 5-4 5-8");
outline!(SKULL_ORGAN, "M12 3a8 8 0 0 0-8 8c0 3 1.5 5 4 6v3h8v-3c2.5-1 4-3 4-6a8 8 0 0 0-8-8ZM9 11a1.6 1.6 0 1 0 0 .1M15 11a1.6 1.6 0 1 0 0 .1M12 15v2");
outline!(STOMACH_ORGAN, "M8 4c0 4 1 6 4 6 4 0 8 2 8 6s-4 5-8 4-6-4-6-8c0-3 1-5 2-8Z");
outline!(KIDNEY_ORGAN, "M9 4C5 4 4 8 4 11c0 5 3 9 6 9 2 0 3-2 3-4 0-2-1-3-1-5s1-3 1-4c0-2-1-3-4-3Zm6 1c2 0 3 2 3 4");
outline!(EYE_ORGAN, "M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12Zm10 3a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z");
outline!(GLAND_ORGAN, "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 3v5m0 8v5M5 8l4 2m6 4 4 2M19 8l-4 2m-6 4-4 2");
outline!(LYMPH_ORGAN, "M12 3v6m0 6v6M7 7a3 3 0 1 0 0 6 3 3 0 0 0 0-6Zm10 4a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z");
outline!(SPLEEN_ORGAN, "M14 4c4 1 6 5 5 10s-5 7-9 6-6-4-5-9 4-8 9-7Z");
outline!(REPRO_ORGAN, "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 3v5m-4 11 3 3m5-3-3 3");
outline!(CONNECTIVE_ORGAN, "M4 7h6l4 5h6M4 17h6l3-4M14 7h6");
outline!(SKIN_ORGAN, "M4 6c3 1 5-1 8 0s5 1 8 0v12c-3 1-5-1-8 0s-5 1-8 0ZM8 10h.01M12 13h.01M16 10h.01");
