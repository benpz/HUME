//! `align-selections`: align the text of each selection to the primary
//! selection's, by display column.

use hume_editing::edit::Edited;
use hume_editing::edit::Landing;
use hume_editing::selection::Facing;
use hume_editing::state::EditState;
use hume_rope::cluster::{ClusterBound, ClusterRange, ClusterStart};
use hume_rope::column::BufferLineCol;
use hume_rope::grapheme::Cluster;
use hume_rope::line::ContentLine;
use hume_rope::width::tab_advance;

use super::apply_edit;

/// Whitespace that alignment adds, removes or skips: a space or a tab.
fn is_blank(cluster: &Cluster) -> bool {
    matches!(cluster.as_char(), Some(' ' | '\t'))
}

/// A single-line selection with text, which takes part in alignment.
/// Positions and columns are those of the unedited text.
struct Slotted {
    /// The selection's index in the set.
    index: usize,
    line: ContentLine,
    /// Where the text this selection's edit cannot touch begins: the end of
    /// the previous selection, or the line start.
    floor: ClusterBound,
    /// The whitespace clusters just before `text` that may be deleted, left
    /// to right. The run they end keeps its first cluster, which is not here.
    run: Vec<ClusterRange>,
    /// The selection without the spaces and tabs at its ends.
    text: ClusterRange,
    /// The selection's end, its trailing whitespace included.
    end: ClusterBound,
    /// The column `text` starts on.
    col: BufferLineCol,
    /// Cells from the start of `text` to the cluster that aligns: its first
    /// cluster facing forward, its last facing backward.
    anchor_width: u32,
    /// Cells across `text`.
    width: u32,
}

impl Slotted {
    fn run_start(&self) -> ClusterBound {
        self.run
            .first()
            .map_or(self.text.start(), |c| c.start())
            .into()
    }
}

/// What one slotted selection's edit does.
struct Shim {
    /// The whitespace deleted before the text.
    remove: Option<ClusterRange>,
    /// The tabs inside the text that become spaces, each with its width.
    retab: Vec<(ClusterRange, usize)>,
    /// Where the padding goes: the start of the text.
    at: ClusterStart,
    pad: usize,
}

