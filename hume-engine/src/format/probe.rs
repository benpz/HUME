//! What a line scan ([`scan_line`](super::scan_line)) hands its cells to: a
//! layout's [`Window`], which keeps them, or a position query's probe
//! ([`ByteProbe`], [`ColProbe`]), which reads its answer off them and keeps
//! none. A probe is also fed the stored cells of a display line already laid
//! out, so each question has one resolver whichever way its cells arrive.

use std::cmp::Ordering;
use std::ops::Range;

use hume_rope::cluster::ClusterStart;
use hume_rope::column::DisplayLineCol;
use hume_rope::lines::PlainRun;

use crate::display_lines::DisplayColTarget;
use crate::types::{CursorStop, Grapheme};

/// What a line scan does with the cells it lays out.
pub(crate) trait ScanSink {
    /// Whether the scan can stop with its column at `col`.
    fn done(&self, col: DisplayLineCol) -> bool;

    /// Whether a cell `width` columns wide at `col` is worth building.
    fn keeps(&self, col: DisplayLineCol, width: u32) -> bool;

    /// Whether the sink keeps a cell for every cluster of the line, so the
    /// scan copies the line's text once for all of them.
    fn keeps_every_cell(&self) -> bool;

    /// How many plain clusters the scan may step over as one run, the next
    /// cluster being `pos` at column `col`. They get no cell: the sink hears
    /// of them through [`Self::plain`] alone.
    fn plain_limit(&self, pos: ClusterStart, col: DisplayLineCol) -> usize;

    /// The scan stepped over `run`, whose first cluster sits at `col`.
    fn plain(&mut self, run: &PlainRun, col: DisplayLineCol);

    /// Reads where the cell of real cluster `pos` sits, `width` columns wide
    /// at `col`, and returns whether the scan builds the cell.
    fn text_cluster(&mut self, pos: ClusterStart, col: DisplayLineCol, width: u8) -> bool;

    /// Takes the cells laid out since the last call. A sink that stores none
    /// empties both buffers.
    fn cells(&mut self, cells: &mut Vec<Grapheme>, texts: &mut String);
}

/// A layout's sink: every cell of the line, or under `WrapMode::None` those
/// overlapping a horizontal window.
pub(super) struct Window<'a>(pub(super) Option<&'a Range<DisplayLineCol>>);

impl ScanSink for Window<'_> {
    fn done(&self, col: DisplayLineCol) -> bool {
        self.0.is_some_and(|window| col >= window.end)
    }

    fn keeps(&self, col: DisplayLineCol, width: u32) -> bool {
        self.0
            .is_none_or(|window| col.advance_saturating(width) > window.start)
    }

    fn keeps_every_cell(&self) -> bool {
        self.0.is_none()
    }

    fn plain_limit(&self, _pos: ClusterStart, col: DisplayLineCol) -> usize {
        self.0.map_or(0, |window| {
            window.start.cells_since_saturating(col) as usize
        })
    }

    fn plain(&mut self, _run: &PlainRun, _col: DisplayLineCol) {}

    fn text_cluster(&mut self, _pos: ClusterStart, col: DisplayLineCol, width: u8) -> bool {
        self.keeps(col, u32::from(width))
    }

    fn cells(&mut self, _cells: &mut Vec<Grapheme>, _texts: &mut String) {}
}

/// What a probe reads of a cell: where it sits, and whether the cursor can
/// stand on it.
#[derive(Clone, Copy)]
pub(crate) struct CellPlace {
    pub(crate) pos: Option<ClusterStart>,
    pub(crate) col: DisplayLineCol,
    pub(crate) width: u8,
    pub(crate) stop: CursorStop,
}

impl CellPlace {
    pub(crate) fn of(cell: &Grapheme) -> Self {
        Self {
            pos: cell.pos,
            col: cell.display_col,
            width: cell.width,
            stop: cell.cursor_stop(),
        }
    }
}

/// A position query's sink: it reads every cell it is handed, in order,
/// keeps none, and lets the scan stop once each target is answered.
pub(crate) trait Probe {
    fn answered(&self) -> bool;

