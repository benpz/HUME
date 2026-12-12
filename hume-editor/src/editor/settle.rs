//! Scrolling each pane onto its cursor when a reveal is due, and the
//! settled view a read between frames sees.

use hume_core::PaneId;
use hume_engine::display_lines::{DisplayLineMap, Revealed};
use hume_engine::pane::{Pane, ViewLayouts, Viewport};
use hume_engine::pipeline::{EngineView, PanePool};
use hume_engine::scope_headers::PaneRows;

use super::EditorState;
use super::buffer::Buffer;
use super::buffer::store::BufferStore;
use super::geometry::LayoutKey;
use super::pane_state::PaneEntries;

/// Scroll pane `pid` onto its primary cursor when a reveal is due, laid out
/// as `layout_key`, and return the view it leaves, `None` for a pane with no
/// rows.
///
/// A reveal is due when the pane's own action raised
/// `PaneBufferState::reveal_pending`, or when `layout_key` differs from the
/// pane's `last_layout_key` and the pane isn't parked: a pane parked behind
/// an unfollowable scroll must not snap back onto its cursor because
/// something changed elsewhere in the buffer it shows.
///
/// Every frame runs it per pane, [`Editor::settle_views`] before each input,
/// [`settled_pane_view`], [`settled_pane_rows`] and [`settle_pane`] before a
/// read between frames, and a view move runs it after moving the view, so
/// `parked` describes the view the move left.
///
/// [`Editor::settle_views`]: super::Editor::settle_views
pub(in crate::editor) fn reveal_due_cursor(
    buffers: &BufferStore,
    entries: &mut PaneEntries,
    panes: &mut PanePool,
    pid: PaneId,
    layout_key: &LayoutKey,
) -> Option<SettledPane> {
    let buf_id = panes[pid].buffer_id();
    // Per (pane, buffer) state: a pane that just switched buffers reads a
    // fresh entry whose `last_layout_key` is `None`.
    let pbs = entries.shown_mut(panes, pid);
    let cursor = pbs.view(buffers.get(buf_id).text()).primary().head();
    let layout_changed = pbs.last_layout_key.as_ref() != Some(layout_key);
    pbs.last_layout_key = Some(layout_key.clone());
    let reveal = std::mem::take(&mut pbs.reveal_pending) || (layout_changed && !pbs.parked);
    let outcome = scroll_into_view(
        buffers.get(buf_id),
        &mut panes[pid],
        cursor,
        layout_key,
        reveal,
    );
    entries.shown_mut(panes, pid).parked = outcome.parked;
    outcome.settled
}

/// Pane `pid`'s display lines and viewport between frames, laid out as
/// `layout_key`, after [`settle`] runs the reveal the next frame would.
/// `clippy.toml` bans the engine's own viewport readers outside the few
/// sites that want the view as drawn, so every other reader comes through
/// here or [`settle_pane`]: a read after a cursor move in the same dispatch
/// (a command that jumps and then pages) or from a timer sees the view that
/// move would have drawn. Unlike [`Editor::settle_views`] it syncs no
/// providers, so it lays the pane out by those the last sync left.
///
/// [`Editor::settle_views`]: super::Editor::settle_views
#[allow(clippy::disallowed_methods)] // settled first
pub(in crate::editor) fn settled_pane_view<'a>(
    buffers: &'a BufferStore,
    entries: &mut PaneEntries,
    panes: &'a mut PanePool,
    pid: PaneId,
    layout_key: &LayoutKey,
) -> (DisplayLineMap<'a>, &'a mut Viewport) {
    let (pane, doc, _) = settled(buffers, entries, panes, pid, layout_key);
    pane.display_lines_and_viewport(doc.text().rope(), layout_key.inputs())
}

