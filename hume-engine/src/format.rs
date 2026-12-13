use std::ops::{ControlFlow, Range};

use hume_rope::column::{ByteCol, DisplayLineCol};
use hume_rope::lines::LineWalk;
use hume_rope::offset::ExclusiveRange;
use ropey::Rope;

use crate::display_lines::line_store::FormatParams;
use crate::pane::{ResolvedWrap, WhitespaceRender};
use crate::providers::{Conceal, ConcealSpan, InlineInsert, ProviderId, conceal_ranges_overlap};
use crate::types::{CellContent, DisplayLine, DisplayLineKind, Grapheme, ScopeId};

mod cells;
pub(crate) mod probe;
mod scratch;
mod virtual_cells;
mod virtual_lines;

pub use scratch::{LineFormat, VirtualFormat};
pub(crate) use virtual_cells::{VirtualRun, push_arena_text, push_virtual_cells};
pub(crate) use virtual_lines::format_virtual_lines;

use cells::cell_content;
use probe::{ScanSink, Window};

// Buffer line formatting

/// Format one buffer line, appending zero or more `DisplayLine`s.
///
/// `h_window` clips the cells kept to a horizontal column range, under
/// `WrapMode::None` only, where a single line can be arbitrarily long (a 1MB
/// minified-JS line is a real case). The scan stops once it passes
/// `h_window.end`; clusters left of `h_window.start` are stepped over for
/// their columns and leave no cell. Pass `None` for wrapping modes, which lay
/// the whole line out.
///
/// `conceals` is sorted by `(bytes().start, bytes().end)` with no two
/// overlapping under [`conceal_ranges_overlap`]. A cluster whose start byte
/// lies in a hidden run emits nothing and takes no width; the run's text,
/// if any, is drawn in its place as one unit at its first hidden cluster.
/// The runs drawn before one cluster come in a fixed order: inline inserts,
/// then an `Inserted` conceal, then a replacement. An inline insert strictly
/// inside a hidden run is dropped: the cluster it would precede has no cell.
pub fn format_buffer_line(
    rope: &Rope,
    line_idx: hume_rope::line::RopeyLine,
    params: &FormatParams,
    h_window: Option<Range<DisplayLineCol>>,
    inline_inserts: &[InlineInsert],
    conceals: &[Conceal],
    out: &mut LineFormat,
) {
    let mut window = Window(h_window.as_ref());
    scan_line(
        rope,
        line_idx,
        params,
        inline_inserts,
        conceals,
        &mut window,
        out,
    );
}

