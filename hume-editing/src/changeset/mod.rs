use std::borrow::Cow;

use hume_rope::line::ContentLine;
use hume_rope::offset::{CharOffset, ExclusiveRange};

use ropey::Rope;

use crate::error::ApplyError;
use crate::text::{BufferText, TextVersion};

/// A single atomic edit operation within a changeset.
///
/// A changeset decomposes any text transformation into three OT primitives,
/// applied sequentially against the old document:
/// - `Retain` advances through both old and new documents (1:1 mapping)
/// - `Delete` consumes from the old document only (chars vanish)
/// - `Insert` produces into the new document only (chars appear)
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Operation {
    /// Skip `n` chars unchanged. Advances both old and new cursors by `n`.
    Retain(usize),
    /// Remove `n` chars from the old document. Advances old cursor by `n`,
    /// new cursor stays put.
    Delete(usize),
    /// Insert `text` into the new document. Advances new cursor by
    /// `text.chars().count()`, old cursor stays put.
    Insert(String),
}

/// Sticky-side preference when mapping a position through an insertion.
///
/// When an old position coincides with an insertion point, `Before` keeps it
/// before the new text and `After` moves it past. Inserting `"XY"` at offset 3
/// maps 3 to 3 (`Before`) or 5 (`After`).
///
/// Mostly used to re-anchor positions the edit did not produce (bookmarks,
/// LSP ranges) via [`PosMapCursor`]. `>`/`<` (`hume-ops/src/edit/indent.rs`)
/// also relies on it, ordering each line's `Insert` before its `Delete` so a
/// selection endpoint at the line start resolves by `Assoc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    /// Stay before inserted text ("sticky left").
    /// Use this for anchors and positions that should remain pinned to the
    /// character that was at this offset before the edit.
    Before,
    /// Move past inserted text ("sticky right").
    /// Use this for cursors that should advance past text inserted at their
    /// position (e.g. when replaying where the user's cursor ended up).
    After,
}

/// A complete description of a document transformation.
///
/// Maps an old document of `len_before` chars to a new document of `len_after`
/// chars via a sequence of `Retain`/`Delete`/`Insert` operations. The
/// operations must exactly consume `len_before` old-document chars (via
/// `Retain` + `Delete`) and produce exactly `len_after` new-document chars
/// (via `Retain` + `Insert`).
///
/// # Normalization
///
/// Operations are always normalized: adjacent ops of the same variant are
/// merged (e.g. `Retain(3), Retain(5)` becomes `Retain(8)`), and zero-length
/// ops are omitted. This makes equality comparison meaningful and keeps
/// `compose` simple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeSet {
    ops: Vec<Operation>,
    len_before: usize,
    len_after: usize,
}

/// One region [`ChangeSet::edited_regions`] touched: the old-doc span it
/// replaced, and the text it replaced that span with (empty for a region
/// that only deleted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditedRegion<'a> {
    pub old: ExclusiveRange<CharOffset>,
    pub inserted: Cow<'a, str>,
}

/// Appends `s` to `cow` in place: `edited_regions`' own accumulator for a
/// region touched by more than one `Insert` op. Stays `Cow::Borrowed` (no
/// allocation) for the first piece; converts to owned only once a second
/// piece needs concatenating.
fn push_str<'a>(cow: &mut Cow<'a, str>, s: &'a str) {
    if cow.is_empty() {
        *cow = Cow::Borrowed(s);
    } else {
        cow.to_mut().push_str(s);
    }
}

// ── push_merge helper ────────────────────────────────────────────────────────

