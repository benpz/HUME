//! Scanning primitives for paired delimiters (brackets and quotes).

use std::cell::RefCell;

use hume_editing::selection::SelectionView;
use hume_editing::string_literal::StringLiteral;
use hume_editing::text::BufferText;
use hume_rope::cluster::{ClusterRange, ClusterStart};
use hume_rope::line::ContentLine;
use hume_rope::offset::{CharOffset, ExclusiveRange};
use rustc_hash::FxHashMap;

/// A pair's two delimiters, each a run of whole clusters, `open` before
/// `close`.
pub(crate) struct Delimiters {
    pub(crate) open: ClusterRange,
    pub(crate) close: ClusterRange,
}

impl Delimiters {
    /// The delimiters and what they hold.
    pub(crate) fn around(&self) -> ClusterRange {
        self.open.hull(self.close)
    }

    /// What the delimiters hold, `None` when nothing lies between them.
    pub(crate) fn inner(&self, text: &BufferText) -> Option<ClusterRange> {
        text.within(ExclusiveRange::new(
            self.open.end().offset(),
            self.close.start().offset(),
        ))
    }
}

/// The clusters holding the delimiters at `open` and at `close`. The bracket
/// scans below walk chars, and a delimiter can share its cluster with a
/// preceding prepend mark, so every bracket pair they find leaves this
/// module through here, as does a quote pair the line's parity finds.
fn delimited(text: &BufferText, open: CharOffset, close: CharOffset) -> Delimiters {
    let (open, close) = (text.snap(open), text.snap(close));
    assert!(open <= close, "an open delimiter precedes its close");
    Delimiters {
        open: ClusterRange::of(text.full_slice(), open),
        close: ClusterRange::of(text.full_slice(), close),
    }
}

/// The first char of the cluster at `pos` that `is_delimiter` accepts, with
/// its offset. A delimiter joined to a preceding prepend mark is not its
/// cluster's first char.
pub(crate) fn delimiter_at(
    text: &BufferText,
    pos: ClusterStart,
    is_delimiter: impl Fn(char) -> bool,
) -> Option<(CharOffset, char)> {
    let len = text
        .clusters()
        .end_of(pos)
        .offset()
        .chars_since(pos.offset());
    text.chars_at(pos.offset())
        .take(len)
        .find(|&(_, ch)| is_delimiter(ch))
}

// Bracket pairs

/// The bracket pairs `%`-style matching and the argument text object both
/// scan for. `<>` is absent: in real code it's a comparison
/// operator (`a < b`) far more often than a delimiter, which is why vim's own
/// `matchpairs` default excludes it too; `<div>`/`</div>` tag matching is a
/// separate scan ([`crate::tag`]).
const BRACKET_PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

