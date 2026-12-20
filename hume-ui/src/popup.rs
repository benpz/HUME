//! Cursor-anchored popup widget (`show-popup!`): a floating text panel used
//! by hover, signature help, and (as a menu) the selection menu, completion
//! menu and minibuffer `:` completion.
//!
//! Geometry rules:
//! - A box stays inside its `bounds`: for a box anchored in a buffer, every
//!   pane, so it may cover the panes beside the one it is anchored in.
//! - Preferred placement: below-right of the anchor cell. Flip above when the
//!   space below is smaller than the content and the space above is larger.
//!   The box shrinks to the room on the side it takes and never covers the
//!   anchor row. When neither side has room for a frame around one row,
//!   there is no box ([`NoRoom`]) and the caller closes what it shows.
//! - Clamp horizontally to the right edge of `bounds`.
//! - Max width `min(120, pane_width - 4)`, max height a third of `bounds`.
//!   Taller content scrolls; [`fits_cursor_box`] tells a caller when to dock
//!   it instead.
//! - 1-cell frame themed `ui.popup` (`ui.menu` for menus), box-drawn when
//!   `popup-border` is on. Rendering lives in [`super::menu_box`].
//! - A side popup ([`resolve_side_popup`]) sits beside another box rather
//!   than below or above an anchor cell.
//!
//! [`resolve_popup`]/[`resolve_menu`]/[`resolve_band`] resolve geometry and
//! the scroll window every frame, against the current layout, so
//! a resize or scroll never leaves them stale. For a menu, [`menu_window`]
//! picks the window from counts alone and the caller materializes only those
//! rows, so width is measured over visible rows only. `PopupOverlay`,
//! `MenuOverlay` and `PopupBandWidget::render` paint the resolved result.
//!
//! [`resolve_menu`]: crate::menu::resolve_menu
//! [`menu_window`]: crate::menu::menu_window

use hume_engine::text_lines::{StyledLine, push_run};
use hume_engine::types::ResolvedStyle;
use hume_grid::{Rect, Rgb};
use std::cell::{Cell, Ref, RefCell};
use std::sync::Arc;

use hume_engine::lock::SharedSlot;

use hume_engine::providers::{ChromeProvider, OverlayProvider};
use hume_engine::render::Canvas;
use hume_engine::theme::Theme;
use hume_rope::width::chrome_cluster_width;

use super::menu_box::{BoxRows, FRAME_CELLS, MenuBoxStyles, draw_menu_box, inner_rows};

/// Maximum popup width in terminal columns, before any pane-width clamp.
/// Popup-only: a menu doesn't wrap, so it has no analogous cap here (it
/// uses [`super::menu_box::MAX_MENU_ROWS`], a row cap, instead).
const MAX_POPUP_WIDTH: u16 = 120;

/// Popup text, wrapped on demand and memoized by width: a pure function of
/// `(source, width)`. Source is fixed at construction (a `show-popup!`
/// builds a fresh `PopupContent`; text/highlights never change during a
/// popup's lifetime), so `width` is the only invalidation key the cache
/// needs; a `:theme` switch does not need to invalidate it either: a
/// `Scrollable` popup closes on any non-scroll key (`Editor::popup_input`)
/// and a `Sticky` one dies with its mode layer as soon as Insert ends
/// (`EditorState::push_mode_layer`'s `clear_popups()` call) before
/// Command-mode input like `:theme` can run, so no popup survives to see a
/// stale highlight.
///
/// [`Self::plain`]/[`Self::styled`] both resolve through the same
/// `wrap_styled` call internally. There is one wrap algorithm, not two;
/// each `plain` line is a single default-style run. `styled` takes
/// pre-resolved lines of `(text, style)` runs rather than a grammar name: this crate
/// has no tree-sitter dependency of its own, so `hume-editor` (which does,
/// via `MarkupSyntax`) resolves spans against its own baked `Theme` before
/// handing them over: `Theme::resolve` debug-asserts on an unbaked
/// `ScopeId`, and this crate has no `ScopeRegistry` access to bake one.
pub struct PopupContent {
    source: PopupSource,
    cache: RefCell<Option<Wrapped>>,
    /// `(width, rows)` at a width `cache` does not hold, from
    /// [`Self::row_count`] or the cache [`Self::wrapped`] last replaced, so
    /// measuring one width while painting another wraps neither again.
    counted: Cell<Option<(u16, usize)>>,
}