/// [`settled_pane_view`] with the rows of the settled view, `None` for a
/// pane with no rows: those the reveal laid out when [`settle`] ran one,
/// else walked from the settled top.
#[allow(clippy::disallowed_methods)] // settled first
pub(in crate::editor) fn settled_pane_rows<'a>(
    buffers: &'a BufferStore,
    entries: &mut PaneEntries,
    panes: &'a mut PanePool,
    pid: PaneId,
    layout_key: &LayoutKey,
) -> (DisplayLineMap<'a>, &'a mut Viewport, Option<PaneRows>) {
    let (pane, doc, revealed) = settled(buffers, entries, panes, pid, layout_key);
    let (mut dlm, viewport) =
        pane.display_lines_and_viewport(doc.text().rope(), layout_key.inputs());
    let rows = revealed.map(|settled| settled.rows).or_else(|| {
        layout_key
            .geometry(doc.syntax_source())
            .map(|geo| geo.rows(&mut dlm, viewport))
    });
    (dlm, viewport, rows)
}

/// [`settled_pane_view`] with the pane's raw layout beside the drawn one,
/// for a view move that places cursors by the raw layout.
#[allow(clippy::disallowed_methods)] // settled first
pub(in crate::editor) fn settled_view_layouts<'a>(
    buffers: &'a BufferStore,
    entries: &mut PaneEntries,
    panes: &'a mut PanePool,
    pid: PaneId,
    layout_key: &LayoutKey,
) -> ViewLayouts<'a> {
    let (pane, doc, _) = settled(buffers, entries, panes, pid, layout_key);
    pane.view_layouts(doc.text().rope(), layout_key.inputs())
}

/// Pane `pid` and the buffer it shows after [`settle`], with what
/// [`settle`] returned.
fn settled<'a>(
    buffers: &'a BufferStore,
    entries: &mut PaneEntries,
    panes: &'a mut PanePool,
    pid: PaneId,
    layout_key: &LayoutKey,
) -> (&'a mut Pane, &'a Buffer, Option<SettledPane>) {
    let revealed = settle(buffers, entries, panes, pid, layout_key);
    let pane = &mut panes[pid];
    let doc = buffers.get(pane.buffer_id());
    (pane, doc, revealed)
}

/// [`settled_pane_view`] for a reader that wants no display lines back:
/// settle pane `pid`, active or in a background tab, at the size
/// [`EditorState::pane_size`] gives it, before a step that keeps its view
/// (a split copying it, a buffer switch saving it, a session snapshot).
pub(in crate::editor) fn settle_pane(state: &mut EditorState, view: &mut EngineView, pid: PaneId) {
    let size = state.pane_size(view, pid);
    let key = state.layout_key(view, pid, size);
    settle(
        &state.buffers,
        &mut state.panes.entries,
        &mut view.panes,
        pid,
        &key,
    );
}

/// Run [`reveal_due_cursor`] on pane `pid` unless its view is already
/// settled for `layout_key`, returning the view the reveal settled. `None`
/// when the view was settled already or the pane has no rows.
fn settle(
    buffers: &BufferStore,
    entries: &mut PaneEntries,
    panes: &mut PanePool,
    pid: PaneId,
    layout_key: &LayoutKey,
) -> Option<SettledPane> {
    if view_settled(entries, panes, pid, layout_key) {
        return None;
    }
    reveal_due_cursor(buffers, entries, panes, pid, layout_key)
}

/// Whether nothing [`reveal_due_cursor`] reads for pane `pid` has changed
/// since it last ran: `reveal_pending` clear and the same `layout_key`. The
/// view is then the one that run left, and `parked` already describes it. A
/// parked pane whose key changed is not settled, though no reveal is due:
/// running it records the key and recomputes `parked`.
pub(in crate::editor) fn view_settled(
    entries: &PaneEntries,
    panes: &PanePool,
    pid: PaneId,
    layout_key: &LayoutKey,
) -> bool {
    let pbs = entries.shown(panes, pid);
    !pbs.reveal_pending && pbs.last_layout_key.as_ref() == Some(layout_key)
}

/// A pane's view as the scroll pass leaves it: its rows, which render
/// draws, and where its cursor is on screen.
pub(in crate::editor) struct SettledPane {
    pub(in crate::editor) rows: PaneRows,
    /// Pane-relative, before the gutter. `None` when the cursor has scrolled
    /// out of view or under a header row: a legitimate state, not a bug. The
    /// cursor can only occupy content display lines, so a pure view scroll
    /// into a virtual-line block can carry the viewport further than the
    /// cursor can follow. The terminal caret is simply hidden until an
    /// ordinary cursor motion resyncs the view.
    pub(in crate::editor) cursor_screen: Option<(u16, u16)>,
}

