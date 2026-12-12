//! Seam dividers between panes, and the junction glyphs where they meet.

use hume_grid::box_glyphs::{
    BOTTOM_LEFT, BOTTOM_RIGHT, CROSS, HORIZONTAL, HORIZONTAL_DOWN, HORIZONTAL_UP, TOP_LEFT,
    TOP_RIGHT, VERTICAL, VERTICAL_LEFT, VERTICAL_RIGHT,
};
use hume_grid::{Grid, Position, Rect};
use rustc_hash::FxHashMap;

use super::split_tree::{Direction, Seam};
use crate::theme::Theme;

/// Draws `seams`, the part of each beside `focused_rect` in the theme's
/// focused-window style. `seam_arms` is scratch for the junction arms.
pub(super) fn draw(
    seams: &[Seam],
    focused_rect: Option<Rect>,
    theme: &Theme,
    seam_arms: &mut FxHashMap<(u16, u16), u8>,
    grid: &mut Grid,
) {
    seam_arms.clear();
    collect_seam_arms(seams, seam_arms);

    let seam_base = crate::style::line_base(theme.default_style(), theme.ui().background.bg);
    let muted = seam_base.layer(theme.ui().window);
    let accent = seam_base.layer(theme.ui().window_focused);

    // Junction cells at the focused pane's corners are missed by the
    // per-seam accent test (see `focused_pane_corners`); precompute
    // them once so the per-cell loop only does a membership check.
    let corners = focused_rect.map(focused_pane_corners);

    // The grid's size, read once ahead of `canvas` below. `Grid` is
    // origin-free, so this `(u16, u16)` is all a per-seam clamp
    // needs, and it's `Copy` rather than a borrow, so it can be read
    // before the canvas takes its exclusive `&mut Grid` for the whole
    // seam pass.
    let (grid_w, grid_h) = grid.size();
    let mut canvas = crate::render::Canvas::new(grid, theme.ui().invisible, None);
    for seam in seams {
        let (x0, y0, x1, y1) = crate::render::clamp_rect_to_grid((grid_w, grid_h), seam.rect);
        let base = match seam.direction() {
            Direction::Horizontal => ARM_N | ARM_S,
            Direction::Vertical => ARM_E | ARM_W,
        };
        // The slice of this seam adjacent to the focused pane, drawn
        // in the accent color. Computed once per seam so the per-cell
        // loop below only needs a bounds check, not a repeated call.
        let accent_rect = focused_rect.and_then(|fr| focused_seam_segment(seam.rect, fr));

        for y in y0..y1 {
            for x in x0..x1 {
                let arms = seam_arms.get(&(x, y)).copied().unwrap_or(0);
                let glyph = junction_glyph(base | arms);
                let in_accent = accent_rect.is_some_and(|r| r.contains(Position::new(x, y)))
                    || corners.is_some_and(|cs| cs.contains(&Some((x, y))));
                let style = if in_accent { accent } else { muted };
                // One junction glyph per seam cell. Through the same
                // writer as everything else rather than a raw cell
                // poke, bounded to this single cell. A box-drawing
                // glyph never needs the placeholder substitution, but
                // `write_text_run` takes no exemption from it.
                canvas.write_text_run(x, y, glyph, style, x + 1);
            }
        }
    }
}

// Seam junction glyphs
//
// Where a horizontal seam meets a vertical seam, the crossing cell needs a
// junction glyph (`┬ ┴ ├ ┤ ┼`) instead of a plain `│`/`─`. Connectivity at a
// cell is a 4-bit compass mask; `junction_glyph` resolves a mask to a glyph,
// and `collect_seam_arms` derives the perpendicular bits a seam contributes
// to the cells just past its two endpoints.
//
// `collect_seam_arms` touches only two cells per seam: the one beyond each
// endpoint where a perpendicular seam would be drawn if one abuts. But those
// recorded cells can land on the *interior* of the perpendicular seam being
// drawn: a child split's seam starts or ends partway along the parent seam,
// so its endpoint-adjacent record lands on an interior cell of the parent
// (see `collect_seam_arms_t_junction`: a `│` seam starting one row below a
// `─` seam records `ARM_S` on the `─` seam's interior). The draw loop
// therefore probes every cell of each seam's rect, OR-ing the seam's `base`
// mask with any arms recorded for that cell. This stays per-seam, not a
// full-frame scan, and the arms map is sparse (at most two entries per seam)
// so the lookups hit a tiny map and the per-cell buffer writes dominate.

const ARM_N: u8 = 0b0001;
const ARM_E: u8 = 0b0010;
const ARM_S: u8 = 0b0100;
const ARM_W: u8 = 0b1000;

