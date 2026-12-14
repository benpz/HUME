use std::borrow::Cow;
use std::ops::Range;

use ropey::RopeSlice;
use unicode_segmentation::{GraphemeIndices, UnicodeSegmentation};

use crate::cluster::{ClusterBound, ClusterRange, ClusterStart};
use crate::column::{BufferLineCol, CharCol, GraphemeCol};
use crate::line::ContentLine;
use crate::offset::CharOffset;

mod chunk_cursor;

use chunk_cursor::ChunkCursor;

/// One grapheme cluster yielded by [`graphemes_at`]: chars `[start, end)`,
/// and the first of them, which is what classifies the cluster (a base
/// letter, not the combining mark after it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cluster {
    pub(crate) start: CharOffset,
    pub(crate) end: CharOffset,
    pub(crate) first: char,
}

impl Cluster {
    pub fn start(&self) -> ClusterStart {
        ClusterStart::mint(self.start)
    }

    pub fn end(&self) -> ClusterBound {
        ClusterBound::mint(self.end)
    }

    /// This cluster alone, as a range.
    pub fn range(&self) -> ClusterRange {
        ClusterRange::mint(self.start(), self.start(), self.end())
    }

    /// The char that classifies the cluster: a base letter, not the
    /// combining mark after it.
    pub fn first(&self) -> char {
        self.first
    }

    /// The cluster's char when it is one char.
    pub fn as_char(&self) -> Option<char> {
        (self.end.chars_since(self.start) == 1).then_some(self.first)
    }
}

