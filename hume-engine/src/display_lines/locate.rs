//! Cluster position <-> display line conversions. Internally self-contained past
//! the map's own private fields and its
//! `content_line_of`/`ensure_layout`/`scan`/`format_at` (all defined in the
//! parent, reachable here as a descendant of `display_lines`).

use hume_rope::cluster::{ClusterBound, ClusterRange, ClusterStart};
use hume_rope::column::{BufferLineCol, ByteCol, DisplayLineCol};
use hume_rope::line::{ContentLine, RopeyLine};

use crate::format::probe::{ByteProbe, ColProbe};
use crate::types::DisplayLine;

use super::DisplayLineMap;
use super::pos::{DisplayColTarget, DisplayLinePos};

impl<'a> DisplayLineMap<'a> {
    /// Locate `pos`: its display line, and its display column in that
    /// display line. A position on a hidden line is at column 0 of its
    /// fold's first line.
    pub fn locate(&mut self, pos: ClusterStart) -> (DisplayLinePos, DisplayLineCol) {
        self.debug_assert_in_text(pos);
        let (ropey_line, target_byte) =
            hume_rope::lines::char_to_line_byte(self.rope, pos.offset());
        let line = self.content_line_of(ropey_line);
        if self.hidden.is_hidden(line) {
            return (
                self.first_content_display_line(line),
                DisplayLineCol::new(0),
            );
        }
        let before = self.block(line).before;
        let (sub, display_col) = self.locate_in_line(line, target_byte, pos);
        (DisplayLinePos::new(line, before + sub), display_col)
    }

    /// A position is typed for the text it was read from; one held across
    /// an edit (an LSP completion anchor, a stale selection) must be
    /// revalidated against the current buffer before it reaches here.
    fn debug_assert_in_text(&self, pos: ClusterStart) {
        debug_assert!(
            pos.offset().index() < self.rope.len_chars(),
            "{pos:?} lies past the end of a buffer of {} chars",
            self.rope.len_chars()
        );
    }

    /// Which content display line of `line` holds `pos`, at line byte
    /// `target_byte`, and at what column.
    ///
    /// A display line holds the bytes from its first cell's up to the next
    /// display line's first cell's; the first starts at byte 0 and the last
    /// runs to the line's end. A concealed byte, which has no cell, belongs to
    /// the display line whose cells precede it (the first one when it opens
    /// the line), and sits at the column of the first cell after it there, or
    /// at that display line's end.
    ///
    /// Unwrapped, the line is one display line and its layout holds a
    /// window's cells alone, so the column is read off a scan from the line's
    /// start, which stores nothing.
    fn locate_in_line(
        &mut self,
        line: ContentLine,
        target_byte: ByteCol,
        pos: ClusterStart,
    ) -> (usize, DisplayLineCol) {
        let targets = [pos];
        let mut probe = ByteProbe::new(&targets);
        if !self.key.params.wrap.is_wrapping() {
            let end = self.scan(line, &mut probe);
            return (0, probe.finish(end)[0]);
        }
        let idx = self.ensure_layout(line);
        let format = self.format_at(idx);
        let lines = &format.display_lines;
        let graphemes = &format.graphemes;
        let first_cell = |dline: &DisplayLine| graphemes[dline.graphemes.clone()].first();

        let last_sub = lines
            .len()
            .checked_sub(1)
            .expect("a formatted line has at least one display line");
        let sub = lines[1..]
            .iter()
            .position(|next| first_cell(next).is_some_and(|g| target_byte < g.byte_range.start))
            .unwrap_or(last_sub);
        let cells = &graphemes[lines[sub].graphemes.clone()];
        for cell in cells {
            probe.feed(cell);
        }
        let end = cells.last().map_or(DisplayLineCol::new(0), |last| {
            last.display_col.advance_saturating(last.width as u32)
        });
        (sub, probe.finish(end)[0])
    }