/// A popup's text: plain, painted in one style, or styled lines.
enum PopupSource {
    Plain(String),
    Styled(Vec<StyledLine>),
}

struct Wrapped {
    width: u16,
    lines: Arc<WrappedLines>,
    /// Widest line's display width, measured once per wrap, not
    /// re-measured every frame an unchanged wrap is reused, via
    /// [`super::menu_box::widest`].
    inner_width: u16,
}

impl Wrapped {
    /// The popup showing these rows in the box at `rect`, scrolled to
    /// `scroll` clamped to what its inner height leaves scrollable.
    fn popup_state(&self, rect: Rect, scroll: usize, border: bool) -> PopupState {
        let total_rows = self.lines.len();
        let inner_h = inner_rows(rect.height);
        let scroll = scroll.min(total_rows.saturating_sub(inner_h));
        PopupState {
            rows: PopupRows {
                lines: Arc::clone(&self.lines),
                visible: super::menu_box::window_range(total_rows, scroll, inner_h),
                total_rows,
                scroll,
                border,
            },
            rect,
        }
    }
}

/// A popup's wrapped lines: a plain popup's text, or a
/// [`PopupContent::styled`] popup's runs.
pub enum WrappedLines {
    Plain(Vec<String>),
    Styled(Vec<StyledRow>),
}

impl WrappedLines {
    pub fn len(&self) -> usize {
        match self {
            Self::Plain(lines) => lines.len(),
            Self::Styled(rows) => rows.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Each line's text, a styled line's runs joined.
    #[cfg(any(test, feature = "test-util"))]
    pub fn texts(&self) -> Vec<String> {
        match self {
            Self::Plain(lines) => lines.clone(),
            Self::Styled(rows) => rows.iter().map(row_text).collect(),
        }
    }

    /// Each line's runs, `None` for a plain popup.
    #[cfg(any(test, feature = "test-util"))]
    pub fn styled(&self) -> Option<&[StyledRow]> {
        match self {
            Self::Plain(_) => None,
            Self::Styled(rows) => Some(rows),
        }
    }

    /// The widest line's display width.
    fn widest(&self) -> u16 {
        match self {
            Self::Plain(lines) => super::menu_box::widest(lines.iter()),
            Self::Styled(rows) => super::menu_box::widest(rows.iter().map(row_text)),
        }
    }

    /// The lines in `visible`, as the box paints them.
    fn box_rows(&self, visible: std::ops::Range<usize>) -> BoxRows<'_> {
        match self {
            Self::Plain(lines) => BoxRows::Plain(&lines[visible]),
            Self::Styled(rows) => BoxRows::Styled(&rows[visible]),
        }
    }
}

/// A wrapped row's text, its runs joined.
fn row_text(row: &StyledRow) -> String {
    row.runs.iter().map(|(text, _)| text.as_str()).collect()
}

impl PopupContent {
    /// `text`, one row per line before wrapping. A final line break ends
    /// the last line, as in a styled popup's text, rather than starting a
    /// blank one.
    pub fn plain(text: &str) -> Self {
        Self {
            source: PopupSource::Plain(text.to_string()),
            cache: RefCell::new(None),
            counted: Cell::new(None),
        }
    }

    /// `lines`: the text's lines in order, each its pre-highlighted runs.
    /// See this type's own doc for why the caller resolves these rather than
    /// handing over a grammar name.
    pub fn styled(lines: Vec<StyledLine>) -> Self {
        Self {
            source: PopupSource::Styled(lines),
            cache: RefCell::new(None),
            counted: Cell::new(None),
        }
    }