/// The grapheme clusters of `slice` from `pos` to its end, in order. The one
/// forward grapheme stepper: [`cluster_end`] is its first step, and a loop
/// that walks forward cluster by cluster iterates this instead of calling
/// that once per step, which would re-seek the rope every time.
///
/// # Why byte offsets internally?
///
/// `GraphemeCursor` (from `unicode-segmentation`) operates in *byte* space
/// because Unicode break algorithms work on UTF-8 encoded bytes. Byte offsets
/// never leave this module: each cluster's char count is taken from its own
/// bytes, so the walk never converts back through the rope per step.
///
/// # Why chunks instead of a full `&str`?
///
/// Ropey stores the rope as a B-tree of `&str` chunks. Materializing the
/// whole buffer into a single `String` just to walk it would be O(n) in
/// space. `GraphemeCursor` takes the text a chunk at a time, and the walk
/// keeps its place in the chunk sequence, so the rope is descended at most
/// twice: once to open the walk, once on its first chunk crossing.
pub fn graphemes_at(slice: RopeSlice<'_>, from: ClusterBound) -> Graphemes<'_> {
    Graphemes {
        on_boundary: true,
        ..walk_from(slice, from.offset())
    }
}

/// [`graphemes_at`] from any char offset up to the text end: a start inside
/// a cluster yields that cluster's tail as the first item. For the
/// offset-based functions below, whose callers may hold such a position.
fn walk_from(slice: RopeSlice<'_>, pos: CharOffset) -> Graphemes<'_> {
    let (cur, byte) = ChunkCursor::at_char(slice, pos.index());
    Graphemes {
        cur,
        byte,
        char: pos,
        on_boundary: false,
        within: None,
    }
}

/// See [`graphemes_at`].
pub struct Graphemes<'a> {
    cur: ChunkCursor<'a>,
    byte: usize,
    char: CharOffset,
    /// Whether `byte` is known to start a cluster: the walk was opened on
    /// one, or has stepped to it. From such a byte the rest of its chunk
    /// segments on its own, with no text before it.
    on_boundary: bool,
    /// The rest of the current chunk, segmented in one pass, and the byte
    /// its next cluster starts at. Stale when that is not `byte`.
    within: Option<(GraphemeIndices<'a>, usize)>,
}

impl<'a> Graphemes<'a> {
    /// The walk from `byte` of `slice`, which must start a cluster.
    pub(crate) fn at_byte(slice: RopeSlice<'a>, byte: usize) -> Self {
        let cur = ChunkCursor::at_byte(slice, byte);
        let char = CharOffset::new(cur.byte_to_char(byte));
        Self {
            cur,
            byte,
            char,
            on_boundary: true,
            within: None,
        }
    }

    /// The byte the next cluster starts at.
    #[inline]
    pub(crate) fn byte(&self) -> usize {
        self.byte
    }

    /// The char the next cluster starts at.
    #[inline]
    pub(crate) fn char(&self) -> CharOffset {
        self.char
    }

    /// The byte the chunk the walk is in ends at.
    pub(crate) fn chunk_end(&self) -> usize {
        self.cur.chunk_byte_end()
    }

    /// Steps over up to `max` clusters of plain text and returns how many:
    /// printable ASCII bytes, each followed in its chunk by another ASCII
    /// byte. Such a byte is a cluster of one char and one column: no
    /// segmentation rule joins two ASCII chars but `\r\n`, and neither is
    /// printable. 0 when the next cluster is anything else, or the chunk's
    /// last byte, whose cluster the next chunk may extend.
    pub(crate) fn skip_plain(&mut self, max: usize) -> usize {
        let rest = &self.cur.chunk().as_bytes()[self.byte - self.cur.chunk_byte_start()..];
        // One byte past `max`: the byte that says whether the last one taken
        // ends its cluster.
        let rest = &rest[..rest.len().min(max.saturating_add(1))];
        let run = rest
            .iter()
            .position(|byte| !(0x20..=0x7E).contains(byte))
            .unwrap_or(rest.len());
        // A run that fills `rest` ends at the chunk's end or at `max`, and
        // either way its last byte is not taken.
        let skipped = match rest.get(run) {
            Some(next) if next.is_ascii() => run,
            _ => run.saturating_sub(1),
        };
        self.byte += skipped;
        self.char = CharOffset::new(self.char.index() + skipped);
        skipped
    }

    /// Steps over one cluster that ends inside the current chunk, read off
    /// the chunk's own segmentation. `None` for the chunk's last cluster,
    /// which the next chunk may extend, and before the walk stands on a
    /// cluster start.
    ///
    /// One pass over a chunk costs far less per cluster than a cursor opened
    /// at each: a line laid out whole walks every cluster of it.
    #[inline]
    fn step_within(&mut self) -> Option<(Cluster, Option<&'a str>)> {
        if !self.on_boundary {
            return None;
        }
        let (chunk, chunk_start) = (self.cur.chunk(), self.cur.chunk_byte_start());
        let local = self.byte - chunk_start;
        // An ASCII char followed by another is a cluster of its own, with no
        // segmentation to run: no rule joins two ASCII chars but `\r\n`.
        if let Some(&[first, next]) = chunk.as_bytes().get(local..local + 2)
            && first.is_ascii()
            && next.is_ascii()
            && (first, next) != (b'\r', b'\n')
        {
            let cluster = Cluster {
                start: self.char,
                end: CharOffset::new(self.char.index() + 1),
                first: char::from(first),
            };
            self.byte += 1;
            self.char = cluster.end;
            return Some((cluster, Some(&chunk[local..=local])));
        }
        if !matches!(self.within, Some((_, next)) if next == self.byte) {
            self.within = Some((chunk[local..].grapheme_indices(true), self.byte));
        }
        let (clusters, next) = self.within.as_mut()?;
        let (_, text) = clusters.next()?;
        let end_byte = self.byte + text.len();
        if end_byte == chunk_start + chunk.len() {
            return None;
        }
        *next = end_byte;
        let cluster = Cluster {
            start: self.char,
            // Trusted mint: this module is the grapheme-boundary authority.
            end: CharOffset::new(self.char.index() + text.chars().count()),
            first: text.chars().next()?,
        };
        self.byte = end_byte;
        self.char = cluster.end;
        Some((cluster, Some(text)))
    }

    /// Steps over one cluster: the cluster, and its text when it lies inside
    /// one chunk.
    #[inline]
    fn step(&mut self) -> Option<(Cluster, Option<&'a str>)> {
        if let Some(stepped) = self.step_within() {
            return Some(stepped);
        }
        self.step_across()
    }

    /// [`Self::step`] for a cluster the current chunk's own segmentation
    /// cannot give: its last, or one the walk was opened inside.
    fn step_across(&mut self) -> Option<(Cluster, Option<&'a str>)> {
        if self.byte == self.cur.slice().len_bytes() {
            return None;
        }
        self.within = None;
        self.on_boundary = true;
        let first = self.cur.char_at(self.byte);
        let (chunk, chunk_start) = (self.cur.chunk(), self.cur.chunk_byte_start());
        let end_byte = self.cur.next_boundary(self.byte);
        let text = chunk.get(self.byte - chunk_start..end_byte - chunk_start);
        let end = match text {
            // Trusted mint: this module is the grapheme-boundary authority.
            Some(text) => CharOffset::new(self.char.index() + text.chars().count()),
            None => CharOffset::new(self.cur.byte_to_char(end_byte)),
        };
        let cluster = Cluster {
            start: self.char,
            end,
            first,
        };
        self.byte = end_byte;
        self.char = end;
        Some((cluster, text))
    }

    /// The next cluster with its text: the shape `width::grapheme_width`
    /// needs, since `unicode-width`'s context-sensitive rules (a combining
    /// mark folding into its base's width) need the whole cluster, not just
    /// its first char. Borrowed from the rope unless the cluster straddles a
    /// chunk boundary, which is rare: chunks run hundreds of bytes.
    #[inline]
    pub(crate) fn next_with_text(&mut self) -> Option<(Cluster, Cow<'a, str>)> {
        let start = self.byte;
        let (cluster, text) = self.step()?;
        let text = match text {
            Some(text) => Cow::Borrowed(text),
            None => Cow::Owned(String::from(self.cur.slice().byte_slice(start..self.byte))),
        };
        Some((cluster, text))
    }
}

impl Iterator for Graphemes<'_> {
    type Item = Cluster;

    fn next(&mut self) -> Option<Cluster> {
        self.step().map(|(cluster, _)| cluster)
    }
}

/// Returns the char offset of the start of the *next* grapheme cluster after
/// `char_offset`, or `slice.len_chars()` when already at the end: the first
/// step of [`graphemes_at`], for a caller taking a single step. Panics past
/// the end.
pub(crate) fn next_grapheme_boundary(slice: RopeSlice<'_>, char_offset: CharOffset) -> CharOffset {
    walk_from(slice, char_offset)
        .next()
        .map_or(CharOffset::new(slice.len_chars()), |cluster| cluster.end)
}

/// Returns the char offset of the start of the grapheme cluster *before*
/// `char_offset`.
///
/// Returns `0` when `char_offset` is already at the start of the slice.
/// Panics past the end.
pub(crate) fn prev_grapheme_boundary(slice: RopeSlice<'_>, char_offset: CharOffset) -> CharOffset {
    let (mut cur, byte) = ChunkCursor::at_char(slice, char_offset.index());
    if byte == 0 {
        return CharOffset::new(0);
    }
    let prev = cur.prev_boundary(byte);
    CharOffset::new(cur.byte_to_char(prev))
}

/// The start of the cluster holding the char at `offset`, which must be
/// below the text end, and the start of the cluster before that one, or
/// `None` when the first is the text's first cluster.
pub(crate) fn floor_with_prev_start(
    slice: RopeSlice<'_>,
    offset: CharOffset,
) -> (CharOffset, Option<ClusterStart>) {
    let (mut cur, byte) = ChunkCursor::at_char(slice, offset.index());
    let end = cur.next_boundary(byte);
    let floor = cur.prev_boundary(end);
    let floor_char = CharOffset::new(cur.byte_to_char(floor));
    let prev = (floor > 0).then(|| {
        let prev = cur.prev_boundary(floor);
        ClusterStart::mint(CharOffset::new(cur.byte_to_char(prev)))
    });
    (floor_char, prev)
}

/// The boundary after the cluster starting at `start`.
pub fn cluster_end(slice: RopeSlice<'_>, start: ClusterStart) -> ClusterBound {
    ClusterBound::mint(next_grapheme_boundary(slice, start.offset()))
}

/// The cluster after the one starting at `start`, or `None` when `start` is
/// the last cluster.
pub fn next_cluster(slice: RopeSlice<'_>, start: ClusterStart) -> Option<ClusterStart> {
    let end = cluster_end(slice, start).offset();
    (end.index() < slice.len_chars()).then(|| ClusterStart::mint(end))
}

/// The cluster ending at `bound`, or `None` at the text start.
pub fn prev_cluster(slice: RopeSlice<'_>, bound: ClusterBound) -> Option<ClusterStart> {
    (bound.offset().index() > 0)
        .then(|| ClusterStart::mint(prev_grapheme_boundary(slice, bound.offset())))
}

/// The slice's first cluster, or `None` when it is empty.
pub fn first_cluster(slice: RopeSlice<'_>) -> Option<ClusterStart> {
    (slice.len_chars() > 0).then(|| ClusterStart::mint(CharOffset::new(0)))
}

/// The slice's last cluster, or `None` when it is empty.
pub fn last_cluster(slice: RopeSlice<'_>) -> Option<ClusterStart> {
    prev_cluster(slice, text_end(slice))
}

/// The boundary at the slice's end.
pub fn text_end(slice: RopeSlice<'_>) -> ClusterBound {
    ClusterBound::mint(CharOffset::new(slice.len_chars()))
}

/// The cluster holding the char at `offset`; the last cluster when `offset`
/// is at or past the end. `None` only for an empty slice. The entry point for
/// a position from a foreign coordinate system.
pub fn snap_to_cluster(slice: RopeSlice<'_>, offset: CharOffset) -> Option<Cluster> {
    let last = slice.len_chars().checked_sub(1)?;
    let at = offset.min(CharOffset::new(last));
    let (mut cur, byte) = ChunkCursor::at_char(slice, at.index());
    Some(snap_on_cursor(&mut cur, at, byte))
}

/// The cluster holding the char at `at`, which starts at `byte`, read from
/// `cur`.
fn snap_on_cursor(cur: &mut ChunkCursor<'_>, at: CharOffset, byte: usize) -> Cluster {
    // Every char that joins a cluster to its neighbour is non-ASCII, so a
    // boundary between two ASCII chars is missing only inside "\r\n", which
    // ropey never splits across chunks.
    let breaks_between = |before: char, after: char| {
        before.is_ascii() && after.is_ascii() && !(before == '\r' && after == '\n')
    };
    let here = cur.char_at(byte);
    let after = byte + here.len_utf8();
    let before = cur.char_before(byte);
    let (end_byte, end) = match cur.char_after(after) {
        Some(next) if !breaks_between(here, next) => {
            let end_byte = cur.next_boundary(byte);
            (end_byte, CharOffset::new(cur.byte_to_char(end_byte)))
        }
        _ => (after, CharOffset::new(at.index() + 1)),
    };
    let (start, first) = if before.is_none_or(|before| breaks_between(before, here)) {
        (at, here)
    } else {
        let start_byte = cur.prev_boundary(end_byte);
        let start = CharOffset::new(cur.byte_to_char(start_byte));
        (start, cur.char_at(start_byte))
    };
    Cluster { start, end, first }
}

/// The first and last clusters covering the chars `bytes` fall in, or
/// `None` when `bytes` holds no whole char. A bound inside a codepoint moves
/// to that codepoint's start. Panics if either bound is past the slice.
pub(crate) fn snap_covering_bytes(
    slice: RopeSlice<'_>,
    bytes: Range<usize>,
) -> Option<(Cluster, Cluster)> {
    let mut first = ChunkCursor::at_byte(slice, bytes.start);
    let (first_char, first_byte) = first.char_holding(bytes.start);
    let mut last = ChunkCursor::at_byte(slice, bytes.end);
    let (end_char, end_byte) = last.char_holding(bytes.end);
    if first_char >= end_char {
        return None;
    }
    if end_byte == last.chunk_byte_start() {
        last.retreat();
    }
    let (last_char, last_byte) = last.char_holding(end_byte - 1);
    Some((
        snap_on_cursor(&mut first, CharOffset::new(first_char), first_byte),
        snap_on_cursor(&mut last, CharOffset::new(last_char), last_byte),
    ))
}

/// The boundary at or after `offset`: the text end for an offset at or past
/// it.
pub(crate) fn ceil_boundary(slice: RopeSlice<'_>, offset: CharOffset) -> ClusterBound {
    match snap_to_cluster(slice, offset) {
        Some(cluster) if offset.index() < slice.len_chars() => {
            if cluster.start == offset {
                cluster.start().into()
            } else {
                cluster.end()
            }
        }
        _ => text_end(slice),
    }
}

/// The clusters of `slice` before `bound`, nearest first: the backward
/// counterpart of [`graphemes_at`], descending the rope at most twice, as
/// it does.
pub fn clusters_before(slice: RopeSlice<'_>, bound: ClusterBound) -> ClustersBefore<'_> {
    let (cur, byte) = ChunkCursor::at_char(slice, bound.offset().index());
    ClustersBefore {
        cur,
        byte,
        char: bound.offset(),
    }
}

/// See [`clusters_before`].
pub struct ClustersBefore<'a> {
    cur: ChunkCursor<'a>,
    byte: usize,
    char: CharOffset,
}

impl Iterator for ClustersBefore<'_> {
    type Item = Cluster;

    fn next(&mut self) -> Option<Cluster> {
        if self.byte == 0 {
            return None;
        }
        let start_byte = self.cur.prev_boundary(self.byte);
        let chunk_start = self.cur.chunk_byte_start();
        let start = match self
            .cur
            .chunk()
            .get(start_byte - chunk_start..self.byte - chunk_start)
        {
            Some(text) => self.char.retreat(text.chars().count()),
            None => CharOffset::new(self.cur.byte_to_char(start_byte)),
        };
        let cluster = Cluster {
            start,
            end: self.char,
            first: self.cur.char_at(start_byte),
        };
        self.byte = start_byte;
        self.char = start;
        Some(cluster)
    }
}