/// Scan one buffer line from its start, laying its cells out into `out` and
/// handing them to `sink`, which decides which are kept, how much of the
/// line is scanned, and what is read off the cells on the way. Returns the
/// display column the scan ended at.
///
/// The one implementation of a line's column arithmetic: a layout
/// ([`format_buffer_line`]) and a position query (a [`probe`]) differ only
/// in their sink, so they cannot disagree on where a cluster lands.
// Each argument is a separate input to the line's layout, none derived from another.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scan_line<S: ScanSink>(
    rope: &Rope,
    line_idx: hume_rope::line::RopeyLine,
    params: &FormatParams,
    inline_inserts: &[InlineInsert],
    conceals: &[Conceal],
    sink: &mut S,
    out: &mut LineFormat,
) -> DisplayLineCol {
    let &FormatParams {
        wrap,
        tab_width,
        ref whitespace,
    } = params;
    debug_assert!(
        conceals.windows(2).all(|w| {
            w[0].format_order() <= w[1].format_order()
                && !conceal_ranges_overlap(w[0].bytes(), w[1].bytes())
        }),
        "conceals must be sorted by range and must not overlap"
    );
    let mut walk = LineWalk::new(rope, line_idx);
    let break_pos = walk.break_pos();
    let had_newline = break_pos.is_some();
    // Both the EOL sentinel and the newline indicator sit at the line's own
    // end byte: an empty span, since neither is real line content.
    let eol_bytes = ExclusiveRange::new(walk.content_bytes(), walk.content_bytes());

    // Byte offset where trailing whitespace begins. A ws grapheme is
    // "trailing" iff its byte offset is at/after this point, which excludes
    // leading and interior whitespace in one check. On an all-whitespace line
    // it is 0, so every ws char counts as trailing. Only a `Trailing`
    // indicator reads it.
    let trailing_ws_start = [whitespace.space, whitespace.tab]
        .contains(&WhitespaceRender::Trailing)
        .then(|| hume_rope::lines::trailing_whitespace_start(rope, line_idx));
    let indent_depth = hume_rope::lines::indent_depth(rope, line_idx, tab_width);

    // ── Display line / column state ─────────────────────────────────────
    // Short aliases into the output buffers for the rest of the function.
    let lines_out = &mut out.display_lines;
    let graphemes_out = &mut out.graphemes;
    let texts_out = &mut out.texts;

    // Where the line's text starts in the arena, for a sink keeping a cell
    // of every cluster: one copy of the line costs less than a push per
    // cell.
    let line_text = sink.keeps_every_cell().then(|| {
        let start = texts_out.len();
        let line = rope.line(line_idx.index());
        texts_out.reserve(line.len_bytes());
        for chunk in line.chunks() {
            texts_out.push_str(chunk);
        }
        start
    });

    let mut insert_idx = 0usize;
    let mut conceal_idx = 0usize;
    // End of the hidden run the scan is inside: a cluster starting before
    // it is hidden.
    let mut hidden_until = ByteCol::new(0);
    let emitter = RunEmitter { tab_width };
    let mut state = WrapState::start(
        WrapOwner::Buffer(line_idx),
        wrap,
        || indent_depth,
        tab_width,
        lines_out,
        graphemes_out.len(),
    );

    // Set when the scan stopped before the line's end, the sink having all
    // it needs. Everything past that point (the EOL sentinel, trailing
    // inserts, the newline indicator) sits at or beyond the true end of
    // line, so it is skipped rather than emitted at a column the truncated
    // scan never reached.
    let mut clipped = false;

    'lines: while let Some(pos) = walk.pos() {
        let at = walk.byte();
        // ── Inject inline inserts before this byte offset ─────────────────
        while insert_idx < inline_inserts.len() && inline_inserts[insert_idx].byte_offset <= at {
            let ins = &inline_inserts[insert_idx];
            insert_idx += 1;
            if strictly_hidden(conceals, ins.byte_offset) {
                continue;
            }
            let run = VirtualRun {
                text: &ins.text,
                bytes: ExclusiveRange::new(at, at),
                pos: Some(pos),
                indent_depth,
            };
            if emitter
                .emit(
                    &run,
                    Some(ins.scope),
                    &mut state,
                    sink,
                    lines_out,
                    graphemes_out,
                    texts_out,
                )
                .is_break()
            {
                clipped = true;
                break 'lines;
            }
        }

        while let Some(conceal) = conceals.get(conceal_idx)
            && conceal.bytes().start <= at
        {
            conceal_idx += 1;
            let (bytes, text) = match &conceal.span {
                ConcealSpan::Inserted { text, .. } => (ExclusiveRange::new(at, at), Some(text)),
                ConcealSpan::Hidden { bytes, text } => {
                    // A run no cluster starts in hides nothing.
                    if at >= bytes.end {
                        continue;
                    }
                    hidden_until = bytes.end;
                    (*bytes, text.as_ref())
                }
            };
            let Some(text) = text else {
                continue;
            };
            let run = VirtualRun {
                text: &text.text,
                bytes,
                pos: Some(pos),
                indent_depth,
            };
            if emitter
                .emit(
                    &run,
                    text.scope,
                    &mut state,
                    sink,
                    lines_out,
                    graphemes_out,
                    texts_out,
                )
                .is_break()
            {
                clipped = true;
                break 'lines;
            }
        }

        sink.cells(graphemes_out, texts_out);
        if sink.done(state.current_display_col) {
            clipped = true;
            break 'lines;
        }

        if at < hidden_until {
            walk.seek_past(hidden_until);
            continue;
        }

        // ── Step over plain clusters the sink keeps no cell of ────────────
        // Up to the next insert or conceal, which the top of the loop draws
        // before the cluster at its byte.
        let next_decoration = [
            inline_inserts.get(insert_idx).map(|ins| ins.byte_offset),
            conceals.get(conceal_idx).map(|c| c.bytes().start),
        ]
        .into_iter()
        .flatten()
        .min();
        let limit = sink
            .plain_limit(pos, state.current_display_col)
            .min(next_decoration.map_or(usize::MAX, |next| next.index() - at.index()));
        if limit > 0
            && let Some(run) = walk.skip_plain(limit)
        {
            sink.plain(&run, state.current_display_col);
            state.current_display_col = state
                .current_display_col
                .advance_saturating(run.count as u32);
            continue;
        }

        let cluster = walk.next().expect("a walk with a position has a cluster");
        let grapheme_str = &*cluster.text;

        // ── Skip newlines (the walk stops before the line's own; this guards edge cases) ──
        if grapheme_str == "\n" {
            continue;
        }
        // NOTE: newline indicator is emitted after the main loop, below.

        let is_ws = is_whitespace_grapheme(grapheme_str);
        let is_trailing = trailing_ws_start.is_some_and(|start| at >= start);

        // ── Compute display width ─────────────────────────────────────────
        let class = hume_rope::width::classify(
            grapheme_str,
            state.current_display_col.get() as usize,
            tab_width,
        );
        let width = class.width() as u8;

        // ── Wrap if necessary ─────────────────────────────────────────────
        state.maybe_wrap(width, indent_depth, lines_out, graphemes_out);

        // A tab deferred whole to a continuation display line expands from its new
        // (post-wrap) column, not the one it was classified at: tab width is
        // column-dependent, unlike every other grapheme's.
        let width = if grapheme_str == "\t" {
            hume_rope::width::grapheme_width(
                "\t",
                state.current_display_col.get() as usize,
                tab_width,
            ) as u8
        } else {
            width
        };

        // ── Emit grapheme ─────────────────────────────────────────────────
        // Read after `maybe_wrap`, which rewrites `current_display_col` when it moves
        // this grapheme to a continuation display line.
        let start_display_col = state.current_display_col;
        let byte_range = cluster.bytes;
        let kept = sink.keeps(start_display_col, width as u32);
        if kept {
            graphemes_out.push(Grapheme {
                byte_range,
                pos: Some(cluster.start),
                display_col: start_display_col,
                width,
                content: cell_content(
                    grapheme_str,
                    &class,
                    whitespace,
                    is_trailing,
                    line_text.map(|start| (start + at.index()) as u32),
                    texts_out,
                ),
                indent_depth,
                scope: None,
            });
        }
        state.current_display_col = state.current_display_col.advance_saturating(width as u32);

        // For CJK (width == 2): emit a WidthContinuation placeholder so the
        // render stage knows not to write anything to the second cell.
        if width == 2 && kept {
            // Both cells of a double-wide char always stay on the same display line.
            // Backing up the primary to avoid overflow is not yet implemented.
            graphemes_out.push(Grapheme {
                byte_range,
                // Same cluster as the primary cell; not a distinct buffer position.
                pos: Some(cluster.start),
                display_col: state.current_display_col,
                width: 0, // zero: does not consume columns
                content: CellContent::WidthContinuation,
                indent_depth,
                scope: None,
            });
        }

        // ── Track word-break position ─────────────────────────────────────
        // Recorded after the emit above (the grapheme and, for a two-column
        // cluster, its `WidthContinuation`) so `graphemes_out.len()` already
        // points one past every cell this whitespace grapheme occupies. A
        // tab landing on a 2-column stop pushes both its own cell and a
        // continuation cell; recording the boundary before either was pushed
        // (as a bare `+ 1`) assumed one cell per whitespace grapheme and left
        // a split at this boundary stranding the continuation as the next
        // display line's first cell while the tab itself stayed on the
        // previous display line.
        state.note_ws(is_ws, graphemes_out.len());

        // Handed over only here, the cluster's cell whole and after any
        // inline inserts that precede it: a sink reading the cells one
        // cluster at a time never sees a run of `Virtual` cells without the
        // real grapheme they decorate.
        sink.cells(graphemes_out, texts_out);
    }

    // ── End-of-line sentinel, trailing inserts, newline indicator ──────────
    // Skipped entirely when the scan stopped early (`clipped`): all three
    // sit at or past the true end of line.
    if !clipped {
        // An `Inserted` conceal past the last cluster start (at the line's
        // `\n`, or anywhere on an empty line) draws before the sentinel. A
        // `Hidden` left here has no cluster start inside it, so it hides
        // nothing.
        for conceal in &conceals[conceal_idx..] {
            if let ConcealSpan::Inserted { text, .. } = &conceal.span {
                let run = VirtualRun {
                    text: &text.text,
                    bytes: eol_bytes,
                    pos: break_pos,
                    indent_depth,
                };
                if emitter
                    .emit(
                        &run,
                        text.scope,
                        &mut state,
                        sink,
                        lines_out,
                        graphemes_out,
                        texts_out,
                    )
                    .is_break()
                {
                    break;
                }
            }
        }

        // Emit an Empty grapheme at the trailing `\n` whenever the line has
        // one. This gives the cursor/selection-head a cell to land on when
        // positioned on the newline character (e.g. after `x` selects the
        // whole line). Without this, the style stage finds no grapheme at the
        // `\n` position and leaves the cursor invisible in block-cursor modes.
        //
        // For truly empty lines (just "\n") this is the only grapheme (display_col 0).
        // For non-empty lines it sits one column past the last visible character.
        if had_newline {
            // A display line that fits exactly `wrap_width` columns of real
            // content has no column left for the sentinel itself. Wrap it
            // onto a fresh continuation display line (its own `maybe_wrap`
            // call, same as any other cell) rather than letting it land one
            // column past the pane's own right edge, where the cursor it
            // stands in for would render invisible or bleed into the divider
            // seam.
            state.maybe_wrap(1, indent_depth, lines_out, graphemes_out);
            graphemes_out.push(Grapheme {
                byte_range: eol_bytes,
                pos: break_pos,
                display_col: state.current_display_col,
                width: 1,
                content: CellContent::Empty,
                indent_depth: 0,
                scope: None,
            });
        }

        // ── Emit any trailing inline inserts ────────────────────────────────
        for ins in inline_inserts[insert_idx..]
            .iter()
            .filter(|ins| !strictly_hidden(conceals, ins.byte_offset))
        {
            push_virtual_cells(
                texts_out,
                graphemes_out,
                &VirtualRun {
                    text: &ins.text,
                    bytes: eol_bytes,
                    pos: break_pos,
                    indent_depth,
                },
                tab_width,
                &mut state.current_display_col,
                |_| Some(ins.scope),
            );
        }

        // ── Newline indicator ───────────────────────────────────────────────
        // Emitted at the end of the line (after all content and trailing inserts)
        // on the last wrap display line. A newline is inherently always at end-of-line,
        // so there's no "trailing vs interior" distinction here, just on/off.
        if had_newline && whitespace.newline {
            let (start, len) = push_arena_text(texts_out, whitespace.newline_char);
            graphemes_out.push(Grapheme {
                byte_range: eol_bytes,
                // Same cluster as the EOL sentinel (the `\n`). Style-stage
                // lookups resolve to the first non-`Virtual` grapheme at a
                // given cluster, which is the EOL sentinel pushed earlier in
                // this function.
                // The indicator itself is never the cursor-cell match.
                pos: break_pos,
                display_col: state.current_display_col,
                width: 1,
                content: CellContent::Whitespace { start, len },
                indent_depth,
                scope: None,
            });
        }
    }

    // Close the last display line.
    close_display_line_at(lines_out, state.line_g_start, graphemes_out.len());
    sink.cells(graphemes_out, texts_out);
    state.current_display_col
}