    /// A plain popup's lines, or a [`Self::styled`] popup's runs, wrapped
    /// at `width`, recomputing only when `width` differs from the cached one:
    /// an unchanged width across frames is O(1), not a re-wrap. The lines
    /// are `Arc`-wrapped here so the *cache* itself is a pointer, not a
    /// copy, across frames; [`resolve_popup`]/[`resolve_band`]
    /// hand that same `Arc` straight to [`PopupRows`] (an `Arc` clone, never
    /// a copy, regardless of scroll position) along with a `visible` range
    /// into it. The window is a view, not a slice
    /// taken up front. A cache it replaces leaves its row count to
    /// [`Self::row_count`].
    fn wrapped(&self, width: u16) -> Ref<'_, Wrapped> {
        let stale = self
            .cache
            .borrow()
            .as_ref()
            .is_none_or(|c| c.width != width);
        if stale {
            if let Some(old) = self.cache.borrow().as_ref() {
                self.counted.set(Some((old.width, old.lines.len())));
            }
            let lines = self.wrap(width);
            let inner_width = lines.widest();
            *self.cache.borrow_mut() = Some(Wrapped {
                width,
                lines: Arc::new(lines),
                inner_width,
            });
        }
        Ref::map(self.cache.borrow(), |cache| {
            cache.as_ref().expect("populated above")
        })
    }

    /// The rows `self` wraps to at `width`. Reads [`Self::wrapped`]'s cache
    /// when it is empty or at `width`, and otherwise leaves it holding the
    /// width it is painted at.
    fn row_count(&self, width: u16) -> usize {
        let holds_another = self
            .cache
            .borrow()
            .as_ref()
            .is_some_and(|c| c.width != width);
        if !holds_another {
            return self.wrapped(width).lines.len();
        }
        if let Some((counted_width, rows)) = self.counted.get()
            && counted_width == width
        {
            return rows;
        }
        let rows = self.wrap(width).len();
        self.counted.set(Some((width, rows)));
        rows
    }

    /// The source wrapped at `width`, uncached.
    fn wrap(&self, width: u16) -> WrappedLines {
        match &self.source {
            PopupSource::Plain(text) => WrappedLines::Plain(
                wrap_styled(
                    text.strip_suffix('\n')
                        .unwrap_or(text)
                        .split('\n')
                        .map(|line| ([(line, ResolvedStyle::default())], None)),
                    width,
                )
                .iter()
                .map(row_text)
                .collect(),
            ),
            PopupSource::Styled(lines) => WrappedLines::Styled(wrap_styled(
                lines.iter().map(|line| {
                    let runs = line
                        .runs
                        .iter()
                        .map(|(text, style)| (text.as_str(), *style));
                    (runs, line.fill)
                }),
                width,
            )),
        }
    }
}

/// The rows a framed popup paints and the scroll window over them: a
/// floating popup's (inside [`PopupState`]) or a docked popup's band.
pub struct PopupRows {
    /// The *full* wrapped row list, `Arc`-shared with the source
    /// [`PopupContent`]'s cache. `visible` carries the window into it, so a
    /// scrolled popup taller than its box still costs a refcount bump per
    /// frame, not a fresh `Vec` copy of whatever's on screen.
    pub lines: Arc<WrappedLines>,
    /// The window into `lines` that's actually on screen: `draw_menu_box`
    /// paints `&lines[visible]`, never `lines` whole. Same length as the
    /// box's inner height (or less, for the last partial window at the end
    /// of a short list).
    pub visible: std::ops::Range<usize>,
    /// The full row count `lines` holds; together with `scroll`, what the
    /// scrollbar thumb sizes and places itself against.
    pub total_rows: usize,
    /// The visible window's own start, `visible.start`: the resolved
    /// counterpart of `PopupLayer::scroll`. Used only by the scrollbar
    /// thumb.
    pub scroll: usize,
    /// Whether to draw box-drawing border glyphs around the box (vs. a
    /// plain background-filled 1-cell margin). Fed from the `popup-border`
    /// setting.
    pub border: bool,
}

impl PopupRows {
    /// Paint the visible window into the box at `outer`.
    fn draw(&self, canvas: &mut Canvas, outer: Rect, theme: &Theme) {
        draw_menu_box(
            canvas,
            outer,
            self.lines.box_rows(self.visible.clone()),
            self.total_rows,
            self.scroll,
            self.border,
            MenuBoxStyles::popup(theme),
        );
    }
}