/// Align selections into slots, using the primary's line as a baseline.
///
/// A selection's text is the selection without the spaces and tabs at its
/// ends; it aligns on its first cluster going forward and on its last going
/// backward, which gives left- and right-alignment. The primary's line has
/// `N` single-line selections with text, one slot each, left to right. On
/// every other line the k-th such selection aligns to slot `k`. Extras
/// (slot >= N), multiline selections and selections of whitespace only move
/// with the edits before them.
///
/// Slots are solved left to right, `target[k] = max(baseline[k], reach[k])`.
/// `baseline[k]` is the column the primary line's k-th text aligns on.
/// `reach[k]` is the largest, over all lines, of the column the slot-`k`
/// text aligns on with its removable whitespace gone. A selection can only
/// shrink the space/tab run just before its text, down to one char, so the
/// primary line may move too.
///
/// A text moves as one block and keeps its look: when it moves by other
/// than a whole number of tab stops, each tab inside it becomes the spaces
/// it covered, so every column is reachable. Every column after slot `k-1`
/// is walked again from where that slot landed, because a tab between two
/// slots ends on a tab stop: padding before it can move what follows by a
/// whole stop, or not at all.
pub fn align_selections(state: EditState, tab_width: u8) -> Edited {
    let text = state.text();
    let view = state.view();
    let clusters = text.clusters();
    let columns = text.columns();

    // Selections are sorted, so each line's single-line selections are
    // contiguous, in slot order.
    let mut slotted: Vec<Slotted> = Vec::new();
    let mut previous_end = ClusterBound::TEXT_START;
    for sel in view.iter() {
        let covered = sel.covered();
        let floor = previous_end;
        previous_end = covered.end();
        let lines = sel.lines();
        if lines.start != lines.end {
            continue;
        }
        let line = lines.start;
        let Some(sel_text) = clusters
            .graphemes_at(covered.start().into())
            .take_while(|c| c.start() <= covered.last())
            .filter(|c| !is_blank(c))
            .map(|c| c.range())
            .reduce(ClusterRange::hull)
        else {
            continue;
        };
        let floor = floor.max(text.lines().start(line).into());
        let mut run: Vec<ClusterRange> = clusters
            .before(sel_text.start().into())
            .take_while(|c| ClusterBound::from(c.start()) >= floor && is_blank(c))
            .map(|c| c.range())
            .collect();
        run.pop();
        run.reverse();
        let col = match slotted.last() {
            Some(prev) if prev.line == line => columns.display_col_after(
                prev.text.end(),
                sel_text.start().offset(),
                prev.col.advance_saturating(prev.width),
                tab_width,
            ),
            _ => columns.display_col(line, sel_text.start().offset(), tab_width),
        };
        let aligned = match sel.facing() {
            Facing::Forward => sel_text.start(),
            Facing::Backward => sel_text.last(),
        };
        let anchor_col =
            columns.display_col_after(sel_text.start().into(), aligned.offset(), col, tab_width);
        let end_col = columns.display_col_after(
            aligned.into(),
            sel_text.end().offset(),
            anchor_col,
            tab_width,
        );
        slotted.push(Slotted {
            index: sel.index(),
            line,
            floor,
            run,
            text: sel_text,
            end: covered.end(),
            col,
            anchor_width: anchor_col.cells_since(col),
            width: end_col.cells_since(col),
        });
    }

    let mut lines: Vec<&[Slotted]> = slotted.chunk_by(|a, b| a.line == b.line).collect();

    let primary = view.primary().index();
    let Some(primary_slots) = lines.iter().find(|l| l.iter().any(|s| s.index == primary)) else {
        // The primary is multiline or only whitespace: no slot structure,
        // everything passes through.
        return Edited::unchanged(state);
    };
    let baseline: Vec<BufferLineCol> = primary_slots
        .iter()
        .map(|s| s.col.advance_saturating(s.anchor_width))
        .collect();
    for l in &mut lines {
        *l = &l[..l.len().min(baseline.len())];
    }

    // The column each line's next slot starts walking from. Slot 0's text
    // is unedited, so its floor keeps its original column.
    let mut walk_from: Vec<BufferLineCol> = lines
        .iter()
        .map(|l| columns.display_col(l[0].line, l[0].floor.offset(), tab_width))
        .collect();
    let mut shims: Vec<Option<Shim>> = (0..view.len()).map(|_| None).collect();
    let stop = u32::from(tab_width.max(1));

    for (k, &base) in baseline.iter().enumerate() {
        // The column the text starts on with its whole removable run gone.
        let low = |s: &Slotted, from: BufferLineCol| {
            columns.display_col_after(s.floor, s.run_start().offset(), from, tab_width)
        };
        let target = lines
            .iter()
            .zip(&walk_from)
            .filter_map(|(l, &from)| {
                let s = l.get(k)?;
                Some(low(s, from).advance_saturating(s.anchor_width))
            })
            .fold(base, BufferLineCol::max);

        for (l, from) in lines.iter().zip(&mut walk_from) {
            let Some(s) = l.get(k) else { continue };
            // Keep as much of the removable run as still fits before target.
            let mut start_col = low(s, *from);
            let mut kept = 0;
            for c in &s.run {
                let col = columns.display_col_after(
                    c.start().into(),
                    c.end().offset(),
                    start_col,
                    tab_width,
                );
                if col.advance_saturating(s.anchor_width) > target {
                    break;
                }
                start_col = col;
                kept += 1;
            }
            let landing = target.retreat_saturating(s.anchor_width);
            let mut retab = Vec::new();
            if landing.get() % stop != s.col.get() % stop {
                let mut bound = ClusterBound::from(s.text.start());
                let mut col = s.col;
                for tab in clusters
                    .graphemes_at(s.text.start().into())
                    .take_while(|c| c.start() <= s.text.last())
                    .filter(|c| c.as_char() == Some('\t'))
                {
                    let tab_col =
                        columns.display_col_after(bound, tab.start().offset(), col, tab_width);
                    let cells = tab_advance(tab_col.get() as usize, tab_width);
                    retab.push((tab.range(), cells));
                    bound = tab.end();
                    col = tab_col.advance_saturating(cells as u32);
                }
            }
            shims[s.index] = Some(Shim {
                remove: s.run[kept..].iter().copied().reduce(ClusterRange::hull),
                retab,
                at: s.text.start(),
                pad: landing.cells_since(start_col) as usize,
            });
            *from = columns.display_col_after(
                s.text.end(),
                s.end.offset(),
                landing.advance_saturating(s.width),
                tab_width,
            );
        }
    }

    apply_edit(state, |b, sel| {
        if let Some(shim) = &shims[sel.index()] {
            if let Some(run) = shim.remove {
                b.delete(run);
            }
            for &(tab, cells) in &shim.retab {
                b.replace(tab, &" ".repeat(cells));
            }
            if shim.pad > 0 {
                b.insert(shim.at, &" ".repeat(shim.pad));
            }
        }
        let mark = b.keep(sel.covered());
        Landing::covering(mark, sel.facing())
    })
}
