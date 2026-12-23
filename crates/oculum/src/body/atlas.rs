//! Reference-style atlas surface for the whole-body workspace: minimal masthead with
//! Male/Female reference switch, transparent SYSTEMS rail, map markers/labels, editorial reading
//! card, floating hint, scale ruler and zoom/recenter pill. Legacy study workspaces still render
//! through `body/phone.rs` / the legacy body view when `Body::overview` is false.

use super::*;
pub(super) mod related;
mod location;
pub(super) mod annotations;
mod board;
mod detail_control;
mod pieces;
mod signs;
use crate::shell::icons::{
    ARROW_RIGHT, BACK, BRAIN_ORGAN, BRAND, CHEVRON_DOWN, CHEVRON_UP, CLOSE, CONNECTIVE_ORGAN, EYE_ORGAN,
    FULLSCREEN, GLAND_ORGAN, HEART_ORGAN, HELP, KIDNEY_ORGAN, LAYERS as ICON_LAYERS,
    LUNG_ORGAN, LYMPH_ORGAN, MINUS, MORE, MUSCLE_ORGAN, PLUS, REPRO_ORGAN, RESTORE, SEARCH,
    SIDE_PANEL, SKIN_ORGAN, SKULL_ORGAN, SPLEEN_ORGAN, STOMACH_ORGAN,
};
use crate::shell::SheetKind;
use crate::state::AppState;
use rune::{Color, El, Family, ScrollSpec, Shape, TextStyle, canvas, col, el, icon, row, text};
use super::content::{CutRailDef, ExploreDef, LabelDef, OrganRailDef, PartQuery, RailItemDef, RailTo, SummaryDef};
pub(super) use super::content::ExploreTo as Explore;

fn sans(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("Source Sans 3"))
}
fn sans_lh(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("Source Sans 3")).lh(size * 1.48)
}
fn serif(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("Newsreader")).tracking(-size * 0.036)
}
fn ink() -> Color { Color::srgb(0xf8f5ef) }
fn quiet() -> Color { Color::srgb(0xd0d5df) }
fn tint() -> Color { Color::srgb(0xffd5ba) }
fn rim() -> Color { Color::srgb(0xcdd8e6).alpha(0.155) }
fn float_fill() -> Color { Color::srgb(0x101217).alpha(0.94) }
fn btn_round(glyph: &'static rune::Icon, label: &'static str, size: f32, on_press: impl Fn(&mut AppState) + 'static) -> El {
    el()
        .role("button")
        .label(label)
        .focusable(true)
        .size(size, size)
        .center()
        .radius(size * 0.5)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.14))
        .press_fill(Color::srgb(0xfff2e4).alpha(0.07))
        .child(icon(glyph, (size * 0.50).clamp(16.0, 21.0)).color(Color::srgb(0xccd0d8)))
        .on_press(move |s: &mut AppState| on_press(s))
}

fn side_inset(w: f32) -> f32 {
    if w < 760.0 { 10.0 } else if w <= 1120.0 { 17.0 } else { 31.0 }
}

pub(super) fn contrast_area(s: &AppState, w: f32, h: f32) -> [f32; 4] {
    if !s.body.overview || s.ui.clean { return [0.; 4]; }
    let (left, _, width) = rail_frame(w, h);
    let rail = if w >= 760. && !s.ui.atlas_rail_folded { left + width } else { 0. };
    let card = if w >= 760. && (s.body.selected.is_some() || s.body.zoom.active) {
        card_x(w)
    } else { w };
    [w, h, rail, card]
}

/// Size of the control for detail, on a desktop and on a phone.
pub(super) const DETAIL_CONTROL: [[f32; 2]; 2] = [[220., 40.], [40., 40.]];
/// The controls at the bottom right: where the row is, and the control for detail in it or above.
#[derive(Clone, Copy, Debug)]
struct BottomRow {
    /// Without the control for detail.
    width: f32,
    right: f32,
    gap: f32,
    detail: DetailPlace,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum DetailPlace {
    /// Left of the button for labels.
    InRow,
    /// Above the row, with the same right edge: left and top.
    Above([f32; 2]),
}
fn bottom_row(s: &AppState, w: f32, h: f32, compact: bool) -> BottomRow {
    let z = &s.body.zoom;
    let open = z.active || s.body.selected.is_some() || s.body.only.is_some();
    let gap = if compact { 6. } else { 9. };
    let round = if compact { 38. } else { 42. };
    let walks = !z.active && s.body.specimen_view().is_some_and(|v| v.walk) && !zoom::calm();
    let mut width = match (z.active, compact) {
        (true, true) => round * 2. + 36. + 73. + gap * 3.,
        (true, false) => 232.,
        (false, true) => 36. + 73. + round + gap * 2.,
        (false, false) => 181.,
    };
    if walks || z.active && z.replays() {
        width += round + gap;
    }
    if !compact && annotations::pages(s).1 > 1 {
        width += 80. + gap;
    }
    let right = if compact { w - 10. } else { w - side_inset(w) };
    // What the row must not touch: the list on the left, and the hint in the middle.
    let [_, _, rail, _] = contrast_area(s, w, h);
    let hint = !open && s.body.atlas_system.is_none();
    let free = (rail + 12.).max(if hint { w * 0.5 + 165. } else { 0. });
    let [dw, dh] = DETAIL_CONTROL[usize::from(compact)];
    let detail = if !compact && right - width - gap - dw >= free {
        DetailPlace::InRow
    } else {
        // The ruler, or the sheet of a phone, is part of what it stands on.
        let top = match (compact, z.active) {
            (true, true) => h - mobile_card_height(h) - 52.,
            (true, false) => mobile_card_top(s, h).map_or(h - 20., |top| top - 10.) - 42.,
            _ if open => h - 114.,
            _ => h - 77.,
        };
        DetailPlace::Above([right - dw, top - gap - dh])
    };
    BottomRow { width, right, gap, detail }
}
/// The corner that labels keep out of. In the row the control is below all of them.
fn detail_corner(s: &AppState, w: f32, h: f32, compact: bool) -> [f32; 4] {
    match bottom_row(s, w, h, compact).detail {
        DetailPlace::Above([x, y]) => [x - 8., y - 8., f32::MAX, f32::MAX],
        DetailPlace::InRow => [w, h, w, h],
    }
}

/// Dark edges under the rail, the card and the header of a mesh guide, whose pictures can be
/// bright there. The other scenes darken their own light (`legibility.wgsl`, same distances).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn scrim([w, h, left, right]: [f32; 4]) -> El {
    const STRIP: f32 = 2.;
    let mut shape = Shape::new();
    if w <= 0. {
        return canvas(shape);
    }
    let ink = Color::srgb(0x07080c);
    let margin = (w * 0.168).clamp(103., 260.);
    let fade = |from: f32, to: f32, v: f32| {
        let t = ((v - from) / (to - from)).clamp(0., 1.);
        0.72 * (1. - t * t * (3. - 2. * t))
    };
    // How dark it is so far from an edge that is covered up to `solid`.
    let mut edge = |solid: f32, reach: f32, strip: &dyn Fn(f32, f32) -> [f32; 4]| {
        shape = std::mem::take(&mut shape).rounded_rect(strip(0., solid), 0., ink.alpha(0.72));
        for i in 0..(reach / STRIP).ceil() as u32 {
            let at = i as f32 * STRIP;
            shape = std::mem::take(&mut shape).rounded_rect(strip(solid + at, STRIP), 0., ink.alpha(fade(0., reach, at + STRIP * 0.5)));
        }
    };
    if left > 0. {
        edge(left.round(), margin, &|at, size| [at, 0., size, h]);
    }
    if right < w {
        edge((w - right).round(), margin * 0.6, &|at, size| [w - at - size, 0., size, h]);
    }
    edge(40., 40., &|at, size| [0., at, w, size]);
    canvas(shape).absolute(0., 0.).size(w, h)
}

/// A view that only a GPU can draw, on a device that merely simulates one.
#[cfg(target_arch = "wasm32")]
fn slow_offer(middle: f32, h: f32, compact: bool) -> El {
    let width = if compact { 300. } else { 340. };
    col().key("slow-offer").absolute(middle - width * 0.5, h * if compact { 0.24 } else { 0.38 }).w(width).items_center().gap(14.)
        .child(crate::theme::para("This view is a 3D model. Your device has no graphics card for it, so drawing takes long, and the page may stutter meanwhile.", 13., tint()))
        .child(
            el().role("button").label("Draw in 3D (slow on this device)").focusable(true).h(40.).px(18.).center().radius(20.)
                .fill(Color::srgb(0xedb694))
                .child(text("Draw in 3D (slow on this device)").font(sans(13., 550.)).color(Color::srgb(0x1c1919)))
                .on_press(|s: &mut AppState| zoom::scene::decide(&s.body.zoom, true)),
        )
}
#[cfg(target_arch = "wasm32")]
fn slow_stop(middle: f32, h: f32, compact: bool) -> El {
    let width = 300.;
    row().key("slow-stop").absolute(middle - width * 0.5, if compact { 132. } else { h - 84. }).w(width).center().gap(10.)
        .child(el().padding(8.).radius(8.).fill(float_fill()).child(text("Drawing in 3D, slowly").font(sans(12., 450.)).color(tint())))
        .child(
            el().role("button").label("Stop drawing").focusable(true).h(34.).px(14.).center().radius(17.).fill(float_fill()).border(1., rim())
                .child(text("Stop drawing").font(sans(12., 520.)).color(ink()))
                .on_press(|s: &mut AppState| zoom::scene::decide(&s.body.zoom, false)),
        )
}

/* ----------------------------- geometry helpers --------------------------- */

pub(super) use oculum_stage::reproject::rotate_vec;

fn project(s: &AppState, anchor: [f32; 3], w: f32, h: f32) -> (f32, f32) {
    let b = &s.body;
    let [px, py, pz, half, yaw, pitch, panx, pany] = b.preview().map_or_else(||b.pose(),|(_,pose)|pose);
    let half = b.view_half(half, w, h);
    let [sx, sy] = b.shift(w,h);
    let v = rotate_vec([anchor[0] - px, anchor[1] - py, anchor[2] - pz], yaw, pitch);
    let x = v[0] / (half * (w / h).max(0.2)) + panx + sx;
    let y = v[1] / half + pany + sy;
    ((x * 0.5 + 0.5) * w, (0.5 - y * 0.5) * h)
}

/* --------------------------- catalog group helpers ------------------------ */

fn select_parts(query: &PartQuery) -> Vec<usize> {
    let layers = tables().layer_list(&query.layers);
    let (y_min, y_max) = query.y_range();
    let names = &search_index().parts;
    catalog()
        .parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            if !layers.contains(&p.layer) || !query.source.accepts(p) {
                return None;
            }
            let name = &names[i].0;
            if !query.require.iter().all(|t| name.contains(t)) {
                return None;
            }
            if !query.any.is_empty() && !query.any.iter().any(|t| name.contains(t)) {
                return None;
            }
            if query.exclude.iter().any(|t| name.contains(t)) {
                return None;
            }
            let cy = (p.bounds[0][1] + p.bounds[1][1]) * 0.5;
            ((y_min..=y_max).contains(&cy)).then_some(i)
        })
        .collect()
}

/// Those of `parts` that the male (0) or female (1) body has.
fn of_body(variant: u8, mut parts: Vec<usize>) -> Vec<usize> {
    parts.retain(|&i| catalog().parts[i].fits(variant));
    parts
}

fn bounds_center(parts: &[usize]) -> Option<[f32; 3]> {
    if parts.is_empty() {
        return None;
    }
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for &i in parts {
        let b = catalog().parts.get(i)?.bounds;
        for k in 0..3 {
            lo[k] = lo[k].min(b[0][k]);
            hi[k] = hi[k].max(b[1][k]);
        }
    }
    Some([
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    ])
}

fn beautify(name: &str) -> String {
    let mut out = name.to_string();
    if let Some(c) = out.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    out
}

/* ---------------------------------- labels -------------------------------- */

struct LabelSpec {
    title: &'static str,
    left: bool,
    group: Vec<usize>,
}

fn labels_cache() -> &'static Vec<LabelSpec> {
    oculum_content::derive(|reg| {
        catalogue::<LabelDef>()
            .iter()
            .map(|d| {
                LabelSpec {
                    title: reg.text(&d.title),
                    left: d.left,
                    group: select_parts(&d.parts),
                }
            })
            .collect()
    })
}

/// Vertical packing of label pills `(x, width, wanted_y)`: each stays at its marker height
/// when it can, moves below earlier pills it overlaps horizontally, and is dropped (`None`)
/// rather than pushed past `bottom` or over another pill.
pub(super) fn pack_labels(slots: &[(f32, f32, f32)], top: f32, bottom: f32, row_h: f32) -> Vec<Option<f32>> {
    const GAP: f32 = 4.0;
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by(|&a, &b| slots[a].2.total_cmp(&slots[b].2).then(a.cmp(&b)));
    let mut out = vec![None; slots.len()];
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    for i in order {
        let (x, width, wanted) = slots[i];
        let mut y = wanted.max(top);
        // Placed pills are visited in rising y, so one pass settles each move.
        placed.sort_by(|a, b| a.2.total_cmp(&b.2));
        for &(px, pw, py) in &placed {
            let beside = x + width + GAP <= px || px + pw + GAP <= x;
            if !beside && y < py + row_h && py < y + row_h {
                y = py + row_h;
            }
        }
        if y <= bottom {
            out[i] = Some(y);
            placed.push((x, width, y));
        }
    }
    out
}

fn labels_els(s: &AppState, w: f32, h: f32, compact: bool) -> Vec<El> {
    let center_x = w * 0.5;
    struct Placed<'a> {
        spec: &'a LabelSpec,
        group: Vec<usize>,
        px: f32,
        py: f32,
        x: f32,
        y: f32,
        width: f32,
    }
    let mut placed: Vec<Placed> = Vec::new();
    for spec in labels_cache() {
        let group = of_body(s.body.variant, spec.group.clone());
        let Some(anchor) = bounds_center(&group) else { continue };
        let (px, py) = project(s, anchor, w, h);
        if !px.is_finite() || !py.is_finite() || px < -40.0 || px > w + 40.0 || py < 40.0 || py > h - 16.0 {
            continue;
        }
        let title = spec.title;
        let est_w = if compact {
            (title.len() as f32 * 8.2 + 14.0).clamp(58.0, 132.0)
        } else {
            (title.len() as f32 * 9.8 + 18.0).clamp(64.0, 190.0)
        };
        let x = if compact {
            (px + 10.0).min(w - est_w - 6.0).max(6.0)
        } else if spec.left {
            (center_x - 88.0 - est_w).max(side_inset(w) + 8.0)
        } else {
            (center_x + 92.0).min(w - est_w - side_inset(w) - 8.0)
        };
        placed.push(Placed { spec, group, px, py, x, y: py - 16.0, width: est_w });
    }
    // Keep labels near their markers without overlaps; labels that cannot fit are left out.
    let row_h = if compact { 30.0 } else { 31.0 };
    let top_limit = if compact { 94.0 } else { 72.0 };
    let bottom_limit = h - if compact { 124.0 } else { 88.0 };
    let slots: Vec<(f32, f32, f32)> = placed.iter().map(|p| (p.x, p.width, p.y)).collect();
    let packed = pack_labels(&slots, top_limit, bottom_limit, row_h);
    let placed: Vec<Placed> = placed
        .into_iter()
        .zip(packed)
        .filter_map(|(p, y)| y.map(|y| Placed { y, ..p }))
        .collect();
    let mut out = Vec::new();
    for p in placed {
        let title = p.spec.title;
        let group = p.group;
        let rep = group.first().copied();
        let dot = el()
            .absolute(p.px - 2.0, p.py - 2.0)
            .w(4.0)
            .h(4.0)
            .radius(2.0)
            .fill(Color::srgb(0xede3d4).alpha(0.85));
        let pill = el()
            .role("button")
            .label(title)
            .focusable(true)
            .absolute(p.x, p.y)
            .h(30.0)
            .px(4.0)
            .center_y()
            .fill(float_fill()).radius(6.)
            .hover_fill(Color::srgb(0x292124))
            .child(
                text(title)
                    .font(serif(if compact { 15.0 } else { (w * 0.0128).clamp(16.5, 20.0) }, 410.0))
                    .color(Color::srgb(0xfffaf3))
                    .single_line(),
            )
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                if let Some(i) = rep {
                    crate::body::atlas_open_group(s, group.clone(), title.to_string(), Some(i));
                }
                tx.instant();
            });
        out.push(dot);
        out.push(pill);
    }
    out
}

/* ------------------------------ system entries ---------------------------- */

fn entries_for(key: &str, variant: u8) -> Vec<(String, Vec<usize>)> {
    let Some(sys) = ATLAS_SYSTEMS.iter().find(|s| s.key == key) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for spec in sys
        .entries
        .iter()
        .filter(|e| e.variant.is_none_or(|v| v.index() == variant))
    {
        let group = of_body(variant, select_parts(&spec.parts));
        let title = tr(&spec.title);
        if !group.is_empty() && !out.iter().any(|(t, _)| t == title) {
            out.push((title.to_string(), group));
        }
    }
    // Fill with additional unique primary names if a curated system had few entries.
    if !sys.curated_only && out.len() < 6 {
        let mut seen: Vec<String> = out.iter().map(|(t, _)| t.to_ascii_lowercase()).collect();
        for (i, p) in catalog().parts.iter().enumerate() {
            if !p.primary() || !p.fits(variant) {
                continue;
            }
            let bit = 1 << p.layer;
            if sys.mask & bit == 0 || (key == "reproductive" && variant == 1 && p.layer != 18) {
                continue;
            }
            let n = p.name.to_ascii_lowercase();
            if seen.iter().any(|t| t == &n) {
                continue;
            }
            seen.push(n);
            out.push((beautify(&p.name), vec![i]));
            if out.len() >= 12 {
                break;
            }
        }
    }
    out
}

/// Curated rail entries (title, parts) of atlas system `system` for a body variant.
/// Built lazily per system: prebuilding all systems for both variants made the first
/// click on a body system do avoidable main-thread work.
pub(super) fn system_entries(variant: u8, system: usize) -> &'static [(String, Vec<usize>)] {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<(u8, usize), &'static [(String, Vec<usize>)]>> =
            RefCell::new(HashMap::new());
    }
    let variant = variant.min(1);
    if let Some(rows) = CACHE.with_borrow(|c| c.get(&(variant, system)).copied()) {
        return rows;
    }
    let Some(sys) = ATLAS_SYSTEMS.get(system) else { return &[] };
    let rows = related::extend(sys.key, variant, entries_for(sys.key, variant));
    let rows: &'static [(String, Vec<usize>)] = Box::leak(rows.into_boxed_slice());
    CACHE.with_borrow_mut(|c| {
        c.insert((variant, system), rows);
    });
    rows
}

/// A structure row of a system rail or tray: rendered preview, title, opens the structure.
fn entry_row(s: &AppState, system: usize, entry: usize, title: &str, group: &'static [usize], compact: bool) -> El {
    let color = system_color(ATLAS_SYSTEMS[system].key);
    let preview = match super::thumbs::get(s.body.variant, system, entry) {
        Some(pixels) => el().size(super::thumbs::SIDE, super::thumbs::SIDE).pixels(&pixels),
        // Until the studio has rendered it: a quiet placeholder in the system colour.
        None => el()
            .size(super::thumbs::SIDE, super::thumbs::SIDE)
            .center()
            .child(el().size(7.0, 7.0).radius(3.5).fill(color.alpha(0.55))),
    };
    let title_owned = title.to_string();
    let row_el = row()
        .role("button")
        .label(title.to_string())
        .focusable(true)
        .w_full()
        .min_h(if compact { 46.0 } else { 40.0 })
        .py(4.0)
        .px(if compact { 10.0 } else { 6.0 })
        .gap(if compact { 12.0 } else { 10.0 })
        .center_y()
        .radius(11.0)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.07))
        .child(preview)
        .child(
            text(title.to_string())
                .font(serif(if compact { 16.0 } else { RAIL_ITEM }, 411.0).tracking(-0.17))
                .color(Color::srgb(0xe5e4e1))
                .grow(1.0)
                .min_w(0.0)
                .wrap_anywhere(),
        )
        .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
            s.ui.atlas_tray = false;
            crate::body::atlas_open_group(s, group.to_vec(), title_owned.clone(), group.first().copied());
            tx.instant();
        });
    spotlight_on_hover(row_el, group.to_vec(), title.to_string())
}

/// Hovering a rail row lights its structure on the stage and names it there.
fn spotlight_on_hover(row: El, mut group: Vec<usize>, title: String) -> El {
    group.sort_unstable();
    group.dedup();
    row.on_hover_change(move |s: &mut AppState, inside: bool, tx: &mut rune::Tx| {
        let b = &mut s.body;
        if inside && !group.is_empty() {
            b.spotlight = Some((group.clone(), title.clone()));
        } else if b.spotlight.as_ref().is_some_and(|(_, t)| *t == title) {
            b.spotlight = None;
        }
        tx.instant();
    })
}