/// Whether `at` lies inside one of `conceals`' hidden runs, past its start.
/// `conceals` is canonical, so their ends never decrease along the list.
fn strictly_hidden(conceals: &[Conceal], at: ByteCol) -> bool {
    let i = conceals.partition_point(|c| c.bytes().end <= at);
    conceals
        .get(i)
        .is_some_and(|c| matches!(c.span, ConcealSpan::Hidden { .. }) && c.bytes().start < at)
}

/// The per-call constants of [`scan_line`]'s cluster loop that emitting a
/// run of virtual text reads.
struct RunEmitter {
    tab_width: u8,
}

impl RunEmitter {
    /// Emit `run` before the cluster or line end the loop is at, as one
    /// unit: wrap first if it overflows, push its cells if `sink` keeps any
    /// column of it, and advance the column past it either way. Returns
    /// `Break` without emitting when `sink` already has all it needs, which
    /// ends the scan.
    // Each argument is a separate piece of the scan's state.
    #[allow(clippy::too_many_arguments)]
    fn emit<S: ScanSink>(
        &self,
        run: &VirtualRun<'_>,
        scope: Option<ScopeId>,
        state: &mut WrapState,
        sink: &S,
        lines_out: &mut Vec<DisplayLine>,
        graphemes_out: &mut Vec<Grapheme>,
        texts_out: &mut String,
    ) -> ControlFlow<()> {
        if sink.done(state.current_display_col) {
            return ControlFlow::Break(());
        }
        let width = run.width_at(state.current_display_col, self.tab_width);
        if width == 0 {
            return ControlFlow::Continue(());
        }
        // A wrap moves the column and a window reads the width, and the two
        // never meet (`DisplayLineMap::with_h_window` asserts a window is
        // `WrapMode::None`-only), so the width is measured at the column it
        // is used at.
        state.maybe_wrap(
            width.min(u32::from(u8::MAX)) as u8,
            run.indent_depth,
            lines_out,
            graphemes_out,
        );
        if sink.keeps(state.current_display_col, width) {
            push_virtual_cells(
                texts_out,
                graphemes_out,
                run,
                self.tab_width,
                &mut state.current_display_col,
                |_| scope,
            );
        } else {
            state.current_display_col = state.current_display_col.advance_saturating(width);
        }
        ControlFlow::Continue(())
    }
}