/// Fully-resolved popup content and position, computed once per frame by
/// the write side; the overlay only paints.
pub struct PopupState {
    pub rows: PopupRows,
    /// Outer footprint (including the 1-cell frame), top-left corner already
    /// flipped/clamped by the write side. Carrying the resolved size here,
    /// rather than re-deriving it from `lines.len()` at render time, keeps
    /// the painted box and the positioned box the same box.
    pub rect: Rect,
}

impl PopupState {
    /// Rows of content `rect` shows inside its frame.
    pub fn inner_height(&self) -> usize {
        inner_rows(self.rect.height)
    }
}

/// Overlay that paints a `PopupState` snapshot in `ui.popup`: a hover-style
/// popup (`show-popup!`) or the completion documentation box.
pub(crate) struct PopupOverlay {
    pub(crate) data: SharedSlot<Option<PopupState>>,
}

impl OverlayProvider for PopupOverlay {
    fn is_active(&self) -> bool {
        self.data.read().is_some()
    }

    fn render(&self, theme: &Theme, canvas: &mut Canvas) {
        let guard = self.data.read();
        let Some(state) = guard.as_ref() else { return };
        if state.rows.lines.is_empty() {
            return;
        }
        state.rows.draw(canvas, state.rect, theme);
    }
}

/// Engine-facing bottom-band provider for a docked popup. Mirrors
/// [`super::drawer::DrawerWidget`]'s shape (chrome, not per-pane), but paints
/// through `draw_menu_box` so a docked hover keeps the popup's framed,
/// `ui.popup`-scoped look rather than the drawer's plain list rows.
pub(crate) struct PopupBandWidget {
    pub(crate) data: SharedSlot<Option<PopupRows>>,
}

/// A docked popup's `content` wrapped for a terminal `area_width` columns
/// wide.
fn band_wrapped(content: &PopupContent, area_width: u16) -> Ref<'_, Wrapped> {
    content.wrapped(super::menu_box::band_inner_width(area_width))
}

/// Wrapped lines a docked popup's `content` has on a terminal `area_width`
/// columns wide.
pub fn band_total_rows(content: &PopupContent, area_width: u16) -> usize {
    band_wrapped(content, area_width).lines.len()
}

/// Rows a docked popup of `lines` wrapped lines takes on a terminal
/// `terminal_height` rows tall.
pub fn band_height(lines: usize, terminal_height: u16) -> u16 {
    super::menu_box::band_capacity(lines, FRAME_CELLS, terminal_height)
}

/// Lines a docked popup shows at once inside [`band_height`]: the number
/// Ctrl-d/Ctrl-u page it against.
pub fn band_visible_rows(lines: usize, terminal_height: u16) -> usize {
    super::menu_box::band_visible_rows(lines, FRAME_CELLS, terminal_height)
}

impl ChromeProvider for PopupBandWidget {
    fn render(&self, area: Rect, theme: &Theme, canvas: &mut Canvas) {
        if area.height == 0 {
            return;
        }
        let guard = self.data.read();
        let Some(rows) = guard.as_ref() else { return };
        rows.draw(canvas, area, theme);
    }
}

/// Where a cursor-anchored box sits: the anchor cell (absolute screen
/// coords), the area it must stay inside, and the anchor pane's text-column
/// budget. Three facts about the cursor, no per-widget size cap here: a
/// popup wraps to ⅓ of `bounds`' height and `MAX_POPUP_WIDTH`, a menu doesn't wrap
/// at all and uses `MAX_MENU_ROWS` instead, so folding either onto this
/// shared value would leave the other caller discarding it.
#[derive(Clone, Copy)]
pub struct PopupPlacement {
    pub anchor: (u16, u16),
    /// The area the box stays inside. A box anchored in a buffer may cover
    /// every pane, not only the one it is anchored in.
    pub bounds: Rect,
    pub content_width: u16,
}

