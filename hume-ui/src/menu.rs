//! A cursor-anchored menu: its rows, the window of them shown, and its
//! overlay.

use hume_engine::lock::SharedSlot;
use hume_engine::providers::OverlayProvider;
use hume_engine::render::Canvas;
use hume_engine::theme::{Theme, ui_scopes};
use hume_engine::types::Scope;
use hume_grid::Rect;
use hume_rope::width::chrome_width;

use crate::list_row::ListRow;
use crate::menu_box::{BoxRows, FRAME_CELLS, MenuBoxStyles, draw_menu_box, inner_rows};
use crate::popup::{NoRoom, PopupPlacement, horizontal_slot, vertical_slot};

/// One menu row: a primary label, plus an optional plain second part
/// right-aligned against it (an LSP completion candidate's `detail`, e.g.).
/// See [`resolve_menu`] for how the two are laid out into one row.
#[derive(Clone)]
pub struct MenuRow {
    pub main: ListRow,
    pub trailing: Option<String>,
}

impl MenuRow {
    /// A single-column row, `trailing` absent.
    pub fn plain(main: ListRow) -> Self {
        Self {
            main,
            trailing: None,
        }
    }
}

/// The blank column separator between a row's `main` and `trailing` parts.
const MENU_COLUMN_GAP: u16 = 2;

/// Which rows of a menu are on screen this frame, resolved by
/// [`menu_window`] from *counts alone*, before any row is materialized. A
/// caller slices its own list to `range`, hands those rows alone to
/// [`resolve_menu`], and the rest of the list never reaches the resolver at
/// all. Every field but `range` is private and there is no constructor
/// besides `menu_window`, so a window can't be faked or widened by hand.
pub struct MenuWindow {
    /// The `[start, end)` slice of the full ranked list that's visible.
    pub range: std::ops::Range<usize>,
    /// The highlighted row, window-relative; `None` for an empty list or with
    /// no row picked.
    selected_rel: Option<usize>,
    /// Where the box sits: its rows are settled here, and [`resolve_menu`]
    /// takes its columns from the same anchor and bounds.
    placement: PopupPlacement,
    /// The box's top row.
    y: u16,
    /// Outer row count including the 1-cell frame, already clamped to the
    /// room on the side of the anchor the box takes.
    outer_h: u16,
    /// The full list's length `range` was cut from: the scrollbar thumb's
    /// denominator.
    total_rows: usize,
}

/// Phase 1 of resolving a menu (selection menu or completion menu): the
/// visible window, from `total_rows`/`selected` and the anchor row and
/// bounds of `placement` only. Height doesn't depend on width, so the box's
/// side of the anchor, its top row and its height are settled here, and
/// [`resolve_menu`] only adds the width. [`NoRoom`] when neither side of
/// the anchor row has room for the box.
///
/// A session narrowed to zero matches still resolves a (tiny, unpainted:
/// `draw_menu_box` bails on an empty window) box:
/// geometry stays a pure function of `(total_rows, placement)`, with no
/// special-cased early return, so a caller never sees a stale rect from
/// the *previous* nonempty frame linger into this one.
///
/// A `None` selection highlights nothing and windows from the top.
pub fn menu_window(
    total_rows: usize,
    selected: Option<usize>,
    placement: PopupPlacement,
) -> Result<MenuWindow, NoRoom> {
    let raw_outer_h = super::menu_box::outer_rows(total_rows, super::menu_box::MAX_MENU_ROWS);
    let (y, outer_h) = vertical_slot(raw_outer_h, placement.anchor.1, placement.bounds)?;
    let inner_h = inner_rows(outer_h);
    let (selected_rel, range) = if total_rows == 0 {
        (None, 0..0)
    } else {
        let selected = selected.map(|row| row.min(total_rows - 1));
        let range = super::menu_box::window_range(
            total_rows,
            selected.unwrap_or(0).saturating_sub(inner_h / 2),
            inner_h,
        );
        (selected.map(|row| row - range.start), range)
    };
    Ok(MenuWindow {
        range,
        selected_rel,
        placement,
        y,
        outer_h,
        total_rows,
    })
}

