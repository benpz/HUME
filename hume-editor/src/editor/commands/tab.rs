//! Tab-page commands: `:tabnew`/`:tabclose`/`:tabmove` cores (the typed `:`
//! wrappers live in `typed_misc.rs`, next to `:split`/`:vsplit`, so they can
//! share `open_path_arg`) and the mappable `tab-goto-next`/`tab-goto-prev`.
//!
//! Each tab owns its own window layout (its own `LayoutTree` + focused
//! pane); see `editor::tab`'s module doc for the full model. Panes are
//! never shared across tabs, but all live in the single global
//! `view.panes: SlotMap<PaneId, Pane>` regardless of which tab is active:
//! only `view.layout` (which panes are *reachable*) differs per tab.
//!
//! `tab-goto-next`/`tab-goto-prev` carry no `.jump(..)` meta,
//! unlike `buffer-goto-next`/`buffer-goto-prev`: a tab switch changes
//! the focused pane itself (a different pane, possibly in a different tab),
//! and the jump list is written to `state.panes.entries[view.focused_pane()].jumps`
//! read *after* the switch, the same reason `pane-focus-next`/`-prev`/`-left`/
//! `-right`/`-up`/`-down` (which also change the focused pane) carry no `.jump(..)`
//! either, while buffer-switch commands (which keep the same pane) do.

use std::num::NonZeroUsize;

use hume_core::Count;
use hume_engine::pipeline::{Cycle, EngineView};
use hume_ops::MotionMode;

use crate::editor::EditorState;
use crate::editor::error::CommandError;
use crate::editor::tab::{SingleTab, switch_to_tab};

use super::FocusedPane;
use super::pane::{CloseRefused, check_no_pipe_from, drop_pane_state, open_pane_as_new_tab};

/// `:tabclose`'s core, and `typed_quit`'s tab-close step for `:q` on a
/// tab's last pane: close the current tab and free every pane it reached.
/// Refused, with nothing changed, when it is the only tab, or when one of
/// its panes started a pipe run still in flight.
///
/// The adjacent tab (Vim's placement, see `TabStore::adjacent`) goes live
/// before any pane state is dropped. `focus::install_layout` ends the
/// closing tab's open Insert/paste session while `view` still holds that
/// tab's layout. Left any later, the teardown's per-(pane, buffer) writes
/// would land after `drop_pane_state` has already removed the closing
/// pane's own state below.
///
/// The closed tab's layout comes back only as its detached panes, one
/// token per pane its tree reached, so every pane the tab held is freed.
pub(in crate::editor) fn close_tab(
    state: &mut EditorState,
    view: &mut EngineView,
) -> Result<(), CloseRefused> {
    state
        .tabs
        .refuse_close()
        .map_err(|SingleTab| CloseRefused::Last)?;
    check_no_pipe_from(state, &view.layout().leaves())?;
    let detached = crate::editor::tab::close_tab(state, view)
        .unwrap_or_else(|SingleTab| unreachable!("one of several tabs closes"));
    for detached in detached {
        drop_pane_state(state, view, detached);
    }
    Ok(())
}

/// The one place a display-order tab step is taken. Mirrors
/// `jump::goto_buffer_in_order`'s shape.
pub(super) fn goto_tab_in_order(state: &mut EditorState, view: &mut EngineView, cycle: Cycle) {
    let target = state.tabs.step(cycle);
    switch_to_tab(state, view, target);
}

/// Where `:tabmove` puts the current tab.
pub(super) enum TabPlace {
    /// `^`
    First,
    /// `$`
    Last,
    /// `N`, a 1-based position.
    Nth(NonZeroUsize),
    /// `+N`
    Right(usize),
    /// `-N`
    Left(usize),
}

impl TabPlace {
    /// `None` for anything not written as one of the variants' forms.
    pub(super) fn parse(arg: &str) -> Option<Self> {
        match arg {
            "^" => Some(Self::First),
            "$" => Some(Self::Last),
            _ => {
                if let Some(n) = arg.strip_prefix('+') {
                    places(n).map(Self::Right)
                } else if let Some(n) = arg.strip_prefix('-') {
                    places(n).map(Self::Left)
                } else {
                    arg.parse().ok().map(Self::Nth)
                }
            }
        }
    }
}

/// The count after a `+`/`-`. `usize`'s own parse would take a second `+`.
fn places(digits: &str) -> Option<usize> {
    if digits.starts_with(|c: char| c.is_ascii_digit()) {
        digits.parse().ok()
    } else {
        None
    }
}

/// `:tabmove`'s core: move the current tab to `place` in display order.
/// Refused, with nothing changed, when no tab is there.
pub(super) fn move_current_tab(
    state: &mut EditorState,
    place: TabPlace,
) -> Result<(), CommandError> {
    let tabs = &mut state.tabs;
    let last = tabs.len() - 1;
    let current = tabs.current_pos();
    let index = match place {
        TabPlace::First => 0,
        TabPlace::Last => last,
        TabPlace::Nth(n) if n.get() <= tabs.len() => n.get() - 1,
        TabPlace::Nth(n) => {
            return Err(CommandError::transient(format!("no tab at position {n}")));
        }
        TabPlace::Right(n) => current
            .checked_add(n)
            .filter(|&i| i <= last)
            .ok_or_else(|| CommandError::transient("cannot move the tab past the last one"))?,
        TabPlace::Left(n) => current
            .checked_sub(n)
            .ok_or_else(|| CommandError::transient("cannot move the tab before the first one"))?,
    };
    tabs.move_current_to(index);
    Ok(())
}

// ── Mappable commands ───────────────────────────────────────────────────────

/// `tab-new`: the mappable sibling of `:tabnew` with no path argument, for
/// `bind-key!`/`call!` callers that have no typed-command dispatch path.
pub(crate) fn cmd_tab_new(
    state: &mut EditorState,
    view: &mut EngineView,
    fp: FocusedPane,
    _count: Count,
    _mode: MotionMode,
) -> Result<(), CommandError> {
    let bid = fp.bid(view);
    open_pane_as_new_tab(state, view, bid);
    Ok(())
}

/// `tab-goto-next`: switch to the next tab in display order.
pub(crate) fn cmd_tab_goto_next(
    state: &mut EditorState,
    view: &mut EngineView,
    _fp: FocusedPane,
    _count: Count,
    _mode: MotionMode,
) -> Result<(), CommandError> {
    goto_tab_in_order(state, view, Cycle::Next);
    Ok(())
}

/// `tab-goto-prev`: switch to the previous tab in display order.
pub(crate) fn cmd_tab_goto_prev(
    state: &mut EditorState,
    view: &mut EngineView,
    _fp: FocusedPane,
    _count: Count,
    _mode: MotionMode,
) -> Result<(), CommandError> {
    goto_tab_in_order(state, view, Cycle::Prev);
    Ok(())
}