/// Resolve a cursor-anchored popup's content + position for this frame.
/// `scroll` is the model's raw scroll value; the result clamps it to the
/// resolved content height and windows its lines down to it. [`NoRoom`]
/// when neither side of the anchor row has room for the box.
pub fn resolve_popup(
    content: &PopupContent,
    placement: PopupPlacement,
    scroll: usize,
    border: bool,
) -> Result<PopupState, NoRoom> {
    let (max_width, max_height) =
        cursor_box_limits(placement.bounds.height, placement.content_width);

    let wrapped = content.wrapped(max_width);
    let total_rows = wrapped.lines.len();
    let (outer_w, outer_h) =
        super::menu_box::outer_dims_from_width(wrapped.inner_width, total_rows, max_height);
    let (anchor_x, anchor_y) = placement.anchor;
    let (y, outer_h) = vertical_slot(outer_h, anchor_y, placement.bounds)?;
    let (x, outer_w) = horizontal_slot(outer_w, anchor_x, placement.bounds);
    Ok(wrapped.popup_state(Rect::new(x, y, outer_w, outer_h), scroll, border))
}

/// A cursor box's wrap width and most content rows, in bounds
/// `bounds_height` rows tall, anchored in a pane with `content_width` text
/// columns. The frame's cells are reserved on each axis, so content and
/// border together fit inside the envelope. Whenever either side of the
/// anchor row has room for a box, a third of the height fits on the
/// roomier side.
fn cursor_box_limits(bounds_height: u16, content_width: u16) -> (u16, u16) {
    let wrap_width = MAX_POPUP_WIDTH
        .min(content_width.saturating_sub(4))
        .saturating_sub(FRAME_CELLS);
    let max_rows = (bounds_height / 3)
        .max(1)
        .saturating_sub(FRAME_CELLS)
        .max(1);
    (wrap_width, max_rows)
}

/// Whether [`resolve_popup`] shows all of `content` in bounds
/// `bounds_height` rows tall, anchored in a pane with `content_width` text
/// columns, without scrolling.
pub fn fits_cursor_box(content: &PopupContent, bounds_height: u16, content_width: u16) -> bool {
    let (wrap_width, max_rows) = cursor_box_limits(bounds_height, content_width);
    content.row_count(wrap_width) <= usize::from(max_rows)
}

/// Narrowest side popup worth drawing, frame included.
const MIN_SIDE_POPUP_WIDTH: u16 = 20;

/// Where a popup beside another box goes, from [`side_slot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SideSlot {
    beside: Rect,
    /// Columns free on the chosen side, frame included.
    room: u16,
    right: bool,
    above: bool,
    max_outer_h: u16,
}

/// Room for a popup beside `beside`, another box's outer rect in
/// `bounds` (the completion menu's): to its right when at least
/// `MIN_SIDE_POPUP_WIDTH` cells fit there, else to its left, else `None`.
/// It may grow to the taller of `beside` and a third of `bounds`, away from
/// `anchor_row`, the row `beside` was placed against: below it, its top
/// edge is level with `beside`'s and it stops at the bottom of `bounds`;
/// above it, its bottom edge is, and it stops at the top. Either way it
/// never covers the anchor row. `None` too when that leaves no content row.
pub fn side_slot(beside: Rect, anchor_row: u16, bounds: Rect) -> Option<SideSlot> {
    let room_right = bounds.right().saturating_sub(beside.right());
    let room_left = beside.x.saturating_sub(bounds.x);
    let (room, right) = if room_right >= MIN_SIDE_POPUP_WIDTH {
        (room_right, true)
    } else if room_left >= MIN_SIDE_POPUP_WIDTH {
        (room_left, false)
    } else {
        return None;
    };
    let above = beside.bottom() <= anchor_row;
    let vertical_room = if above {
        beside.bottom().saturating_sub(bounds.y)
    } else {
        bounds.bottom().saturating_sub(beside.y)
    };
    let max_outer_h = beside.height.max(bounds.height / 3).min(vertical_room);
    if inner_rows(max_outer_h) == 0 {
        return None;
    }
    Some(SideSlot {
        beside,
        room,
        right,
        above,
        max_outer_h,
    })
}