/// Byte offset of the start of the grapheme cluster ending at `byte_pos`:
/// the `&str` sibling of [`prev_cluster`], for the short, already
/// contiguous strings the UI edits in place (a minibuffer prompt, a picker
/// query) rather than a rope. `0` when `byte_pos` is already 0.
///
/// A plain `&str` needs none of the rope walker's chunk machinery: one
/// backwards `grapheme_indices` step over the prefix is exact and
/// allocation-free. Both exist so no caller is tempted to hand-roll the
/// `next_back()` walk and land mid-cluster on a combining sequence or a ZWJ
/// emoji.
pub fn prev_str_boundary(s: &str, byte_pos: usize) -> usize {
    s[..byte_pos]
        .grapheme_indices(true)
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// Byte offset just past the grapheme cluster starting at `byte_pos`: the
/// `&str` sibling of [`cluster_end`]. `s.len()` when `byte_pos` is
/// at or past the end. See [`prev_str_boundary`] for why these exist.
pub fn next_str_boundary(s: &str, byte_pos: usize) -> usize {
    s[byte_pos..]
        .grapheme_indices(true)
        .next()
        .map(|(_, g)| byte_pos + g.len())
        .unwrap_or(s.len())
}

/// Byte offset where the grapheme cluster holding `byte_pos` starts:
/// `byte_pos` itself on a cluster start, the start of the cluster it splits
/// otherwise. `s.len()` at the end. For an offset an edit beside it may
/// have moved inside a cluster, such as a combining mark typed after it.
pub fn str_cluster_start(s: &str, byte_pos: usize) -> usize {
    if byte_pos == s.len() {
        return byte_pos;
    }
    s.grapheme_indices(true)
        .map(|(i, _)| i)
        .take_while(|&i| i <= byte_pos)
        .last()
        .unwrap_or(0)
}

/// The longest run of whole grapheme clusters `a` and `b` both start with,
/// borrowed from `a`.
pub fn common_str_prefix<'a>(a: &'a str, b: &str) -> &'a str {
    let len = a
        .grapheme_indices(true)
        .zip(b.graphemes(true))
        .take_while(|((_, x), y)| x == y)
        .last()
        .map_or(0, |((i, x), _)| i + x.len());
    &a[..len]
}