/// Scan left from `pos` (exclusive) to find an unmatched `open` bracket at
/// or after `bound.start`.
pub(crate) fn scan_left_for_open(
    text: &BufferText,
    pos: CharOffset,
    open: char,
    close: char,
    bound: ExclusiveRange<CharOffset>,
) -> Option<CharOffset> {
    let mut depth = 0usize;
    let mut cursor = text.chars_at(pos);
    while let Some((i, ch)) = cursor.prev() {
        if i < bound.start {
            return None;
        }
        if ch == close {
            depth += 1;
        } else if ch == open {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

/// Scan right from `pos` (inclusive) to find an unmatched `close` bracket
/// before `bound.end`.
pub(crate) fn scan_right_for_close(
    text: &BufferText,
    pos: CharOffset,
    open: char,
    close: char,
    bound: ExclusiveRange<CharOffset>,
) -> Option<CharOffset> {
    let mut depth = 0usize;
    for (i, ch) in text.chars_at(pos) {
        if i >= bound.end {
            return None;
        }
        if ch == open {
            depth += 1;
        } else if ch == close {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

/// The char offsets of the innermost `(open, close)` bracket pair enclosing
/// the char at `pos`.
///
/// If `pos` is ON an open bracket, that bracket itself is the start.
/// If ON a close bracket, that bracket is the end.
/// Otherwise, scans both directions for the enclosing pair. `None` when
/// `pos` lies outside `bound`, so neither scan reads a char outside it.
fn bracket_pair_chars(
    text: &BufferText,
    pos: CharOffset,
    open: char,
    close: char,
    bound: ExclusiveRange<CharOffset>,
) -> Option<(CharOffset, CharOffset)> {
    if !bound.contains(pos) {
        return None;
    }
    match text.char_at(pos)? {
        ch if ch == open => {
            // `pos.shift(1)` cannot panic: `char_at` above already proved
            // `pos < text.len_chars()`.
            let close_pos = scan_right_for_close(text, pos.shift(1), open, close, bound)?;
            Some((pos, close_pos))
        }
        ch if ch == close => Some((scan_left_for_open(text, pos, open, close, bound)?, pos)),
        _ => Some((
            scan_left_for_open(text, pos, open, close, bound)?,
            scan_right_for_close(text, pos, open, close, bound)?,
        )),
    }
}

/// The innermost `open`/`close` bracket pair enclosing `pos`. A cluster on
/// either bracket belongs to that bracket's pair.
pub(crate) fn find_bracket_pair(
    text: &BufferText,
    pos: ClusterStart,
    open: char,
    close: char,
) -> Option<Delimiters> {
    let at =
        delimiter_at(text, pos, |ch| ch == open || ch == close).map_or(pos.offset(), |(at, _)| at);
    let whole = ExclusiveRange::new(CharOffset::default(), text.end());
    let (open_pos, close_pos) = bracket_pair_chars(text, at, open, close, whole)?;
    Some(delimited(text, open_pos, close_pos))
}

/// `bracket_role` for every ASCII byte, built from `BRACKET_PAIRS` so the
/// table can never drift out of sync with the pairs it indexes. Every
/// `BRACKET_PAIRS` char is ASCII, so a 128-entry table covers all of them;
/// `bracket_role` is the hot per-char dispatch in
/// [`find_tightest_bracket_pair`]'s scanning loops, where a linear scan over
/// `BRACKET_PAIRS` would otherwise run on every character those loops visit,
/// most of which aren't brackets at all.
const BRACKET_ROLE_TABLE: [Option<(u8, bool)>; 128] = {
    let mut table = [None; 128];
    let mut k = 0;
    while k < BRACKET_PAIRS.len() {
        let (open, close) = BRACKET_PAIRS[k];
        table[open as usize] = Some((k as u8, true));
        table[close as usize] = Some((k as u8, false));
        k += 1;
    }
    table
};

/// Which `BRACKET_PAIRS` entry `ch` belongs to, and whether it's the open
/// side (`true`) or the close side (`false`). `None` for any other char.
///
/// `pub(crate)`, not just the tables it's built from, so a caller that needs
/// "is this char a bracket, and which side" (currently `text_object::argument`'s
/// comma-depth counter) can ask the crate's one answer
/// instead of hardcoding its own copy of `BRACKET_PAIRS`'s contents.
pub(crate) fn bracket_role(ch: char) -> Option<(usize, bool)> {
    let byte = u32::from(ch);
    if byte >= BRACKET_ROLE_TABLE.len() as u32 {
        return None;
    }
    let (k, is_open) = BRACKET_ROLE_TABLE[byte as usize]?;
    Some((k as usize, is_open))
}

/// Feeds one scanned char into a bracket type's depth counter, resolving
/// `slots[k]` (`opens` when `seek_open`, scanning left for an unmatched
/// open; `closes` when scanning right for an unmatched close) the first
/// time depth returns to zero on the side being sought. Returns the type
/// index just resolved, if any.
///
/// Shared by both scan directions in [`find_tightest_bracket_pair`]: the two
/// differ only in which side they're seeking and which array they fill, so
/// one function serves both, called with `depths`/`slots` swapped.
fn step_bracket(
    (i, c): (CharOffset, char),
    seek_open: bool,
    depths: &mut [usize; BRACKET_PAIRS.len()],
    slots: &mut [Option<CharOffset>; BRACKET_PAIRS.len()],
) -> Option<usize> {
    let (k, is_open) = bracket_role(c)?;
    if slots[k].is_some() {
        return None;
    }
    if is_open != seek_open {
        depths[k] += 1;
        return None;
    }
    if depths[k] > 0 {
        depths[k] -= 1;
        return None;
    }
    slots[k] = Some(i);
    Some(k)
}

/// Find the tightest (smallest-span) of the three `BRACKET_PAIRS` pairs that
/// encloses `pos`.
///
/// Each bracket type is an independent candidate with its own depth counter
/// per direction. On `{(abc}    )` with the cursor on `b`, the nearest
/// unmatched open is `(`, but `{}` (span 5) beats `()` (span 9); a shared
/// counter would return `()`. If `pos` is on a type's open or close, that side
/// costs no scan for that type.
///
/// The leftward and rightward scans run interleaved, one char at a time, at
/// distances `dl` and `dr` from `pos`. Once some type resolves with span `s`,
/// a type still missing its open lies more than `dl` back and closes at
/// `pos + 1` or later, so it can't beat `s` once `dl >= s`; the rightward
/// scan is bounded by `dr` the same way. The common case (one type never
/// resolving) thus costs O(winning span) instead of O(buffer).
///
/// A side also stops when it has nothing left to find (`opens_missing` or
/// `right_pending` at zero). The rightward scan only runs while some type has
/// a known open, but it tracks every type, so a close can resolve out of order
/// before its own open; each side checks for the other's answer. Ties break
/// in `BRACKET_PAIRS` order.
pub(crate) fn find_tightest_bracket_pair(
    text: &BufferText,
    pos: ClusterStart,
) -> Option<Delimiters> {
    let (pos, ch) = match delimiter_at(text, pos, |ch| bracket_role(ch).is_some()) {
        Some(delimiter) => delimiter,
        None => (pos.offset(), text.char_at(pos.offset())?),
    };
    let role = bracket_role(ch);

    let mut opens: [Option<CharOffset>; BRACKET_PAIRS.len()] = [None; BRACKET_PAIRS.len()];
    let mut closes: [Option<CharOffset>; BRACKET_PAIRS.len()] = [None; BRACKET_PAIRS.len()];
    let mut depths_left = [0usize; BRACKET_PAIRS.len()];
    let mut depths_right = [0usize; BRACKET_PAIRS.len()];

    // `ch` can be at most one type's open char, so at most one slot is
    // seeded here, so `opens_missing` always starts at 2 or 3, never 0.
    let mut opens_missing = BRACKET_PAIRS.len();
    // Types with a known open and unknown close: what the rightward scan
    // is still live for. Excludes a type whose close is already known (the
    // on-close shortcut just below, or the "resolved out of order" case
    // documented above) the moment its open is found, since neither needs
    // any further scanning.
    let mut right_pending = 0usize;
    if let Some((k, true)) = role {
        opens[k] = Some(pos);
        opens_missing -= 1;
        right_pending += 1;
    }

    let mut best_span: Option<usize> = None;
    let within_bound = |best: Option<usize>, d: usize| best.is_none_or(|s| d < s);

    let mut left_cursor = text.chars_at(pos);
    // `pos.shift(1)` cannot panic: `text.char_at(pos)` above already proved
    // `pos < text.len_chars()`.
    let mut right_cursor = text.chars_at(pos.shift(1));
    let (mut dl, mut dr) = (0usize, 0usize);
    let (mut left_exhausted, mut right_exhausted) = (false, false);

    loop {
        let left_live = !left_exhausted && opens_missing > 0 && within_bound(best_span, dl);
        let right_live = !right_exhausted && right_pending > 0 && within_bound(best_span, dr);
        if !left_live && !right_live {
            break;
        }

        if left_live {
            match left_cursor.prev() {
                Some(hit) => {
                    dl += 1;
                    if let Some(k) = step_bracket(hit, true, &mut depths_left, &mut opens) {
                        opens_missing -= 1;
                        let open_pos = hit.0;
                        if role == Some((k, false)) {
                            // On-close shortcut: `pos` itself is this
                            // type's close.
                            closes[k] = Some(pos);
                            let span = pos.chars_since(open_pos);
                            best_span = Some(best_span.map_or(span, |s| s.min(span)));
                        } else if let Some(close_pos) = closes[k] {
                            // Rightward scan already found this type's
                            // close before its open resolved here.
                            let span = close_pos.chars_since(open_pos);
                            best_span = Some(best_span.map_or(span, |s| s.min(span)));
                        } else {
                            right_pending += 1;
                        }
                    }
                }
                None => left_exhausted = true,
            }
        }

        if right_live {
            match right_cursor.next() {
                Some(hit) => {
                    dr += 1;
                    if let Some(k) = step_bracket(hit, false, &mut depths_right, &mut closes)
                        && let Some(open_pos) = opens[k]
                    {
                        right_pending -= 1;
                        let close_pos = hit.0;
                        let span = close_pos.chars_since(open_pos);
                        best_span = Some(best_span.map_or(span, |s| s.min(span)));
                    }
                }
                None => right_exhausted = true,
            }
        }
    }

    opens
        .iter()
        .zip(&closes)
        .filter_map(|(&open_pos, &close_pos)| open_pos.zip(close_pos))
        .min_by_key(|&(open_pos, close_pos)| close_pos.chars_since(open_pos))
        .map(|(open_pos, close_pos)| delimited(text, open_pos, close_pos))
}

/// Find the bracket nearest `sel`'s head, scanning the selection span.
///
/// `sel`'s head is always one extremity of the span (its first or last
/// cluster; for a cursor the two coincide), never interior, so
/// "nearest to head, within the selection" is just "scan the span from the
/// head's end inward"; the first hit is the nearest one.
/// Uses `chars_at` rather than indexed `char_at` calls so the scan pays
/// ropey's O(log n) tree descent once, not once per char (same reason
/// `scan_left_for_open`/`scan_right_for_close` above use it).
///
/// The span scanned is the selection itself only when it sits on one line,
/// and only its part inside `bound`, which holds the head:
/// this resolver also runs once per frame for the bracket-match highlight,
/// so scanning a selection of unbounded length (e.g. `%` select-all, or a
/// whole line megabytes long) would put an unbounded-cost scan on every
/// keystroke. A selection crossing a
/// line boundary falls back to probing just the head's own cluster.
/// This never loses the motivating `") "` case: `expand_word_unit`'s
/// whitespace bookend stops at a newline, so a `w`/`W`/`maw` selection never
/// crosses one.
fn nearest_bracket(sel: SelectionView<'_>, bound: ExclusiveRange<CharOffset>) -> Option<Bracket> {
    let text = sel.text();
    let lines = sel.lines();
    if lines.start != lines.end {
        return bracket_in_cluster(text, sel.head());
    }
    let span = sel.covered().chars().intersection(bound)?;
    if sel.head().offset() == span.start {
        text.chars_at(span.start)
            .take(span.end.chars_since(span.start))
            .find_map(as_bracket)
    } else {
        let mut cursor = text.chars_at(span.end);
        std::iter::from_fn(|| cursor.prev())
            .take_while(|&(i, _)| i >= span.start)
            .find_map(as_bracket)
    }
}

/// A bracket char's offset, with its pair's open and close chars.
struct Bracket {
    at: CharOffset,
    open: char,
    close: char,
}

/// `ch` at `at` as a [`Bracket`], `None` for any other char.
fn as_bracket((at, ch): (CharOffset, char)) -> Option<Bracket> {
    let (k, _) = bracket_role(ch)?;
    let (open, close) = BRACKET_PAIRS[k];
    Some(Bracket { at, open, close })
}

/// The first bracket char of the cluster at `pos`.
fn bracket_in_cluster(text: &BufferText, pos: ClusterStart) -> Option<Bracket> {
    delimiter_at(text, pos, |ch| bracket_role(ch).is_some()).and_then(as_bracket)
}

/// The cluster holding `bracket`'s partner. The scan stays inside `bound`.
fn bracket_partner(
    text: &BufferText,
    Bracket { at, open, close }: Bracket,
    bound: ExclusiveRange<CharOffset>,
) -> Option<ClusterStart> {
    let (open_pos, close_pos) = bracket_pair_chars(text, at, open, close, bound)?;
    let partner = if at == open_pos { close_pos } else { open_pos };
    Some(text.snap(partner))
}

/// Find the partner of the bracket nearest `sel`'s head, within `sel`.
///
/// Resolves against the whole selection, not just the head's own grapheme
/// cluster: a `w`-motion selection like `") "` leaves the head on the
/// trailing space rather than the bracket itself (`word-selects-whitespace`
/// gives a run with no whitespace before it the whitespace after it), and
/// `%`-style matching should still find the `)`. The
/// head's own cluster is always checked first: a bracket char is always
/// ASCII and never itself combines forward, but a `GC_Prepend` codepoint
/// immediately before one (e.g. U+0600 ARABIC NUMBER SIGN) joins *into* it,
/// so a head landing on that leading codepoint (where every position that
/// matches such a bracket lands, since it is the cluster's start) must still
/// resolve, or a second `%`-style press
/// (an involution) finds nothing and the cursor-match highlight goes dark on
/// a bracket the cursor is visibly beside.
///
/// This is the resolver `%`-style matching needs ("which pair is this
/// delimiter part of, and where's the other end") that `find_bracket_pair`
/// doesn't provide on its own, since that function is only ever called with
/// one already-known pair. Also the resolver for the bracket-match cursor
/// highlight outside Insert mode (`hume-editor`'s `decoration_providers`);
/// [`matching_bracket_beside`] is Insert mode's.
///
/// Both scans read only chars inside `bound`: a head outside it yields
/// `None`, and so does a pair the partner scan would have to cross the bound
/// to join. The highlight runs on every frame and bounds them to the chars
/// the pane paints, since a bracket past them is never drawn; `%` passes the
/// whole text.
pub fn matching_bracket(
    sel: SelectionView<'_>,
    bound: ExclusiveRange<CharOffset>,
) -> Option<ClusterStart> {
    if !bound.contains(sel.head().offset()) {
        return None;
    }
    nearest_bracket(sel, bound).and_then(|bracket| bracket_partner(sel.text(), bracket, bound))
}

/// Find the partner of the bracket beside an Insert-mode cursor at `head`.
///
/// `head`'s own cluster is checked first, so inside a pair the open bracket
/// stays highlighted whether the cursor follows it or the text typed after
/// it. The cluster before `head`, which holds what was just typed, is checked
/// only when `head`'s holds no bracket. The bracket is chosen before its
/// partner is looked for, so an unmatched bracket under the cursor yields
/// `None`. The partner scan stays inside `bound`, as in [`matching_bracket`].
pub fn matching_bracket_beside(
    text: &BufferText,
    head: ClusterStart,
    bound: ExclusiveRange<CharOffset>,
) -> Option<ClusterStart> {
    bracket_in_cluster(text, head)
        .or_else(|| {
            text.clusters()
                .prev(head.into())
                .and_then(|left| bracket_in_cluster(text, left))
        })
        .and_then(|bracket| bracket_partner(text, bracket, bound))
}

// Quote pairs

/// The string literals a parser finds reaching into the chars it is asked
/// for, each whole even where it reaches past them, in any order; none where
/// no parser answers for those chars.
pub type ParsedStrings<'a> = dyn Fn(ExclusiveRange<CharOffset>) -> Vec<StringLiteral> + 'a;

/// The `quote` pairs a command seeks from each of its selections. A string
/// literal of `quote` pairs its own quotes; the other quotes pair on the
/// line. Each line's literals are asked for once, however many selections
/// probe it.
pub(crate) struct QuotePairs<'s> {
    quote: char,
    strings: &'s ParsedStrings<'s>,
    /// Per line, its literals of `quote` in the order they open.
    lines: RefCell<FxHashMap<ContentLine, Vec<StringLiteral>>>,
}

impl<'s> QuotePairs<'s> {
    pub(crate) fn new(quote: char, strings: &'s ParsedStrings<'s>) -> Self {
        Self {
            quote,
            strings,
            lines: RefCell::default(),
        }
    }

    /// The quote pair that encloses `pos`: the quotes of the innermost
    /// string literal of `quote` around it, whatever it holds and wherever
    /// it ends, or else the pair the other quotes of its line make around
    /// it.
    pub(crate) fn enclosing(&self, text: &BufferText, pos: ClusterStart) -> Option<Delimiters> {
        let pos = delimiter_at(text, pos, |ch| ch == self.quote).map_or(pos.offset(), |(at, _)| at);
        self.literal_around(text, pos)
            .or_else(|| self.pair_on_line(text, pos))
    }

    /// The literals of `quote` the parser finds reaching into `chars`.
    fn literals(&self, chars: ExclusiveRange<CharOffset>) -> impl Iterator<Item = StringLiteral> {
        (self.strings)(chars)
            .into_iter()
            .filter(|literal| literal.quote() == self.quote)
    }

    /// The quotes of the innermost literal of `quote` holding the char at
    /// `pos`.
    fn literal_around(&self, text: &BufferText, pos: CharOffset) -> Option<Delimiters> {
        let literal = self
            .literals(ExclusiveRange::new(pos, pos.shift(1)))
            .filter(|literal| literal.around().contains(pos))
            .max_by_key(|literal| literal.around().start)?;
        let covering = |quotes| text.covering(quotes).expect("a run of quotes is not empty");
        Some(Delimiters {
            open: covering(literal.open()),
            close: covering(literal.close()),
        })
    }

    /// The pair around the char at `pos` among the quotes of its line that
    /// lie outside the line's literals. They pair by parity: odd occurrences
    /// open, even ones close, so a `pos` on a quote is on the one its place
    /// in that order makes it. A quote escaped by an odd run of `\` before
    /// it is content, not a delimiter, and a `\` escapes the one char after
    /// it whatever that char is, as a language's lexer reads it. When
    /// `quote` is `\` itself nothing is escaped.
    fn pair_on_line(&self, text: &BufferText, pos: CharOffset) -> Option<Delimiters> {
        let quote = self.quote;
        let line_index = text.char_to_line(pos);
        let line = text.lines().range(line_index).chars();
        let mut lines = self.lines.borrow_mut();
        let literals = lines.entry(line_index).or_insert_with(|| {
            let mut literals: Vec<StringLiteral> = self.literals(line).collect();
            literals.sort_unstable_by_key(|literal| literal.around().start);
            literals
        });

        // Single pass: track the opening quote position; on every second hit
        // we have a complete pair and can test whether `pos` falls inside it.
        let mut open: Option<CharOffset> = None;
        let mut after_backslash = false;
        let mut literals = literals.iter().peekable();
        let mut skip_end = line.start;
        for (i, ch) in text
            .chars_at(line.start)
            .take(line.end.chars_since(line.start))
        {
            while let Some(literal) = literals.next_if(|literal| literal.around().start <= i) {
                skip_end = skip_end.max(literal.around().end);
            }
            if i < skip_end {
                after_backslash = false;
                continue;
            }
            let escaped = after_backslash;
            after_backslash = !escaped && ch == '\\' && quote != '\\';
            if ch == quote && !escaped {
                match open {
                    None => open = Some(i), // odd occurrence → opening quote
                    Some(open_pos) => {
                        // even occurrence → closing quote
                        if open_pos <= pos && pos <= i {
                            return Some(delimited(text, open_pos, i));
                        }
                        open = None; // reset for next pair
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