/// The name of the structure under a hovered rail row, pinned beside it on the stage.
fn spotlight_label(s: &AppState, w: f32, h: f32) -> Option<El> {
    let (group, title) = s.body.spotlight.as_ref()?;
    let anchor = bounds_center(group)?;
    let (px, py) = project(s, anchor, w, h);
    if !px.is_finite() || !py.is_finite() || px < 0.0 || px > w || py < 50.0 || py > h - 30.0 {
        return None;
    }
    let [_,_,rail,card] = contrast_area(s,w,h);
    let left = rail + 12.;
    let right = card - 12.;
    let est = (title.chars().count() as f32 * 10.1 + 18.).min(right-left);
    if est < 60. || py < 80. || py > h-54. { return None; }
    let x = if px + 26. + est <= right { px + 26. } else { px - 26. - est };
    let x = x.clamp(left,(right-est).max(left));
    Some(
        el().key("spotlight-label")
            .absolute(0.0, 0.0)
            .size(w, h)
            .child(
                el().absolute(px - 6.0, py - 6.0)
                    .size(12.0, 12.0)
                    .radius(6.0)
                    .border(1.5, Color::srgb(0xfffaf3).alpha(0.9))
                    .center()
                    .child(el().size(4.0, 4.0).radius(2.0).fill(Color::srgb(0xfffaf3))),
            )
            .child(
                el().absolute(x, py - 16.).max_w(right-x).h(32.).center_y().px(7.).radius(7.).fill(float_fill())
                    .child(text(title.clone()).font(serif(19.0, 410.0))
                        .color(Color::srgb(0xfffaf3)).min_w(0.).single_line()),
            ),
    )
}

/* ------------------------------ icon / colors ----------------------------- */

fn system_icon(key: &str) -> &'static rune::Icon {
    match ATLAS_SYSTEMS.iter().find(|s| s.key == key).map_or("", |s| s.icon) {
        "heart" => &HEART_ORGAN,
        "lung" => &LUNG_ORGAN,
        "brain" => &BRAIN_ORGAN,
        "muscle" => &MUSCLE_ORGAN,
        "skull" => &SKULL_ORGAN,
        "stomach" => &STOMACH_ORGAN,
        "kidney" => &KIDNEY_ORGAN,
        "eye" => &EYE_ORGAN,
        "gland" => &GLAND_ORGAN,
        "lymph" => &LYMPH_ORGAN,
        "spleen" => &SPLEEN_ORGAN,
        "repro" => &REPRO_ORGAN,
        "connective" => &CONNECTIVE_ORGAN,
        _ => &SKIN_ORGAN,
    }
}

fn system_color(key: &str) -> Color {
    Color::srgb(
        ATLAS_SYSTEMS
            .iter()
            .find(|s| s.key == key)
            .map_or(0x9db0bd, |s| s.color),
    )
}

/// The one-line description of an atlas system, by key.
fn system_description(key: &str) -> String {
    ATLAS_SYSTEMS
        .iter()
        .find(|s| s.key == key)
        .map_or("", |s| s.description)
        .to_string()
}

fn organ_summary(title: &str, layer: usize) -> String {
    let t = title.to_ascii_lowercase();
    let words = organs::words(title);
    let key = LAYERS.get(layer).map(|l| l.0);
    if let Some(rule) = catalogue::<SummaryDef>()
        .iter()
        .filter(|r| r.layers.is_empty() || r.layers.iter().any(|l| Some(l.as_str()) == key))
        .find(|r| r.equals.contains(&t) || organs::says(&words, &r.words))
    {
        if let Some(text) = &rule.text {
            return tr(text).to_string();
        }
        if let Some(key) = &rule.system {
            return system_description(key);
        }
    }
    LAYERS
        .get(layer)
        .map(|l| l.3)
        .or_else(|| ATLAS_SYSTEMS.first().map(|s| s.description))
        .unwrap_or_default()
        .to_string()
}

/// The explore action for a structure (`title`, the selected part's `name` and `layer`, and
/// how many parts the open structure has), with its button text. `None`: nothing deeper, so
/// no button: a button that does nothing is worse than none.
pub(super) fn explore_target(
    title: &str,
    name: &str,
    layer: usize,
    members: usize,
) -> Option<(Explore, &'static str)> {
    let text = format!("{title} {name}").to_ascii_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    // Whole words or word starts ("bronch" matches "bronchus", never the middle of a word).
    if let Some((i,label))=super::zoom::target(layer,&words) {
        return Some((Explore::Ladder(i),label));
    }
    let key = LAYERS.get(layer).map(|l| l.0);
    let rule = catalogue::<ExploreDef>().iter().find(|r| {
        members >= r.min_members.unwrap_or_default()
            && (r.layers.is_empty() || r.layers.iter().any(|k| Some(k.as_str()) == key))
            && ((r.words.is_empty() && r.stems.is_empty())
                || words.iter().any(|w| {
                    r.words.iter().any(|exact| exact == *w) || r.stems.iter().any(|stem| w.starts_with(stem))
                }))
    })?;
    let default = match rule.to {
        Explore::Ladder(c) => super::zoom::chains().get(c)?.levels.first()?.title,
        Explore::Diagram(g) if super::micro::pages(g).is_empty() => return None,
        _ => &rule.key,
    };
    Some((rule.to, rule.label.as_ref().map_or(default, tr)))
}

/* --------------------------------- actions -------------------------------- */

fn open_search(s: &mut AppState, tx: &mut rune::Tx) {
    s.open_sheet(SheetKind::Search);
    tx.focus("shell-search-input", true);
    tx.instant();
}

fn open_sheet(s: &mut AppState, sheet: SheetKind) {
    s.ui.sheet = if s.ui.sheet == Some(sheet) { None } else { Some(sheet) };
}

/* ---------------------------------- chrome -------------------------------- */

/// Ends the opening animation: until then it asks for a view every 16 ms of real time.
#[cfg(test)]
pub(super) fn end_intro() {
    intro::finish();
}
/// Brand intro: the mark turns in, OCULUM writes on letter by letter, then a warm highlight
/// sweeps across the wordmark. It starts when the boot overlay begins to fade (before that
/// it would play unseen underneath it) and is skipped when the system asks for less motion.
mod intro {
    use std::cell::Cell;
    thread_local! {
        /// Last frame time (0 before the intro starts).
        static LAST: Cell<i64> = const { Cell::new(0) };
        /// Intro time played so far.
        static PLAYED: Cell<f32> = const { Cell::new(0.0) };
    }
    /// Longest step one frame may advance: a busy startup pauses the intro instead of
    /// skipping it.
    const MAX_STEP_MS: f32 = 120.0;
    /// Lets the boot overlay's 0.55 s ease-out fade mostly clear first, in milliseconds.
    pub const DELAY: f32 = 250.0;
    /// The mark turns in.
    pub const MARK: (f32, f32) = (0.0, 1100.0);
    /// Letter `i` writes on at `LETTERS.0 + i * LETTERS.1` for `LETTERS.2` ms.
    pub const LETTERS: (f32, f32, f32) = (420.0, 130.0, 760.0);
    /// The highlight reaches letter `i` at `SWEEP.0 + i * SWEEP.1`, lasting `SWEEP.2` ms.
    pub const SWEEP: (f32, f32, f32) = (1950.0, 105.0, 520.0);
    /// Total length in milliseconds, delay included.
    pub const LENGTH: f32 = DELAY + SWEEP.0 + 5.0 * SWEEP.1 + SWEEP.2;

    /// Advances one frame. `revealed`: the page is visible. Returns how long until the next
    /// frame is needed, or `None` once the intro has finished.
    pub fn tick(now_ms: i64, revealed: bool, reduced: bool) -> Option<i64> {
        if PLAYED.get() >= LENGTH {
            return None;
        }
        if !revealed {
            // Still under the boot overlay: check again shortly, without driving frames.
            return Some(100);
        }
        if reduced {
            PLAYED.set(LENGTH);
            LAST.set(now_ms.max(1));
            return None;
        }
        let last = LAST.replace(now_ms.max(1));
        if last != 0 {
            let step = ((now_ms - last) as f32).clamp(0.0, MAX_STEP_MS);
            PLAYED.set((PLAYED.get() + step).min(LENGTH));
        }
        (PLAYED.get() < LENGTH).then_some(16)
    }
    pub fn started() -> bool {
        LAST.get() != 0
    }
    /// Skips to its end.
    #[cfg(test)]
    pub fn finish() {
        LAST.set(1);
        PLAYED.set(LENGTH);
    }
    /// Changes with every step of the animation, and no more after it.
    pub fn stamp() -> (bool, u32) {
        (started(), PLAYED.get().to_bits())
    }
    fn local(delay: f32) -> f32 {
        PLAYED.get() - DELAY - delay
    }
    /// Eased 0..1 progress of a phase starting at `delay` lasting `length` ms.
    pub fn phase(delay: f32, length: f32) -> f32 {
        if !started() {
            // Hidden until the page is revealed; native renders (tests, tools) show the end.
            return if cfg!(target_arch = "wasm32") { 0.0 } else { 1.0 };
        }
        let t = (local(delay) / length).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }
    /// 0 → 1 → 0 hump over `length` ms from `delay` (the highlight passing).
    pub fn pulse(delay: f32, length: f32) -> f32 {
        if !started() {
            return 0.0;
        }
        let t = (local(delay) / length).clamp(0.0, 1.0);
        (t * std::f32::consts::PI).sin().powi(2)
    }
}

/// Advances the brand intro; the delay until it needs another frame, if any.
pub(super) fn intro_tick(now_ms: i64) -> Option<i64> {
    #[cfg(target_arch = "wasm32")]
    let (revealed, reduced) = (crate::web::page_revealed(), crate::web::reduced_motion());
    #[cfg(not(target_arch = "wasm32"))]
    let (revealed, reduced) = (true, false);
    intro::tick(now_ms, revealed, reduced)
}

/// Linear blend of two sRGB colours.
fn mix(a: u32, b: u32, t: f32) -> Color {
    let ch = |c: u32, shift: u32| ((c >> shift) & 0xff) as f32;
    let blend = |shift: u32| (ch(a, shift) + (ch(b, shift) - ch(a, shift)) * t.clamp(0.0, 1.0)).round() as u32;
    Color::srgb((blend(16) << 16) | (blend(8) << 8) | blend(0))
}

fn brand(s: &AppState, compact: bool) -> El {
    let _ = s;
    let mark_size = if compact { 19.0 } else { 28.0 };
    let mark = intro::phase(intro::MARK.0, intro::MARK.1);
    let turn = -std::f32::consts::FRAC_PI_2 * 1.5 * (1.0 - mark);
    let font = if compact { sans(16.0, 500.0) } else { serif(23.4, 430.0) };
    // Cap height sits above the line box centre: nudge the wordmark onto the mark's centre.
    let optical = if compact { 0.5 } else { 1.5 };
    let mut word = row().gap(0.0).center_y().mt(optical * 2.0);
    let (l0, l_step, l_len) = intro::LETTERS;
    let (s0, s_step, s_len) = intro::SWEEP;
    for (i, letter) in "OCULUM".chars().enumerate() {
        let k = i as f32;
        let p = intro::phase(l0 + l_step * k, l_len);
        let glow = intro::pulse(s0 + s_step * k, s_len);
        word = word.child(
            text(letter.to_string())
                .font(font.clone())
                .color(mix(0xf7f4ed, 0xf2c2a4, glow).alpha(p))
                .single_line()
                .transform_matrix([1.0, 0.0, 0.0, 1.0, 0.0, 9.0 * (1.0 - p)]),
        );
    }
    // The mark brightens with the sweep's first letters.
    let mark_glow = intro::pulse(s0 - 160.0, s_len + 120.0);
    row()
        .key("brand")
        .role("button")
        .label("OCULUM · return to the whole-body atlas")
        .focusable(true)
        .h(if compact { 34.0 } else { 36.0 })
        .gap(if compact { 6.0 } else { 11.0 })
        .center_y()
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.08))
        .child(
            icon(&BRAND, mark_size)
                .color(mix(0xf2c2a4, 0xffe3cc, mark_glow).alpha(mark))
                .rotate(turn)
                .scale(0.55 + 0.45 * mark),
        )
        .child(word)
        .on_press(|s: &mut AppState| crate::body::atlas_home(s))
}

fn reference_choice(label: &'static str, variant: u8, active: bool, compact: bool) -> El {
    let size = if compact { 12.0 } else { 15.0 };
    let _ = size;
    col()
        .role("button")
        .label(label)
        .focusable(true)
        // 34 pt tall even on phones: comfortable touch targets.
        .h(34.0)
        .gap(0.0)
        .center()
        .px(if compact { 4.0 } else { 5.0 })
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.06))
        .child(
            text(label)
                .font(sans(if compact { 11.6 } else { 15.0 }, if active { 520.0 } else { 448.0 }))
                .color(if active { Color::srgb(0xf2eee8) } else { Color::srgb(0xc0c0c8) })
                .single_line(),
        )
        .child(el().w_full().h(1.0).mt(2.0).fill(if active { tint() } else { Color::TRANSPARENT }))
        .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
            crate::body::atlas_set_variant(s, variant);
            tx.instant();
        })
}

fn reference_switch(s: &AppState, compact: bool) -> El {
    let male = s.body.variant == 0;
    row()
        .h(34.0)
        .gap(if compact { 4.0 } else { 10.0 })
        .center_y()
        // Keep the divider clear of the wordmark's last letter.
        .ml(if compact { 8.0 } else { 18.0 })
        .pl(if compact { 7.0 } else { 18.0 })
        .child(el().absolute(0.0, 8.0).w(1.0).h(18.0).fill(Color::srgb(0xf2ede3).alpha(0.22)))
        .child(reference_choice(caption("variant.male"), 0, male, compact))
        .child(reference_choice(caption("variant.female"), 1, !male, compact))
}

fn utility(s: &AppState, w: f32, compact: bool) -> El {
    let _ = s;
    let search: El = if compact {
        btn_round(&SEARCH, "Search anatomy", 34.0, |s| s.open_sheet(SheetKind::Search))
    } else {
        let width = (w * 0.159).clamp(205.0, 290.0);
        row()
            .key("search-pill")
            .role("button")
            .label("Search anatomy")
            .focusable(true)
            .h(41.0)
            .w(width)
            .px(14.0)
            .gap(10.0)
            .center_y()
            .radius(21.0)
            .fill(Color::srgb(0xd9e2fb).alpha(0.043))
            .backdrop_blur(quality::blur(22.0))
            .border(1.0, rim())
            .hover_fill(Color::srgb(0xfff2e4).alpha(0.08))
            .child(icon(&SEARCH, 18.0).color(Color::srgb(0xaeb4c0)))
            .child(text("Search anatomy").font(sans(13.7, 430.0)).color(quiet()).grow(1.0).min_w(0.0).single_line())
            .child(
                el().h(21.0).px(7.0).center().radius(6.0).fill(Color::srgb(0xe4eef8).alpha(0.06))
                    .child(text("Ctrl K").font(sans(10.7, 430.0)).color(Color::srgb(0xb8bec9)).single_line()),
            )
            .on_press(|s: &mut AppState, tx: &mut rune::Tx| open_search(s, tx))
    };
    let mut row_ = row()
        .h(41.0)
        .gap(if compact { 2.0 } else { 4.0 })
        .center_y()
        .child(search);
    if !compact {
        row_ = row_.child(btn_round(&HELP, "How to explore", 39.0, |s| open_sheet(s, SheetKind::Help)));
        row_ = row_.child(btn_round(&FULLSCREEN, "Full screen", 39.0, |s| {
            s.ui.sheet = None;
            crate::toggle_fullscreen_native_safe();
        }));
        row_ = row_.child(btn_round(&MORE, "More options", 39.0, |s| open_sheet(s, SheetKind::More)));
    } else {
        row_ = row_.child(btn_round(&HELP, "How to explore", 34.0, |s| s.open_sheet(SheetKind::Help)));
        row_ = row_.child(btn_round(&MORE, "More options", 34.0, |s| s.open_sheet(SheetKind::More)));
    }
    row_
}

fn top_bar(s: &AppState, w: f32, compact: bool) -> El {
    let side = side_inset(w);
    row()
        .key("atlas-top")
        .absolute(if compact { 0.0 } else { side }, if compact { 14.0 } else { 20.0 })
        .w(if compact { w } else { w - side * 2.0 })
        .h(if compact { 38.0 } else { 41.0 })
        .px(if compact { 10.0 } else { 0.0 })
        .center_y()
        .child(brand(s, compact))
        .child(reference_switch(s, compact))
        .child(el().grow(1.0))
        .child(utility(s, w, compact))
}

/* ---------------------------------- rail ---------------------------------- */

/// Header row height shared by every rail, so the back row, the SYSTEMS heading and the
/// fold button sit on one line whichever rail is showing.
const RAIL_HEADER_H: f32 = 38.0;
const RAIL_TOGGLE: f32 = 34.;
const RAIL_CLEARANCE: f32 = 16.;
// Two 6-point rail insets, the Back + Whole body group (162 points at
// the widest measured font metrics), a real gap and the fold hit area.
const MIN_RAIL_WIDTH: f32 = 12. + 162. + RAIL_CLEARANCE + RAIL_TOGGLE;

/// One frame for every desktop rail (whole body, system, structure): `(x, top, width)`.
/// Moving between them must never shift or resize the panel.
fn rail_frame(w: f32, h: f32) -> (f32, f32, f32) {
    let x = (side_inset(w) - 11.0).max(4.0);
    let top = (h * 0.4925 - 315.0).clamp(70.0, 132.0);
    let width = (w * 0.16).clamp(MIN_RAIL_WIDTH, 248.0);
    (x, top, width)
}

/// The desktop rail in its shared frame, or, folded, a pill in the same place that names
/// what the rail holds and opens it again.
fn rail_shell(s: &AppState, w: f32, h: f32, folded_label: &str, content: El) -> El {
    let (x, top, width) = rail_frame(w, h);
    if s.ui.atlas_rail_folded {
        return el().key("atlas-rail").absolute(x + 6.0, top).child(
            row()
                .role("button")
                .label(content::fill(caption("rail.show"), folded_label))
                .focusable(true)
                .key("choose-system")
                .h(36.0)
                .max_w(width)
                .px(15.0)
                .gap(9.0)
                .center_y()
                .radius(18.0)
                .fill(float_fill())
                .backdrop_blur(quality::blur(20.0))
                .border(1.0, rim())
                .hover_fill(Color::srgb(0x201d1c).alpha(0.9))
                .child(icon(&ICON_LAYERS, 16.0).color(Color::srgb(0xedeff5)))
                .child(text(folded_label.to_string()).font(sans(13.0, 430.0)).color(Color::srgb(0xedeff5)).single_line().min_w(0.0))
                .child(icon(&CHEVRON_DOWN, 13.0).color(Color::srgb(0xaeb4c0)))
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                    s.ui.atlas_rail_folded = false;
                    tx.instant();
                }),
        );
    }
    col()
        .key("atlas-rail")
        .absolute(x, top)
        .w(width)
        .min_w(0.0)
        .px(6.0)
        .child(content)
}

/// Rail header: the step-up row (or a heading) on the left, the fold button on the right.
fn rail_header(lead: El) -> El {
    row()
        .key("atlas-rail-header")
        .w_full()
        .h(RAIL_HEADER_H)
        .center_y()
        .gap(RAIL_CLEARANCE)
        .child(el().grow(1.0).min_w(0.0).child(lead))
        .child(rail_toggle())
}

/// The large serif title under a rail header.
fn rail_title(title: String, w: f32) -> El {
    text(title)
        .font(serif((w * 0.0215).clamp(24.0, 29.0), 420.0))
        .color(ink())
        .w_full()
        .wrap()
}

fn rail_toggle() -> El {
    el()
        .role("button")
        .label(caption("rail.hide"))
        .focusable(true)
        .size(RAIL_TOGGLE, RAIL_TOGGLE)
        .center()
        .radius(16.0)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
        .child(icon(&SIDE_PANEL, 16.0).color(Color::srgb(0xe5e4e1).alpha(0.78)))
        .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
            s.ui.atlas_rail_folded = !s.ui.atlas_rail_folded;
            tx.instant();
        })
}

fn whole_body_row(compact: bool) -> El {
    back_row(caption("rail.home"), compact).on_press(|s: &mut AppState| crate::body::atlas_home(s))
}

/// Inside a structure: back to the system it was opened from, else to the whole body.
fn up_row(s: &AppState, compact: bool) -> El {
    match s.body.atlas_parent.and_then(|i| ATLAS_SYSTEMS.get(i)) {
        Some(sys) => back_row(sys.title, compact).on_press(|s: &mut AppState| crate::body::atlas_up(s)),
        None => whole_body_row(compact),
    }
}

fn back_row(label: &'static str, compact: bool) -> El {
    row()
        .role("button")
        .label(label)
        .focusable(true)
        .h(if compact { 34.0 } else { 36.0 })
        .gap(6.0)
        .center_y()
        .px(4.0)
        .radius(10.0)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.08))
        .child(icon(&BACK, 14.0).color(Color::srgb(0xc1c5ce)))
        .child(text(label).font(sans(if compact { 13.0 } else { 14.0 }, 450.0).tracking(-0.168)).color(Color::srgb(0xd6d6d5)).single_line())
}

fn overview_rail(s: &AppState, w: f32, h: f32) -> El {
    let (_, top, _) = rail_frame(w, h);
    let row_h = (h * 0.052).clamp(36.0, 46.0);
    // Short windows (landscape tablets) scroll the list instead of clipping the lower systems.
    let list_h = (h - top - RAIL_HEADER_H - 16.0).max(row_h * 3.0);
    let mut list = col().w_full().gap(0.0).max_h(list_h).scroll(ScrollSpec { stick_bottom: false });
    for (i, sys) in ATLAS_SYSTEMS.iter().enumerate() {
        let active = s.body.atlas_system == Some(i) && s.body.only.is_none();
        list = list.child(
            row()
                .role("button")
                .label(sys.title)
                .focusable(true)
                .w_full()
                .h(row_h)
                .px(11.0)
                .gap(14.0)
                .center_y()
                .radius(13.0)
                .fill(if active { Color::srgb(0xfff2e4).alpha(0.07) } else { Color::TRANSPARENT })
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.065))
                .child(icon(system_icon(sys.key), 25.0).color(system_color(sys.key)))
                .child(
                    text(sys.title)
                        .font(sans((w * 0.0118).clamp(13.4, 15.0), 425.0))
                        .color(Color::srgb(0xd6d8dd))
                        .single_line(),
                )
                .a11y_selected(active)
                .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                    crate::body::atlas_open_system(s, i);
                    tx.instant();
                }),
        );
    }
    let heading = text(tables().rail.systems_heading)
        .font(sans(10.8, 570.0).tracking(1.55))
        .color(quiet())
        .single_line()
        .px(4.0);
    rail_shell(s, w, h, tables().rail.systems, col().w_full().gap(3.0).child(rail_header(heading)).child(list))
}