/// Resolve a popup in `slot`, wrapped to the room there. `scroll` is
/// clamped the same way [`resolve_popup`] clamps it.
pub fn resolve_side_popup(
    content: &PopupContent,
    slot: &SideSlot,
    scroll: usize,
    border: bool,
) -> PopupState {
    let SideSlot {
        beside,
        room,
        right,
        above,
        max_outer_h,
    } = *slot;
    let wrapped = content.wrapped(room.min(MAX_POPUP_WIDTH) - FRAME_CELLS);
    let total_rows = wrapped.lines.len();
    let (outer_w, outer_h) = super::menu_box::outer_dims_from_width(
        wrapped.inner_width,
        total_rows,
        max_outer_h - FRAME_CELLS,
    );
    let x = if right {
        beside.right()
    } else {
        beside.x - outer_w
    };
    let y = if above {
        beside.bottom() - outer_h
    } else {
        beside.y
    };
    wrapped.popup_state(Rect::new(x, y, outer_w, outer_h), scroll, border)
}

/// Resolve a docked popup's content for this frame: the
/// [`hume_core::PopupLayout::Docked`] counterpart of [`resolve_popup`]. No anchor or pane rect: a
/// bottom band's rows come from the layout ([`band_height`]) and its
/// position from the engine at render time (mirroring the drawer's own
/// contract), so this only resolves content. `terminal` is the raw,
/// un-subtracted terminal area: the band spans the full terminal width, not
/// just the panes region, and its ceiling is a share of the full height.
pub fn resolve_band(
    content: &PopupContent,
    terminal: Rect,
    scroll: usize,
    border: bool,
) -> PopupRows {
    let wrapped = band_wrapped(content, terminal.width);
    let total_rows = wrapped.lines.len();
    let inner_h = band_visible_rows(total_rows, terminal.height);
    let scroll = scroll.min(total_rows.saturating_sub(inner_h));
    let visible = super::menu_box::window_range(total_rows, scroll, inner_h);
    PopupRows {
        lines: Arc::clone(&wrapped.lines),
        visible,
        total_rows,
        scroll,
        border,
    }
}

/// The left column and width of a `width`-column box against an anchor in
/// column `anchor_x`: the box starts at the anchor, shifted left as far as
/// it must to stay inside `bounds`, and no wider than `bounds`.
pub(crate) fn horizontal_slot(width: u16, anchor_x: u16, bounds: Rect) -> (u16, u16) {
    let width = width.min(bounds.width);
    let x = anchor_x
        .max(bounds.x)
        .min(bounds.right().saturating_sub(width));
    (x, width)
}

/// A cursor-anchored box has no room: neither side of its anchor row holds
/// a frame around one row. The anchor row is never covered, so the caller
/// closes the box instead of drawing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRoom;

/// The top row and height of a `height`-row box against an anchor on row
/// `anchor_y` inside `bounds`: below the anchor when it fits there or there
/// is at least as much room below as above, else above. The height shrinks
/// to the room on the chosen side, so the box never covers the anchor row.
/// [`NoRoom`] when neither side has `FRAME_CELLS + 1` rows, whatever
/// `height` asks for.
pub(crate) fn vertical_slot(
    height: u16,
    anchor_y: u16,
    bounds: Rect,
) -> Result<(u16, u16), NoRoom> {
    let below = bounds.bottom().saturating_sub(anchor_y + 1);
    let above = anchor_y.saturating_sub(bounds.y);
    if below.max(above) < FRAME_CELLS + 1 {
        return Err(NoRoom);
    }
    Ok(if below >= height || below >= above {
        (anchor_y + 1, height.min(below))
    } else {
        let height = height.min(above);
        (anchor_y - height, height)
    })
}

/// One wrapped popup row's content, as contiguous same-style runs: the
/// styled counterpart of a plain-wrapped row (a list of runs instead of a
/// bare `String`), with its line's [`StyledLine::fill`].
#[derive(Clone, Debug, PartialEq)]
pub struct StyledRow {
    pub runs: Vec<(String, ResolvedStyle)>,
    pub fill: Option<Rgb>,
}

/// Merge adjacent atoms sharing the same `ResolvedStyle` into a row filled
/// with `fill`.
fn coalesce_atoms(atoms: Vec<(&str, ResolvedStyle)>, fill: Option<Rgb>) -> StyledRow {
    let mut runs = Vec::new();
    for (g, style) in atoms {
        push_run(&mut runs, g, style);
    }
    StyledRow { runs, fill }
}