/// Phase 2: a menu's content + position for this frame, from `rows`, which
/// are `window.range`'s rows, nothing more. No wrapping (menu
/// entries are short labels, not prose), so, unlike [`resolve_popup`], there
/// is no fixed width budget: the box is as wide as `rows` need, up to
/// the width of the window's bounds. Because a caller can only ever hand
/// over the window's own rows, one long candidate scrolled out of view
/// *cannot* inflate the box. That guarantee is the reason the resolver is
/// split in two, not a property this function has to remember to uphold.
/// Column widths (`main`/`trailing`) are resolved from `rows` and composed
/// into each row before painting: `draw_menu_box` receives pre-aligned
/// rows, unaware rows ever had two parts.
///
/// [`resolve_popup`]: crate::popup::resolve_popup
pub fn resolve_menu(rows: &[MenuRow], window: &MenuWindow, border: bool) -> MenuState {
    let placement = window.placement;
    debug_assert_eq!(
        rows.len(),
        window.range.len(),
        "resolve_menu: `rows` must be the window's own slice"
    );

    let max_inner = placement.bounds.width.saturating_sub(FRAME_CELLS);
    let main_w = super::menu_box::widest(rows.iter().map(|r| r.main.text()));
    let trail_w = super::menu_box::widest(rows.iter().filter_map(|r| r.trailing.as_deref()));
    let main_col = main_w.min(max_inner);
    // `trail_w == 0` (no row has a `trailing` at all) already collapses to
    // `trail_col == 0` through the `.min` below. A real budget-of-zero and
    // an absent trailing column are indistinguishable to this arithmetic,
    // and that's fine: both mean "reserve no trailing column".
    let trail_col = trail_w.min(
        max_inner
            .saturating_sub(main_col)
            .saturating_sub(MENU_COLUMN_GAP),
    );
    let inner_w = main_col
        + if trail_col > 0 {
            MENU_COLUMN_GAP + trail_col
        } else {
            0
        };

    let composed: Vec<ListRow> = rows
        .iter()
        .map(|row| compose_menu_row(row, main_col, trail_col))
        .collect();

    let (x, outer_w) = horizontal_slot(inner_w + FRAME_CELLS, placement.anchor.0, placement.bounds);
    MenuState {
        rows: composed,
        rect: Rect::new(x, window.y, outer_w, window.outer_h),
        selected: window.selected_rel,
        total_rows: window.total_rows,
        scroll: window.range.start,
        border,
    }
}

/// Compose one [`MenuRow`] into a single painted row: `main` left-aligned
/// and padded to `main_col`, then (when `trail_col > 0`) [`MENU_COLUMN_GAP`]
/// blank cells and `trailing` right-aligned and padded to `trail_col`. A
/// row with no `trailing` of its own still reserves that column as blank, so
/// every row's second part lines up under the others'. Both parts are
/// truncated (never wrapped) to their column width, since a menu row is
/// one screen line.
fn compose_menu_row(row: &MenuRow, main_col: u16, trail_col: u16) -> ListRow {
    use hume_core::TruncateEnd;

    let main = row.main.clone().fit(main_col as usize, TruncateEnd::Tail);
    if trail_col == 0 {
        return main;
    }
    let main_pad = main_col as usize - chrome_width(main.text());
    let trailing = hume_rope::width::truncate_marked(
        row.trailing.as_deref().unwrap_or(""),
        trail_col as usize,
        TruncateEnd::Tail,
    );
    let trail_pad = trail_col as usize - chrome_width(&trailing);
    let gap = main_pad + MENU_COLUMN_GAP as usize + trail_pad;
    main.append(&format!("{:gap$}{trailing}", ""))
}

/// A menu's content and position for this frame, resolved by
/// [`resolve_menu`]; `MenuOverlay` only paints it.
pub struct MenuState {
    /// The visible window's rows, each already laid out to the box's inner
    /// width.
    pub rows: Vec<ListRow>,
    /// Outer footprint (including the 1-cell frame), top-left corner already
    /// flipped/clamped to the placement's bounds.
    pub rect: Rect,
    /// The highlighted row, an index into `rows`; `None` with no row picked.
    pub selected: Option<usize>,
    /// The full list's row count and the window's start within it, for the
    /// scrollbar thumb.
    pub total_rows: usize,
    pub scroll: usize,
    /// Fed from the `popup-border` setting.
    pub border: bool,
}

/// Overlay that paints a [`MenuState`] in `ui.menu`: the selection menu, the
/// completion menu and the minibuffer's `:` completion, each from its own
/// slot.
pub(crate) struct MenuOverlay {
    pub(crate) data: SharedSlot<Option<MenuState>>,
}

impl OverlayProvider for MenuOverlay {
    fn is_active(&self) -> bool {
        self.data.read().is_some()
    }

    fn render(&self, theme: &Theme, canvas: &mut Canvas) {
        let guard = self.data.read();
        let Some(state) = guard.as_ref() else { return };
        draw_menu_box(
            canvas,
            state.rect,
            BoxRows::List {
                rows: &state.rows,
                selected: state.selected,
                selected_style: theme.resolve_by_name(Scope(ui_scopes::MENU_SELECTED)),
                theme,
            },
            state.total_rows,
            state.scroll,
            state.border,
            MenuBoxStyles::menu(theme),
        );
    }
}

#[cfg(test)]
mod tests;