fn system_view_rail(s: &AppState, w: f32, h: f32) -> El {
    let compact = false;
    let idx = s.body.atlas_system.unwrap_or(0);
    let Some(sys) = ATLAS_SYSTEMS.get(idx) else { return overview_rail(s, w, h) };
    let entries = system_entries(s.body.variant, idx);
    let mut list = col().w_full().gap(0.0).scroll(ScrollSpec { stick_bottom: false });
    for (entry, (title, group)) in entries.iter().enumerate() {
        list = list.child(entry_row(s, idx, entry, title, group, compact));
    }
    let content = col()
        .w_full()
        .gap(6.0)
        .child(rail_header(whole_body_row(compact)))
        .child(rail_title(sys.title.to_string(), w))
        .child(el().h(4.0))
        .child(list.max_h((h - rail_frame(w,h).1 - 130.0).max(170.0)));
    rail_shell(s, w, h, sys.title, content)
}

/// A reduced-motion jump has no flight to mark its first frame as interactive.
/// Check the destination so opening a note or closing a map stays sharp.
fn navigate(s:&mut AppState, tx:&mut rune::Tx, action:impl FnOnce(&mut AppState)) {
    let position=|s:&AppState| {
        let z=&s.body.zoom;
        z.active.then_some((z.chain,z.level))
    };
    let before=position(s);
    action(s);
    if position(s)!=before {
        s.ui.annotation_page=0;
        s.body.moving_until=tx.unix_ms()+150;
    }
    tx.instant();
}

/// A rail link in the list face. `action` runs on press.
fn rail_link(label: impl Into<String>, active: bool, action: impl Fn(&mut AppState) + 'static) -> El {
    rail_item(label.into(), active).on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
        // The row may vanish with the view it opens, so its hover never ends: clear here.
        s.body.spotlight = None;
        s.ui.atlas_tray = false;
        navigate(s,tx,&action);
    })
}

/// A collapsible rail section: a heading in the accent with a chevron, then its links.
/// `bit` keys the reader's choice in `ui.atlas_sections`; it flips `open_default`.
fn rail_section(s: &AppState, bit: u32, title: &str, open_default: bool, rows: Vec<El>) -> El {
    let open = open_default ^ (s.ui.atlas_sections & (1 << bit) != 0);
    let head = row()
        .role("button")
        .label(title.to_string())
        .focusable(true)
        .expanded(open)
        .w_full()
        .min_h(30.0)
        .py(4.0)
        .px(6.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.05))
        .child(
            text(title.to_uppercase())
                .font(sans(11.5, 570.0).tracking(1.725).lh(15.0))
                .color(tint())
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
        .child(icon(if open { &CHEVRON_UP } else { &CHEVRON_DOWN }, 12.0).color(quiet()))
        .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
            s.ui.atlas_sections ^= 1 << bit;
            tx.instant();
        });
    let mut out = col().w_full().gap(2.0).child(head);
    if open {
        let mut list = col().w_full().gap(0.0);
        for r in rows {
            list = list.child(r);
        }
        out = out.child(list);
    }
    out
}

/// "Back" and "Whole body" side by side, as at the top of every inner rail.
fn back_and_home(back: impl Fn(&mut AppState) + 'static) -> El {
    row()
        .gap(14.0)
        .center_y()
        .child(back_row(caption("rail.back"), false).on_press(
            move |s:&mut AppState,tx:&mut rune::Tx| navigate(s,tx,&back)))
        .child(
            el().role("button")
                .label(caption("rail.home"))
                .focusable(true)
                .h(36.0)
                .px(4.0)
                .center()
                .radius(10.0)
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.08))
                .child(text(caption("rail.home")).font(sans(14.0, 450.0).tracking(-0.168)).color(Color::srgb(0xd6d6d5)).single_line())
                .on_press(|s: &mut AppState| crate::body::atlas_home(s)),
        )
}

/// An inner rail (structure, explore level): header, then sections. It sits in the same
/// frame as the whole-body and system rails, so the back arrow stays exactly where it was
/// when a reader steps in or out; long rails scroll below the header.
fn inner_rail(s: &AppState, w: f32, h: f32, folded_label: &str, lead: El, sections: Vec<El>) -> El {
    let (_, top, _) = rail_frame(w, h);
    let mut list = col().w_full().gap(22.0);
    for sec in sections {
        list = list.child(sec);
    }
    let content = col()
        .w_full()
        .gap(18.0)
        .child(rail_header(lead))
        .child(list.max_h((h - top - RAIL_HEADER_H - 40.0).max(180.0)).scroll(ScrollSpec { stick_bottom: false }));
    rail_shell(s, w, h, folded_label, content)
}

/// A part's name as a rail row: within "Liver" the "… of right lobe of liver" tail says
/// nothing new, so it goes; anything still long is cut at a word.
fn short_part_name(name: &str, organ: &str) -> String {
    let organ_word = organ
        .trim_start_matches("Left ")
        .trim_start_matches("Right ")
        .split_whitespace()
        .last()
        .unwrap_or("")
        .to_ascii_lowercase();
    let lower = name.to_ascii_lowercase();
    let mut out = name.to_string();
    if let Some(at) = lower.find(" of ") {
        if !organ_word.is_empty() && lower[at..].contains(&organ_word) && at >= 6 {
            out = name[..at].to_string();
        }
    }
    if out.chars().count() > 34 {
        let mut cut = String::new();
        for word in out.split_whitespace() {
            if cut.chars().count() + word.chars().count() + 1 > 32 {
                break;
            }
            if !cut.is_empty() {
                cut.push(' ');
            }
            cut.push_str(word);
        }
        out = cut + "…";
    }
    out
}

/// A curated rail item. A spotlight always uses the current group, including any
/// additional vessels shown around the heart.
fn curated_row(b: &Body, item: &'static RailItemDef) -> Option<El> {
    let label = tr(&item.label);
    let title = item.title.as_ref().map_or(label, tr);
    let mut group: Vec<_> = b
        .only
        .iter()
        .flatten()
        .copied()
        .filter(|&i| {
            let name = &search_index().parts[i].0;
            item.terms.iter().any(|term| name.contains(term))
        })
        .collect();
    group.sort_unstable();
    if let Some(focus)=station::get(&item.key) {
        let parts=focus.parts();
        let active=b.focused.as_ref().is_some_and(|f| f.station.title()==focus.title());
        let link=rail_link(label,active,move |s| {
            station::open(&mut s.body,&item.key);
            if let Some(f)=&s.body.focused {
                s.body.spotlight=Some((f.ids.clone(),label.into()));
                if !s.body.zoom.active && s.body.selected.is_none() {s.body.selected=f.ids.first().copied();}
            }
        });
        return Some(spotlight_on_hover(link,parts,label.into()));
    }
    let link = match item.to {
        RailTo::Station => return None, // A missing station has no meaningful fallback.
        RailTo::Ladder([chain, level]) => {
            super::zoom::chains().get(chain)?.levels.get(level)?;
            rail_link(label, false, move |s| super::zoom::open_at(s, chain, level))
        }
        RailTo::Diagram([g, i]) => {
            super::micro::pages(g).get(i)?;
            rail_link(label, false, move |s| super::micro::open(s, g, i))
        }
        RailTo::Select => {
            let selected = group.clone();
            rail_link(label, b.atlas_title.as_deref() == Some(title), move |s| {
                if let Some(&first) = selected.first() {
                    s.body.selected = Some(first);
                    s.body.atlas_title = Some(title.to_string());
                    s.body.spotlight = Some((selected.clone(), title.to_string()));
                }
            })
        }
        RailTo::Level | RailTo::Light => {
            let level = (item.to == RailTo::Level)
                .then(|| b.zoom.chain().levels.iter().position(|l| l.key == item.key))
                .flatten();
            if let Some(i) = level.filter(|&i| b.zoom.level != i) {
                rail_link(label, false, move |s| super::zoom::goto(s, i))
            } else {
                let on = group.clone();
                let active = b.spotlight.as_ref().is_some_and(|(_, t)| t == label) && b.zoom.dive.is_none();
                rail_link(label, active, move |s| {
                    s.body.spotlight = Some((on.clone(), label.to_string()))
                })
            }
        }
    };
    Some(if item.terms.is_empty() {
        link
    } else {
        spotlight_on_hover(link, group, label.into())
    })
}

fn organ_sections(s: &AppState, rail: &'static OrganRailDef, layer: usize) -> Vec<El> {
    let b = &s.body;
    let rows = rail
        .items
        .iter()
        .filter_map(|item| curated_row(b, item))
        .collect();
    let mut sections = vec![rail_section(s, 0, tr(&rail.title), true, rows)];
    if let Some(sys) = b.atlas_parent.or_else(|| system_for_layer(layer)) {
        let entries = system_entries(b.variant, sys);
        let rows = entries
            .iter()
            .map(|(t, g)| {
                let (t2, g2) = (t.clone(), g.clone());
                spotlight_on_hover(
                    rail_link(t.clone(), b.only.as_ref() == Some(g), move |s: &mut AppState| {
                        crate::body::atlas_open_group(s, g2.clone(), t2.clone(), g2.first().copied());
                    }),
                    g.clone(),
                    t.clone(),
                )
            })
            .collect();
        sections.push(rail_section(s, 2, ATLAS_SYSTEMS[sys].title, false, rows));
    }
    sections
}

/// The system an atlas layer belongs to (index into `ATLAS_SYSTEMS`).
fn system_for_layer(layer: usize) -> Option<usize> {
    ATLAS_SYSTEMS.iter().position(|sys| sys.mask & (1 << layer) != 0)
}

/// Rail of an open structure: its parts, closer views (the explore ladder, a diagram or the
/// eye workspace), then the rest of its system, folded.
fn inside_rail(s: &AppState, w: f32, h: f32) -> El {
    let (title,sections) = inside_sections(s);
    let lead = back_and_home(|s: &mut AppState| crate::body::atlas_up(s));
    inner_rail(s, w, h, &title, lead, sections)
}

fn inside_sections(s:&AppState) -> (String,Vec<El>) {
    let b = &s.body;
    // With the card closed the open structure still defines the rail.
    let layer = b
        .selected
        .or_else(|| b.only.as_ref().and_then(|g| g.first().copied()))
        .and_then(|i| catalog().parts.get(i).map(|p| p.layer))
        .unwrap_or(0);
    let organ = b.only.as_deref().and_then(super::dominant_layer).unwrap_or(layer);
    let title = b
        .atlas_title
        .clone()
        .unwrap_or_else(|| atlas_layer_system(layer).to_string());
    let group = b.only.clone().unwrap_or_default();
    let eye = material::eye(&group).is_some();
    let mut related: Vec<(String, usize)> = Vec::new();
    let rail = catalogue::<OrganRailDef>().iter().find(|d| {
        tables().layer(&d.layer) == Some(organ) && d.requires_group.as_ref().is_none_or(|key| {
            let required = super::material::group(key);
            !required.is_empty() && required.iter().all(|i| group.contains(i))
        })
    });
    if let Some(rail) = rail.filter(|d| d.requires_group.is_none()) {
        return (title,organ_sections(s,rail,organ));
    }
    if rail.is_none() && !eye {
        let mut parts: Vec<usize> = group
            .iter()
            .copied()
            .filter(|&i| catalog().parts[i].layer == organ)
            .collect();
        parts.sort_by(|&a, &c| bounds_volume(c).total_cmp(&bounds_volume(a)));
        let mut seen = std::collections::BTreeSet::new();
        for i in parts {
            let name = short_part_name(&beautify(&catalog().parts[i].name), &title);
            if seen.insert(name.to_ascii_lowercase()) {
                related.push((name, i));
                if related.len() >= 7 {
                    break;
                }
            }
        }
    }
    let t = title.trim_start_matches("Left ").trim_start_matches("Right ");
    let anatomy_title = content::fill(tables().rail.anatomy_of, t);
    let mut sections = Vec::new();
    // 1. The parts of the open structure: choosing one reads about it in place.
    if eye {
        let mut rows = vec![rail_link(if b.exposed_eye { "Show eyelids" } else { "Expose globe" }, b.exposed_eye, |s| {
            s.body.exposed_eye = !s.body.exposed_eye;
            atlas_recenter(s);
        })];
        for (term, label) in [("cornea","Cornea"),("iris","Iris"),("sclera","Sclera"),("lacrimal","Tear drainage")] {
            let parts: Vec<_> = group.iter().copied().filter(|&i| search_index().parts[i].0.contains(term)).collect();
            if parts.is_empty() { continue; }
            let chosen = parts.clone();
            let link = rail_link(label, false, move |s| {
                story_open(s, chosen.clone(), label.into());
            });
            rows.push(spotlight_on_hover(link, parts, label.into()));
        }
        sections.push(rail_section(s, 0, &anatomy_title, true, rows));
    } else if let Some(rail) = rail {
        let rows = rail.items.iter().filter_map(|item| curated_row(b, item)).collect();
        sections.push(rail_section(s, 0, tr(&rail.title), true, rows));
    } else if !related.is_empty() {
        let rows = related
            .into_iter()
            .map(|(name, idx)| {
                let active = b.selected == Some(idx) && b.atlas_title.as_deref() == Some(name.as_str());
                let label = name.clone();
                let link = rail_link(name.clone(), active, move |s: &mut AppState| {
                    if s.body.only.as_ref().is_some_and(|g| g.contains(&idx)) && catalog().parts[idx].layer != 5 {
                        story_open(s, vec![idx], label.clone());
                    } else {
                        s.body.selected = Some(idx);
                        s.body.atlas_title = Some(label.clone());
                    }
                });
                spotlight_on_hover(link,vec![idx],name)
            })
            .collect();
        sections.push(rail_section(s, 0, &anatomy_title, true, rows));
    }
    // 2. Closer views: the same places the card's link leads to, listed.
    let (members, name) = match b.selected.and_then(|i| catalog().parts.get(i)) {
        Some(p) => (group.len(), p.name.clone()),
        None => (group.len(), String::new()),
    };
    let selected_layer=b.selected.and_then(|i|catalog().parts.get(i)).map_or(organ,|p|p.layer);
    let target=explore_target(&title,&name,selected_layer,members);
    let mut closer: Vec<(String, Box<dyn Fn(&mut AppState)>)> = match target {
        Some((Explore::Ladder(c), _)) => super::zoom::chains()[c]
            .levels
            .iter()
            .enumerate()
            .take(6)
            .map(|(i, lv)| (lv.title.to_string(), Box::new(move |s: &mut AppState| super::zoom::open_at(s, c, i)) as Box<dyn Fn(&mut AppState)>))
            .collect(),
        Some((Explore::Diagram(g), _)) => super::micro::pages(g)
            .iter()
            .enumerate()
            .map(|(i, page)| (page.to_string(), Box::new(move |s: &mut AppState| super::micro::open(s, g, i)) as Box<dyn Fn(&mut AppState)>))
            .collect(),
        // The card already opens the eye workspace.
        Some((Explore::Eye, _)) => Vec::new(),
        _ => Vec::new(),
    };
    if let Some((Explore::Ladder(c),_))=target {
        let chain=&super::zoom::chains()[c];
        for key in chain.branches {
            if let Some(i) = zoom::chain_index(key) {
                closer.insert(0,(zoom::chains()[i].organ.into(),Box::new(move |s|zoom::jump(s,i,0))));
            }
        }
        if chain.key=="lung" && let Some(branch)=super::zoom::chain_index("alveolus") {
            closer.insert(1,(super::zoom::chains()[branch].levels[0].title.into(),Box::new(move |s|super::zoom::open(s,branch))));
        }
        if chain.key=="eye" {
            closer.insert(0,("Explore the living eye".into(),Box::new(crate::body::open_eye)));
        }
        if let Some((diagram,label))=chain.diagram {
            closer.insert(1,(label.into(),Box::new(move |s|super::micro::open(s,diagram,0))));
        }
    }
    if !closer.is_empty() {
        let rows = closer.into_iter().map(|(label, action)| rail_link(label, false, action)).collect();
        sections.push(rail_section(s, 1, tables().rail.closer_views, true, rows));
    }
    // 3. Nearby entries, the rest of the system and a way back to its full rail.
    if let Some(sys) = b.atlas_parent.or_else(|| system_for_layer(organ)) {
        sections.extend(related::sections(s,sys));
    }
    (title,sections)
}

fn bounds_volume(i: usize) -> f32 {
    let b = catalog().parts[i].bounds;
    ((b[1][0] - b[0][0]) * (b[1][1] - b[0][1]) * (b[1][2] - b[0][2])).abs()
}

/* ---------------------------- reading card / hints ------------------------ */

fn story_open(s: &mut AppState, group: Vec<usize>, title: String) {
    if s.body.only.as_ref() == Some(&group) { return; }
    let mut history = std::mem::take(&mut s.body.story_back);
    history.push(atlas_moment(&s.body));
    let first = group.first().copied();
    atlas_open_group(s, group, title, first);
    s.body.story_back = history;
}

/// One viewport-relative hit area for the entire story, including illustrated
/// sections. The reader can keep the pointer over either the label or arrow.
#[derive(Clone, Copy)]
pub(super) struct StoryLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub top: f32,
    pub compact: bool,
}

impl StoryLayout {
    pub const LINK_H: f32 = 52.;

    pub fn new(w: f32, h: f32) -> Self {
        if w < 760. {
            Self {
                x: 24.,
                y: (h - 20. - Self::LINK_H).max(0.),
                width: (w - 48.).max(1.),
                top: h - mobile_card_height(h) + 14.,
                compact: true,
            }
        } else {
            // Reserve the bottom corner for scale, playback and orbit controls.
            let y = (h * 0.68 - Self::LINK_H / 2.).min(h - 178.).max(0.);
            Self {
                x: card_x(w),
                y,
                width: card_width(w),
                top: (h * 0.13).max(80.).min((y - 64.).max(0.)),
                compact: false,
            }
        }
    }

    pub fn link(self, key: &'static str, label: String, visible: &str) -> El {
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .size(self.width, Self::LINK_H)
            .radius(10.)
            .hover_fill(Color::srgb(0xfff2e4).alpha(0.08))
            .center_y()
            .gap(8.)
            .px(6.)
            .child(text(visible.to_string())
                .font(sans(if self.compact || self.width < 235. { 15. } else { CARD_TEXT }, 515.)
                    .tracking(-0.064).lh(19.))
                .color(tint()).grow(1.).min_w(0.).wrap_anywhere())
            .child(icon(&ARROW_RIGHT, 18.).color(tint()))
    }

    /// Only the copy scrolls. A new selection starts at the top even if the
    /// previous card was scrolled to its last paragraph. An optional fixed
    /// footer (a guide's step navigator) sits between the copy and the primary
    /// action, so neither can be clipped or covered by the other.
    fn card(self, identity: String, body: El, next: Option<El>) -> El {
        self.card_with_steps(identity, body, None, next)
    }

    fn card_with_steps(self, identity: String, body: El, steps: Option<(El, f32)>, next: Option<El>) -> El {
        let indent = if self.compact { 16. } else { 0. };
        let pad = if self.compact { 14. } else { 0. };
        let link_top = self.y - self.top + pad;
        let height = link_top + Self::LINK_H + if self.compact { 12. } else { 0. };
        let reserve = steps.as_ref().map_or(0., |(_, h)| h + 6.);
        let room = (link_top - pad - 5. - reserve + if next.is_none() { Self::LINK_H } else { 0. }).max(1.);
        let mut card = el()
            .key("reading-card")
            .absolute(self.x - indent, self.top - pad)
            .size(self.width + 2. * indent, height);
        if self.compact {
            card = card.radius(22.)
                .fill(Color::srgb(0x111318).alpha(0.985))
                .backdrop_blur(quality::blur(26.))
                .border(1., rim())
                .shadow(4., 24., Color::srgb(0x000000).alpha(0.45));
        }
        let mut copy = col().absolute(indent, pad).size(self.width, room);
        if !self.compact { copy = copy.justify_end(); }
        // Claim the initial press here so Rune pans the copy viewport instead
        // of handing a swipe on a paragraph to the model's orbit handler.
        let body = body.key(identity).max_h(room)
            .scroll(ScrollSpec { stick_bottom: false })
            .on_background_press(|_: &mut AppState| {});
        let mut card = card.child(copy.child(body));
        if let Some((nav, h)) = steps {
            card = card.child(
                col()
                    .key("guide-steps-holder")
                    .absolute(indent, link_top - h - 6.)
                    .size(self.width, h)
                    .child(nav),
            );
        }
        card.children(next.map(|button| button.absolute(indent, link_top)))
            .on_background_press(|_: &mut AppState| {})
    }
}