/// Resolve a compass-bit mask (`ARM_N | ARM_E | ...`) to the box-drawing
/// glyph with exactly those arms. Masks with fewer than two bits, or with
/// only two opposite bits, fall back to a straight line. This keeps the
/// function a total resolver even though seam geometry only ever produces
/// `│ ─ ├ ┤ ┬ ┴ ┼`.
fn junction_glyph(mask: u8) -> &'static str {
    match mask {
        m if m == ARM_N | ARM_E | ARM_S | ARM_W => CROSS,
        m if m == ARM_E | ARM_S | ARM_W => HORIZONTAL_DOWN,
        m if m == ARM_N | ARM_E | ARM_W => HORIZONTAL_UP,
        m if m == ARM_N | ARM_E | ARM_S => VERTICAL_RIGHT,
        m if m == ARM_N | ARM_S | ARM_W => VERTICAL_LEFT,
        m if m == ARM_N | ARM_E => BOTTOM_LEFT,
        m if m == ARM_N | ARM_W => BOTTOM_RIGHT,
        m if m == ARM_E | ARM_S => TOP_LEFT,
        m if m == ARM_S | ARM_W => TOP_RIGHT,
        m if m & (ARM_E | ARM_W) != 0 && m & (ARM_N | ARM_S) == 0 => HORIZONTAL,
        _ => VERTICAL,
    }
}

/// Record the perpendicular arms each seam contributes to its two endpoint
/// cells into `out` (not cleared; caller must clear first). A seam reserves
/// its own cell (see `Split::member_rects`), so a perpendicular seam's
/// nearest cell sits one cell *past* this seam's endpoint. E.g. a vertical seam
/// starting at row `y` contributes a southward arm to the cell at `y - 1`,
/// which is where a horizontal seam ending there would actually be drawn.
fn collect_seam_arms(seams: &[Seam], out: &mut FxHashMap<(u16, u16), u8>) {
    for seam in seams {
        match seam.direction() {
            // `Horizontal` (width split) carves a vertical `│` line.
            Direction::Horizontal => {
                let x = seam.rect.x;
                if seam.rect.y > 0 {
                    *out.entry((x, seam.rect.y - 1)).or_insert(0) |= ARM_S;
                }
                *out.entry((x, seam.rect.y + seam.rect.height)).or_insert(0) |= ARM_N;
            }
            // `Vertical` (height split) carves a horizontal `─` line.
            Direction::Vertical => {
                let y = seam.rect.y;
                if seam.rect.x > 0 {
                    *out.entry((seam.rect.x - 1, y)).or_insert(0) |= ARM_E;
                }
                *out.entry((seam.rect.x + seam.rect.width, y)).or_insert(0) |= ARM_W;
            }
        }
    }
}

/// The slice of `seam` that should render with the focused-accent color when
/// `pane` is focused: the seam is immediately adjacent on the perpendicular
/// axis, and the returned rect is the overlap of their spans on the parallel
/// axis. `None` when not adjacent or the spans don't overlap. A seam shared by
/// several sibling panes (e.g. one pane stacked over two side-by-side panes)
/// lights up only above/beside the focused sibling, not the whole seam. Works
/// for both seam orientations without needing `Seam::direction`: a
/// width-split seam has `width == 1` (checked by the vertical-adjacency arm),
/// a height-split seam has `height == 1` (checked by the horizontal-adjacency
/// arm).
fn focused_seam_segment(seam: Rect, pane: Rect) -> Option<Rect> {
    if seam.x == pane.right() || seam.right() == pane.x {
        let y0 = seam.y.max(pane.y);
        let y1 = seam.bottom().min(pane.bottom());
        if y0 < y1 {
            return Some(Rect {
                y: y0,
                height: y1 - y0,
                ..seam
            });
        }
    }
    if seam.y == pane.bottom() || seam.bottom() == pane.y {
        let x0 = seam.x.max(pane.x);
        let x1 = seam.right().min(pane.right());
        if x0 < x1 {
            return Some(Rect {
                x: x0,
                width: x1 - x0,
                ..seam
            });
        }
    }
    None
}

/// The four cells just outside the corners of `pane`, where the pane's
/// edge seams meet perpendicular seams from siblings, forming junctions.
/// `focused_seam_segment` misses these because a junction cell sits on the
/// perpendicular seam's column/row, which is the pane's boundary and thus
/// one cell outside the accent sub-rect (which only covers the pane's own
/// span on the parallel axis). A corner is `None` when it would sit off the
/// screen origin: the screen edge carries no seam, so there is no junction
/// there to color. Coordinates past the far screen edge are harmless: the
/// draw loop's buffer clamp never visits them.
fn focused_pane_corners(pane: Rect) -> [Option<(u16, u16)>; 4] {
    let x0 = pane.x.checked_sub(1);
    let x1 = pane.x.checked_add(pane.width);
    let y0 = pane.y.checked_sub(1);
    let y1 = pane.y.checked_add(pane.height);
    [x0.zip(y0), x1.zip(y0), x0.zip(y1), x1.zip(y1)]
}

#[cfg(test)]
mod tests;