/// Count grapheme clusters in the char range `[from_char, to_char)`.
///
/// `to_char` is an **exclusive** upper bound: the character at `to_char` is
/// not itself counted. For example, if the cursor sits at char offset `c`,
/// `grapheme_count(slice, line_start, c)` returns the number of grapheme
/// clusters that precede the cursor on that line, i.e. its 0-based grapheme
/// column. A cluster that `to_char` falls inside is not counted.
///
/// If `to_char < from_char` the range is treated as empty and 0 is returned.
pub(crate) fn grapheme_count(
    slice: RopeSlice<'_>,
    from_char: CharOffset,
    to_char: CharOffset,
) -> usize {
    let mut walk = walk_from(slice, from_char);
    let mut count = 0;
    while walk.char < to_char {
        let skipped = walk.skip_plain(to_char.chars_since(walk.char));
        count += skipped;
        if skipped == 0 {
            match walk.next() {
                Some(cluster) if cluster.end <= to_char => count += 1,
                _ => break,
            }
        }
    }
    count
}

/// 0-based grapheme column of char column `char_col` in `line`: the `&str`
/// sibling of [`grapheme_col_in_line`], for a line held as a string rather
/// than in a rope. A char column inside a cluster gets that cluster's
/// column, as it does there.
pub fn str_grapheme_col(line: &str, char_col: CharCol) -> GraphemeCol {
    // `RopeSlice::from` borrows `line`, so reaching the rope kernel
    // allocates no rope.
    GraphemeCol::new(grapheme_count(
        RopeSlice::from(line),
        CharOffset::default(),
        CharOffset::new(char_col.index()),
    ))
}