    /// The display line `pos` sits on, without resolving its column.
    ///
    /// In `WrapMode::None` a line is exactly one content display line (see
    /// [`DisplayLineMap::block`]), so the sub-index is always 0 and the
    /// answer falls out of the block breakdown with no formatting at all:
    /// the difference between O(1) and O(offset into the line) for the
    /// callers that only want the display line.
    pub fn locate_display_line(&mut self, pos: ClusterStart) -> DisplayLinePos {
        self.debug_assert_in_text(pos);
        if self.key.params.wrap.is_wrapping() {
            // Wrapping needs the sub-index, which only formatting can
            // answer, and `block` has already formatted the line to count
            // its display lines.
            return self.locate(pos).0;
        }
        let line = self.content_line_of(hume_rope::lines::char_to_ropey_line(
            self.rope,
            pos.offset(),
        ));
        self.first_content_display_line(line)
    }

    /// `line`'s first content display line, past its `before` virtual lines,
    /// or for a hidden line its fold's first line's.
    pub fn first_content_display_line(&mut self, line: ContentLine) -> DisplayLinePos {
        let line = self.hidden.shown_at_or_before(line);
        DisplayLinePos::new(line, self.block(line).before)
    }

    /// The cluster `target_display_col` resolves to on `pos`'s display line,
    /// under `target`'s policy.
    ///
    /// A virtual display line is not buffer content, so `pos` landing on
    /// one clamps to the nearest content sub-line of the same line: the
    /// first for a `Before` display line, the last for an `After` one.
    pub fn char_at(
        &mut self,
        pos: DisplayLinePos,
        target_display_col: DisplayLineCol,
        target: DisplayColTarget,
    ) -> ClusterStart {
        let b = self.block(pos.line);
        let sub = pos
            .slot
            .saturating_sub(b.before)
            .min(b.content.saturating_sub(1));
        self.resolve_in_display_line(pos.line, sub, target_display_col, target)
    }

    /// Which cluster on content display line `sub` of `line` resolves to
    /// `target_display_col`, under `target`'s policy. Unwrapped, the answer
    /// is read off a scan from the line's start, as
    /// [`DisplayLineMap::locate_in_line`]'s is.
    fn resolve_in_display_line(
        &mut self,
        line: ContentLine,
        sub: usize,
        target_display_col: DisplayLineCol,
        target: DisplayColTarget,
    ) -> ClusterStart {
        let line_start = hume_rope::lines::line_start(self.rope, line);
        let targets = [target_display_col];
        let mut probe = ColProbe::new(&targets, target);
        if self.key.params.wrap.is_wrapping() {
            let idx = self.ensure_layout(line);
            let format = self.format_at(idx);
            let Some(dline) = format.display_lines.get(sub) else {
                return line_start;
            };
            for cell in &format.graphemes[dline.graphemes.clone()] {
                probe.feed(cell);
            }
        } else {
            self.scan(line, &mut probe);
        }
        probe.finish(line_start)[0]
    }

    /// `(indent, span)` for content display line `sub` of `idx`'s line.
    /// `indent` is the display column the display line's first cell starts
    /// at: 0 on a line's own first display line, `indent_display_cols` on
    /// a wrap continuation display line (see
    /// [`crate::types::Grapheme::display_col`]). `span` is the display
    /// line's own content width with that indent excluded, so summing
    /// `span` across every display line before `sub`, plus the
    /// indent-excluded offset within `sub`, converts a display-line-relative
    /// column into one relative to the whole buffer line.
    fn display_line_shape(&self, idx: usize, sub: usize) -> (DisplayLineCol, u32) {
        let format = self.format_at(idx);
        let Some(dline) = format.display_lines.get(sub) else {
            return (DisplayLineCol::new(0), 0);
        };
        let graphemes = &format.graphemes[dline.graphemes.clone()];
        let Some(first) = graphemes.first() else {
            return (DisplayLineCol::new(0), 0);
        };
        let last = graphemes.last().expect("non-empty checked above");
        let indent = first.display_col;
        let span = last
            .display_col
            .advance_saturating(last.width as u32)
            .cells_since(indent);
        (indent, span)
    }

