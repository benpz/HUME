//! The session as plain data. Buffers are named by their index in
//! [`SessionSnapshot::buffers`] and panes by their index in their tab, since
//! buffer and pane ids last one run. No type is recursive, so decoding a
//! crafted file cannot exhaust the stack.

use std::collections::HashSet;
use std::ffi::OsString;
use std::num::NonZeroU32;

use hume_core::{BufferId, PaneId};
use hume_editing::selection::SelectionsSnapshot;
use hume_engine::pane::{WrapMode, WrapOverride};
use hume_engine::pipeline::{Direction, EngineView, LayoutTree, SplitShare};
use hume_ops::register::{MACRO_REGISTERS, Shape};
use serde::{Deserialize, Serialize};
use slotmap::SecondaryMap;

use crate::editor::EditorState;
use crate::editor::jump_list::kept_with_cursor;
use crate::editor::minibuf::history::HistoryKind;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct SessionSnapshot {
    /// The file buffers a pane of some tab shows, and the last file shown
    /// before the focused pane's, in open order.
    pub(super) buffers: Vec<BufferSnapshot>,
    /// Every buffer index once, least recently shown first.
    pub(super) mru: Vec<usize>,
    /// The tabs in display order, each with only its panes that show a file,
    /// laid out as closing the others would leave it. A tab with none is
    /// left out. When that leaves none, the focused pane alone is kept on the
    /// most recent file, so there is no tab only when there is no buffer.
    pub(super) tabs: Vec<TabSnapshot>,
    /// The current tab. When it is left out, the first tab after it, or else
    /// the last one; 0 when there is none.
    pub(super) current_tab: usize,
    /// Each kept register's pieces: each one's text and shape.
    pub(super) registers: Vec<(char, Vec<(String, ShapeSnapshot)>)>,
    pub(super) search: Option<String>,
    /// Each prompt's history, oldest entry first.
    pub(super) history: Vec<(HistoryKind, Vec<String>)>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct BufferSnapshot {
    /// The path as the user named it, symlinks kept.
    pub(super) path: OsString,
    /// The MD5 of the text the positions below were taken on.
    pub(super) md5: [u8; 16],
}

/// One tab's layout, rebuilt from its first pane by splitting: split `k`
/// splits pane `splits[k].pane`, which keeps its place before the new pane,
/// and creates pane `k + 1` after it.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct TabSnapshot {
    pub(super) panes: Vec<PaneSnapshot>,
    pub(super) splits: Vec<SplitStep>,
    pub(super) focused: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct SplitStep {
    pub(super) pane: usize,
    pub(super) direction: SplitDirection,
    /// Where the split puts its seam in the space of the pane it splits (a
    /// `SplitShare`), `None` for a plain split, which keeps an equal split
    /// equal.
    pub(super) at: Option<NonZeroU32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) enum SplitDirection {
    Horizontal,
    Vertical,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct PaneSnapshot {
    /// The buffer the pane shows.
    pub(super) shown: usize,
    /// The pane's state for each kept buffer it has shown.
    pub(super) buffers: Vec<PaneBufferSnapshot>,
    pub(super) jumps: Vec<JumpSnapshot>,
    /// Where the pane stands in `jumps`, `jumps.len()` at the present.
    pub(super) jump_cursor: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct PaneBufferSnapshot {
    pub(super) buffer: usize,
    pub(super) selections: SelectionsSnapshot,
    /// The viewport's top display line, as its buffer line and slot.
    pub(super) top: (usize, usize),
    pub(super) wrap: Option<WrapSnapshot>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct JumpSnapshot {
    pub(super) buffer: usize,
    pub(super) selections: SelectionsSnapshot,
}

/// A pane's wrap override for one buffer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct WrapSnapshot {
    pub(super) mode: Option<WrapModeSnapshot>,
    pub(super) saved: Option<WrapModeSnapshot>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) enum WrapModeSnapshot {
    None,
    Soft(u16),
    Word(u16),
    Indent(u16),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) enum ShapeSnapshot {
    Charwise,
    Linewise,
}

impl SessionSnapshot {
    pub(super) fn capture(state: &EditorState, view: &EngineView) -> Self {
        let focused = view.panes[view.focused_pane()].buffer_id();
        // Restore makes this file the alternate.
        let alternate = state
            .buffers
            .recent_excluding(focused)
            .find(|&bid| state.buffers.get(bid).file().is_some());
        let kept: HashSet<BufferId> = view
            .panes
            .every_pane_across_all_tabs()
            .map(|(_, pane)| pane.buffer_id())
            .chain(alternate)
            .collect();
        let mut index = SecondaryMap::new();
        let buffers = state
            .buffers
            .iter()
            .filter(|(bid, _)| kept.contains(bid))
            .filter_map(|(bid, buf)| {
                let file = buf.file()?;
                index.insert(bid, index.len());
                Some(BufferSnapshot {
                    path: file.typed().as_os_str().to_owned(),
                    md5: buf.text_md5(),
                })
            })
            .collect();
        let mru: Vec<usize> = state
            .buffers
            .mru()
            .iter()
            .filter_map(|&bid| index.get(bid).copied())
            .collect();
        let shows_no_file = |pid| !index.contains_key(view.panes[pid].buffer_id());
        let current = state.tabs.current_pos();
        let (positions, mut tabs): (Vec<usize>, Vec<TabSnapshot>) = state
            .tabs
            .layouts(view.focused_layout())
            .enumerate()
            .filter_map(|(pos, (_, layout))| {
                let (tree, focus) = layout.without(shows_no_file)?;
                let mut splits = Vec::new();
                let mut leaves = Vec::new();
                grow(&tree, 0, &mut splits, &mut leaves);
                leaves.sort_by_key(|&(n, _)| n);
                Some((
                    pos,
                    TabSnapshot {
                        focused: leaves
                            .iter()
                            .position(|&(_, pid)| pid == focus)
                            .expect("the focused pane is a leaf of its layout"),
                        panes: leaves
                            .iter()
                            .map(|&(_, pid)| {
                                let shown = *index
                                    .get(view.panes[pid].buffer_id())
                                    .expect("a kept pane shows a kept file");
                                capture_pane(state, view, &index, pid, shown)
                            })
                            .collect(),
                        splits,
                    },
                ))
            })
            .unzip();
        let current_tab = positions
            .iter()
            .position(|&pos| pos >= current)
            .unwrap_or(positions.len().saturating_sub(1));
        // Restore shows the most recent file in the pane it starts on, so the
        // focused pane's selections and jumps in it are kept for that pane.
        if tabs.is_empty()
            && let Some(&shown) = mru.last()
        {
            tabs.push(TabSnapshot {
                panes: vec![capture_pane(
                    state,
                    view,
                    &index,
                    view.focused_pane(),
                    shown,
                )],
                splits: Vec::new(),
                focused: 0,
            });
        }
        // The macro registers are the ones only the user writes.
        let registers = MACRO_REGISTERS
            .into_iter()
            .filter_map(|name| {
                let pieces = state.registers.read(name)?;
                Some((
                    name,
                    pieces
                        .iter()
                        .map(|p| (p.text().to_owned(), p.shape().into()))
                        .collect(),
                ))
            })
            .collect();
        Self {
            buffers,
            mru,
            tabs,
            current_tab,
            registers,
            search: state.registers.search_register().map(str::to_owned),
            history: state
                .history
                .entries_by_kind()
                .into_iter()
                .map(|(kind, entries)| (kind, entries.iter().cloned().collect()))
                .collect(),
        }
    }
}

/// Record the split steps that turn pane `at` into `tree`, and each leaf
/// with the number of the pane that ends up as it. A split's members are
/// made first, each by splitting the one before it, which numbers the new
/// pane after itself; then each member grows from its own pane.
fn grow(
    tree: &LayoutTree,
    at: usize,
    splits: &mut Vec<SplitStep>,
    leaves: &mut Vec<(usize, PaneId)>,
) {
    match tree {
        LayoutTree::Leaf(pid) => leaves.push((at, *pid)),
        LayoutTree::Split(split) => {
            let mut panes = vec![at];
            let mut prev = at;
            for share in split.rebuild_shares() {
                splits.push(SplitStep {
                    pane: prev,
                    direction: split.direction().into(),
                    at: share.map(SplitShare::bits),
                });
                prev = splits.len();
                panes.push(prev);
            }
            for (member, pane) in split.members().iter().zip(panes) {
                grow(member, pane, splits, leaves);
            }
        }
    }
}

/// `pid`'s state for each kept buffer, saved as showing buffer `shown`.
fn capture_pane(
    state: &EditorState,
    view: &EngineView,
    index: &SecondaryMap<BufferId, usize>,
    pid: PaneId,
    shown: usize,
) -> PaneSnapshot {
    let pane = &view.panes[pid];
    let entry = &state.panes.entries[pid];
    let buffers = entry
        .buffers()
        .filter_map(|(bid, buffer_state)| {
            #[allow(clippy::disallowed_methods)] // `Editor::write_session` settled every pane
            let top = pane.scroll_top(bid);
            Some(PaneBufferSnapshot {
                buffer: *index.get(bid)?,
                selections: SelectionsSnapshot::of(buffer_state.selections()),
                top: (top.line.index(), top.slot),
                wrap: pane.wrap_in(bid).map(WrapSnapshot::from),
            })
        })
        .collect();
    let (entries, cursor) = entry.jumps.history();
    let (jumps, jump_cursor) = kept_with_cursor(
        entries.iter().map(|jump| {
            Some(JumpSnapshot {
                buffer: *index.get(jump.buffer_id)?,
                selections: SelectionsSnapshot::of(&jump.selections),
            })
        }),
        cursor,
    );
    PaneSnapshot {
        shown,
        buffers,
        jumps,
        jump_cursor,
    }
}

mirror!(Direction <=> SplitDirection { Horizontal, Vertical });

impl From<WrapOverride> for WrapSnapshot {
    fn from(wrap: WrapOverride) -> Self {
        Self {
            mode: wrap.mode.map(Into::into),
            saved: wrap.saved.map(Into::into),
        }
    }
}

impl From<WrapSnapshot> for WrapOverride {
    fn from(wrap: WrapSnapshot) -> Self {
        Self {
            mode: wrap.mode.map(Into::into),
            saved: wrap.saved.map(Into::into),
        }
    }
}

impl From<WrapMode> for WrapModeSnapshot {
    fn from(mode: WrapMode) -> Self {
        match mode {
            WrapMode::None => Self::None,
            WrapMode::Soft { width } => Self::Soft(width),
            WrapMode::Word { width } => Self::Word(width),
            WrapMode::Indent { width } => Self::Indent(width),
        }
    }
}

impl From<WrapModeSnapshot> for WrapMode {
    fn from(mode: WrapModeSnapshot) -> Self {
        match mode {
            WrapModeSnapshot::None => Self::None,
            WrapModeSnapshot::Soft(width) => Self::Soft { width },
            WrapModeSnapshot::Word(width) => Self::Word { width },
            WrapModeSnapshot::Indent(width) => Self::Indent { width },
        }
    }
}

mirror!(Shape <=> ShapeSnapshot { Charwise, Linewise });