/// 0-based grapheme column of `char_pos` within line `line_idx`.
///
/// This is a logical position (grapheme index), not a display column: wide
/// characters count as one, not two. The value matches how many times the
/// user pressed → to reach the cursor from the start of the line.
pub fn grapheme_col_in_line(
    slice: RopeSlice<'_>,
    line_idx: ContentLine,
    char_pos: CharOffset,
) -> GraphemeCol {
    GraphemeCol::new(grapheme_count(
        slice,
        crate::lines::slice_line_start_char(slice, line_idx.into()),
        char_pos,
    ))
}

/// 0-based display column of `char_pos` within line `line_idx`, with `\t`
/// expanded to tab stops of width `tab_width` and every other grapheme
/// weighted by [`crate::width::grapheme_width`]. That is the same convention the
/// renderer uses, so this and `hume_engine::format::format_buffer_line` always
/// agree on where a given position lands on screen.
///
/// Vertical motion uses
/// `hume_engine::display_lines::DisplayLineMap` instead, which measures through the
/// decoration layer this rope-only function can't see.
pub fn display_col_in_line(
    slice: RopeSlice<'_>,
    line_idx: ContentLine,
    char_pos: CharOffset,
    tab_width: u8,
) -> BufferLineCol {
    let line_start = crate::lines::slice_line_start_char(slice, line_idx.into());
    ColumnWalk::new(
        slice,
        ClusterBound::mint(line_start),
        BufferLineCol::new(0),
        tab_width,
    )
    .walk_until(char_pos)
}