/// Push an operation onto `ops`, merging with the last element if they are
/// the same variant. Zero-length ops are silently dropped.
///
/// This is the single normalization point. Every path that constructs a `Vec<Operation>` goes
/// through here to guarantee the merged/no-zeros invariant.
pub(super) fn push_merge(ops: &mut Vec<Operation>, op: Operation) {
    match op {
        Operation::Retain(0) | Operation::Delete(0) => return,
        Operation::Insert(ref s) if s.is_empty() => return,
        _ => {}
    }

    match (ops.last_mut(), &op) {
        (Some(Operation::Retain(existing)), Operation::Retain(n)) => {
            *existing += n;
        }
        (Some(Operation::Delete(existing)), Operation::Delete(n)) => {
            *existing += n;
        }
        (Some(Operation::Insert(existing)), Operation::Insert(s)) => {
            existing.push_str(s);
        }
        _ => {
            ops.push(op);
        }
    }
}

// ── ChangeSet impl ───────────────────────────────────────────────────────────

impl ChangeSet {
    /// Builds the identity changeset for a document of `len` chars: retains
    /// everything, changes nothing. Starting point for callers that accumulate
    /// edits via repeated [`compose`](Self::compose) calls (e.g. a session
    /// tracking every edit since some earlier snapshot) and need a neutral
    /// element to compose the first observed edit onto.
    pub fn identity(len: usize) -> ChangeSet {
        let mut ops = Vec::new();
        push_merge(&mut ops, Operation::Retain(len));
        ChangeSet {
            ops,
            len_before: len,
            len_after: len,
        }
    }

    /// `ops`, applying to a text of `len_before` chars, as a changeset.
    /// `None` unless they are normalized, consume `len_before` chars and no
    /// more, and insert no `\r`.
    pub(crate) fn from_ops(ops: Vec<Operation>, len_before: usize) -> Option<ChangeSet> {
        let (mut consumed, mut len_after) = (0usize, 0usize);
        let mut previous = None;
        for op in &ops {
            let kind = std::mem::discriminant(op);
            if previous == Some(kind) {
                return None;
            }
            previous = Some(kind);
            match op {
                Operation::Retain(n) if *n > 0 => {
                    consumed = consumed.checked_add(*n)?;
                    len_after = len_after.checked_add(*n)?;
                }
                Operation::Delete(n) if *n > 0 => consumed = consumed.checked_add(*n)?,
                Operation::Insert(s) if !s.is_empty() && !s.contains('\r') => {
                    len_after = len_after.checked_add(s.chars().count())?;
                }
                _ => return None,
            }
        }
        (consumed == len_before).then_some(ChangeSet {
            ops,
            len_before,
            len_after,
        })
    }

    /// Returns `true` if this changeset is the identity transform: all
    /// operations are `Retain` and the document is unchanged.
    pub fn is_identity(&self) -> bool {
        self.ops.iter().all(|op| matches!(op, Operation::Retain(_)))
    }

    /// The ordered list of operations in this changeset.
    pub fn ops(&self) -> &[Operation] {
        &self.ops
    }

    /// Char length of the document this changeset expects to be applied to.
    pub fn len_before(&self) -> usize {
        self.len_before
    }

    /// Char length of the document this changeset produces.
    pub(crate) fn len_after(&self) -> usize {
        self.len_after
    }

    /// Apply this changeset to `text`, producing a new buffer.
    ///
    /// Clones the buffer's rope and mutates the clone via `Rope::remove`/
    /// `Rope::insert` (each O(log n)); retains are free. Total cost O(k log n)
    /// for k non-retain operations, vs. O(n) for flattening to a `String`
    /// and rebuilding.
    ///
    /// Positions are in **old-document space**; a running `delta` translates
    /// them to the mutated rope's current coordinates, the pattern used
    /// throughout HUME's multi-selection editing.
    ///
    /// Assembling a `Transaction` from outside the editor's named commands?
    /// Use [`crate::transaction::Transaction::apply`] instead; it also
    /// validates the bundled selection against the post-edit buffer.
    ///
    /// # Errors
    ///
    /// - [`ApplyError::LengthMismatch`] if `text.len_chars() != self.len_before`.
    /// - [`ApplyError::TrailingNewlineMissing`] if the result rope doesn't end
    ///   with `\n` (the changeset deleted the structural trailing newline).
    ///
    /// On error the original `text` is untouched, and the caller still owns it.
    pub fn apply(&self, text: &BufferText) -> Result<BufferText, ApplyError> {
        Ok(match self.applied_rope(text)? {
            Some(rope) => text.successor(rope),
            None => text.clone(),
        })
    }

