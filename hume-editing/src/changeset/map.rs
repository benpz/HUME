//! Mapping positions and lines through a change.

use super::*;

/// A resumable, monotone version of `ChangeSet::map_pos` for batch queries.
///
/// Each `map()` call must receive `pos` values in non-decreasing order across
/// the cursor's lifetime. It never revisits an earlier op, so a caller
/// walking `n` sorted positions through one cursor pays O(ops + n) total
/// instead of O(ops × n) for `n` fresh `map_pos` calls. Same amortized-cursor
/// shape as `IntervalCursor` in `hume_engine::style::highlight`.
pub struct PosMapCursor<'a> {
    walk: OpWalk<'a>,
    /// The new-doc char offset matching `walk.old`.
    new: usize,
}

impl<'a> PosMapCursor<'a> {
    pub fn new(ops: &'a [Operation]) -> Self {
        Self {
            walk: OpWalk::new(ops),
            new: 0,
        }
    }

    /// Map `pos` from old-doc to new-doc space. `pos` must be `>=` every
    /// position passed to a prior call on this cursor (see struct docs).
    ///
    /// Thin shorthand over [`Self::map_anchor`] for callers that don't care
    /// whether the position's anchor character survived the edit (selections,
    /// cursors: a collapsed-to-the-deletion-point result is exactly what
    /// they want).
    pub fn map(&mut self, pos: CharOffset, assoc: Assoc) -> CharOffset {
        self.map_anchor(pos, assoc).pos
    }

    /// Map `pos` from old-doc to new-doc space, additionally reporting
    /// whether `pos` named a character a `Delete` op consumed. The mapped
    /// value is then the deletion point, a *neighbour* of the vanished
    /// anchor rather than the anchor itself. Callers that treat `pos` as
    /// naming a specific character (a decoration anchor, not a cursor) use
    /// this to tell "moved" from "its character is gone" apart.
    ///
    /// `ChangeSet::map_pos` is a one-shot convenience built on top of this:
    /// it opens a fresh cursor and delegates a single query to it.
    pub fn map_anchor(&mut self, pos: CharOffset, assoc: Assoc) -> MappedPos {
        let pos = pos.index();
        debug_assert!(
            pos >= self.walk.old,
            "PosMapCursor: queries must be non-decreasing"
        );
        let hit = self.walk.seek(&mut CharProbe {
            pos,
            new: &mut self.new,
        });
        // Bare usize: `old`/`new` are running cursors advanced by op
        // *lengths*, arithmetic `CharOffset` has no `Add`/`Sub` for.
        let (mapped, anchor_deleted) = match hit {
            Hit::Retained => (self.new + (pos - self.walk.old), false),
            Hit::Deleted => (self.new, true),
            Hit::InsertPoint(s) => {
                let deleted = self.walk.deletes_after_stop();
                match assoc {
                    Assoc::Before => (self.new, deleted),
                    Assoc::After => (self.new + s.chars().count(), deleted),
                }
            }
        };
        MappedPos {
            pos: CharOffset::new(mapped),
            anchor_deleted,
        }
    }
}

/// The op walk both cursors share: the op the previous query stopped at and
/// the old-doc char offset it starts at.
struct OpWalk<'a> {
    ops: &'a [Operation],
    idx: usize,
    old: usize,
}

impl<'a> OpWalk<'a> {
    fn new(ops: &'a [Operation]) -> Self {
        Self {
            ops,
            idx: 0,
            old: 0,
        }
    }

    /// Walks forward from wherever the previous query left off to the op
    /// holding the position `probe` asks about, handing `probe` each op it
    /// walks past. Ops fully behind a past query never matter again for a
    /// non-decreasing sequence of queries, so the walk never restarts.
    ///
    /// The position is at an `Insert` when it lies before `old + 1`: the
    /// queries are monotone, so it never lies before `old` itself.
    fn seek(&mut self, probe: &mut impl Probe) -> Hit<'a> {
        while let Some(op) = self.ops.get(self.idx) {
            match op {
                Operation::Retain(n) => {
                    if probe.lies_before(self.old + n) {
                        return Hit::Retained;
                    }
                    probe.passed(op, self.old);
                    self.old += n;
                }
                Operation::Delete(n) => {
                    if probe.lies_before(self.old + n) {
                        return Hit::Deleted;
                    }
                    probe.passed(op, self.old);
                    self.old += n;
                }
                Operation::Insert(s) => {
                    if probe.lies_before(self.old + 1) {
                        return Hit::InsertPoint(s);
                    }
                    probe.passed(op, self.old);
                }
            }
            self.idx += 1;
        }
        Hit::Retained
    }

    /// Whether the op after the one [`Self::seek`] stopped on deletes the
    /// character at the stop offset, so a query that stopped on an `Insert`
    /// there still learns that the character itself is consumed. `Insert`
    /// consumes no old chars, so the next op starts at the same offset.
    fn deletes_after_stop(&self) -> bool {
        matches!(self.ops.get(self.idx + 1), Some(Operation::Delete(_)))
    }
}