    /// Reads the place of one cell of the display line, in order.
    fn read(&mut self, place: CellPlace);

    /// Reads one cell of the display line, in order.
    fn feed(&mut self, cell: &Grapheme) {
        self.read(CellPlace::of(cell));
    }

    fn plain_limit(&self, pos: ClusterStart, col: DisplayLineCol) -> usize;

    fn plain(&mut self, _run: &PlainRun, _col: DisplayLineCol) {}
}

impl<P: Probe> ScanSink for P {
    fn done(&self, _col: DisplayLineCol) -> bool {
        self.answered()
    }

    fn keeps(&self, _col: DisplayLineCol, _width: u32) -> bool {
        true
    }

    fn keeps_every_cell(&self) -> bool {
        false
    }

    fn plain_limit(&self, pos: ClusterStart, col: DisplayLineCol) -> usize {
        Probe::plain_limit(self, pos, col)
    }

    fn plain(&mut self, run: &PlainRun, col: DisplayLineCol) {
        Probe::plain(self, run, col);
    }

    /// A probe reads the place alone, and the scan builds no cell: the
    /// cursor stands on every real cluster's cell, and the padding cell of a
    /// double-width one answers no target its first cell has not.
    fn text_cluster(&mut self, pos: ClusterStart, col: DisplayLineCol, width: u8) -> bool {
        self.read(CellPlace {
            pos: Some(pos),
            col,
            width,
            stop: CursorStop::Text,
        });
        false
    }

    fn cells(&mut self, cells: &mut Vec<Grapheme>, texts: &mut String) {
        for cell in cells.drain(..) {
            self.feed(&cell);
        }
        texts.clear();
    }
}

/// Whether the cell at `place` is where `pos` shows: the first cell at or
/// after it that the cursor can stand on. A decoration sharing the cluster of the real
/// grapheme it precedes is passed over; a cell of a later cluster answers
/// for a position with no cell of its own (hidden by a conceal).
///
/// The rule both column lookups use, cursor placement (through
/// [`ByteProbe`]) and selection styling
/// (`style::resolve_grapheme_display_col`), so they cannot drift on how
/// they treat a `Virtual` tie.
pub(crate) fn shows(place: CellPlace, pos: ClusterStart) -> bool {
    match place.pos.cmp(&Some(pos)) {
        Ordering::Less => false,
        Ordering::Equal => place.stop != CursorStop::Skip,
        Ordering::Greater => true,
    }
}

/// The display column each of `targets` sits at on one display line.
pub(crate) struct ByteProbe<'t> {
    /// In text order.
    targets: &'t [ClusterStart],
    /// The columns of the targets answered so far, in `targets`' order.
    cols: Vec<DisplayLineCol>,
}

impl<'t> ByteProbe<'t> {
    pub(crate) fn new(targets: &'t [ClusterStart]) -> Self {
        debug_assert!(targets.is_sorted(), "probe targets come in text order");
        Self {
            targets,
            cols: Vec::with_capacity(targets.len()),
        }
    }

    fn pending(&self) -> Option<ClusterStart> {
        self.targets.get(self.cols.len()).copied()
    }

    /// The targets' columns, the display line having ended at column `end`:
    /// a target past every cell sits there.
    pub(crate) fn finish(mut self, end: DisplayLineCol) -> Vec<DisplayLineCol> {
        self.cols.resize(self.targets.len(), end);
        self.cols
    }
}

impl Probe for ByteProbe<'_> {
    fn answered(&self) -> bool {
        self.pending().is_none()
    }

    fn read(&mut self, place: CellPlace) {
        while self.pending().is_some_and(|target| shows(place, target)) {
            self.cols.push(place.col);
        }
    }

    /// Up to the next target, whose own cell answers for it.
    fn plain_limit(&self, pos: ClusterStart, _col: DisplayLineCol) -> usize {
        match self.pending() {
            Some(target) if target > pos => target.offset().chars_since(pos.offset()),
            _ => 0,
        }
    }
}