/// A walk over clusters that knows the display column each one starts on,
/// with the same tab and width rules as [`display_col_in_line`]. It starts
/// from any position and column: a tab's width depends on the column it
/// starts on, so this measures text at a column it does not sit at yet, such
/// as after spaces are inserted before it.
pub struct ColumnWalk<'a> {
    walk: Graphemes<'a>,
    col: BufferLineCol,
    tab_width: u8,
}

/// One cluster of a [`ColumnWalk`] and the columns it spans.
pub struct PlacedCluster {
    pub cluster: Cluster,
    pub col: BufferLineCol,
    pub end_col: BufferLineCol,
}

impl<'a> ColumnWalk<'a> {
    /// The walk from `start`, which sits on column `col`.
    pub fn new(
        slice: RopeSlice<'a>,
        start: ClusterBound,
        col: BufferLineCol,
        tab_width: u8,
    ) -> Self {
        Self {
            walk: graphemes_at(slice, start),
            col,
            tab_width,
        }
    }

    /// The column the next cluster starts on.
    pub fn col(&self) -> BufferLineCol {
        self.col
    }

    /// Walks every cluster before `end` and returns the column `end` sits on.
    /// `end` is a bound of the same text at or after the walk's position.
    pub fn advance_to(&mut self, end: ClusterBound) -> BufferLineCol {
        let col = self.walk_until(end.offset());
        debug_assert_eq!(
            self.walk.char(),
            end.offset(),
            "ColumnWalk::advance_to overshot its bound"
        );
        col
    }