// Wrap owner

/// What a run of wrapped display lines belongs to: a buffer line or one
/// provider virtual line. Decides the kind of each display line the wrap
/// pass opens, so both go through the same [`WrapState::maybe_wrap`].
#[derive(Copy, Clone)]
enum WrapOwner {
    Buffer(hume_rope::line::RopeyLine),
    Virtual {
        provider_id: ProviderId,
        anchor_line: hume_rope::line::RopeyLine,
    },
}

impl WrapOwner {
    fn first(self) -> DisplayLineKind {
        match self {
            WrapOwner::Buffer(line_idx) => DisplayLineKind::LineStart { line_idx },
            WrapOwner::Virtual {
                provider_id,
                anchor_line,
            } => DisplayLineKind::Virtual {
                provider_id,
                anchor_line,
            },
        }
    }

    /// The kind of the `wrap_index`th continuation display line.
    fn continuation(self, wrap_index: u16) -> DisplayLineKind {
        match self {
            WrapOwner::Buffer(line_idx) => DisplayLineKind::Wrap {
                line_idx,
                wrap_index,
            },
            virtual_line => virtual_line.first(),
        }
    }
}

// Wrap state

/// Mutable state for the word-wrap / soft-wrap pass inside `format_buffer_line`
/// and `format_virtual_lines`.
///
/// Grouping these fields avoids threading them as separate `&mut`
/// parameters through `maybe_wrap`.
struct WrapState {
    /// The line whose display lines this pass is producing.
    owner: WrapOwner,
    current_display_col: DisplayLineCol,
    wrap_index: u16,
    /// Index into `graphemes_out` where the current display line began.
    line_g_start: usize,
    /// Grapheme index of the last seen whitespace boundary in the current
    /// display line (for word-wrap backtracking). `== line_g_start` means
    /// none has been seen yet, since a split resets both to the same value
    /// in the same `maybe_wrap` call.
    last_ws_g_idx: usize,
    /// Wrap column, or `None` when wrapping is off. `WrapMode`'s width is
    /// terminal-bounded (`u16`); widened because `current_display_col` tracks
    /// a document column that can exceed one.
    wrap_width: Option<u32>,
    /// Column continuation display lines start at: the line's indent under
    /// `Indent`, 0 under every other mode.
    continuation_col: DisplayLineCol,
    /// Whether to backtrack to the last whitespace boundary on overflow.
    /// True for `Word`/`Indent`; false for `Soft`, which always splits at the
    /// exact wrap column even mid-word.
    word_break: bool,
    /// No non-whitespace grapheme seen yet; leading whitespace is never a
    /// word-break boundary.
    in_leading_ws: bool,
}