/// The cluster each of `targets`, display columns of one display line in
/// any order, resolves to under `policy`.
pub(crate) struct ColProbe {
    /// The targets in ascending order, each with its index among those given.
    targets: Vec<(DisplayLineCol, usize)>,
    policy: DisplayColTarget,
    /// The answers so far, in ascending target order.
    found: Vec<ClusterStart>,
    /// The last cell read: what a column past the line's end resolves to
    /// under `Cell`.
    last: Option<ClusterStart>,
    /// The last cell read that `policy` lets a column land on, with its
    /// column: the nearest such cell at or left of every pending target.
    left: Option<(DisplayLineCol, ClusterStart)>,
    /// The end-of-line sentinel, which `NearestContent` falls back on when
    /// the line has no other cell to land on.
    line_end: Option<ClusterStart>,
}

impl ColProbe {
    pub(crate) fn new(targets: &[DisplayLineCol], policy: DisplayColTarget) -> Self {
        let mut targets: Vec<_> = targets.iter().copied().zip(0..).collect();
        targets.sort_unstable();
        Self {
            found: Vec::with_capacity(targets.len()),
            targets,
            policy,
            last: None,
            left: None,
            line_end: None,
        }
    }

    fn pending(&self) -> Option<DisplayLineCol> {
        self.targets.get(self.found.len()).map(|&(col, _)| col)
    }

    /// The targets' clusters in the order they were given, the display line
    /// having ended: a column past its last cell resolves to that cell under
    /// `Cell`, to the last cell the policy lands on otherwise. `line_start`
    /// answers for a display line with no cell at all.
    pub(crate) fn finish(self, line_start: ClusterStart) -> Vec<ClusterStart> {
        let rest = match self.policy {
            DisplayColTarget::Cell => self.last,
            DisplayColTarget::NearestContent | DisplayColTarget::NearestInsertionPoint => {
                self.left.map(|(_, pos)| pos).or(self.line_end)
            }
        }
        .unwrap_or(line_start);
        let mut answers = vec![rest; self.targets.len()];
        for (&(_, i), pos) in self.targets.iter().zip(self.found) {
            answers[i] = pos;
        }
        answers
    }
}

impl Probe for ColProbe {
    fn answered(&self) -> bool {
        self.pending().is_none()
    }

    fn read(&mut self, place: CellPlace) {
        // Virtual display line cells (laid out separately by
        // `format_virtual_lines`) have no buffer position at all; a content
        // display line's all carry one.
        let Some(pos) = place.pos else {
            return;
        };
        self.last = Some(pos);
        let col = place.col;
        if self.policy == DisplayColTarget::Cell {
            let end = col.advance_saturating(u32::from(place.width));
            while self.pending().is_some_and(|target| target < end) {
                self.found.push(pos);
            }
            return;
        }
        let stop = place.stop;
        if stop == CursorStop::LineEnd {
            self.line_end = Some(pos);
        }
        // `NearestContent` takes the EOL sentinel only when nothing else can
        // answer; `NearestInsertionPoint` admits it as one more candidate,
        // and since it follows every content cell on its display line, a tie
        // goes to content.
        let lands = match stop {
            CursorStop::Text => true,
            CursorStop::LineEnd => self.policy == DisplayColTarget::NearestInsertionPoint,
            CursorStop::Skip => false,
        };
        if !lands {
            return;
        }
        // The first cell right of a target and the last at or left of it are
        // its two nearest; a tie goes left.
        while let Some(target) = self.pending().filter(|&target| target < col) {
            let nearest = match self.left {
                Some((left, left_pos)) if target.abs_diff(left) <= col.abs_diff(target) => left_pos,
                _ => pos,
            };
            self.found.push(nearest);
        }
        self.left = Some((col, pos));
    }

    /// The clusters left of the next target: none of them is a target's own
    /// cell, and only the last can be the nearest one left of a target.
    fn plain_limit(&self, _pos: ClusterStart, col: DisplayLineCol) -> usize {
        self.pending()
            .map_or(0, |target| target.cells_since_saturating(col) as usize)
    }

    fn plain(&mut self, run: &PlainRun, col: DisplayLineCol) {
        self.last = Some(run.last);
        // A plain cluster is text, one column wide.
        self.left = Some((col.advance_saturating(run.count as u32 - 1), run.last));
    }
}