/// [`scroll_into_view`]'s result: the view it leaves, and whether this pane
/// came out of the pass parked (its cursor outside the scroll-margin band),
/// which [`reveal_due_cursor`] stores back onto `PaneBufferState::parked`.
struct ScrollOutcome {
    /// `None` for a pane with no rows.
    settled: Option<SettledPane>,
    /// See [`PaneBufferState::parked`](crate::editor::pane_state::PaneBufferState::parked)'s own doc.
    parked: bool,
}

/// Scroll the pane viewport so `cursor` stays within the visible area.
///
/// Calls both the vertical (`reveal`) and horizontal (`reveal_horizontal`)
/// verbs in one shot, over a single display-line map, so the two agree on
/// the same display-line list, and a line's format is reused
/// across them. The cursor is resolved exactly once here, for both plus the
/// terminal-cursor placement: scrolling only ever *writes* the viewport, and
/// the display-line map holds no viewport, so no arm below can change what
/// `locate` already answered.
///
/// `reveal` is whether [`reveal_due_cursor`] found a reveal due. When
/// `true`, `Viewport::reveal` runs and the pane comes out unparked. When
/// `false`, `Viewport::settled_row` answers whether the cursor is already
/// where `reveal` would have left it:
/// `Some` places the cursor there directly (an unparked pane, same walk
/// `reveal` itself would need); `None` means the cursor is outside the band,
/// so this pass reads the rows of the view as it stands, places the cursor
/// through them, hidden under a header row as off screen, and reports the
/// pane parked.
#[allow(clippy::disallowed_methods)] // the reveal itself, which settles the view
fn scroll_into_view(
    doc: &Buffer,
    pane: &mut Pane,
    cursor: hume_rope::cluster::ClusterStart,
    layout_key: &LayoutKey,
    reveal: bool,
) -> ScrollOutcome {
    // Whatever this pass formats deciding where to scroll, the render pass
    // finds already done: both work through this pane's one store.
    let (mut dlm, viewport) =
        pane.display_lines_and_viewport(doc.text().rope(), layout_key.inputs());
    // A collapsed split has nothing to scroll and nowhere to put a cursor.
    // Checked before `locate`, which would otherwise format the cursor's
    // line for an answer no one can use, and before `geometry`, which
    // returns `None` for exactly this case.
    let Some(geo) = layout_key.geometry(doc.syntax_source()) else {
        return ScrollOutcome {
            settled: None,
            parked: false,
        };
    };
    let (cursor_pos, cursor_display_col) = dlm.locate(cursor);
    // Horizontal scroll is its own axis (a fixed margin, no `scroll-margin`, no
    // document-edge special-casing; see `reveal_horizontal`'s own doc) and
    // has no snap-back to guard against, so it always runs: a
    // same-display-line cursor move (`l` on a long unwrapped line) changes
    // the column without changing `cursor_pos`, and gating this on the same
    // `reveal` the vertical arm below reads would leave it stale for
    // exactly that case.
    viewport.reveal_horizontal(&mut dlm, cursor_display_col);
    let settled = if reveal {
        Some(viewport.reveal(&mut dlm, geo, cursor_pos))
    } else {
        viewport.settled_row(&mut dlm, geo, cursor_pos)
    };
    if let Some(Revealed { rows, row }) = settled {
        ScrollOutcome {
            settled: Some(SettledPane {
                rows,
                cursor_screen: Some(super::cursor::place(viewport, cursor_display_col, row)),
            }),
            parked: false,
        }
    } else {
        // `reveal_horizontal` just guaranteed `cursor_display_col >=
        // horizontal_offset`, so this is `cursor::content_pos` minus the
        // check it exists to make for a caller that hasn't already made it.
        let rows = geo.rows(&mut dlm, viewport);
        let cursor_screen = rows
            .row_of(&mut dlm, cursor_pos)
            .map(|screen_row| super::cursor::place(viewport, cursor_display_col, screen_row));
        ScrollOutcome {
            settled: Some(SettledPane {
                rows,
                cursor_screen,
            }),
            parked: true,
        }
    }
}