    /// [`Self::apply`], the result tagged `version`: a version whose content
    /// this changeset reproduces, as undo's does. A changeset that changes
    /// nothing relabels `text` without moving its generation.
    ///
    /// # Errors
    /// As [`Self::apply`].
    pub(crate) fn apply_as(
        &self,
        text: &BufferText,
        version: TextVersion,
    ) -> Result<BufferText, ApplyError> {
        Ok(match self.applied_rope(text)? {
            Some(rope) => text.restored(rope, version),
            None => text.relabeled(version),
        })
    }

    /// The rope this changeset makes of `text`'s, `None` for a changeset
    /// that changes nothing.
    fn applied_rope(&self, text: &BufferText) -> Result<Option<Rope>, ApplyError> {
        if text.len_chars() != self.len_before {
            return Err(ApplyError::LengthMismatch {
                buf_len: text.len_chars(),
                expected: self.len_before,
            });
        }
        if self.is_identity() {
            return Ok(None);
        }

        // Clone the rope (O(1), since ropey uses Arc-based tree nodes). We mutate
        // the clone so that `text` remains valid on the error path.
        let mut rope = text.rope().clone();

        // `delta` tracks the net char-count shift from all mutations so far.
        // Changeset positions are in old-doc space; `old_pos + delta` gives
        // the corresponding position in the mutated rope.
        let mut delta: isize = 0;
        let mut old_pos: usize = 0;

        for op in &self.ops {
            match op {
                Operation::Retain(n) => {
                    // Nothing to do: these chars are already in the rope.
                    old_pos += n;
                }
                Operation::Delete(n) => {
                    // `checked_add_signed` fails loudly in both debug and release
                    // if delta somehow drives old_pos below zero.
                    let start = old_pos
                        .checked_add_signed(delta)
                        .expect("changeset apply: rope position underflow");
                    rope.remove(start..start + n);
                    old_pos += n;
                    delta -= *n as isize;
                }
                Operation::Insert(s) => {
                    let pos = old_pos
                        .checked_add_signed(delta)
                        .expect("changeset apply: rope position underflow");
                    // Ropey tracks its own char count in O(1), so the insert's
                    // char length is read off the rope rather than by scanning
                    // `s` a second time.
                    let before = rope.len_chars();
                    rope.insert(pos, s);
                    delta += (rope.len_chars() - before) as isize;
                }
            }
        }

        if !crate::text::is_valid_buffer_rope(&rope) {
            return Err(ApplyError::TrailingNewlineMissing);
        }
        Ok(Some(rope))
    }

    // ── map_positions / map_ranges ──────────────────────────────────────────

    // ── edited_old_ranges / edited_regions ────────────────────────────────────

    /// Old-doc `(start, end)` spans touched by this changeset's edits, sorted
    /// ascending and merged where adjacent/overlapping.
    ///
    /// `Delete(n)` contributes `[old, old+n)`; `Insert` contributes the point
    /// range `[old, old)`: it touches only the exact offset it lands at,
    /// since it doesn't consume any old-doc chars. A point can merge into a
    /// preceding range when it sits exactly at that range's end (e.g. an
    /// Insert immediately following a Delete at the same position).
    ///
    /// One O(ops) walk lets a caller check every selection's line against
    /// these ranges with a single forward-only cursor, instead of re-walking
    /// `self.ops` per selection.
    pub(crate) fn edited_old_ranges(&self) -> Vec<ExclusiveRange<CharOffset>> {
        self.edited_regions().into_iter().map(|r| r.old).collect()
    }