impl WrapState {
    /// State for a line starting at `graphemes_len`, with its first display
    /// line already pushed onto `lines_out` (closed later). `indent_depth` yields
    /// the indent of the text being wrapped, which `Indent` mode continues at;
    /// it runs only under that mode.
    fn start(
        owner: WrapOwner,
        wrap: ResolvedWrap,
        indent_depth: impl FnOnce() -> u8,
        tab_width: u8,
        lines_out: &mut Vec<DisplayLine>,
        graphemes_len: usize,
    ) -> Self {
        lines_out.push(DisplayLine {
            kind: owner.first(),
            graphemes: graphemes_len..0,
        });
        Self {
            owner,
            current_display_col: DisplayLineCol::new(0),
            wrap_index: 0,
            line_g_start: graphemes_len,
            last_ws_g_idx: graphemes_len,
            wrap_width: wrap.wrap_width().map(u32::from),
            continuation_col: if wrap.indents_continuations() {
                DisplayLineCol::new(hume_rope::width::indent_stop(
                    indent_depth() as u32,
                    tab_width,
                ))
            } else {
                DisplayLineCol::new(0)
            },
            word_break: wrap.breaks_at_word(),
            in_leading_ws: true,
        }
    }

    /// Record a grapheme just emitted. `graphemes_len` is the output length
    /// after it, including a trailing `WidthContinuation` cell: a split at
    /// this boundary must not strand that cell on the next display line.
    fn note_ws(&mut self, is_ws: bool, graphemes_len: usize) {
        self.in_leading_ws &= is_ws;
        if is_ws && !self.in_leading_ws {
            self.last_ws_g_idx = graphemes_len;
        }
    }