fn reading_card(s: &AppState, w: f32, h: f32) -> Option<El> {
    let b = &s.body;
    let idx = b.selected?;
    let p = catalog().parts.get(idx)?;
    let layout = StoryLayout::new(w, h);
    let compact = layout.compact;
    let title = b.focused.as_ref().map(|f|f.station.title().to_string())
        .or_else(||b.atlas_title.clone())
        .unwrap_or_else(|| beautify(&p.name));
    let kicker = atlas_layer_system(p.layer).to_uppercase();
    let mut summary = organ_summary(&title, p.layer);
    if title.eq_ignore_ascii_case(&p.name) || p.name.to_ascii_lowercase().contains(&title.to_ascii_lowercase()) {
        if let Some(note) = study_note(&p.name) {
            summary = note.to_string();
        }
    }
    if let Some(f)=&b.focused {summary=f.station.text().to_owned();}
    let subject=b.focused.as_ref().and_then(|f| f.ids.first()).and_then(|&id|catalog().parts.get(id)).unwrap_or(p);
    let study = b.only.as_deref().and_then(related::study)
        .filter(|e| b.focused.is_none() && e.title() == title);
    if let Some(text) = study.and_then(|e| e.summary.as_ref()) { summary = tr(text).into(); }
    let next = study.and_then(|e| e.next.as_deref()).and_then(related::named);
    let explore = explore_target(&title, &subject.name, subject.layer, b.only.as_ref().map_or(1, Vec::len));
    let kicker_row = row()
        .w_full()
        .center_y()
        .child(
            text(kicker)
                .font(sans(if compact { 10.8 } else { 11.5 }, 570.0).tracking(1.725))
                .color(tint())
                .grow(1.0)
                .single_line(),
        )
        .child(
            el()
                .role("button")
                .label("Hide information")
                .focusable(true)
                .size(30.0, 30.0)
                .center()
                .radius(15.0)
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
                .child(icon(&CLOSE, 15.0).color(Color::srgb(0xc9ccd3)))
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                    crate::body::atlas_close_reading(s);
                    tx.instant();
                }),
        );
    let cta_btn = if let Some((entry, ids)) = next {
        Some(layout.link("reading-explore", entry.title().into(), entry.title())
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                story_open(s, ids.to_vec(), entry.title().into());
                tx.instant();
            }))
    } else { explore.map(|(target, cta)| {
        layout.link("reading-explore", cta.to_string(), cta)
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                match target {
                    // Opens over the structure; its Back returns here.
                    Explore::Diagram(group) => super::micro::open(s, group, 0),
                    Explore::Eye => crate::body::open_eye(s),
                    Explore::Ladder(chain) => {
                        super::zoom::open(s, chain);
                        s.body.moving_until = tx.unix_ms() + 180;
                    }
                    Explore::Next => crate::body::atlas_deeper(s),
                }
                tx.instant();
            })
    }) };
    let identity = format!("organ-{idx}-{}", b.focused.as_ref().map_or("", |f| f.station.key.as_str()));
    let body = col()
        .w_full().gap(if compact { 5. } else { 8. })
        .child(kicker_row)
        .child(story_title(&title,w))
        .child(
            text(summary)
                .font(if compact { sans_lh(13.2, 410.) } else { sans(CARD_TEXT, 407.).lh(24.32) })
                .color(Color::srgb(0xe5e4e1))
                .w_full()
                .wrap(),
        )
        .children(related::reading(s,idx));
    Some(layout.card(identity, body, cta_btn))
}

fn hint_el(s: &AppState, w: f32, h: f32, compact: bool) -> El {
    let inside = s.body.selected.is_some() || s.body.only.is_some() || s.body.atlas_system.is_some();
    if inside {
        return el().size(0.0, 0.0);
    }
    if compact {
        let line1 = if s.ui.atlas_labels { caption("hint.tap-label") } else { caption("hint.tap") };
        return col()
            .key("atlas-hint")
            .absolute(12.0, h - 116.0)
            .gap(4.0)
            .child(text(line1).font(sans(13.2, 430.0)).color(Color::srgb(0xe9e6e1)).single_line())
            .child(text(caption("hint.rotate")).font(sans(13.2, 430.0)).color(Color::srgb(0xe9e6e1)).single_line());
    }
    let side = side_inset(w);
    row()
        .key("atlas-hint")
        .absolute(0.0, h - 64.0)
        .w_full()
        .justify_center()
        .gap(8.0)
        .child(text(caption("hint.click")).font(sans(14.0, 430.0)).color(Color::srgb(0xe9e6e1)).single_line())
        .child(text("·").font(sans(14.0, 430.0)).color(Color::srgb(0xbdb2a8)).single_line())
        .child(text(caption("hint.rotate")).font(sans(14.0, 430.0)).color(Color::srgb(0xe9e6e1)).single_line())
        .child(el().absolute(side, 0.0).w(0.0).h(0.0))
}

fn scale_readout(s: &AppState, w: f32, h: f32) -> (String, String, f32) {
    // The half-height actually rendered (flights and phone framing included).
    let half = s.body.view_half(s.body.pose()[3], w, h).max(0.002);
    let m_per_px = 2.0 * half / h.max(1.0);
    let target = m_per_px * ruler_target(w);
    let pow = 10f32.powf(target.max(1e-6).log10().floor());
    let n = target / pow;
    let nice = if n < 1.5 { 1.0 } else if n < 3.5 { 2.0 } else if n < 7.5 { 5.0 } else { 10.0 } * pow;
    let px = nice / m_per_px;
    let label = if nice >= 1.0 {
        format!("Scale {:.0} m", nice)
    } else if nice >= 0.01 {
        format!("Scale {:.0} cm", nice * 100.0)
    } else if nice >= 0.001 {
        format!("Scale {:.0} mm", nice * 1000.0)
    } else {
        format!("Scale {:.1} mm", nice * 1000.0)
    };
    let physical = nice * 100.0 / 2.54 * 96.0;
    let mag = px / physical.max(1.0);
    let mag_label = if mag < 1.0 {
        format!("1 ∶ {:.1}", (1.0 / mag).max(1.0))
    } else {
        format!("{:.1}×", mag)
    };
    (label, mag_label, px.max(28.0))
}

/// Top of the phone reading sheet, when one is showing.
fn mobile_card_top(s: &AppState, h: f32) -> Option<f32> {
    (s.body.selected.is_some() && s.ui.sheet.is_none()).then_some(h - mobile_card_height(h))
}

/// Phone reading sheet height (the sheet hugs the bottom edge).
fn mobile_card_height(h: f32) -> f32 { (h * 0.40).clamp(150., 260.).min(h) }

/// Stage between the navigation pills and the playback row. Both camera
/// types and the ruler must use the same available height on short phones.
pub(super) fn mobile_stage(w: f32, h: f32) -> [f32;2] {
    let [_,top,_,bottom] = mobile_stage_rect(w,h);
    let side = w.min(bottom-top).max(1.);
    [side, 1.-(top+bottom)/h.max(1.)]
}

pub(super) fn mobile_stage_rect(w:f32,h:f32)->[f32;4] {
    [6.,94.,w-6.,(h-mobile_card_height(h)-58.).max(95.)]
}

// Choose a smaller physical interval before rounding to 1, 2 or 5. Clipping
// the finished line to fit would make its displayed measurement inaccurate.
fn ruler_target(w: f32) -> f32 {
    if w < 380. { 58. } else { 86. }
}

fn ruler(w: f32, label: String, mag: String, px: f32) -> El {
    let narrow = w < 380.;
    let captions = if narrow { col().gap(0.).items_center() } else { row().gap(8.).center_y() };
    let size = if narrow { 10. } else { 10.8 };
    col().key("scale-readout").gap(if narrow {1.} else {3.}).items_center()
        .child(captions
            .child(text(label).font(sans(size,445.).lh(12.)).color(Color::srgb(0xeaecf0)).single_line())
            .child(text(mag).font(sans(size,445.).lh(12.)).color(quiet()).single_line()))
        .child(el().w(px).h(1.).fill(Color::srgb(0xeaecf0).alpha(0.86)))
}

fn mobile_ruler(w: f32, scale: El) -> El {
    scale.absolute(8., if w<380. {2.} else {7.}).padding(6.).radius(8.).fill(float_fill())
}

fn zoom_controls(s: &AppState, w: f32, h: f32, compact: bool) -> El {
    let inside = s.body.selected.is_some() || s.body.only.is_some();
    let scale = inside.then(|| {
        let (label, mag, px) = scale_readout(s, w, h);
        ruler(w,label,mag,px)
    });
    let mut content = col().gap(8.0).items_center();
    if !compact {
        if let Some(scale) = scale.clone() {
            content = content.child(scale);
        }
    }
    let gap = if compact { 6.0 } else { 9.0 };
    let round_size = if compact { 38.0 } else { 42.0 };
    let step_size = if compact { 34.0 } else { 38.0 };
    let toggle_size = if compact { 36.0 } else { 40.0 };
    let pill_h = if compact { 36.0 } else { 40.0 };
    let zoom_pill = row()
        .key("zoom-pill")
        .h(pill_h)
        .px(1.0)
        .gap(1.0)
        .center_y()
        .radius(pill_h * 0.5)
        .fill(float_fill())
        .backdrop_blur(quality::blur(21.0))
        .border(1.0, rim())
        .child(
            el().role("button").label("Zoom out").focusable(true).size(step_size, step_size).center().radius(step_size * 0.5)
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
                .child(icon(&MINUS, 18.0).color(Color::srgb(0xccd0d8)))
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| { crate::body::atlas_zoom(s, false); tx.instant(); }),
        )
        .child(el().w(1.0).h(16.0).fill(Color::srgb(0xcdd8e6).alpha(0.18)))
        .child(
            el().role("button").label("Zoom in").focusable(true).size(step_size, step_size).center().radius(step_size * 0.5)
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
                .child(icon(&PLUS, 18.0).color(Color::srgb(0xccd0d8)))
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| { crate::body::atlas_zoom(s, true); tx.instant(); }),
        );
    let recenter = el()
        .key("recenter-view")
        .role("button")
        .label("Recenter this view")
        .focusable(true)
        .size(round_size, round_size)
        .center()
        .radius(round_size * 0.5)
        .fill(float_fill())
        .backdrop_blur(quality::blur(21.0))
        .border(1.0, rim())
        .hover_fill(Color::srgb(0x201d1c).alpha(0.92))
        .child(icon(&RESTORE, 19.0).color(Color::srgb(0xccd0d8)))
        .on_press(|s: &mut AppState, tx: &mut rune::Tx| { crate::body::atlas_recenter(s); tx.instant(); });
    let walk = s.body.specimen_view().is_some_and(|v| v.walk) && !zoom::calm();
    let playback = walk.then(|| {
        let paused = s.body.motion_paused;
        btn_round(if paused { &crate::shell::icons::PLAY } else { &crate::shell::icons::PAUSE },
            if paused { "Play the animation" } else { "Pause the animation" }, round_size,
            |s| s.body.motion_paused = !s.body.motion_paused).key("motion-toggle")
    });
    let mut pager = annotations::pager(s);
    let compact_pager = if compact { pager.take() } else { None };
    let controls = row()
        .key("view-controls")
        .gap(gap)
        .center_y()
        .children(playback)
        .children(pager)
        .children(detail_control::in_row(s, w, h, compact))
        .child(annotations::toggle(s, toggle_size))
        .child(zoom_pill)
        .child(recenter);
    let place = bottom_row(s, w, h, compact);
    let width = place.width + if detail_control::shown_in_row(s, &place) { DETAIL_CONTROL[0][0] + place.gap } else { 0. };
    content = content.child(controls);
    if compact {
        // Reference phone layout: ruler on the left and zoom on the right, both resting on
        // the reading sheet when one is open.
        let bottom = mobile_card_top(s, h).map_or(h - 20.0, |top| top - 10.0);
        let mut layer = el().key("atlas-mobile-controls").absolute(0.0, bottom - 42.0).w(w).h(42.0);
        if let Some(scale) = scale {
            layer = layer.child(mobile_ruler(w,scale));
        }
        if let Some(pager) = compact_pager {
            layer = layer.child(el().key("annotation-pager-holder").absolute(w - 10.0 - 80.0 - if detail_control::useful(s) { 46. } else { 0. }, -43.0).child(pager));
        }
        layer.child(content.w(width).absolute(w - 10.0 - width, 0.0))
    } else {
        content.w(width).absolute(place.right - width, if inside { h - 114.0 } else { h - 77.0 })
    }
}

fn hover_tip(s: &AppState, w: f32, h: f32, compact: bool) -> Option<El> {
    if compact || s.ui.sheet.is_some() || s.body.dragging {
        return None;
    }
    let i = s.body.hover?;
    let p = catalog().parts.get(i)?;
    let name = beautify(&p.name);
    let [_,_,rail,card] = contrast_area(s,w,h);
    let width = 270_f32.min(card-rail-24.);
    if width < 60. {return None;}
    let x = (s.body.pointer[0] + 17.).clamp(rail+12.,(card-width-12.).max(rail+12.));
    let y = (s.body.pointer[1] + 18.0).clamp(72.,(h - 80.).max(72.));
    Some(
        el()
            .absolute(x, y)
            .max_w(width)
            .min_h(26.0).py(4.)
            .px(9.0)
            .center()
            .radius(8.0)
            .fill(Color::srgb(0x14171d).alpha(0.95))
            .border(1.0, rim())
            .child(text(name).font(sans(12.0, 430.0)).color(ink()).min_w(0.).max_w(width-18.).wrap_anywhere()),
    )
}

/* ------------------------------- mobile tray ------------------------------ */

/// A floating pill under the phone masthead (reference: "← Whole body", "≋ Systems ⌄").
fn pill(key: &'static str, label: String, lead: &'static rune::Icon, chevron: bool, expanded: Option<bool>) -> El {
    let mut p = row()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .h(36.0)
        .min_w(44.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(18.0)
        .fill(float_fill())
        .backdrop_blur(quality::blur(20.0))
        .border(1.0, rim())
        .hover_fill(Color::srgb(0x201d1c).alpha(0.92))
        .child(icon(lead, 16.0).color(ink()))
        .child(text(label).font(sans(13.0, 430.0)).color(ink()).single_line().min_w(0.0));
    if chevron {
        p = p.child(icon(&CHEVRON_DOWN, 13.0).color(quiet()));
    }
    if let Some(open) = expanded {
        p = p.expanded(open);
    }
    p
}

/// Phone navigation under the masthead: Systems on the whole body; Whole body plus the
/// open system (which lists its structures) inside a system or a structure.
fn mobile_pills(s: &AppState, w: f32) -> El {
    let b = &s.body;
    let toggle_tray = |s: &mut AppState, tx: &mut rune::Tx| {
        s.ui.atlas_tray = !s.ui.atlas_tray;
        tx.instant();
    };
    let home = b.atlas_system.is_none() && b.only.is_none();
    let mut bar = row().key("atlas-mobile-pills").absolute(10.0, 52.0).w(w - 20.0).center_y().gap(8.0);
    if b.zoom.active {
        let map=location::button(&b.zoom,w,true);
        let limit=if map.is_some() {
            (w - if w<360. {158.}else{180.}).min(w*0.56)
        }else{w*0.56};
        return bar.child(pill("atlas-home-pill","Back".into(),&BACK,false,None)
            .on_press(|s:&mut AppState,tx:&mut rune::Tx|navigate(s,tx,super::zoom::up)))
            .child(el().grow(1.0))
            .children(map)
            .child(pill("atlas-system-pill",b.zoom.chain().organ.into(),&ICON_LAYERS,w>=360.,Some(s.ui.atlas_tray))
                .max_w(limit).on_press(toggle_tray));
    }
    if home {
        return bar.child(
            pill("atlas-systems-pill", tables().rail.systems.into(), &ICON_LAYERS, true, Some(s.ui.atlas_tray))
                .on_press(toggle_tray),
        );
    }
    bar = bar.child(
        pill("atlas-home-pill", if b.focused.is_some() || (b.only.is_some() && b.atlas_parent.is_some()) {caption("rail.back")}else{caption("rail.home")}.into(), &BACK, false, None)
            .on_press(|s: &mut AppState| crate::body::atlas_up(s)),
    );
    let system = b.atlas_system.or(b.atlas_parent).or_else(|| {
        b.selected
            .or_else(|| b.only.as_ref().and_then(|g| g.first().copied()))
            .and_then(|i| catalog().parts.get(i))
            .map(|p| atlas_layer_system(p.layer))
            .and_then(|title| ATLAS_SYSTEMS.iter().position(|sys| sys.title == title))
    });
    let title = system.map_or(tables().rail.systems, |i| ATLAS_SYSTEMS[i].title);
    bar.child(el().grow(1.0)).child(
        pill("atlas-system-pill", title.into(), &ICON_LAYERS, true, Some(s.ui.atlas_tray))
            .max_w((w * 0.55).min(w-154.).max(104.))
            .on_press(toggle_tray),
    )
}

/// Phone bottom tray: the open system's structures (with previews), then every system.
fn systems_tray(s: &AppState, w: f32, h: f32) -> El {
    let current = s.body.atlas_system.or(s.body.atlas_parent);
    let mut list = col().w_full().gap(2.0);
    if s.body.zoom.active {
        list=list.children(ladder_sections(s));
    } else if s.body.only.is_some() {
        let (_,sections)=inside_sections(s);
        list=list.children(sections);
    } else if let Some(idx) = current {
        for (entry, (title, group)) in system_entries(s.body.variant, idx).iter().enumerate() {
            list = list.child(entry_row(s, idx, entry, title, group, true));
        }
        list = list.child(
            text(tables().rail.all_systems)
                .font(sans(10.8, 570.0).tracking(1.55))
                .color(quiet())
                .single_line()
                .mt(14.0)
                .mb(4.0)
                .px(10.0),
        );
    }
    for (i, sys) in ATLAS_SYSTEMS.iter().enumerate().filter(|_| !s.body.zoom.active) {
        let active = current == Some(i) && s.body.only.is_none();
        let title = sys.title;
        list = list.child(
            row()
                .role("button")
                .label(title)
                .focusable(true)
                .a11y_selected(active)
                .w_full()
                .min_h(44.0)
                .px(12.0)
                .gap(12.0)
                .center_y()
                .radius(12.0)
                .fill(if active { Color::srgb(0xfff2e4).alpha(0.09) } else { Color::TRANSPARENT })
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.07))
                .child(icon(system_icon(sys.key), 23.0).color(system_color(sys.key)))
                .child(text(title).font(sans(14.4, 425.0)).color(Color::srgb(0xe2e5ec)).grow(1.0).min_w(0.0).single_line())
                .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                    s.ui.atlas_tray = false;
                    crate::body::atlas_open_system(s, i);
                    tx.instant();
                }),
        );
    }
    let heading = if s.body.zoom.active {s.body.zoom.current().title} else {current.map_or("Systems", |i| ATLAS_SYSTEMS[i].title)};
    let panel_h = (h - 96.0).min(620.0).max(260.0);
    // The pill that opened the tray takes focus back when it closes.
    let home = s.body.atlas_system.is_none() && s.body.only.is_none();
    let trigger = if home { "atlas-systems-pill" } else { "atlas-system-pill" };
    el()
        .key("systems-tray")
        .absolute(0.0, 0.0)
        .w(w)
        .h(h)
        // However the tray leaves the screen (closed, the window widened past the phone
        // layout, clean mode, another workspace), it must not stay "open" unseen: a stale flag
        // swallowed Escape and hid the desktop labels.
        .on_unmount(|s: &mut AppState, _tx: &mut rune::Tx| s.ui.atlas_tray = false)
        // Dim scrim only; presses outside the dialog are handled by its modal.
        .child(el().absolute(0.0, 0.0).w(w).h(h).fill(Color::srgb(0x020305).alpha(0.55)))
        .child(
            col()
                .key("systems-tray-panel")
                .role("dialog")
                .label(heading)
                // Modal: focus stays inside, the stage and controls behind are inert, and
                // Escape or a press outside closes it.
                .modal_tx(true, |s: &mut AppState, tx: &mut rune::Tx| {
                    s.ui.atlas_tray = false;
                    tx.instant();
                })
                .focus_return(trigger)
                .absolute(8.0, h - panel_h - 8.0)
                .w(w - 16.0)
                .max_h(panel_h)
                .gap(6.0)
                .padding(12.0)
                .pb(16.0)
                .radius(24.0)
                .fill(Color::srgb(0x141619).alpha(0.97))
                .backdrop_blur(quality::blur(28.0))
                .border(1.0, rim())
                .child(
                    row().w_full().center_y().gap(6.0)
                        .child(text(heading).font(serif(22.0, 420.0)).color(ink()).grow(1.0))
                        .child(
                            btn_round(&CLOSE, caption("rail.close"), 34.0, |s| s.ui.atlas_tray = false),
                        ),
                )
                .child(list.max_h((panel_h - 60.0).max(150.0)).scroll(ScrollSpec { stick_bottom: false })),
        )
}

/* ---------------------------------- render -------------------------------- */

/* ------------------------------- type scale -------------------------------- */
// Tuned at 1280×800 (Newsreader titles and lists, Source Sans 3
// text). Every card and rail uses these so the atlas and the explore ladder read the same.

fn card_title_size(w: f32) -> f32 { (w * 0.0335).clamp(30.0, 46.0) }
fn story_title(title:&str,w:f32)->El {
    let width=StoryLayout::new(w,800.).width;
    let preferred=if w<760. {28.} else {card_title_size(w)};
    // Fit the longest word first. Very long terms retain a readable floor
    // and may wrap within the word, with the original text intact.
    let em=title.split_whitespace().map(|word|word.chars().map(|c|match c {
        'i'|'l'|'j'|'f'|'t'|'r'|'.'|','=>0.34,
        'm'|'w'|'M'|'W'=>0.9,
        c if c.is_uppercase()=>0.74,
        _=>0.55,
    }).sum::<f32>()).fold(1.,f32::max);
    let size=preferred.min((width-5.)/em).max(22.);
    text(title.to_owned()).key("story-title").font(serif(size,404.))
        .color(ink()).w_full().min_w(0.).wrap_anywhere()
}
fn card_width(w: f32) -> f32 { (w * 0.192).clamp(218.0, 280.0) }
/// Left edge of the desktop reading card.
fn card_x(w: f32) -> f32 { w - side_inset(w) - 5.0 - card_width(w) }
const CARD_TEXT: f32 = 16.0;
const RAIL_ITEM: f32 = 17.0;
const RAIL_ROW_H: f32 = 39.0;

/// Small capitals in the warm accent: card kicker and rail section headings.
fn heading(label: impl Into<String>) -> El {
    text(label.into().to_uppercase())
        .font(sans(11.5, 570.0).tracking(1.725))
        .color(tint())
        .w_full().min_w(0.).wrap_anywhere()
}