    /// The display column `pos` sits at, measured from its own
    /// buffer line's start rather than from its display line's. That's the
    /// column a numeric-prefixed vertical move (`9j`/`9k`) latches, since it
    /// targets the same buffer-line column on its landing line regardless
    /// of which display line of that (possibly wrapped) line it lands on.
    ///
    /// Continuation-display-line indent is excluded (see
    /// `DisplayLineMap::display_line_shape`) and inline virtual cells
    /// (inlay hints, ghost text) are included, same as
    /// [`DisplayLineMap::locate`]. The two differ only in what they're
    /// measured from, and coincide under `WrapMode::None`, where a line is
    /// exactly one display line with no indent.
    pub fn buffer_line_col(&mut self, pos: ClusterStart) -> BufferLineCol {
        self.debug_assert_in_text(pos);
        let (ropey_line, target_byte) =
            hume_rope::lines::char_to_line_byte(self.rope, pos.offset());
        let line = self.content_line_of(ropey_line);
        let (sub, dline_display_col) = self.locate_in_line(line, target_byte, pos);
        if !self.key.params.wrap.is_wrapping() {
            // One display line, from the buffer line's own start.
            return BufferLineCol::new(dline_display_col.get());
        }
        let idx = self.ensure_layout(line);
        let (dline_indent, _) = self.display_line_shape(idx, sub);
        let preceding: u32 = (0..sub).map(|j| self.display_line_shape(idx, j).1).sum();
        BufferLineCol::new(preceding + dline_display_col.cells_since(dline_indent))
    }

    /// Inverse of [`DisplayLineMap::buffer_line_col`]: the cluster
    /// `target_line_display_col` resolves to on `line`, under `target`'s
    /// policy.
    ///
    /// A line-relative column past the line's total width clamps to its
    /// last display line, where `target`'s own clamp rule (see
    /// [`DisplayColTarget`]) applies. That's the same "stick to the last real
    /// character, land on `\n` only when the line is empty" rule bare
    /// `j`/`k` already gets from [`DisplayLineMap::char_at`].
    pub fn char_at_buffer_line_col(
        &mut self,
        line: ContentLine,
        target_line_display_col: BufferLineCol,
        target: DisplayColTarget,
    ) -> ClusterStart {
        if !self.key.params.wrap.is_wrapping() {
            // One display line, so the two columns coincide (see
            // `BufferLineCol::as_display_line_unwrapped`'s own doc).
            let col = target_line_display_col.as_display_line_unwrapped();
            return self.resolve_in_display_line(line, 0, col, target);
        }
        let content_display_lines = self.block(line).content;
        let idx = self.ensure_layout(line);
        let mut remaining = target_line_display_col.get();
        let mut sub = 0;
        let mut dline_indent = DisplayLineCol::new(0);
        for j in 0..content_display_lines {
            let (indent, span) = self.display_line_shape(idx, j);
            sub = j;
            dline_indent = indent;
            if j + 1 == content_display_lines || remaining < span {
                break;
            }
            remaining -= span;
        }
        self.resolve_in_display_line(
            line,
            sub,
            dline_indent.advance_saturating(remaining),
            target,
        )
    }

    /// The clusters one content display line covers. `None` when `pos` is
    /// not a content display line.
    ///
    /// Lets a caller scope a line-oriented search (nearest word) to the
    /// head's own display line instead of the whole buffer line.
    pub fn content_display_line_clusters(&mut self, pos: DisplayLinePos) -> Option<ClusterRange> {
        let b = self.block(pos.line);
        let sub = pos.slot.checked_sub(b.before)?;
        if sub >= b.content {
            return None;
        }
        let line_end =
            hume_rope::lines::ropey_line_start(self.rope, RopeyLine::from(pos.line).advance(1));
        if !self.key.params.wrap.is_wrapping() {
            // One display line: the whole line.
            let start = hume_rope::lines::line_start(self.rope, pos.line);
            return ClusterRange::between(self.rope.slice(..), start, line_end);
        }
        let idx = self.ensure_layout(pos.line);

        let format = self.format_at(idx);
        let lines = &format.display_lines;
        let graphemes = &format.graphemes;
        let first_of = |dline: &DisplayLine| {
            graphemes[dline.graphemes.clone()]
                .iter()
                .filter_map(|g| g.pos)
                .min()
        };

        let start = first_of(lines.get(sub)?)?;
        let end = lines
            .get(sub + 1)
            .and_then(first_of)
            .map(ClusterBound::from)
            .unwrap_or(line_end);
        ClusterRange::between(self.rope.slice(..), start, end)
    }
}