/// The position an [`OpWalk`] query asks about, in whatever unit the query
/// counts in.
trait Probe {
    /// Whether the position lies before old-doc char offset `old`.
    fn lies_before(&mut self, old: usize) -> bool;

    /// Sees each op the walk passes, with the old-doc offset it starts at.
    fn passed(&mut self, op: &Operation, old: usize);
}

/// Where an [`OpWalk`] query landed: inside a `Retain` (or past every
/// op, which maps the same way), inside a `Delete`, or at the point an
/// `Insert` adds its text.
enum Hit<'a> {
    Retained,
    Deleted,
    InsertPoint(&'a str),
}

/// A query for old-doc char offset `pos`, advancing `new` past the text
/// each op it passes leaves in the new doc.
struct CharProbe<'n> {
    pos: usize,
    new: &'n mut usize,
}

impl Probe for CharProbe<'_> {
    fn lies_before(&mut self, old: usize) -> bool {
        self.pos < old
    }

    fn passed(&mut self, op: &Operation, _: usize) {
        match op {
            Operation::Retain(n) => *self.new += n,
            Operation::Delete(_) => {}
            Operation::Insert(s) => *self.new += s.chars().count(),
        }
    }
}

/// Maps content lines of the text before a change into the text after it.
/// A line is its `\n`: it maps to the line its `\n` lands on, and to `None`
/// once a deletion consumed that `\n`. Text inserted at the `\n` goes before
/// it, joining the line's end, and the line maps to where that text starts;
/// a `Delete` that follows the insertion consumes that `\n` all the same, so
/// the line maps to `None` as if the deletion stood alone.
///
/// The answer is the line of the line's `\n` mapped through a
/// [`PosMapCursor`] with [`Assoc::Before`]: it is the same op walk, asked in
/// line units. Line `L`'s `\n` lies before offset `x` when `L` is below
/// the count of `\n`s before `x`, a count read from the rope once per op, so
/// a batch of lines costs one lookup per op walked, none per line.
pub struct LineMapCursor<'a> {
    walk: OpWalk<'a>,
    probe: LineProbe<'a>,
}

impl<'a> LineMapCursor<'a> {
    pub(crate) fn new(before: &'a BufferText, changes: &'a ChangeSet) -> Self {
        Self {
            walk: OpWalk::new(&changes.ops),
            probe: LineProbe {
                text: before,
                line: 0,
                memo: (0, 0),
                breaks_before_old: 0,
                breaks_before_new: 0,
            },
        }
    }

    /// Where `line` lands, `None` when a deletion consumed its `\n`. `line`
    /// must be `>=` every line passed to a prior call on this cursor.
    ///
    /// # Panics
    /// Panics if `line` is not a content line of the text before the change.
    pub fn map_line(&mut self, line: ContentLine) -> Option<ContentLine> {
        assert!(
            line.index() < self.probe.text.content_line_count().get(),
            "map_line: line {} is not a content line of the text before the change",
            line.index()
        );
        debug_assert!(
            line.index() >= self.probe.line,
            "map_line: lines must be non-decreasing"
        );
        self.probe.line = line.index();
        match self.walk.seek(&mut self.probe) {
            Hit::Deleted => None,
            Hit::InsertPoint(_) if self.walk.deletes_after_stop() => None,
            Hit::Retained | Hit::InsertPoint(_) => {
                let probe = &self.probe;
                Some(ContentLine::new(
                    probe.breaks_before_new + (probe.line - probe.breaks_before_old),
                ))
            }
        }
    }
}

/// A query for content line `line`'s `\n`, carrying the `\n` counts of the
/// walk so far: before the cursor's old-doc offset, and in the new text
/// the walked-past ops produced.
struct LineProbe<'a> {
    text: &'a BufferText,
    line: usize,
    /// The last `(offset, \n count before it)` read from the rope: every
    /// query that stops at an op asks about the same offset, and the op's
    /// `passed` asks about it again.
    memo: (usize, usize),
    breaks_before_old: usize,
    breaks_before_new: usize,
}

impl LineProbe<'_> {
    /// The number of `\n`s before old-doc offset `old`.
    fn breaks_before(&mut self, old: usize) -> usize {
        if self.memo.0 != old {
            let breaks = self.text.ropey_char_to_line(CharOffset::new(old)).index();
            self.memo = (old, breaks);
        }
        self.memo.1
    }
}