    /// Like `edited_old_ranges`, but also carries
    /// the text each region's edit inserted: the old-doc span plus its
    /// replacement, in one walk. `inserted` is `Cow::Borrowed` in the common
    /// case (a region touched by at most one `Insert` op); a region merging
    /// more than one (an `Insert` sitting between two other touching
    /// ops, which only `compose` of several changesets can produce) copies
    /// into an owned `String` to concatenate them in order.
    pub fn edited_regions(&self) -> Vec<EditedRegion<'_>> {
        let mut regions: Vec<EditedRegion<'_>> = Vec::new();
        let mut old = 0usize;
        for op in &self.ops {
            match op {
                Operation::Retain(n) => old += n,
                Operation::Delete(n) => {
                    let (start, end) = (old, old + n);
                    match regions.last_mut() {
                        Some(last) if start <= last.old.end.index() => {
                            last.old.end = last.old.end.max(CharOffset::new(end));
                        }
                        _ => regions.push(EditedRegion {
                            old: ExclusiveRange::new(CharOffset::new(start), CharOffset::new(end)),
                            inserted: Cow::Borrowed(""),
                        }),
                    }
                    old += n;
                }
                Operation::Insert(s) => match regions.last_mut() {
                    Some(last) if old <= last.old.end.index() => {
                        last.old.end = last.old.end.max(CharOffset::new(old));
                        push_str(&mut last.inserted, s);
                    }
                    _ => regions.push(EditedRegion {
                        old: ExclusiveRange::new(CharOffset::new(old), CharOffset::new(old)),
                        inserted: Cow::Borrowed(s.as_str()),
                    }),
                },
            }
        }
        regions
    }

    /// Produce a changeset that undoes `self`.
    ///
    /// Applying `self` to `text` gives a new buffer; applying the inverted
    /// changeset to that new buffer gives back `text`. This is the foundation
    /// of undo.
    ///
    /// Requires the **original** buffer (`text`) because `Delete` operations
    /// need the actual deleted text to produce `Insert` operations in the
    /// inverse.
    ///
    /// # Panics
    /// Panics if `text.len_chars() != self.len_before`.
    #[must_use]
    pub fn invert(&self, text: &BufferText) -> ChangeSet {
        assert_eq!(
            text.len_chars(),
            self.len_before,
            "ChangeSet::invert: buffer length {} doesn't match len_before {}",
            text.len_chars(),
            self.len_before,
        );

        let mut inv_ops: Vec<Operation> = Vec::new();
        let mut old_pos = CharOffset::new(0);

        for op in &self.ops {
            match op {
                Operation::Retain(n) => {
                    push_merge(&mut inv_ops, Operation::Retain(*n));
                    old_pos = old_pos.shift(*n as isize);
                }
                Operation::Delete(n) => {
                    // To undo a deletion, re-insert the deleted text.
                    let new_pos = old_pos.shift(*n as isize);
                    let removed = text
                        .slice(ExclusiveRange::new(old_pos, new_pos))
                        .to_string();
                    push_merge(&mut inv_ops, Operation::Insert(removed));
                    old_pos = new_pos;
                }
                Operation::Insert(s) => {
                    // To undo an insertion, delete the same number of chars.
                    let len = s.chars().count();
                    push_merge(&mut inv_ops, Operation::Delete(len));
                    // Insert doesn't consume old chars, so old_pos stays.
                }
            }
        }

        ChangeSet {
            ops: inv_ops,
            len_before: self.len_after,
            len_after: self.len_before,
        }
    }
}

mod builder;
pub use builder::ChangeSetBuilder;

mod compose;

mod map;
pub use map::{LineMapCursor, MappedPos, PosMapCursor};

mod diff_cs;
pub use diff_cs::changeset_from_line_diff;

#[cfg(test)]
mod tests;