/// A rail entry in the list face (serif), highlighted when `active`.
fn rail_item(label: String, active: bool) -> El {
    row()
        .role("button")
        .label(label.clone())
        .focusable(true)
        .w_full()
        .min_h(RAIL_ROW_H)
        .py(4.0)
        .px(6.0)
        .center_y()
        .radius(10.0)
        .fill(if active { Color::srgb(0xfff2e4).alpha(0.075) } else { Color::TRANSPARENT })
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.07))
        .a11y_selected(active)
        .child(
            text(label)
                .font(serif(RAIL_ITEM, 411.0).tracking(-0.17))
                .color(if active { ink() } else { Color::srgb(0xe5e4e1) })
                .grow(1.0)
                .min_w(0.0)
                .wrap_anywhere(),
        )
}

/* ------------------------------ explore ladder ---------------------------- */

/// The explore ladder: its scene fills the stage while the masthead, rail, card and controls
/// keep the atlas layout, so diving from an organ into its cells stays in one place.
/// Centres the scene of a level in the free column between the rail and the card.
fn scene_offset(s: &AppState, w: f32, h: f32) -> f32 {
    if w < 760. || s.ui.clean {
        return 0.;
    }
    let (x, _, rw) = rail_frame(w, h);
    let left = if s.ui.atlas_rail_folded { 0.0 } else { x + rw };
    ((left + card_x(w)) * 0.5 / w) * 2.0 - 1.0
}
/// Shows the open level on the stage, for the camera of now. `false`: it is not there yet.
#[cfg(target_arch = "wasm32")]
pub(super) fn show_scene(s: &AppState, w: f32, h: f32, density: f32, now: i64) -> bool {
    let z = &s.body.zoom;
    let Ok(Some(source)) = zoom::source(z, w, h, scene_offset(s, w, h), contrast_area(s, w, h)) else { return false };
    let playing = !z.paused && !zoom::calm() && !z.ended() && s.ui.sheet.is_none();
    let hand = s.body.dragging || z.dragging || now < s.body.moving_until;
    zoom::scene::show(z, &source, [w, h], density, playing, s.ui.atlas_labels, hand);
    true
}

pub(super) fn ladder(s: &AppState, cx: &mut rune::Cx<AppState>, w: f32, h: f32) -> El {
    use rune::{Drag, Phase, WheelEvent};
    let z = &s.body.zoom;
    let compact = w < 760.0;
    let offset = scene_offset(s, w, h);
    let wheel = cx.unix_ms() < s.body.moving_until;
    let field_centre = if compact && !s.ui.clean {
        let [_,shift]=mobile_stage(w,h);
        [w*0.5,(1.-shift)*h*0.5]
    } else {[(1.+offset)*w*0.5,h*0.5]};
    if wheel { cx.wake_at_unix(s.body.moving_until + 1); }
    let area = contrast_area(s,w,h);
    let photo = z.current().photograph.as_ref().map(|_| {
        let frame = if s.ui.clean { [0.,0.,w,h] } else if compact {
            mobile_stage_rect(w,h)
        } else {
            [area[2]+12.,76.,area[3]-12.,h-32.]
        };
        zoom::photo::View::new(z,frame)
    });
    let mesh = super::zoom::uses_mesh(z);
    let stage = el().key("ladder-stage").absolute(0.0, 0.0).size(w, h);
    #[cfg(target_arch = "wasm32")]
    let slow = zoom::scene::slow(z).filter(|_| photo.is_none() && !mesh);
    #[cfg(target_arch = "wasm32")]
    let offered = slow == Some(zoom::scene::Slow::Offered);
    #[cfg(not(target_arch = "wasm32"))]
    let offered = false;
    let stage = if photo.is_some() || offered { stage.fill(Color::srgb(0x0d0b0a)) } else { hole(stage, Color::srgb(0x0d0b0a)) };
    let notice = |label: &'static str| el().size(w,h).center().child(el().padding(10.).radius(8.).fill(float_fill())
        .child(text(label).font(sans(14.,450.)).color(tint())));
    let retry = |label: &'static str| el().size(w,h).center()
        .child(rail_link(label,false,|s|super::zoom::retry(&s.body.zoom)).w(165.).fill(float_fill()));
    let stage = if mesh {
        // A section level: the atlas renderer shows the cut organ.
        stage
    } else if let Some(view) = photo {
        // A photograph is one texture and is drawn by the page itself.
        match view.picture(z,cx,w,h,area) {
            Ok(Some(picture)) => stage.child(picture),
            Ok(None) => {
                cx.wake_at_unix(cx.unix_ms()+50);
                stage.child(notice("Loading photograph…"))
            }
            Err(()) => stage.child(retry("Retry photograph")),
        }
    } else {
        // The worker draws the scene on the stage behind this. Until its first picture is here,
        // the stage keeps what it showed before.
        #[cfg(target_arch="wasm32")]
        let stage = match zoom::source(z, w, h, offset, area) {
            Ok(Some(_)) => {
                show_scene(s, w, h, cx.env().scale, cx.unix_ms());
                let stage = if z.chain().mesh.is_some() { stage.child(scrim(area)) } else { stage };
                let middle = field_centre[0];
                match slow {
                    Some(zoom::scene::Slow::Offered) => stage.child(slow_offer(middle, h, compact)),
                    Some(zoom::scene::Slow::Drawing) => stage.child(slow_stop(middle, h, compact)),
                    None => stage,
                }
            }
            Ok(None) => {
                link::keep();
                cx.wake_at_unix(cx.unix_ms()+50);
                stage.child(notice("Loading 3D view…"))
            }
            Err(()) => {
                link::keep();
                stage.child(retry("Retry 3D view"))
            }
        };
        stage
    };
    let stage = stage
        .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut rune::Tx| {
            let free = steer::free(s);
            let b = &mut s.body;
            let on_cut = b.zoom.current().cut.is_some();
            match d.phase {
                Phase::Down => {
                    b.zoom.drag_from = [b.zoom.yaw, b.zoom.pitch];
                    if d.press_mods().shift && !on_cut && photo.is_none() && !b.zoom.current().choose_field {
                        d.data=1.;
                        b.zoom.drag_from=b.zoom.pan;
                    }
                }
                Phase::Move if b.zoom.current().choose_field => {}
                Phase::Move if on_cut && !b.dragging && d.dx.abs() + d.dy.abs() <= 3. => {}
                Phase::Move if on_cut => {
                    if !b.dragging {
                        // Only a real drag stops a flight.
                        b.interrupt();
                        b.zoom.drag_from = b.angles;
                    }
                    let rate = (std::f32::consts::PI / (d.w * 0.86).max(1.0)).max(0.0054);
                    b.dragging = true;
                    b.angles = [b.zoom.drag_from[0] - d.dx * rate, (b.zoom.drag_from[1] + d.dy * rate).clamp(-1.52, 1.52)];
                }
                Phase::Move if photo.is_some() => {
                    let side = photo.unwrap().side;
                    b.zoom.yaw = (b.zoom.drag_from[0]-d.dx/side).clamp(-0.45,0.45);
                    b.zoom.pitch = (b.zoom.drag_from[1]-d.dy/side).clamp(-0.45,0.45);
                }
                Phase::Move if d.data==1. => {
                    b.zoom.pan=[b.zoom.drag_from[0]+d.dx/w,b.zoom.drag_from[1]+d.dy/h].map(|v|v.clamp(-0.45,0.45));
                }
                Phase::Move => {
                    b.zoom.yaw = b.zoom.drag_from[0] - d.dx * 0.006;
                    b.zoom.pitch = (b.zoom.drag_from[1] + d.dy * 0.005).clamp(-1.0, 1.0);
                }
                Phase::Up => {
                    if b.zoom.current().choose_field && !d.cancelled() && d.dx.hypot(d.dy)<7. {
                        let x=d.x-field_centre[0];
                        let y=d.y-field_centre[1];
                        let side=if compact {mobile_stage(w,h)[0]}else{h.min(w)};
                        if x.abs().min(y.abs())>3. && x.abs().max(y.abs())<side*0.43*(-b.zoom.zoom).exp() {
                            b.zoom.select(usize::from(x<0.)+2*usize::from(y>0.));
                        }
                    }
                    if let Some(view) = photo && !d.cancelled() && d.dx.hypot(d.dy)<5. {
                        let hit = view.nearest(&b.zoom,d.x,d.y);
                        b.zoom.part = hit.filter(|i| Some(*i) != b.zoom.part);
                        b.zoom.show_detail = false;
                    }
                    #[cfg(target_arch = "wasm32")]
                    if b.zoom.chain().mesh.is_some() && b.zoom.dive.is_none() && !d.cancelled() && d.dx.hypot(d.dy) < 5. {
                        let at = [d.x / w.max(1.), d.y / h.max(1.)];
                        let reach = if crate::web::handheld() { 20. } else { 8. };
                        match zoom::scene::pick(&b.zoom, at, reach, w) {
                            Some(i) => b.zoom.select(i),
                            None => b.zoom.part = None,
                        }
                    }
                    b.zoom.dragging = false;
                    b.dragging = false;
                }
            }
            if d.phase==Phase::Move && !b.zoom.current().choose_field {
                b.zoom.dragging=true;
            }
            if d.phase == Phase::Move { steer::moved(s, free, tx) } else { tx.instant() }
        })
        .on_magnify(move |s: &mut AppState, ev:rune::MagnifyEvent, tx:&mut rune::Tx| {
            let free = steer::free(s);
            let b=&mut s.body;
            b.moving_until=tx.unix_ms()+150;
            zoom::zoom_at(b,1.+ev.delta,[ev.x,ev.y],field_centre,[w,h]);
            steer::moved(s, free, tx);
            true
        })
        .on_wheel(move |s: &mut AppState, ev: WheelEvent, tx: &mut rune::Tx| {
            let free = steer::free(s);
            if ev.touch {
                let b=&mut s.body;
                b.moving_until=tx.unix_ms()+150;
                if let Some(view)=photo {
                    b.zoom.yaw=(b.zoom.yaw-ev.dx/view.side).clamp(-0.45,0.45);
                    b.zoom.pitch=(b.zoom.pitch-ev.dy/view.side).clamp(-0.45,0.45);
                }else if b.zoom.current().cut.is_some() {
                    b.interrupt();
                    b.pan_by(ev.dx,ev.dy,w,h);
                }else if !b.zoom.current().choose_field {
                    b.zoom.pan=[b.zoom.pan[0]+ev.dx/w,b.zoom.pan[1]+ev.dy/h].map(|v|v.clamp(-0.45,0.45));
                }
                steer::moved(s, free, tx);
                return true;
            }
            let factor = wheel::factor(&ev);
            if factor == 1. {
                return false;
            }
            let b = &mut s.body;
            b.moving_until = tx.unix_ms() + 150;
            zoom::zoom_at(b, factor, [ev.x, ev.y], field_centre, [w, h]);
            steer::moved(s, free, tx);
            true
        });
    let root = el().key("app-root").w_full().h_full();
    let root = if photo.is_some() { root.fill(Color::srgb(0x0d0e10)) } else { hole(root, Color::srgb(0x0d0e10)) };
    let mut root = root.child(stage);
    if s.ui.clean { return root; }
    root = root.child(pieces::top_bar(s, w, compact));
    let transition = z.dive.is_some() || (mesh && s.body.flight.is_some());
    annotations::prepare(s, w, h, photo, offset, transition);
    if compact {
        root = root.child(pieces::pills(s, w));
    } else {
        root = root.child(pieces::rail(s, w, h));
        if s.ui.sheet.is_none() { root=root.children(location::button(z,w,false)); }
    }
    if s.ui.sheet.is_none() {
        root = root.child(pieces::step_card(s, w, h, compact));
    }
    root = root.child(pieces::controls(s, w, h, compact));
    if let Some(message) = s.body.problem().filter(|_| photo.is_none()) {
        root = root.child(problem(message, h * 0.45, w));
    }
    #[cfg(target_arch = "wasm32")]
    if !mesh && photo.is_none() && s.body.problem().is_none() && let Some((phase, _)) = link::waits().filter(|w| w.1 > 250.)
    {
        // What the worker reports: finished tiles, or nothing yet while it prepares.
        let width = (w * 0.22).clamp(104., 190.);
        let (label, fraction) = match phase {
            wire::Phase::Preparing => ("Preparing".to_string(), None),
            wire::Phase::Loading(f) => (format!("Loading 3D model  ·  {:.0}%", f * 100.), Some(f)),
            wire::Phase::Drawing(f) => (format!("Drawing  ·  {:.0}%", f * 100.), Some(f)),
        };
        let bar = col()
            .key("scene-render-bar")
            .absolute((w - width) * 0.5, if compact { 86. } else { 90. })
            .w(width)
            .gap(5.)
            .padding(8.)
            .radius(11.)
            .fill(float_fill())
            .border(1., rim())
            .child(
                row().w_full().center_y().gap(6.)
                    .child(el().size(5., 5.).radius(2.5).fill(tint()))
                    .child(text(label).font(sans(10.8, 520.)).color(ink()).grow(1.))
            )
            .children(fraction.map(|f| crate::shell::cards::progress_line(f, width - 16., 2., tint())))
            .inert();
        root = root.child(bar);
    }
    let drawn = photo.is_none();
    root = annotations::overlay(root, s, w, h, transition);
    if drawn {
        root = detail_control::overlay(root, s, w, h);
    }
    if s.ui.sheet.is_none() && !s.ui.atlas_tray {
        root=root.children(location::expanded(z,w,h));
    }
    if compact && s.ui.atlas_tray { root=root.child(systems_tray(s,w,h)); }
    root
}

fn ladder_rail(s: &AppState, w: f32, h: f32) -> El {
    let lead = back_and_home(|s: &mut AppState| super::zoom::up(s));
    inner_rail(s, w, h, s.body.zoom.current().title, lead, ladder_sections(s))
}

fn ladder_sections(s:&AppState)->Vec<El> {
    let z = &s.body.zoom;
    let chain = z.chain();
    let lv = z.current();
    if lv.cut.is_some() && chain.key == "heart" {
        return section_rows(s);
    }
    let part_rows = |mechanisms:bool| lv
        .parts
        .iter()
        .enumerate()
        .filter(move|(_,p)|p.mechanism.is_some()==mechanisms)
        .map(|(i, p)| {
            let label=p.mechanism.map_or_else(||p.name.to_string(),|n|format!("{n}. {}",p.name));
            rail_link(label, z.part == Some(i), move |s: &mut AppState| {
                s.body.zoom.select(i);
            })
            .on_hover_change(move |s:&mut AppState,inside:bool,tx:&mut rune::Tx| {
                let z=&mut s.body.zoom;
                if inside {z.hover=Some(i);}
                else if z.hover==Some(i) {z.hover=None;}
                tx.instant();
            })
        })
        .collect::<Vec<_>>();
    let mut levels: Vec<El> = chain
        .levels
        .iter()
        .enumerate()
        .map(|(i, l)| rail_link(l.title, z.level == i, move |s: &mut AppState| super::zoom::goto(s, i)))
        .collect();
    if let Some((group,label))=chain.diagram.filter(|_|z.level==0) {
        levels.push(rail_link(label,false,move |s|super::micro::open(s,group,0)));
    }
    let in_view = tables().rail.in_this_view;
    let ladder_title = if chain.guide { chain.organ.to_string() } else { content::fill(tables().rail.organ_to_molecule, chain.organ) };
    let mut sections = vec![rail_section(s, 3, in_view, true, part_rows(false))];
    let mechanisms=part_rows(true);
    if !mechanisms.is_empty() {
        sections.push(rail_section(s,5,"Possible mechanisms",true,mechanisms));
    }
    for key in chain.branches {
        if let Some(i) = zoom::chain_index(key) {
            sections.push(rail_link(zoom::chains()[i].organ, false, move |s| zoom::jump(s,i,0)));
        }
    }
    sections.push(rail_section(s, 4, &ladder_title, true, levels));
    sections
}

/// Rail of a level that shows the opened organ itself: the organ's other views, then the
/// chambers in the cut, each lit on the stage while the pointer is over it.
fn section_rows(s: &AppState) -> Vec<El> {
    let b = &s.body;
    let organ = b.zoom.chain().organ.to_ascii_lowercase();
    catalogue::<CutRailDef>()
        .iter()
        .find(|r| r.chain == b.zoom.chain)
        .into_iter()
        .flat_map(|r| &r.sections)
        .take(29)
        .enumerate()
        .map(|(i, section)| {
            let title = content::fill(tr(&section.title), &organ);
            let rows = section
                .items
                .iter()
                .filter_map(|item| curated_row(b, item))
                .collect();
            rail_section(s, 3 + i as u32, &title, true, rows)
        })
        .collect()
}

fn ladder_card(s: &AppState, w: f32, h: f32, compact: bool) -> El {
    let z = &s.body.zoom;
    let chain = z.chain();
    let lv = z.current();
    let layout = StoryLayout::new(w, h);
    let mut body = col().w_full().gap(if chain.guide { 6.0 } else { 8.0 });
    let station = s.body.focused.as_ref().map(|f|f.station);
    body = body.child(heading(format!("{}  ·  {} / {}", chain.organ, z.level + 1, chain.levels.len())));
    if lv.detail.is_some() {
        let link = |caption: &'static str| {
            el().role("button").label(caption).focusable(true).min_h(32.).center_y()
                .child(text(caption).font(sans(13., 545.)).color(tint()))
        };
        let mut links = row().gap(18.).center_y()
            .child(link(if z.show_detail { "Overview" } else { "Clinical notes" })
                .expanded(z.show_detail).on_press(|s: &mut AppState| {
                    s.body.zoom.show_detail = !s.body.zoom.show_detail;
                    s.body.zoom.part = None;
                }));
        if let Some(sources) = chain.sources {
            links = links.child(link("Sources").on_press(move |s: &mut AppState| {
                s.ui.credits_section = crate::shell::content::credits_section_index(sources);
                s.open_sheet(SheetKind::Credits);
            }));
        }
        body = body.child(links);
    }
    let selected = z.part.and_then(|i| lv.parts.get(i));
    body = body
        .child(story_title(if chain.guide { selected.map_or(lv.title, |p| p.name) } else { station.map_or(lv.title,|st|st.title()) },w))
        .child(
            text(if chain.guide && let Some(part) = selected { part.note }
                else { station.map_or(if z.show_detail { lv.detail.unwrap_or(lv.text) } else { lv.text },|st|st.text()) })
                .font(if compact { sans_lh(14.0, 407.0) } else { sans(CARD_TEXT, 407.0).lh(if chain.guide { 22.0 } else { 24.32 }) })
                .color(Color::srgb(0xe5e4e1))
                .w_full()
                .wrap(),
        );
    // A guide can be stepped through directly from the right card as well as the rail.
    // The compact numbered pills are placed in a fixed footer between the scrollable
    // copy and the primary action, so all steps stay visible and clickable without
    // covering the CTA. Each button keeps the full "Step N of M: title" accessible name.
    let mut guide_nav: Option<(El, f32)> = None;
    if chain.guide {
        let chip = 22.0;
        let gap = if layout.compact { 2.0 } else { 3.0 };
        let count = chain.levels.len();
        let cols = (((layout.width + gap) / (chip + gap)).floor() as usize).max(1);
        let rows = count.div_ceil(cols).max(1);
        let height = 14.0 + 4.0 + rows as f32 * chip + (rows.saturating_sub(1)) as f32 * gap + 1.0;
        let mut grid = row().key("guide-steps").w_full().gap(gap).flex_wrap();
        for (i, level) in chain.levels.iter().enumerate() {
            let active = i == z.level;
            let title = level.title.to_string();
            grid = grid.child(
                el()
                    .role("button")
                    .label(format!("Step {} of {}: {}", i + 1, count, title))
                    .a11y_selected(active)
                    .focusable(true)
                    .size(chip, chip)
                    .center()
                    .radius(7.0)
                    .fill(if active { tint().alpha(0.30) } else { Color::srgb(0xfff2e4).alpha(0.055) })
                    .border(1.0, if active { tint().alpha(0.9) } else { Color::srgb(0xfff2e4).alpha(0.12) })
                    .hover_fill(Color::srgb(0xfff2e4).alpha(0.14))
                    .child(
                        text(format!("{}", i + 1))
                            .font(sans(if layout.compact { 12.2 } else { 11.2 }, if active { 680. } else { 500. }))
                            .color(if active { tint() } else { Color::srgb(0xd9d5cf) }),
                    )
                    .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                        navigate(s, tx, |s| super::zoom::goto(s, i));
                    }),
            );
        }
        let nav = col()
            .w_full()
            .gap(3.0)
            .child(
                text(format!("Steps · {}", count))
                    .font(sans(10.8, 580.0).tracking(0.07))
                    .color(tint())
                    .w_full(),
            )
            .child(grid);
        guide_nav = Some((nav, height));
    }
    let forward = z.next().map(|next| {
            layout.link("ladder-next", content::fill(caption("rail.explore"),next.title), next.title).on_press(
                |s: &mut AppState, tx: &mut rune::Tx| {
                    navigate(s,tx,super::zoom::deeper);
                },
            )
    });
    if let Some(p) = selected.filter(|_| !chain.guide) {
        body = body.child(
            col()
                .key("ladder-part")
                .w_full()
                .gap(4.0)
                .pt(4.0)
                .child(text(p.name).font(serif(19.0, 410.0)).color(tint()).w_full().wrap())
                .child(text(p.note).font(sans_lh(if compact { 13.4 } else { 14.6 }, 407.0)).color(Color::srgb(0xd9d5cf)).w_full().wrap()),
        );
    }
    // On a section the lit structure's name and note follow the reader's choice.
    if let (Some(_), Some((_, label))) = (&lv.cut, &s.body.spotlight) {
        body = body.child(
            text(label.clone())
                .key("ladder-part")
                .font(serif(19.0, 410.0))
                .color(tint())
                .w_full()
                .wrap(),
        );
    }
    layout.card_with_steps(format!("level-{}-{}-{}-{:?}-{}", z.chain, z.level, z.show_detail, z.part, station.map_or("", |st| st.key.as_str())), body, guide_nav, forward)
}