impl Probe for LineProbe<'_> {
    fn lies_before(&mut self, old: usize) -> bool {
        self.line < self.breaks_before(old)
    }

    fn passed(&mut self, op: &Operation, old: usize) {
        match op {
            Operation::Retain(n) => {
                let end = self.breaks_before(old + n);
                self.breaks_before_new += end - self.breaks_before_old;
                self.breaks_before_old = end;
            }
            Operation::Delete(n) => self.breaks_before_old = self.breaks_before(old + n),
            Operation::Insert(s) => {
                self.breaks_before_new += s.bytes().filter(|&b| b == b'\n').count();
            }
        }
    }
}

/// A mapped position, plus whether the character it was anchored to was
/// deleted (the position then names the deletion point, a *neighbour* of
/// the anchor, not the anchor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappedPos {
    pub pos: CharOffset,
    pub anchor_deleted: bool,
}

impl ChangeSet {
    /// Map a single char position from the old document to the new document.
    ///
    /// `assoc` controls what happens when `pos` falls exactly at an insertion
    /// point: `Before` keeps the position before the inserted text, `After`
    /// moves it past. Positions inside a deleted region collapse to the
    /// start of the deletion (the character is gone).
    ///
    /// One-shot convenience over [`PosMapCursor`]. Batch callers mapping
    /// several sorted positions (e.g. a selection set translated through an edit)
    /// should use `PosMapCursor` directly instead, so the walk isn't
    /// restarted per position. Test-only: the tests use it as a reference
    /// implementation that pins `PosMapCursor`'s per-query semantics.
    ///
    /// # Panics
    /// Panics (debug) if `pos > self.len_before`.
    #[cfg(test)]
    pub(crate) fn map_pos(&self, pos: CharOffset, assoc: Assoc) -> CharOffset {
        debug_assert!(
            pos.index() <= self.len_before,
            "map_pos: pos {pos:?} exceeds len_before {}",
            self.len_before,
        );
        PosMapCursor::new(&self.ops).map(pos, assoc)
    }

    /// Map a sorted slice of positions in place, through one [`PosMapCursor`]
    /// pass: O(ops + n) total instead of O(ops × n) for `n` fresh
    /// `ChangeSet::map_pos` calls.
    ///
    /// # Panics
    /// Panics (debug) if `positions` is not sorted ascending, or any position
    /// exceeds `self.len_before`.
    pub fn map_positions(&self, positions: &mut [CharOffset], assoc: Assoc) {
        debug_assert!(
            positions.windows(2).all(|w| w[0] <= w[1]),
            "map_positions: positions must be sorted ascending"
        );
        let mut cursor = PosMapCursor::new(&self.ops);
        for pos in positions.iter_mut() {
            debug_assert!(
                pos.index() <= self.len_before,
                "map_positions: pos {pos:?} exceeds len_before {}",
                self.len_before,
            );
            *pos = cursor.map(*pos, assoc);
        }
    }

    /// Map `(start, end)` ranges in place, sorted by `start`. Starts map with
    /// [`Assoc::After`] and ends with [`Assoc::Before`], so a range shrinks
    /// (never swallows neighbouring text) when edits land exactly at its
    /// boundaries; a range fully inside a deletion collapses to an empty
    /// range at the deletion point (caller may then drop it).
    ///
    /// Two `PosMapCursor` passes (starts, then ends) rather than one
    /// interleaved pass. Starts and ends are each individually sorted but
    /// interleaved with each other, so two O(ops + n) passes are simpler
    /// than merging a tagged list, at the same cost. Nested ranges
    /// (sorted-by-start doesn't imply sorted-by-end, e.g. two LSP
    /// diagnostics on the same span) mean the ends pass walks an index
    /// permutation sorted by end value rather than input order, so the
    /// cursor always sees non-decreasing queries; mapped ends are scattered
    /// back to their original slot before a final O(n) fixup clamps `end` to
    /// `start` where a degenerate zero-width range at an insertion boundary
    /// would otherwise invert.
    ///
    /// # Panics
    /// Panics (debug) if `ranges` is not sorted by `start`, or any input has
    /// `end < start`.
    pub fn map_ranges(&self, ranges: &mut [ExclusiveRange<CharOffset>]) {
        debug_assert!(
            ranges.windows(2).all(|w| w[0].start <= w[1].start),
            "map_ranges: ranges must be sorted by start"
        );
        debug_assert!(
            ranges.iter().all(|r| r.start <= r.end),
            "map_ranges: every range must have start <= end"
        );

        let mut starts = PosMapCursor::new(&self.ops);
        for range in ranges.iter_mut() {
            range.start = starts.map(range.start, Assoc::After);
        }

        let mut end_order: Vec<usize> = (0..ranges.len()).collect();
        end_order.sort_by_key(|&i| ranges[i].end);
        let mut ends = PosMapCursor::new(&self.ops);
        for i in end_order {
            ranges[i].end = ends.map(ranges[i].end, Assoc::Before);
        }

        for range in ranges.iter_mut() {
            range.end = range.end.max(range.start);
        }
    }
}