    /// If adding `width` columns to `current_display_col` would overflow the wrap width,
    /// close the current display line and start a new one. Implements
    /// word-wrap backtracking: when `word_break` is set and a whitespace
    /// boundary has been seen in the current display line, the display line
    /// splits there; otherwise it splits at the current grapheme (soft
    /// break, may split a word).
    fn maybe_wrap(
        &mut self,
        width: u8,
        indent_depth: u8,
        lines_out: &mut Vec<DisplayLine>,
        graphemes_out: &mut [Grapheme],
    ) {
        let Some(wrap_width) = self.wrap_width else {
            return;
        };
        if self
            .current_display_col
            .advance_saturating(width as u32)
            .get()
            <= wrap_width
        {
            return;
        }
        if self.current_display_col == DisplayLineCol::new(0) {
            // Single grapheme wider than the viewport: emit it anyway to avoid
            // an infinite loop. (This can happen with very wide tab stops.)
            return;
        }

        // Determine split point: backtrack to last whitespace only when word
        // breaking is enabled (Word/Indent); Soft always splits at the current
        // grapheme, mid-word if necessary.
        let split_at = if self.word_break && self.last_ws_g_idx > self.line_g_start {
            self.last_ws_g_idx
        } else {
            graphemes_out.len() // soft break: split here
        };

        // Close current display line at split_at.
        close_display_line_at(lines_out, self.line_g_start, split_at);

        // Start new display line.
        self.wrap_index += 1;
        self.line_g_start = split_at;

        // Recalculate `current_display_col` for graphemes in [split_at..] on the new display line.
        let mut new_display_col = self.continuation_col;
        for g in &mut graphemes_out[split_at..] {
            g.display_col = new_display_col;
            g.indent_depth = indent_depth;
            new_display_col = new_display_col.advance_saturating(g.width as u32);
        }
        self.current_display_col = new_display_col;
        self.last_ws_g_idx = split_at;

        lines_out.push(DisplayLine {
            kind: self.owner.continuation(self.wrap_index),
            graphemes: self.line_g_start..0, // closed later
        });
    }
}

// Display line closing helpers

/// Close the last display line in `lines_out`, spanning `[line_g_start, split_at)`.
/// `split_at` is either a mid-line wrap boundary or, for the final display
/// line on a line, `graphemes_out.len()` (every grapheme emitted for the line so far).
fn close_display_line_at(lines_out: &mut [DisplayLine], line_g_start: usize, split_at: usize) {
    if let Some(dline) = lines_out.last_mut() {
        dline.graphemes = line_g_start..split_at;
    }
}

#[inline]
fn is_whitespace_grapheme(s: &str) -> bool {
    s == " " || s == "\t"
}

#[cfg(test)]
mod tests;