/// Scale bar for a view `span` metres tall drawn `h` pixels high: (label, magnification, bar px).
fn scale_for_span(span: f32, w: f32, h: f32) -> (String, String, f32) {
    let m_per_px = span / h.max(1.0);
    let target = m_per_px * ruler_target(w);
    let pow = 10f32.powf(target.max(1e-12).log10().floor());
    let n = target / pow;
    let nice = if n < 1.5 { 1.0 } else if n < 3.5 { 2.0 } else if n < 7.5 { 5.0 } else { 10.0 } * pow;
    let px = nice / m_per_px;
    let label = if nice >= 0.01 {
        format!("Scale {:.0} cm", nice * 100.0)
    } else if nice >= 0.001 {
        format!("Scale {:.0} mm", nice * 1e3)
    } else if nice >= 1e-6 {
        format!("Scale {:.0} µm", nice * 1e6)
    } else if nice >= 0.99999e-9 {
        format!("Scale {:.0} nm", nice * 1e9)
    } else {
        format!("Scale {:.0} pm", nice * 1e12)
    };
    let physical = nice * 100.0 / 2.54 * 96.0;
    let mag = px / physical.max(1e-12);
    let mag_label = if mag < 1.0 {
        format!("1 ∶ {:.1}", (1.0 / mag).max(1.0))
    } else if mag < 10.0 {
        format!("{:.1}×", mag)
    } else {
        let whole = mag.round() as u64;
        let digits = whole.to_string();
        let mut grouped = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(c);
        }
        format!("{grouped}×")
    };
    (label, mag_label, px.max(28.0))
}

/// What the ruler of a level says: length, magnification and its width.
fn ladder_ruler(s: &AppState, w: f32, h: f32, compact: bool) -> (String, String, f32) {
    let z = &s.body.zoom;
    let (span, extent) = if z.current().cut.is_some() {
        (s.body.view_half(super::zoom::mesh_span(&s.body),w,h),h)
    } else {
        (super::zoom::view_span(z),if compact {mobile_stage(w,h)[0]} else {h.min(w)})
    };
    scale_for_span(span, w, extent)
}
fn ladder_controls(s: &AppState, w: f32, h: f32, compact: bool) -> El {
    let z = &s.body.zoom;
    let (label, mag, px) = ladder_ruler(s, w, h, compact);
    let scale = if z.field_guide() {
        col().gap(1.).items_center()
            .child(text(z.field.field()).font(sans(11.,520.)).color(tint()))
            .child(text(format!("→ {}",z.field.retina())).font(sans(11.,480.)).color(ink()))
    } else if z.chain().guide {
        text(format!("{} / {}", z.level + 1, z.chain().levels.len())).font(sans(12., 500.)).color(tint())
    } else { ruler(w,label,mag,px) };
    let gap = if compact { 6.0 } else { 9.0 };
    let round_size = if compact { 38.0 } else { 42.0 };
    let step_size = if compact { 34.0 } else { 38.0 };
    let toggle_size = if compact { 36.0 } else { 40.0 };
    let pill_h = if compact { 36.0 } else { 40.0 };
    let round = |glyph: &'static rune::Icon, label: &'static str| {
        el().role("button")
            .label(label)
            .focusable(true)
            .size(round_size, round_size)
            .center()
            .radius(round_size * 0.5)
            .fill(float_fill())
            .backdrop_blur(quality::blur(21.0))
            .border(1.0, rim())
            .hover_fill(Color::srgb(0x201d1c).alpha(0.92))
            .child(icon(glyph, 18.0).color(Color::srgb(0xccd0d8)))
    };
    let replay = z.replays().then(|| round(&crate::shell::icons::REPLAY, "Play this step again")
        .key("step-replay")
        .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
            s.body.zoom.replay();
            tx.instant();
        }));
    let pause = if z.paused {
        round(&crate::shell::icons::PLAY, "Play the animation")
    } else {
        round(&crate::shell::icons::PAUSE, "Pause the animation")
    }
    .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
        s.body.zoom.paused = !s.body.zoom.paused;
        tx.instant();
    });
    let step = |label: &'static str, glyph: &'static rune::Icon, by: f32| {
        el().role("button")
            .label(label)
            .focusable(true)
            .size(step_size, step_size)
            .center()
            .radius(step_size * 0.5)
            .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
            .child(icon(glyph, 18.0).color(Color::srgb(0xccd0d8)))
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                let b = &mut s.body;
                b.moving_until = tx.unix_ms() + 150;
                if b.zoom.current().cut.is_some() {
                    b.zoom_step((-by).exp());
                } else {
                    b.zoom.zoom = (b.zoom.zoom + by).clamp(-1.3, 0.9);
                }
                tx.instant();
            })
    };
    let zoom_pill = row()
        .key("zoom-pill")
        .h(pill_h)
        .px(1.0)
        .gap(1.0)
        .center_y()
        .radius(pill_h * 0.5)
        .fill(float_fill())
        .backdrop_blur(quality::blur(21.0))
        .border(1.0, rim())
        .child(step("Zoom out", &MINUS, 0.22))
        .child(el().w(1.0).h(16.0).fill(Color::srgb(0xcdd8e6).alpha(0.18)))
        .child(step("Zoom in", &PLUS, -0.22));
    let recenter = round(&RESTORE, "Recenter this view").on_press(|s: &mut AppState, tx: &mut rune::Tx| {
        let b = &mut s.body;
        b.moving_until = tx.unix_ms() + 150;
        super::zoom::recenter(b);
        tx.instant();
    });
    let mut pager = annotations::pager(s);
    let compact_pager = if compact { pager.take() } else { None };
    let controls = row().key("view-controls").gap(gap).center_y()
        .child(if z.current().photograph.is_some(){el().size(round_size,round_size)}else{pause})
        .children(replay)
        .children(pager)
        .children(detail_control::in_row(s, w, h, compact))
        .child(annotations::toggle(s, toggle_size))
        .child(zoom_pill).child(recenter);
    let place = bottom_row(s, w, h, compact);
    let width = place.width + if detail_control::shown_in_row(s, &place) { DETAIL_CONTROL[0][0] + place.gap } else { 0. };
    if compact {
        let bottom = h - mobile_card_height(h) - 10.0;
        let mut layer = el()
            .key("atlas-mobile-controls")
            .absolute(0.0, bottom - 42.0)
            .w(w)
            .h(42.0)
            .child(mobile_ruler(w,scale));
        if let Some(pager) = compact_pager {
            layer = layer.child(el().key("annotation-pager-holder").absolute(w - 10.0 - 80.0 - if detail_control::useful(s) { 46. } else { 0. }, -43.0).child(pager));
        }
        return layer.child(controls.absolute(w - 10.0 - width, 0.0));
    }
    col().w(width).gap(8.0).items_center().child(scale).child(controls).absolute(place.right - width, h - 114.0)
}

/// What stopped the 3D view, with a button to try again.
fn problem(message: String, y: f32, w: f32) -> El {
    row()
        .key("stage-problem")
        .absolute(0.0, y)
        .w(w)
        .justify_center()
        .gap(8.0)
        .child(el().padding(8.).radius(8.).fill(float_fill())
            .child(text(message).font(sans(12.0, 500.0)).color(Color::srgb(0xffb5ad))))
        .child(
            el().role("button").label("Retry").focusable(true).h(32.0).px(12.0).center().radius(16.0)
                .fill(Color::srgb(0xedb694)).child(text("Retry").font(sans(11.5, 550.0)).color(Color::srgb(0x1c1919)))
                .on_press(|s: &mut AppState| s.body.retry_models()),
        )
}

