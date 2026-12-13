//! The per-line formatting buffers ([`LineFormat`], [`VirtualFormat`]) that
//! [`format_buffer_line`](super::format_buffer_line) writes.

use std::ops::Range;

use hume_rope::column::DisplayLineCol;

use crate::types::{DisplayLine, Grapheme, ScopeId};

/// One buffer line's formatted display lines.
///
/// Every index inside is line-local: `DisplayLine::graphemes` indexes
/// `graphemes` and `CellContent`'s arena `(start, len)` pairs index `texts`,
/// so one can be handed between passes without rebasing anything.
///
/// Owned by a [`crate::display_lines::line_store::PaneLineStore`], which
/// reuses its allocations across frames.
pub struct LineFormat {
    /// `DisplayLine`s produced for this buffer line.
    pub display_lines: Vec<DisplayLine>,
    /// `Grapheme`s for this line; display lines index into this.
    pub graphemes: Vec<Grapheme>,
    /// Arena backing the text of this line's cells: a `Grapheme`'s own
    /// cluster, `Virtual` (inline inserts, `Inserted` conceals),
    /// `Replacement` (a hidden run's conceal text), `Placeholder` and
    /// `Whitespace` (indicator glyphs). `TabFill` needs no arena entry: its
    /// text is always a single space.
    pub texts: String,
    /// Whether the line has been laid out into the buffers above. `false`
    /// while only its virtual display lines and block shape are known.
    pub laid_out: bool,
    /// The horizontal clip this format was cut to, if any: `DisplayLineMap`'s
    /// `h_window` when it ran. A windowed format holds the window's cells
    /// alone, so it is not one cut to another window, or to none. Kept here
    /// rather than in `ResolvedFormatKey` so a window change keeps the
    /// entry's window-independent fields (block shape, virtual display
    /// lines).
    pub h_window: Option<Range<DisplayLineCol>>,
}

/// How large each buffer may stay across a frame boundary. Past this,
/// [`LineFormat::reset_and_shrink`] reclaims it down to this size.
///
/// Ceilings, not starting sizes. They sit far above an ordinary source line
/// to catch only the pathological case (a minified-JS line megabytes wide)
/// that would otherwise pin that capacity for the pane's whole life.
const DISPLAY_LINES_CEILING: usize = 256;
const GRAPHEMES_CEILING: usize = 8192;
const TEXTS_CEILING: usize = 8192;

impl LineFormat {
    /// Empty, with nothing allocated yet.
    ///
    /// One exists per buffer line a pass walks, not per line it formats, and
    /// under `WrapMode::None` most never fill, so nothing is reserved up front.
    pub fn new() -> Self {
        Self {
            display_lines: Vec::new(),
            graphemes: Vec::new(),
            texts: String::new(),
            laid_out: false,
            h_window: None,
        }
    }

    /// Empty every buffer, retaining allocated capacity, ready to be
    /// formatted into again.
    pub fn reset(&mut self) {
        self.display_lines.clear();
        self.graphemes.clear();
        self.texts.clear();
        self.laid_out = false;
        self.h_window = None;
    }

    /// [`Self::reset`] plus reclaiming any buffer grown past its ceiling, for
    /// the frame boundary, where the next user may be a different line.
    /// `reset` alone serves a reformat of the same line, where shrinking
    /// would only force a re-grow.
    ///
    /// Resetting first matters: [`shrink_to`](Vec::shrink_to) never drops
    /// capacity below the current length.
    pub fn reset_and_shrink(&mut self) {
        self.reset();
        self.shrink_oversized();
    }

    /// Shrink any buffer that has grown past its ceiling back down to it.
    fn shrink_oversized(&mut self) {
        // `Vec` and `String` share no trait carrying `capacity`/`shrink_to`.
        macro_rules! shrink {
            ($buf:expr, $ceiling:expr) => {
                if $buf.capacity() > $ceiling {
                    $buf.shrink_to($ceiling);
                }
            };
        }
        shrink!(self.display_lines, DISPLAY_LINES_CEILING);
        shrink!(self.graphemes, GRAPHEMES_CEILING);
        shrink!(self.texts, TEXTS_CEILING);
    }

    /// Whether this format is the line's layout cut to `h_window`.
    pub fn covers(&self, h_window: Option<&Range<DisplayLineCol>>) -> bool {
        self.laid_out && self.h_window.as_ref() == h_window
    }
}

impl Default for LineFormat {
    fn default() -> Self {
        Self::new()
    }
}

/// One buffer line's laid-out virtual display lines: every display line
/// its provider virtual lines occupy, `Before`-anchored ones first.
///
/// Separate from `LineFormat` because a `Before` virtual display line
/// renders ahead of content display lines that may already be formatted and
/// cached; laying it out over them would force a reformat.
pub struct VirtualFormat {
    /// The laid-out display lines; each indexes `graphemes`.
    pub display_lines: Vec<DisplayLine>,
    /// How many of `display_lines` are `Before`-anchored: the order
    /// [`hume_core::Side`] imposes puts them first, so the `i`th `After` one
    /// is at index `before + i`.
    pub before: usize,
    /// Each display line's own background scope, parallel to `display_lines`:
    /// every display line a virtual line wraps into carries that virtual
    /// line's `base_scope`.
    pub base_scopes: Vec<Option<ScopeId>>,
    /// Graphemes for `display_lines`.
    pub graphemes: Vec<Grapheme>,
    /// Arena backing these display lines' `CellContent::Virtual` text ranges
    /// (the providers' `VirtualLine::text`).
    pub texts: String,
}

impl VirtualFormat {
    /// Empty, with nothing allocated yet: every line entry holds one, with or
    /// without virtual display lines.
    pub fn new() -> Self {
        Self {
            display_lines: Vec::new(),
            before: 0,
            base_scopes: Vec::new(),
            graphemes: Vec::new(),
            texts: String::new(),
        }
    }

    /// How many display lines are anchored `After` the line.
    pub fn after(&self) -> usize {
        self.display_lines.len() - self.before
    }

    /// Reset to empty, then reclaim a buffer grown past its ceiling, for the
    /// frame boundary.
    ///
    /// A multi-line deleted hunk lands in one `VirtualFormat`, so the ceilings
    /// are the content-line ones: such a hunk is not freed and re-grown every
    /// frame.
    pub fn clear_and_shrink(&mut self) {
        self.display_lines.clear();
        self.before = 0;
        self.base_scopes.clear();
        self.graphemes.clear();
        self.texts.clear();
        if self.graphemes.capacity() > GRAPHEMES_CEILING {
            self.graphemes.shrink_to(GRAPHEMES_CEILING);
        }
        if self.texts.capacity() > TEXTS_CEILING {
            self.texts.shrink_to(TEXTS_CEILING);
        }
    }
}

impl Default for VirtualFormat {
    fn default() -> Self {
        Self::new()
    }
}