/// Word-wrap `lines` (each its contiguous same-style chunks of source text,
/// none holding a `\n`, and its fill) to `max_width` display columns,
/// breaking on grapheme-cluster boundaries. Every row a line wraps to
/// carries that line's fill. A line's leading spaces stay on its first row;
/// continuation rows start at column 0. Unbounded height:
/// [`PopupContent::wrapped`]'s caller windows the result (`scroll`) rather
/// than truncating it here; a `Scrollable` popup needs every row reachable,
/// not just the first screenful.
///
/// Operates on a flat per-grapheme stream per line, never on the runs'
/// original chunk boundaries. A style change (e.g. a `**bold**` span) can
/// land anywhere, including mid-word, so wrapping must not coarsen past
/// grapheme granularity. A plain popup line is a single default-style run,
/// so there is one wrap algorithm here, not a separate one for plain text.
fn wrap_styled<'a, R>(
    lines: impl IntoIterator<Item = (R, Option<Rgb>)>,
    max_width: u16,
) -> Vec<StyledRow>
where
    R: IntoIterator<Item = (&'a str, ResolvedStyle)>,
{
    use unicode_segmentation::UnicodeSegmentation;

    let max_width = max_width.max(1) as usize;
    let mut out: Vec<StyledRow> = Vec::new();

    for (runs, fill) in lines {
        let paragraph: Vec<(&str, ResolvedStyle)> = runs
            .into_iter()
            .flat_map(|(text, style)| text.graphemes(true).map(move |g| (g, style)))
            .collect();
        let paragraph = paragraph.as_slice();

        if paragraph.is_empty() {
            out.push(coalesce_atoms(Vec::new(), fill));
        } else {
            let mut current: Vec<(&str, ResolvedStyle)> = Vec::new();
            let mut current_w = 0usize;
            let mut word_start = 0;
            // The line's leading spaces belong to its first word, so its
            // indentation stays on its first row.
            let mut word_end = paragraph.iter().take_while(|(g, _)| *g == " ").count();
            loop {
                while word_end < paragraph.len() && paragraph[word_end].0 != " " {
                    word_end += 1;
                }
                let word = &paragraph[word_start..word_end];
                let word_w: usize = word.iter().map(|(g, _)| chrome_cluster_width(g)).sum();
                // Would-be width if `word` were appended to the current
                // line, recomputed fresh each iteration (never carried
                // across a break) so a line-break never leaves a stale
                // separator width behind.
                let would_be_w = if current.is_empty() {
                    word_w
                } else {
                    current_w + 1 + word_w
                };

                if would_be_w > max_width && !current.is_empty() {
                    out.push(coalesce_atoms(std::mem::take(&mut current), fill));
                    current_w = 0;
                }

                if word_w > max_width {
                    // A single word wider than the line: hard-break it on
                    // grapheme boundaries rather than overflow.
                    if !current.is_empty() {
                        out.push(coalesce_atoms(std::mem::take(&mut current), fill));
                    }
                    let mut piece: Vec<(&str, ResolvedStyle)> = Vec::new();
                    let mut piece_w = 0usize;
                    for &(g, style) in word {
                        let gw = chrome_cluster_width(g);
                        if piece_w + gw > max_width && !piece.is_empty() {
                            out.push(coalesce_atoms(std::mem::take(&mut piece), fill));
                            piece_w = 0;
                        }
                        piece.push((g, style));
                        piece_w += gw;
                    }
                    current = piece;
                    current_w = piece_w;
                } else {
                    if !current.is_empty() {
                        // The synthetic separator carries the *next* word's
                        // style. It's a single blank cell either way; this
                        // just keeps it from spuriously splitting an
                        // otherwise-uniform run in two.
                        let sep_style = word
                            .first()
                            .map_or_else(ResolvedStyle::default, |&(_, s)| s);
                        current.push((" ", sep_style));
                        current_w += 1;
                    }
                    current.extend_from_slice(word);
                    current_w += word_w;
                }

                if word_end >= paragraph.len() {
                    break;
                }
                word_start = word_end + 1; // skip the delimiting space atom
                word_end = word_start;
            }
            out.push(coalesce_atoms(current, fill));
        }
    }

    out
}

#[cfg(test)]
mod tests;
