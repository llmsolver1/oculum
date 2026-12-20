use std::{cell::Cell, rc::Rc};

use rune::{El, Live, Phase, ScrollPos, el};

use super::{ACCENT, BORDER, DIM};

const WIDTH: f32 = 10.0;
const INSET: f32 = 8.0;

pub(super) fn wrap(key: String, content: El) -> El {
    // Keep the viewport's own key: some panels change it to reset on selection.
    let (_, viewport_key, area, viewport) = content.wrap_scroll_area((file!(), line!(), column!()));
    let track = Live::new([0.0; 4]);
    let thumb = Live::new([0.0; 4]);
    let position = Rc::new(Cell::new(ScrollPos::default()));
    let viewport = viewport.chain_scroll_offset({
        let (track, thumb, position) = (track.clone(), thumb.clone(), position.clone());
        move |at| {
            position.set(at);
            let [w, h] = at.drawn;
            let length = h - 2.0 * INSET;
            let max = at.max[1];
            if max <= 0.0 || length <= 0.0 {
                track.set([0.0; 4]);
                thumb.set([0.0; 4]);
                return;
            }
            let height = (length * h / (h + max)).max(24.0).min(length * 0.9);
            let top = (length - height) * (at.offset[1] / max).clamp(0.0, 1.0);
            track.set([w - WIDTH, INSET, WIDTH, length]);
            thumb.set([2.0, top, WIDTH - 4.0, height]);
        }
    });

    area.key(key).child(viewport).bind_path(move |path, patch| {
        let target = rune::child_path(path, &viewport_key);
        let (position, rect, rail) = (position.clone(), thumb.clone(), track.clone());
        patch.child(
            el().key("scroll-bar")
                .absolute(0.0, 0.0)
                .live_rect(&track)
                .radius(WIDTH / 2.0)
                .fill(BORDER)
                .a11y_hidden()
                .wheel_scrolls(target.clone())
                .child(
                    el().absolute(0.0, 0.0)
                        .live_rect(&thumb)
                        .radius(3.0)
                        .fill(DIM)
                        .hover_fill(ACCENT),
                )
                .on_drag_any(move |d, tx| {
                    tx.live_only();
                    let [_, top, _, height] = rect.get();
                    let travel = rail.get()[3] - height;
                    if matches!(d.phase, Phase::Up) || travel <= 0.0 {
                        return;
                    }
                    if matches!(d.phase, Phase::Down) {
                        // Preserve the grab point, or centre the thumb on a track click.
                        d.data = if (top..=top + height).contains(&d.y) {
                            d.y - top
                        } else {
                            height / 2.0
                        };
                    }
                    let at = position.get();
                    let fraction = ((d.y - d.data) / travel).clamp(0.0, 1.0);
                    tx.scroll_bar_to(&target, at.offset[0], fraction * at.max[1]);
                }),
        );
    })
}