    /// Steps over up to `max` plain clusters, one column each, and returns
    /// how many. See [`Graphemes::skip_plain`].
    fn skip_plain(&mut self, max: usize) -> usize {
        let skipped = self.walk.skip_plain(max);
        self.col = self.col.advance_saturating(skipped as u32);
        skipped
    }

    /// Walks the clusters that end by `end` and returns the column reached.
    /// A cluster that straddles `end` is stepped over but not counted, which
    /// leaves the walk past its column: only a walk that is then dropped
    /// calls this with an offset that may fall inside a cluster.
    fn walk_until(&mut self, end: CharOffset) -> BufferLineCol {
        while self.walk.char() < end {
            if self.skip_plain(end.chars_since(self.walk.char())) == 0 {
                match self.next() {
                    Some(placed) if placed.cluster.end <= end => {}
                    Some(placed) => return placed.col,
                    None => break,
                }
            }
        }
        self.col
    }
}

impl Iterator for ColumnWalk<'_> {
    type Item = PlacedCluster;

    fn next(&mut self) -> Option<PlacedCluster> {
        let (cluster, text) = self.walk.next_with_text()?;
        let col = self.col;
        let width = crate::width::grapheme_width(&text, col.get() as usize, self.tab_width);
        self.col = col.advance_saturating(width as u32);
        Some(PlacedCluster {
            cluster,
            col,
            end_col: self.col,
        })
    }
}

/// Return the char offset on `line_idx` at which the display column first
/// reaches `target_display_col`, walking forward from the line start with
/// `\t` expanded to tab stops of width `tab_width`.
///
/// For `target_display_col == 0` this is the line start. When
/// `target_display_col` is a tab stop and the line's leading content is
/// whitespace (dedent-on-Backspace's case), the position is exact: tabs
/// jump to multiples of `tab_width` and spaces step by one, so every tab
/// stop along the way is hit. Otherwise the result is the closest position
/// not exceeding `target_display_col`: a grapheme that would overshoot (a
/// tab when not aligned, a double-width cluster straddling the target)
/// leaves the walk at the position before it.
///
/// The text must be LF-normalized and end with a `\n`, as every buffer
/// does: a `\r\n` is one grapheme cluster, so the walk could not tell where
/// the line ends, and a last line with no `\n` would let it run to the text
/// end, which starts no cluster.
///
/// The walk never leaves the line: a `target_display_col` beyond the line's
/// width stops on the line's `\n`. A caller that wants a cursor position
/// clamped back onto the last real character instead (vertical motion's
/// case) wants `hume_engine::display_lines::DisplayLineMap::char_at_buffer_line_col`, which
/// also sees the decoration layer this rope-only function can't.
pub fn char_pos_at_display_col(
    slice: RopeSlice<'_>,
    line_idx: ContentLine,
    target_display_col: BufferLineCol,
    tab_width: u8,
) -> ClusterStart {
    let line_start = crate::lines::slice_line_start_char(slice, line_idx.into());
    if target_display_col == BufferLineCol::new(0) {
        return ClusterStart::mint(line_start);
    }
    let mut walk = ColumnWalk::new(
        slice,
        ClusterBound::mint(line_start),
        BufferLineCol::new(0),
        tab_width,
    );
    let mut pos = line_start;
    while walk.col() < target_display_col {
        // A plain cluster is one column, and none is a `\n`.
        if walk.skip_plain(target_display_col.cells_since(walk.col()) as usize) > 0 {
            pos = walk.walk.char();
            continue;
        }
        let Some(placed) = walk.next() else {
            break;
        };
        debug_assert!(
            placed.cluster.first != '\r',
            "char_pos_at_display_col: text must be LF-normalized, found a '\\r'"
        );
        if placed.cluster.first == '\n' {
            break; // end of line: never walk onto the next line
        }
        if placed.end_col > target_display_col {
            break; // this grapheme would overshoot, stop here
        }
        pos = placed.cluster.end;
    }
    // A cluster start: the line's start, or the end of a cluster before the
    // line's `\n`.
    ClusterStart::mint(pos)
}

#[cfg(test)]
mod tests;