pub(super) fn render(s: &AppState, w: f32, h: f32, root: El) -> El {
    let compact = w < 760.0;
    if !s.ui.clean {
        annotations::prepare(s, w, h, None, 0.0, s.body.flight.is_some());
    }
    let mut stack = root;
    if s.ui.clean {
        if let Some(card) = pieces::card(s, w, h) {
            stack = stack.child(card.inert());
        }
        return stack;
    }
    // Loading / error overlays from the legacy workspace remain useful while the first frame loads.
    #[cfg(target_arch = "wasm32")]
    let detail = gpu::failed_detail().filter(|_| s.body.on_stage())
        .map(|name| format!("{name} detail unavailable"));
    #[cfg(not(target_arch = "wasm32"))]
    let detail: Option<String> = None;
    if let Some(message) = s.body.problem().or(detail.clone()) {
        stack = stack.child(problem(message, if detail.is_some() { h - 112.0 } else { h * 0.45 }, w));
    } else if s.body.awaits_picture() && (s.body.flight.is_none() || !s.body.on_stage()) {
        stack = stack.child(
            row()
                .absolute(0.0, h * 0.45)
                .w_full()
                .justify_center()
                .child(el().padding(8.).radius(8.).fill(float_fill())
                    .child(text("Preparing the anatomy…").font(sans(13.0, 450.0)).color(tint()))),
        );
    }
    stack = stack.child(pieces::top_bar(s, w, compact));
    if compact {
        stack = stack.child(pieces::pills(s, w));
        if s.ui.sheet.is_none() {
            if let Some(card) = pieces::card(s, w, h) {
                stack = stack.child(card);
            }
        }
    } else {
        stack = stack.child(pieces::rail(s, w, h));
    }
    if !compact && s.ui.sheet.is_none() {
        if let Some(card) = pieces::card(s, w, h) {
            stack = stack.child(card);
        }
    }
    if !compact && s.ui.sheet.is_none() {
        stack = stack.child(pieces::hint(s, w, h, compact));
        if !s.ui.atlas_labels && let Some(label) = spotlight_label(s, w, h) {
            stack = stack.child(label);
        }
    }
    stack = stack.child(pieces::controls(s, w, h, compact));
    stack = annotations::overlay(stack, s, w, h, s.body.flight.is_some());
    stack = detail_control::overlay(stack, s, w, h);
    if s.ui.sheet.is_none() && !s.ui.atlas_labels {
        if let Some(tip) = hover_tip(s, w, h, compact) {
            stack = stack.child(tip);
        }
    }
    if compact && s.ui.atlas_tray {
        stack = stack.child(systems_tray(s, w, h));
    }
    stack
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_wheel_zooms_in_on_ladder_scenes_and_section_levels() {
        let mut rt = desktop();
        zoom::open_named(&mut rt.state, "heart", "left-ventricle-wall");
        settle(&mut rt);
        let before = rt.state.body.zoom.zoom;
        let span_before = super::zoom::view_span(&rt.state.body.zoom);
        rt.wheel_event(rune::WheelEvent::new(0.0, 120.0).at(640.0, 400.0));
        settle(&mut rt);
        assert!(rt.state.body.zoom.zoom < before, "wheel forward must magnify a procedural level");
        assert!(super::zoom::view_span(&rt.state.body.zoom) < span_before);

        let mut rt = desktop();
        zoom::open_named(&mut rt.state, "heart", "heart-chambers");
        settle(&mut rt);
        rt.state.body.zoom.dive = None;
        super::zoom::sync(&mut rt.state.body);
        let before = rt.state.body.half;
        rt.wheel_event(rune::WheelEvent::new(0.0, 120.0).at(640.0, 400.0));
        settle(&mut rt);
        // A forward notch shrinks the section height (zoom in), not enlarges it.
        assert!(rt.state.body.half < before, "wheel forward must magnify a section level");
    }

    #[test]
    fn document_scroll_stays_open_and_does_not_move_the_underlying_camera() {
        for (w,h) in [(320.,568.),(390.,844.),(1280.,800.)] {
            let mut rt=desktop();
            rt.set_viewport((w,h),1.);
            zoom::open_named(&mut rt.state,"spot-case","supply");
            settle(&mut rt);
            rt.click_by_role("button","Sources");
            settle(&mut rt);
            let y=|rt:&rune::Runtime<AppState>|rt.find_all_by_role("button","Reference reader").first().unwrap().rect[1];
            let before=y(&rt);
            let close=rt.find_all_by_role("button","Close").first().unwrap().rect;
            if w<760. {
                for (i,p) in [0.85,0.78,0.70,0.63,0.58,0.52,0.52].into_iter().enumerate() {
                    let phase=match i {0=>rune::TouchPhase::Started,6=>rune::TouchPhase::Ended,_=>rune::TouchPhase::Moved};
                    rt.touch(1,phase,w*0.5,h*p,0.1+0.05*i as f64);
                    rt.frame(0.05);
                }
            } else {
                rt.wheel(w*0.5,h*0.64,-310.);
            }
            settle(&mut rt);
            assert_eq!(rt.state.ui.sheet,Some(SheetKind::Credits));
            assert!(y(&rt)<before-12.,"{w} document did not scroll: {} vs {before}",y(&rt));
            for delta in [-1800.,-1800.,1900.] {
                rt.wheel(w*0.5,h*0.69,delta);
                settle(&mut rt);
                assert_eq!(rt.state.ui.sheet,Some(SheetKind::Credits));
                assert_eq!(rt.find_all_by_role("button","Close").first().unwrap().rect,close);
            }
            let z=&rt.state.body.zoom;
            assert_eq!([z.yaw,z.pitch,z.zoom],[0.;3]);
            rt.click_by_role("button","Close");
            settle(&mut rt);
            assert!(rt.state.ui.sheet.is_none());
            assert_eq!(rt.state.body.zoom.current().key,"supply");
        }
    }

    #[test]
    fn case_mechanisms_and_annotations_are_reachable_in_the_atlas() {
        for mobile in [false,true] {
            let mut rt=if mobile {phone(false)}else{desktop()};
            zoom::open_named(&mut rt.state,"spot-case","endothelium");
            settle(&mut rt);
            rt.click("atlas-annotations");
            settle(&mut rt);
            assert!(rt.state.ui.atlas_labels);
            if mobile {rt.click("atlas-system-pill");settle(&mut rt);}
            rt.click_by_role("button","22. CD8+ T-cell endotheliopathy");
            settle(&mut rt);
            let z=&rt.state.body.zoom;
            assert_eq!(z.current().parts[z.part.unwrap()].mechanism,Some(22));
            let saved=atlas_moment(&rt.state.body);
            atlas_home(&mut rt.state);
            atlas_restore(&mut rt.state,&saved);
            let z=&rt.state.body.zoom;
            assert_eq!(z.current().parts[z.part.unwrap()].mechanism,Some(22));
        }
    }

    #[test]
    fn clinic_swipe_moves_the_notes_without_dragging_the_scene() {
        let mut rt = phone(false);
        zoom::open(&mut rt.state, zoom::chain_index("visual-clinic").unwrap());
        settle(&mut rt);
        rt.click_by_role("button", "Clinical notes");
        settle(&mut rt);
        let position = |rt: &rune::Runtime<AppState>| {
            rt.find_all_by_role("button", "Overview").first().map(|e| e.rect[1])
        };
        let top = position(&rt).unwrap();
        let forward = rt.find("ladder-next").unwrap();
        for (i, y) in [712., 692., 672., 652., 632., 616., 606., 606.].into_iter().enumerate() {
            let phase = match i {
                0 => rune::TouchPhase::Started,
                7 => rune::TouchPhase::Ended,
                _ => rune::TouchPhase::Moved,
            };
            rt.touch(1, phase, 212., y, 0.1 + 0.05 * i as f64);
            rt.frame(0.05);
        }
        settle(&mut rt);
        let z = &rt.state.body.zoom;
        assert_eq!((z.yaw, z.pitch), (0., 0.));
        assert!(position(&rt).is_none_or(|y| y < top - 12.));
        assert_eq!(rt.find("ladder-next"), Some(forward));
        rt.click("ladder-next");
        settle(&mut rt);
        assert_eq!(rt.state.body.zoom.current().key, "fundus");
    }

    #[test]
    fn labels_never_overlap_and_stay_in_bounds() {
        // Two phone labels beside nearby markers (Lungs, Heart) plus a far one.
        let slots = [(100.0, 80.0, 300.0), (110.0, 80.0, 305.0), (300.0, 60.0, 302.0), (100.0, 80.0, 990.0)];
        let packed = pack_labels(&slots, 90.0, 700.0, 30.0);
        assert_eq!(packed[0], Some(300.0));
        assert_eq!(packed[1], Some(330.0), "overlapping pill moves below");
        assert_eq!(packed[2], Some(302.0), "a pill beside them keeps its height");
        assert_eq!(packed[3], None, "past the bottom: dropped, not stacked over others");
        for (i, a) in packed.iter().enumerate() {
            for (j, b) in packed.iter().enumerate().skip(i + 1) {
                let (Some(ya), Some(yb)) = (a, b) else { continue };
                let (sa, sb) = (slots[i], slots[j]);
                let beside = sa.0 + sa.1 + 4.0 <= sb.0 || sb.0 + sb.1 + 4.0 <= sa.0;
                assert!(beside || (ya - yb).abs() >= 30.0, "{i} and {j} overlap");
            }
        }
    }

    /// The real app view on a phone, settled, with the systems tray open or closed.
    fn phone(tray: bool) -> rune::Runtime<AppState> {
        let mut s = AppState::new();
        s.ui.atlas_tray = tray;
        let mut rt = rune::Runtime::new(s, crate::view, (390.0, 844.0), rune::Env::new(true, 2.0));
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        rt.frame(1.0 / 60.0);
        rt
    }

    fn escape(rt: &mut rune::Runtime<AppState>) {
        rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn the_phone_tray_is_a_modal_dialog() {
        let mut rt = phone(true);
        assert!(rt.find("systems-tray-panel").is_some(), "tray shown");
        // The controls behind it are inert: a press there closes the tray and does nothing else.
        let half = rt.state.body.half;
        let _ = rt.try_click_by_role("button", "Zoom in");
        assert_eq!(rt.state.body.half, half, "zoom behind the tray must not run");
        // Escape is the dialog's own: it closes even without the app's key handler.
        let mut rt = phone(true);
        escape(&mut rt);
        assert!(!rt.state.ui.atlas_tray, "Escape closes the tray");
    }

    /// The phone flow a reader takes: systems tray → a system → its tray → an organ → an
    /// explore level, every step by touch.
    #[test]
    fn a_phone_reaches_the_heart_chambers_by_touch() {
        let mut rt = phone(false);
        let mut time = 0.0;
        let mut tap = |rt: &mut rune::Runtime<AppState>, label: &str| {
            let e = rt
                .elements()
                .into_iter()
                .find(|e| !e.inert && e.label.as_deref() == Some(label) && e.visible[2] > 0.0)
                .unwrap_or_else(|| panic!("no live {label}: {:?}", rt.elements().iter().filter(|e| !e.inert).filter_map(|e| e.label.clone()).collect::<Vec<_>>()));
            let [x, y, w, h] = e.visible;
            for phase in [rune::TouchPhase::Started, rune::TouchPhase::Ended] {
                time += 0.06;
                rt.touch(1, phase, x + w / 2.0, y + h / 2.0, time);
                rt.frame(1.0 / 60.0);
            }
            settle(rt);
        };
        tap(&mut rt, "Systems");
        assert!(rt.state.ui.atlas_tray, "tray opens");
        tap(&mut rt, "Cardiovascular");
        assert!(rt.state.body.atlas_system.is_some() && !rt.state.ui.atlas_tray);
        tap(&mut rt, "Cardiovascular");
        assert!(rt.state.ui.atlas_tray, "the system pill opens its tray");
        tap(&mut rt, "Heart");
        assert!(rt.state.body.only.is_some(), "Heart opened");
        assert_eq!(rt.state.body.atlas_title.as_deref(), Some("Heart"));
        tap(&mut rt, "Cardiovascular");
        tap(&mut rt, "Chambers");
        assert!(rt.state.body.zoom.active && !rt.state.ui.atlas_tray);
        assert_eq!(rt.state.body.zoom.level,0);
        // A mouse in a narrow window takes the same path.
        let mut rt = phone(false);
        rt.click_by_role("button", "Systems");
        settle(&mut rt);
        assert!(rt.state.ui.atlas_tray, "a click opens the tray");
        rt.click_by_role("button", "Cardiovascular");
        settle(&mut rt);
        rt.click_by_role("button", "Cardiovascular");
        settle(&mut rt);
        assert!(rt.state.ui.atlas_tray, "a click on the system pill opens its tray");
    }

    #[test]
    fn both_variants_reach_every_shipped_chain_through_an_organ_or_branch() {
        let chains = super::super::zoom::chains();
        for variant in [0,1] {
            let mut found = std::collections::BTreeSet::new();
            for system in 0..ATLAS_SYSTEMS.len() {
                for (title,ids) in system_entries(variant,system) {
                    let part=&catalog().parts[ids[0]];
                    if let Some((Explore::Ladder(c),_))=explore_target(title,&part.name,part.layer,ids.len()) {
                        found.insert(chains[c].key);
                    }
                }
            }
            if found.contains("lung") && super::super::zoom::chain_index("alveolus").is_some() {
                found.insert("alveolus");
            }
            for c in chains {
                if found.contains(c.key) { found.extend(c.branches.iter().map(String::as_str)); }
            }
            let missing:Vec<_>=chains.iter().filter(|c|!found.contains(c.key)).map(|c|c.key).collect();
            assert!(missing.is_empty(), "variant {variant}: no path to {missing:?}");
        }
    }

    #[test]
    fn lung_stations_keep_the_airway_path_and_restore_the_anatomical_view() {
        let system = atlas_system_index("respiratory").unwrap();
        let (label, group) = &system_entries(0, system)[0];
        for mobile in [false, true] {
            let mut rt = if mobile { phone(false) } else { desktop() };
            atlas_open_system(&mut rt.state, system);
            atlas_open_group(&mut rt.state, group.clone(), label.clone(), group.first().copied());
            settle(&mut rt);
            assert!(rt.state.body.paired_lungs());
            let pose = rt.state.body.pose();
            if mobile {
                rt.click("atlas-system-pill");
                settle(&mut rt);
            }
            rt.click_by_role("button", "Lung hila");
            settle(&mut rt);
            assert!(!rt.state.ui.atlas_tray);
            let b = &rt.state.body;
            let focus = b.focused.as_ref().unwrap();
            assert_eq!(focus.station.key, "lung-hila");
            assert!(focus.ids.iter().all(|i| group.contains(i) || super::super::material::group("lung:context").contains(i)));
            assert!(b.preview().is_none());
            crate::body::atlas_recenter(&mut rt.state);
            crate::body::atlas_up(&mut rt.state);
            settle(&mut rt);
            assert!(rt.state.body.focused.is_none());
            assert_eq!(rt.state.body.pose(), pose);
            assert_eq!(rt.state.body.only.as_ref(), Some(group));
            rt.click("reading-explore");
            settle(&mut rt);
            assert_eq!(rt.state.body.zoom.chain().key, "lung");
        }
    }

    #[test]
    fn phone_lung_ladder_exposes_parts_and_returns_to_the_same_lungs() {
        let mut rt=phone(false);
        let system=atlas_system_index("respiratory").unwrap();
        let (label,group)=&system_entries(0,system)[0];
        crate::body::atlas_open_system(&mut rt.state,system);
        crate::body::atlas_open_group(&mut rt.state,group.clone(),label.clone(),group.first().copied());
        settle(&mut rt);
        rt.click("reading-explore");
        settle(&mut rt);
        assert_eq!(rt.state.body.zoom.chain().key,"lung");
        rt.click("atlas-system-pill");
        settle(&mut rt);
        let label=rt.state.body.zoom.current().parts[0].name;
        rt.click_by_role("button",label);
        settle(&mut rt);
        assert_eq!(rt.state.body.zoom.part,Some(0));
        assert!(!rt.state.ui.atlas_tray);
        rt.click("atlas-home-pill");
        settle(&mut rt);
        assert!(!rt.state.body.zoom.active);
        assert_eq!(rt.state.body.only.as_ref(),Some(group));
    }

    #[test]
    fn a_tray_that_leaves_the_screen_is_closed() {
        let mut rt = phone(true);
        // Widening past the phone layout unmounts the tray; its flag must not linger.
        rt.set_viewport((1280.0, 800.0), 2.0);
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        rt.frame(1.0 / 60.0);
        assert!(rt.find("systems-tray-panel").is_none());
        assert!(!rt.state.ui.atlas_tray, "a hidden tray is closed, not left open");
        // Back on a phone it stays closed.
        rt.set_viewport((390.0, 844.0), 2.0);
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        assert!(rt.find("systems-tray-panel").is_none());
    }

    fn desktop() -> rune::Runtime<AppState> {
        let mut rt = rune::Runtime::new(AppState::new(), crate::view, (1280.0, 800.0), rune::Env::new(true, 1.0));
        // A reused piece of the interface has to be what would be built now.
        rt.verify_memos(rune::memo::MemoVerifyMode::Strict { every: 1 });
        settle(&mut rt);
        rt
    }

    fn settle(rt: &mut rune::Runtime<AppState>) {
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        rt.frame(1.0 / 60.0);
    }

    /// Where the reader is, in words: the destination a button led to.
    fn place(s: &AppState) -> String {
        let b = &s.body;
        if !b.active {
            return format!("workspace:{:?}", s.mode);
        }
        if b.micro.active {
            let (group, page) = super::super::micro::current(&b.micro);
            return format!("diagram:{group}:{page}");
        }
        if b.zoom.active {
            if let Some(f)=&b.focused {
                return format!("station:{}",f.station.title());
            }
            return format!("explore:{}:{}", b.zoom.chain().organ, b.zoom.current().title);
        }
        if let Some(f)=&b.focused {
            return format!("station:{}",f.station.title());
        }
        if let Some(t) = &b.atlas_title {
            return format!("structure:{t}");
        }
        match b.atlas_system {
            Some(i) => format!("system:{}", ATLAS_SYSTEMS[i].title),
            None => "whole body".into(),
        }
    }

    /// Buttons on screen, by region: rail (left), card (right), stage and controls.
    fn buttons(rt: &rune::Runtime<AppState>) -> (Vec<String>, Vec<String>, Vec<String>) {
        let (w, _) = rt.viewport();
        let (mut rail, mut card, mut other) = (Vec::new(), Vec::new(), Vec::new());
        for e in rt.elements() {
            if e.role != "button" || e.inert || e.exiting || e.visible[2] <= 0.0 {
                continue;
            }
            let Some(label) = e.label.clone() else { continue };
            let x = e.visible[0];
            if e.visible[1] < 70.0 {
                continue; // top bar
            }
            if x < w * 0.3 {
                rail.push(label);
            } else if x > w * 0.68 && !matches!(label.as_str(),"Zoom in"|"Zoom out"|"Recenter this view") {
                card.push(label);
            } else {
                other.push(label);
            }
        }
        (rail, card, other)
    }

    /// Every navigable view and where each of its buttons leads, for comparison with
    /// another atlas: `cargo test -p oculum dump_navigation -- --ignored`
    /// writes `.tmp/nav/oculum-nav.json`.
    #[test]
    #[ignore]
    fn dump_navigation() {
        use serde_json::json;
        let mut rt = desktop();
        let mut views = Vec::new();
        let quick = std::env::var_os("OCULUM_VIEWS_ONLY").is_some();
        let skip = |l: &str| matches!(l, "Back" | "Whole body" | "Hide navigation" | "Show navigation");
        // Follow each rail and card button of the current view one step, coming back each time.
        let explore = |rt: &mut rune::Runtime<AppState>, reopen: &dyn Fn(&mut AppState)| -> serde_json::Value {
            *rt = desktop();
            reopen(&mut rt.state);
            settle(rt);
            let (rail, card, other) = buttons(rt);
            let here = place(&rt.state);
            let mut leads = Vec::new();
            let mut occurrences = std::collections::BTreeMap::new();
            for (side, label) in rail.iter().map(|l| ("rail", l)).chain(card.iter().map(|l| ("card", l))) {
                if quick {break;}
                if skip(label) {
                    continue;
                }
                // A fresh app per step: a button may change state that outlives its view.
                let mut fresh = desktop();
                reopen(&mut fresh.state);
                settle(&mut fresh);
                // A card and a rail may offer the same link. Scope the action to
                // the particular live Rune node, and use the real scrolling list.
                let ordinal = occurrences.entry((side, label)).or_insert(0usize);
                let item = fresh.find_all_by_role("button", label).into_iter().filter(|e| {
                    !e.inert && !e.exiting && e.rect[1] >= 70.0
                        && if side == "rail" { e.rect[0] < 384.0 } else { e.rect[0] > 870.4 }
                }).nth(*ordinal);
                *ordinal += 1;
                let Some(item) = item else {
                    leads.push(json!({"button":label, "side":side, "to":"unreachable: no matching node in region"}));
                    continue;
                };
                let mut scrolled = false;
                if side == "rail" && item.rect[1] + item.rect[3] > 740.0 {
                    fresh.wheel(100., 520., 430. - item.rect[1]);
                    settle(&mut fresh);
                    scrolled = true;
                }
                if side == "card" && label == "Sources" && item.rect[1]+item.rect[3] > StoryLayout::new(1280.,800.).y-5. {
                    fresh.wheel(1100., 440., -340.);
                    settle(&mut fresh);
                    scrolled = true;
                }
                let to = match fresh.try_click_by_role_in(&item.path, "button", label) {
                    Ok(()) => {
                        settle(&mut fresh);
                        let p = place(&fresh.state);
                        if p == here { "same view (toggle or no-op)".to_string() } else { p }
                    }
                    Err(e) => format!("unreachable: {}", e.to_string().chars().take(120).collect::<String>()),
                };
                leads.push(json!({ "button": label, "side": side, "scrolled": scrolled, "to": to }));
            }
            json!({ "view": here, "rail": rail, "card": card, "stage": other, "leads": leads })
        };
        views.push(explore(&mut rt, &|s: &mut AppState| crate::body::atlas_home(s)));
        for sys in 0..ATLAS_SYSTEMS.len() {
            views.push(explore(&mut rt, &move |s: &mut AppState| crate::body::atlas_open_system(s, sys)));
            for (title, group) in system_entries(rt.state.body.variant, sys) {
                // Direct links land on an existing exploration level, counted below.
                if related::study(group).filter(|e|e.title() == title).and_then(|e|e.destination()).is_some() { continue; }
                let first = group.first().copied();
                let open = move |s: &mut AppState| {
                    crate::body::atlas_open_system(s, sys);
                    crate::body::atlas_open_group(s, group.clone(), title.clone(), first);
                };
                views.push(explore(&mut rt, &open));
            }
        }
        for (c, chain) in super::super::zoom::chains().iter().enumerate() {
            for i in 0..chain.levels.len() {
                views.push(explore(&mut rt, &move |s: &mut AppState| super::super::zoom::open_at(s, c, i)));
            }
        }
        for g in 0..super::super::micro::count() {
            for page in 0..super::super::micro::pages(g).len() {
                views.push(explore(&mut rt, &move |s: &mut AppState| super::super::micro::open(s, g, page)));
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/nav");
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("oculum-nav.json");
        std::fs::write(&out, serde_json::to_string_pretty(&views).unwrap()).unwrap();
        eprintln!("{} views → {}", views.len(), out.display());
    }

    /// Whole body, system and structure rails share one header row: stepping in or out
    /// never moves the back arrow.
    #[test]
    fn the_rail_stays_put_from_whole_body_to_system_to_structure() {
        let mut rt = desktop();
        let header = |rt: &rune::Runtime<AppState>| rt.find("atlas-rail-header").expect("rail header");
        let home = header(&rt);
        rt.click_by_role("button", "Cardiovascular");
        settle(&mut rt);
        assert!(rt.state.body.atlas_system.is_some());
        let system = header(&rt);
        // A subsystem, clicked in the rail as a user would.
        let first = system_entries(rt.state.body.variant, rt.state.body.atlas_system.unwrap())[0].0.clone();
        rt.click_by_role("button", &first);
        settle(&mut rt);
        assert!(rt.state.body.only.is_some(), "{first} opened");
        let inside = header(&rt);
        assert_eq!(home, system, "whole body → system moved the rail");
        assert_eq!(system, inside, "system → {first} moved the back arrow");
        // Every entry of every system, and an explore level, keep the same header row.
        for sys in 0..ATLAS_SYSTEMS.len() {
            crate::body::atlas_open_system(&mut rt.state, sys);
            settle(&mut rt);
            assert_eq!(header(&rt), home, "{} moved the rail", ATLAS_SYSTEMS[sys].title);
            for (title, group) in system_entries(rt.state.body.variant, sys) {
                // Long rails scroll, so open the entry as its row would.
                let first = group.first().copied();
                crate::body::atlas_open_group(&mut rt.state, group.clone(), title.clone(), first);
                settle(&mut rt);
                assert_eq!(header(&rt), home, "{} → {title} moved the back arrow", ATLAS_SYSTEMS[sys].title);
                crate::body::atlas_open_system(&mut rt.state, sys);
                settle(&mut rt);
            }
        }
        super::super::zoom::open_at(&mut rt.state, 0, 0);
        settle(&mut rt);
        assert_eq!(header(&rt), home, "an explore level moved the back arrow");
    }

    #[test]
    fn short_phones_keep_the_resting_scene_above_controls_and_scales_nonzero() {
        for (w,h) in [(320.,568.),(360.,640.),(390.,844.),(430.,932.),(740.,390.)] {
            let [size,shift] = mobile_stage(w,h);
            let centre = (1.-shift)*0.5*h;
            assert!(centre-size*0.5 >= 93.9);
            assert!(centre+size*0.5 <= h-mobile_card_height(h)-57.9);
            // A guide shows its step number instead of a ruler.
            for level in zoom::chains().iter().filter(|c|!c.guide).flat_map(|c|c.levels) {
                for factor in [0.273,1.,2.46] {
                    let (label,_,width) = scale_for_span(level.span*factor,w,size);
                    assert!(!label.starts_with("Scale 0 "), "{}: {label}",level.key);
                    assert!(width+28. <= w-200., "{}: {width}",level.key);
                }
            }
        }
    }

    /// The control for detail belongs to the row at the bottom right: in it where there is room,
    /// else above it with the same right edge.
    #[test]
    fn the_detail_control_lines_up_with_the_bottom_row() {
        let mut in_row = 0;
        for (w, h) in [(320., 568.), (390., 844.), (760., 700.), (900., 700.), (1024., 690.), (1280., 800.), (1440., 900.), (1920., 1080.)] {
            for place in ["home", "system", "organ", "guide"] {
                let mut rt = desktop();
                rt.set_viewport((w, h), 1.);
                atlas_home(&mut rt.state);
                match place {
                    "system" => atlas_open_system(&mut rt.state, 1),
                    "organ" => {
                        let (title, group) = &system_entries(0, 1)[0];
                        atlas_open_system(&mut rt.state, 1);
                        atlas_open_group(&mut rt.state, group.clone(), title.clone(), group.first().copied());
                    }
                    "guide" => zoom::jump(&mut rt.state, zoom::chain_index("knee-surgery").unwrap(), 6),
                    _ => {}
                }
                rt.state.body.flight = None;
                rt.state.body.zoom.dive = None;
                settle(&mut rt);
                let elements = rt.elements();
                let of = |key: &str| elements.iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect).unwrap_or_else(|| panic!("{w} {place}: no {key}"));
                let button = |label: &str| elements.iter().find(|e| !e.exiting && e.label.as_deref() == Some(label)).map(|e| e.rect).unwrap_or_else(|| panic!("{w} {place}: no {label}"));
                let (detail, last) = (of("detail-control"), button("Recenter this view"));
                let right = last[0] + last[2];
                let label = elements.iter().find(|e| !e.exiting && e.label.as_deref().is_some_and(|l| l.ends_with("annotations") && !l.starts_with("Next"))).map(|e| e.rect);
                let zoom = of("zoom-pill");
                assert!(detail[0] >= 0. && detail[1] >= 60., "{w} {place}: {detail:?}");
                if (detail[1] + detail[3] * 0.5 - (zoom[1] + zoom[3] * 0.5)).abs() < 0.6 {
                    in_row += 1;
                    assert_eq!(detail[3], zoom[3], "{w} {place}: another height");
                    let next = label.unwrap_or(zoom);
                    assert!((next[0] - (detail[0] + detail[2]) - 9.).abs() < 0.6, "{w} {place}: {detail:?} beside {next:?}");
                } else {
                    assert!((detail[0] + detail[2] - right).abs() < 0.6, "{w} {place}: it ends at {} and the row at {right}", detail[0] + detail[2]);
                    assert!(detail[1] + detail[3] < zoom[1], "{w} {place}: not above");
                }
                // The row itself stays where it was.
                let edge = if w < 760. { w - 10. } else { w - side_inset(w) };
                assert!((right - edge).abs() < 1.1, "{w} {place}: the row ends at {right} instead of {edge}");
            }
        }
        assert!(in_row >= 10, "only {in_row} times in the row");
    }

    #[test]
    fn atlas_controls_have_clearance_at_every_breakpoint() {
        let mut problems = std::collections::BTreeSet::new();
        for (w,h) in [(320.,568.),(360.,740.),(390.,844.),(430.,932.),(759.,500.),
                      (760.,500.),(844.,390.),(960.,540.),(1024.,690.),(1120.,720.),
                      (1121.,720.),(1280.,800.),(1440.,900.),(1920.,1080.)] {
            let mut rt = desktop();
            rt.set_viewport((w,h),1.);
            let mut header_y = None;
            let mut check = |rt:&mut rune::Runtime<AppState>, kind:&str| {
                settle(rt);
                let elements = rt.elements();
                let bounds = |label:&str| elements.iter().find(|e| !e.exiting && !e.inert &&
                    e.role=="button" && e.label.as_deref()==Some(label)).map(|e|e.rect);
                if w>=760. {
                    let [x,y,_,hh] = bounds("Hide navigation").unwrap();
                    let cy = y+hh*0.5;
                    assert_eq!(*header_y.get_or_insert(cy),cy,"{w} {kind}");
                    if let Some([a,b,width,height])=bounds("Whole body") {
                        if x-a-width < 14. || (b+height*0.5-cy).abs()>0.51 {
                            problems.insert(format!("{w} {kind}: Whole body gap {:.1}, offset {:.1}",x-a-width,b+height*0.5-cy));
                        }
                    }
                }
                let controls:Vec<_> = elements.iter().filter(|e| !e.exiting && !e.inert &&
                    e.visible[2]>0. && e.visible[3]>0. && (e.role=="button" || e.key.as_deref()==Some("scale-readout"))).collect();
                for (i,e) in controls.iter().enumerate() {
                    let name = e.label.as_deref().unwrap_or(&e.path);
                    let [x,y,a,b] = e.visible;
                    if e.rect[0]< -0.5 || e.rect[0]+e.rect[2]>w+0.5 {
                        problems.insert(format!("{w} {kind}: outside viewport {name} {:?}",e.rect));
                    }
                    for other in &controls[i+1..] {
                        if e.path.starts_with(&format!("{}/",other.path)) || other.path.starts_with(&format!("{}/",e.path)) {continue;}
                        let [xx,yy,aa,bb] = other.visible;
                        if (x+a).min(xx+aa)-x.max(xx)>0.51 && (y+b).min(yy+bb)-y.max(yy)>0.51 {
                            problems.insert(format!("{w} {kind}: {name} over {} {:?} {:?}",other.label.as_deref().unwrap_or(&other.path),e.visible,other.visible));
                        }
                    }
                }
            };
            check(&mut rt,"body");
            for key in ["cardiovascular","integumentary","connective","respiratory","reproductive","muscular"] {
                let sys = atlas_system_index(key).unwrap();
                atlas_open_system(&mut rt.state,sys);
                check(&mut rt,key);
            }
            let (entry,group)=related::named("gait").unwrap();
            atlas_open_group(&mut rt.state,group.to_vec(),entry.title().into(),group.first().copied());
            check(&mut rt,"gait");
            atlas_home(&mut rt.state);
            let sys = atlas_system_index("cardiovascular").unwrap();
            let (title,group) = &system_entries(0,sys)[0];
            atlas_open_system(&mut rt.state,sys);
            atlas_open_group(&mut rt.state,group.clone(),title.clone(),group.first().copied());
            check(&mut rt,"organ");
            for (key,level) in [("heart","heart-chambers"),("eye","optic-nerve"),("eye","retinal"),("scotoma","spot-field"),
                                 ("spot-case","endothelium"),("visual-clinic","right-fundus"),("visual-clinic","antiretinal-antibodies")] {
                zoom::open_named(&mut rt.state,key,level);
                check(&mut rt,level);
            }
        }
        assert!(problems.is_empty(), "{} overlaps:\n{}",problems.len(),problems.into_iter().collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn every_rail_folds_and_unfolds() {
        let mut rt = desktop();
        rt.click_by_role("button", "Cardiovascular");
        settle(&mut rt);
        rt.click_by_role("button", "Hide navigation");
        settle(&mut rt);
        assert!(rt.state.ui.atlas_rail_folded);
        assert!(rt.find("atlas-rail-header").is_none(), "folded rail hides its list");
        rt.click("choose-system");
        settle(&mut rt);
        assert!(!rt.state.ui.atlas_rail_folded);
        assert!(rt.find("atlas-rail-header").is_some());
    }

    /// Every structure a system rail offers opens close enough to read: the group's largest
    /// extent fills a good part of the view unless it is smaller than the closest zoom.
    #[test]
    fn every_rail_entry_is_framed_close_enough() {
        let mut rt = desktop();
        for (system, sys) in crate::body::ATLAS_SYSTEMS.iter().enumerate() {
            for (title, group) in system_entries(0, system).iter() {
                // What a rail row does when pressed (rows below the fold are scrolled to first).
                rt.update(|s, _| {
                    crate::body::atlas_open_system(s, system);
                    crate::body::atlas_open_group(s, group.clone(), title.clone(), group.first().copied());
                });
                settle(&mut rt);
                let b = &rt.state.body;
                let Some(group) = b.only.as_ref() else { continue };
                let mut lo = [f32::MAX; 3];
                let mut hi = [f32::MIN; 3];
                for &i in group {
                    let p = &catalog().parts[i];
                    for k in 0..3 {
                        lo[k] = lo[k].min(p.bounds[0][k]);
                        hi[k] = hi[k].max(p.bounds[1][k]);
                    }
                }
                let extent = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max);
                let limit = (extent * 1.25).max(0.02 + 1e-4);
                assert!(b.half <= limit, "{} › {title}: half {:.3} for a {:.3} m group", sys.title, b.half, extent);
            }
        }
    }

    #[test]
    fn rail_selectors_are_checked_before_empty_rows_are_removed() {
        assert_eq!(labels_cache().len(), 10);
        assert!(labels_cache().iter().all(|l| [0, 1].iter().all(|&v| !of_body(v, l.group.clone()).is_empty())));
        assert_eq!(ATLAS_SYSTEMS.iter().map(|s| s.entries.len()).sum::<usize>(), 117);
        let mut missing = Vec::new();
        for system in ATLAS_SYSTEMS.iter() {
            for entry in system.entries {
                if select_parts(&entry.parts).is_empty() {
                    missing.push((system.key, tr(&entry.title)));
                }
            }
        }
        assert!(missing.is_empty(),"{missing:?}");
        let reproductive = atlas_system_index("reproductive").unwrap();
        for (variant, layer) in [(0, 13), (1, 18)] {
            let entries = system_entries(variant, reproductive);
            for name in ["Mammary gland", "Mammary ducts"] {
                // The published gland is a woman's.
                assert_eq!(entries.iter().any(|(t, ids)| t == name && ids.iter().all(|&id| catalog().parts[id].pack() == 41)), variant == 1);
            }
            let organs:Vec<_>=entries.iter().filter(|(t,_)|!matches!(t.as_str(),"Pelvic cavity"|"Mammary gland"|"Mammary ducts")).collect();
            assert_eq!(organs.len(), if variant==0 {11}else{8});
            assert!(organs.iter().all(|(_, g)| !g.is_empty() && g.iter().all(|&i| catalog().parts[i].layer == layer)));
        }
    }

    #[test]
    fn connective_rail_opens_real_tendons_fascia_and_attachments() {
        let system = atlas_system_index("connective").unwrap();
        let mut s = AppState::new();
        for variant in [0, 1] {
            atlas_set_variant(&mut s, variant);
            let entries = system_entries(variant, system);
            assert_eq!(entries.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
                ["Mesentery", "Renal fascia", "Retroperitoneum", "Ligaments", "Tendons", "Achilles tendon", "Fascia", "Joint capsules & discs", "Attachments",
                 "Right infrapatellar fat pad", "Right menisci and cruciate ligaments", "Right plantar aponeurosis",
                 "L4–L5 intervertebral disc", "Right iliotibial tract"]);
            for (title, pack) in [("Tendons", 17), ("Fascia", 17), ("Attachments", 30)] {
                let (_, group) = entries.iter().find(|(t, _)| t == title).unwrap();
                assert!(!group.is_empty(), "{title}");
                assert!(group.iter().all(|&i| catalog().parts[i].pack() == pack), "{title}");
                atlas_open_system(&mut s, system);
                atlas_open_group(&mut s, group.clone(), title.into(), group.first().copied());
                assert_eq!(&s.body.visible(), group, "{title}");
                assert_eq!(s.body.atlas_parent, Some(system));
            }
            let skin = atlas_system_index("integumentary").unwrap();
            assert!(system_entries(variant, skin).iter().flat_map(|(_, g)| g)
                .all(|&i| catalog().parts[i].pack() != 30));
        }
    }

    #[test]
    fn similar_organ_names_keep_their_own_summary() {
        assert!(organ_summary("Gallbladder",8).contains("bile"));
        assert!(organ_summary("Right suprarenal gland",10).contains("cortex"));
        assert!(organ_summary("Parathyroid glands",10).contains("calcium"));
    }

    /// Every primary part gets a text about itself: a rule only answers for its own organ.
    #[test]
    fn summaries_match_whole_words_on_the_right_layer() {
        let text = |key: &str| {
            let r = catalogue::<SummaryDef>().get(key).unwrap();
            r.text.as_ref().map_or_else(|| system_description(r.system.as_deref().unwrap()), |t| tr(t).to_string())
        };
        // Structures whose names merely contain the name of an organ.
        for (name, wrong) in [
            ("Left flexor retinaculum of wrist", "retina"), ("Circumflex artery of heart", "ear"),
            ("Circumflex artery of heart", "heart"), ("Left interosseous membrane of forearm", "ear"),
            ("Left spinalis capitis muscle", "spinal-cord"), ("Left anterior spinal artery", "spinal-cord"),
            ("Anterior segmental artery of left lung", "lungs"), ("Left renal artery", "kidneys"),
            ("Left inferior thyroid artery", "thyroid"), ("Left sternothyroid muscle", "thyroid"),
            ("Left parotid gland", "glands"), ("Left lacrimal gland", "glands"),
            ("Left aponeurosis of external abdominal oblique muscle", "muscles"),
            ("Left common tendon sheath of fibularis muscles", "muscles"),
            ("Left main bronchus", "lungs"), ("Left motor nucleus of facial nerve", "nerves"),
        ] {
            let p = catalog().parts.iter().find(|p| p.primary() && p.name == name).unwrap_or_else(|| panic!("{name}"));
            assert_ne!(organ_summary(&p.name, p.layer), text(wrong), "{name}");
        }
        for (name, right) in [
            ("Left lens", "eye"), ("Left retina", "retina"), ("Left tympanic membrane", "eardrum"),
            ("Left sciatic nerve", "nerves"), ("Superior lobe of left lung", "lungs"), ("Left main bronchus", "airways"),
            ("Anterior horn of spinal cord", "spinal-cord"), ("Left kidney", "kidneys"), ("Thyroid gland", "thyroid"),
            ("Left superior parathyroid gland", "parathyroid"), ("Left deltoid", ""), ("Jejunum", "small-intestine"),
            ("Left flexor retinaculum of wrist", "connective"), ("Left subcutaneous calcaneal bursa", "bursa"),
            ("Left inferior tarsus", "tarsus"), ("Left testis", "reproductive"), ("Thoracic duct", ""),
        ] {
            let Some(p) = catalog().parts.iter().find(|p| p.primary() && p.name == name) else { continue };
            assert_eq!(organ_summary(&p.name, p.layer), text(right), "{name}");
        }
        let mut hits = std::collections::BTreeMap::<&str, std::collections::BTreeSet<String>>::new();
        for p in catalog().parts.iter().filter(|p| p.primary() && study_note(&p.name).is_none()) {
            let words = organs::words(&p.name);
            let key = LAYERS[p.layer].0;
            let rule = catalogue::<SummaryDef>().iter()
                .filter(|r| r.layers.is_empty() || r.layers.iter().any(|l| l == key))
                .find(|r| r.equals.contains(&p.name.to_ascii_lowercase()) || organs::says(&words, &r.words));
            hits.entry(rule.map_or("(layer)", |r| r.key.as_str())).or_default()
                .insert(format!("{key}: {}", p.name.trim_start_matches("Left ").trim_start_matches("Right ")));
        }
        if let Ok(path) = std::env::var("SUMMARY_TABLE") {
            let table: String = hits.iter().map(|(k, v)| format!("## {k}\n{}\n", v.iter().cloned().collect::<Vec<_>>().join("; "))).collect();
            std::fs::write(path, table).unwrap();
        }
        assert!(hits.len() > 30, "{:?}", hits.keys());
    }

    #[test]
    fn anatomical_names_pick_specific_ladders_before_generic_layer_links() {
        for (name,expected) in [
            ("Left auditory tube","ear"),("Left lower canine","tooth"),
            ("Left optic chiasm","eye"),("Left calcaneal tendon","tendon")
        ] {
            let p=catalog().parts.iter().find(|p|p.name==name && p.primary()).unwrap_or_else(||panic!("{name}"));
            let title=organs::open(catalog().parts.iter().position(|q|q.id==p.id).unwrap(), 0).2;
            let Some((Explore::Ladder(i),_))=explore_target(&title,&p.name,p.layer,1) else {panic!("{name}");};
            assert_eq!(super::super::zoom::chains()[i].key,expected,"{name}");
        }
        assert_ne!(explore_target("Calcaneal bursa","Calcaneal bursa",2,1).map(|p|p.0),
            super::super::zoom::chain_index("tendon").map(Explore::Ladder));
    }

    #[test]
    fn explore_leads_somewhere_real() {
        let parts = &catalog().parts;
        let find = |layer: usize, term: &str| {
            parts
                .iter()
                .find(|p| p.layer == layer && p.name.to_ascii_lowercase().contains(term))
                .unwrap_or_else(|| panic!("no {term} on layer {layer}"))
        };
        let target = |title: &str, layer: usize, term: &str, members: usize| {
            explore_target(title, &find(layer, term).name, layer, members).map(|(t, _)| t)
        };
        assert_eq!(target("Heart", 5, "ventricle", 8), Some(Explore::Ladder(0)));
        for (title,layer,term,chain) in [("Lungs",7,"lung","lung"),("Kidney",9,"kidney","kidney"),("Eye",12,"cornea","eye")] {
            assert_eq!(target(title,layer,term,4),Some(Explore::Ladder(super::super::zoom::chain_index(chain).unwrap())));
        }
        // A brain ventricle is not the heart; with nothing else in the group there is no button.
        assert_eq!(explore_target("Lateral ventricle", "lateral ventricle", 6, 1), None);
        assert_eq!(explore_target("Lateral ventricle", "lateral ventricle", 6, 3).map(|t| t.0), Some(Explore::Next));
        assert_eq!(explore_target("Adrenal gland", "right adrenal gland", 10, 1), None, "adrenal is not renal");
        assert_eq!(explore_target("Linear", "linear part", 12, 1), None, "'ear' only as a word");
        // Every diagram exists and has pages.
        for (title, layer) in [("Tooth", 8), ("Inner ear", 12), ("Lung", 7), ("Colon", 8), ("Liver", 8), ("Kidney", 9)] {
            let diagram=match explore_target(title,title,layer,1) {
                Some((Explore::Diagram(g),_))=>Some(g),
                Some((Explore::Ladder(c),_))=>super::super::zoom::chains()[c].diagram.map(|d|d.0),
                _=>None,
            }.unwrap_or_else(||panic!("{title} needs its diagram"));
            assert!(!super::super::micro::pages(diagram).is_empty());
        }
    }

    #[test]
    fn explore_opens_the_diagram_and_back_returns_to_the_structure() {
        let mut rt = desktop();
        rt.update(|s, _| crate::body::atlas_open_part(s, catalog().parts.iter().position(|p| p.layer == 7).unwrap(), None, true));
        settle(&mut rt);
        let only = rt.state.body.only.clone();
        rt.click_by_role("button", "Illustrated guide");
        settle(&mut rt);
        assert!(rt.state.body.micro.active, "diagram opened");
        rt.click_by_role("button", "Back to the atlas");
        settle(&mut rt);
        assert!(!rt.state.body.micro.active);
        assert_eq!(rt.state.body.only, only, "back on the same structure");
    }


    #[test]
    fn contrast_tracks_visible_chrome_and_leaves_clean_views_alone() {
        let mut s = AppState::new();
        let (w,h) = (1280.,800.);
        let (left,_,width) = rail_frame(w,h);
        assert_eq!(contrast_area(&s,w,h), [w,h,left+width,w]);
        s.ui.atlas_rail_folded = true;
        zoom::open(&mut s,zoom::chain_index("eye").unwrap());
        assert_eq!(contrast_area(&s,w,h), [w,h,0.,card_x(w)]);
        assert_eq!(contrast_area(&s,390.,844.), [390.,844.,0.,390.]);
        s.ui.clean = true;
        assert_eq!(contrast_area(&s,w,h), [0.;4]);
    }

    #[test]
    fn clinic_notes_parts_and_return_path_survive_a_saved_moment() {
        for mobile in [false,true] {
            let mut rt = if mobile { phone(false) } else { desktop() };
            let system = atlas_system_index("sensory").unwrap();
            atlas_open_system(&mut rt.state,system);
            let (title,ids) = system_entries(0,system).iter().find(|(t,_)| t=="Right eye").unwrap();
            atlas_open_group(&mut rt.state,ids.clone(),title.clone(),ids.first().copied());
            rt.state.body.exposed_eye = true;
            zoom::open_named(&mut rt.state,"eye","optic-nerve");
            rt.state.body.zoom.part = Some(1);
            rt.state.body.zoom.yaw = 0.43;
            settle(&mut rt);
            if mobile { rt.click("atlas-system-pill"); settle(&mut rt); }
            rt.click_by_role("button", "Vision clinic");
            settle(&mut rt);
            assert!(!rt.state.ui.atlas_tray);
            assert_eq!(rt.state.body.zoom.chain().key, "visual-clinic");
            let fixed = rt.find("ladder-next").unwrap();
            rt.click_by_role("button","Clinical notes");
            settle(&mut rt);
            assert!(rt.state.body.zoom.show_detail);
            assert_eq!(rt.find("ladder-next"), Some(fixed));
            let state = serde_json::to_string(&atlas_moment(&rt.state.body)).unwrap();
            atlas_home(&mut rt.state);
            atlas_restore(&mut rt.state,&serde_json::from_str(&state).unwrap());
            settle(&mut rt);
            assert!(rt.state.body.zoom.show_detail);
            if mobile { rt.click("atlas-system-pill"); settle(&mut rt); }
            rt.click_by_role("button","Accommodation");
            settle(&mut rt);
            assert_eq!(rt.state.body.zoom.part,Some(1));
            assert_eq!(rt.find("ladder-next"), Some(fixed));
            zoom::up(&mut rt.state);
            let z = &rt.state.body.zoom;
            assert_eq!((z.current().key,z.yaw,z.part), ("optic-nerve",0.43,Some(1)));
            zoom::leave(&mut rt.state.body);
            assert!(rt.state.body.exposed_eye);
            assert_eq!(rt.state.body.only.as_ref(),Some(ids));
        }
    }

    #[test]
    fn field_choices_follow_the_opposite_retinal_patch_and_survive_back() {
        for mobile in [false,true] {
            let mut rt=if mobile {phone(false)}else{desktop()};
            zoom::open_named(&mut rt.state,"eye","retina");
            rt.state.body.zoom.pan=[0.1,-0.16];
            zoom::jump(&mut rt.state,zoom::chain_index("visual-clinic").unwrap(),4);
            zoom::jump(&mut rt.state,zoom::chain_index("scotoma").unwrap(),0);
            settle(&mut rt);
            let anchor=rt.find("ladder-next").unwrap();
            let (w,h)=rt.viewport();
            let centre=if mobile {
                [w*0.5,(1.-mobile_stage(w,h)[1])*h*0.5]
            }else{
                let area=contrast_area(&rt.state,w,h);
                [(area[2]+area[3])*0.5,h*0.5]
            };
            for (dx,dy,expected) in [
                (50.,-50.,"Inferonasal"),(-50.,-50.,"Inferotemporal"),
                (50.,50.,"Superonasal"),(-50.,50.,"Superotemporal"),
            ] {
                let (x,y)=(centre[0]+dx,centre[1]+dy);
                rt.pointer_move(x,y);
                rt.pointer_down(x,y);
                rt.pointer_up(x,y);
                settle(&mut rt);
                assert_eq!(rt.state.body.zoom.field.retina(),expected);
                assert_eq!(rt.find("ladder-next"),Some(anchor));
            }
            rt.click("eye-location");
            settle(&mut rt);
            assert!(rt.find("eye-location-map").is_some());
            zoom::up(&mut rt.state);
            assert!(!rt.state.body.zoom.map_open && rt.state.body.zoom.level==0);
            for i in 1..=4 {
                settle(&mut rt);
                rt.click("ladder-next");
                settle(&mut rt);
                assert_eq!(rt.state.body.zoom.level,i);
                assert_eq!(rt.state.body.zoom.field.retina(),"Superotemporal");
            }
            let json=serde_json::to_string(&atlas_moment(&rt.state.body)).unwrap();
            atlas_home(&mut rt.state);
            atlas_restore(&mut rt.state,&serde_json::from_str(&json).unwrap());
            assert_eq!(rt.state.body.zoom.field.retina(),"Superotemporal");
            for _ in 0..5 {zoom::up(&mut rt.state);}
            assert_eq!(rt.state.body.zoom.current().key,"scotoma");
            zoom::up(&mut rt.state);
            assert_eq!(rt.state.body.zoom.current().key,"retina");
            assert_eq!(rt.state.body.zoom.pan,[0.1,-0.16]);
        }
    }

    #[test]
    fn direct_entries_go_back_to_the_invoking_system() {
        for (key, label, dest) in [
            ("sensory", "Scotomas and flashes", "scotoma"),
            ("sensory", "Vision clinic", "focus"),
            ("sensory", "Trace a missing spot", "spot-field"),
            ("sensory", "Dead pixels · case study", "case-field"),
            ("muscular", "Muscle fibre", "muscle-fibre"),
            ("immune", "Marrow", "marrow-cavity"),
        ] {
            let system = atlas_system_index(key).unwrap();
            let mut rt = desktop();
            atlas_open_system(&mut rt.state,system);
            settle(&mut rt);
            rt.click_by_role("button",label);
            settle(&mut rt);
            assert!(rt.state.body.zoom.active);
            assert_eq!(rt.state.body.zoom.current().key,dest);
            let moment = atlas_moment(&rt.state.body);
            atlas_home(&mut rt.state);
            atlas_restore(&mut rt.state, &moment);
            zoom::up(&mut rt.state);
            assert!(!rt.state.body.zoom.active);
            assert_eq!(rt.state.body.atlas_system,Some(system));
        }
    }

    #[test]
    fn story_link_stays_under_one_pointer_through_every_level() {
        for (w, h) in [(1280., 800.), (960., 540.), (844., 390.), (390., 844.), (320., 568.)] {
            let mut rt = desktop();
            rt.set_viewport((w, h), 1.);
            let cardiac = atlas_system_index("cardiovascular").unwrap();
            let (title, group) = &system_entries(0, cardiac)[0];
            atlas_open_system(&mut rt.state, cardiac);
            atlas_open_group(&mut rt.state, group.clone(), title.clone(), group.first().copied());
            settle(&mut rt);
            let anchor = rt.find("reading-explore").expect("first forward link");
            let (x, y) = anchor;
            assert!(x > 0. && x < w && y > 0. && y < h, "{anchor:?} on {w}×{h}");
            let click = |rt: &mut rune::Runtime<AppState>| {
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                settle(rt);
            };
            click(&mut rt);
            assert!(rt.state.body.zoom.active);
            for (i, chain) in zoom::chains().iter().enumerate() {
                if i != 0 { zoom::open(&mut rt.state, i); }
                for (j, level) in chain.levels.iter().enumerate() {
                    settle(&mut rt);
                    assert_eq!((rt.state.body.zoom.chain, rt.state.body.zoom.level), (i, j));
                    if j + 1 == chain.levels.len() {
                        assert!(rt.find("ladder-next").is_none());
                        break;
                    }
                    assert_eq!(rt.find("ladder-next"), Some(anchor), "{w}×{h}: {}", level.key);
                    click(&mut rt);
                }
            }
            zoom::leave(&mut rt.state.body);
            for g in 0..micro::count() {
                micro::open(&mut rt.state, g, 0);
                for j in 0..micro::pages(g).len().saturating_sub(1) {
                    settle(&mut rt);
                    assert_eq!(rt.find("diagram-next"), Some(anchor), "{w}×{h}: {g}/{j}");
                    click(&mut rt);
                    assert_eq!(micro::current(&rt.state.body.micro), (g, micro::pages(g)[j + 1]));
                }
            }
        }
    }

    /// Heart → Explore walks the ladder: every level's link dives one deeper, the rail lists the
    /// levels and parts, Back climbs out again and ends on the heart it started from.
    #[test]
    fn the_heart_ladder_dives_level_by_level_and_back_out() {
        let mut rt = desktop();
        rt.update(|s, _| crate::body::atlas_open_part(s, catalog().parts.iter().position(|p| p.layer == 5).unwrap(), None, true));
        settle(&mut rt);
        let only = rt.state.body.only.clone();
        rt.click("reading-explore");
        settle(&mut rt);
        assert!(rt.state.body.zoom.active, "ladder opened");
        let levels = rt.state.body.zoom.chain().levels;
        for (i, lv) in levels.iter().enumerate() {
            assert_eq!(rt.state.body.zoom.level, i);
            assert!(rt.find("reading-card").is_some(), "{}: card", lv.title);
            if lv.cut.is_some() {
                // A section of the real organ: its chambers are listed and light up.
                rt.click_by_role("button", "Right atrium");
                settle(&mut rt);
                assert!(rt.state.body.spotlight.as_ref().is_some_and(|(g, t)| !g.is_empty() && t == "Right atrium"), "{}", lv.title);
            } else {
                rt.click_by_role("button", lv.parts[0].name);
                settle(&mut rt);
                assert_eq!(rt.state.body.zoom.part, Some(0), "{}: part chosen", lv.title);
            }
            assert!(rt.find("ladder-part").is_some());
            if let Some(next) = levels.get(i + 1) {
                rt.click_by_role("button", &format!("Explore {}", next.title));
                settle(&mut rt);
            } else {
                assert!(rt.find("ladder-next").is_none(), "the last level has no link");
            }
        }
        // A level picked in the rail.
        rt.click_by_role("button", levels[3].title);
        settle(&mut rt);
        assert_eq!(rt.state.body.zoom.level, 3);
        for _ in 0..4 {
            rt.click_by_role("button", "Back");
            settle(&mut rt);
        }
        assert!(!rt.state.body.zoom.active, "Back from the first level leaves the ladder");
        assert_eq!(rt.state.body.only, only, "on the structure it was opened from");
    }

    /// Guide step pills are present for every step and jump directly to that step,
    /// both in the heart-flow and knee TKA guides; the compact footer never hides them.
    #[test]
    fn guide_step_pills_jump_between_steps() {
        for (chain, steps, index) in [("heart-flow", 7usize, 3usize), ("knee-surgery", 16, 15)] {
            let mut rt = desktop();
            let c = zoom::chain_index(chain).unwrap_or_else(|| panic!("{chain} chain"));
            let label = format!("Step {} of {steps}: {}", index + 1, zoom::chains()[c].levels[index].title);
            zoom::jump(&mut rt.state, c, 0);
            settle(&mut rt);
            let all: Vec<_> = rt.elements().into_iter()
                .filter(|e| !e.inert && e.label.as_deref().is_some_and(|l| l.starts_with("Step ") && l.contains(" of ")))
                .collect();
            assert_eq!(all.len(), steps, "{chain}: every step pill present");
            assert!(all.iter().all(|e| e.visible[2] > 0.0 && e.visible[3] > 0.0), "{chain}: every pill has visible geometry");
            assert_eq!(rt.state.body.zoom.chain, c);
            rt.click_by_role("button", &label);
            settle(&mut rt);
            assert_eq!(rt.state.body.zoom.level, index, "{chain}: jumped to {label}");
        }
    }

    #[test]
    fn labels_respect_the_top_edge() {
        assert_eq!(pack_labels(&[(0.0, 50.0, 10.0)], 72.0, 500.0, 31.0), vec![Some(72.0)]);
    }
}
