//! `:reflow`: refill the paragraphs of the lines each selection touches so
//! no line is wider than a width.
//!
//! A line's prefix is its indent, then its comment marker (a line comment
//! token, or the `*` leader of a line inside a block comment), any quote
//! markers (runs of `>`) and at most one list marker (`-`, `*`, `+`, or one
//! to nine digits then `.` or `)`), each with the blanks after it. These
//! blanks are the ones indentation counts, no-break and ideographic spaces
//! included. A paragraph is a run of lines that share one comment marker,
//! or none, and one quote depth, and a list item starts a new one. A line
//! with nothing after its prefix separates paragraphs and stays as it is.
//!
//! A paragraph's words are its text after each line's prefix, split at
//! spaces and tabs and filled greedily. A word that would read as a quote or
//! list marker at the start of a line stays with the word before it. The
//! first line keeps its own prefix and every later line takes the second
//! line's, or on a one-line list item the first line's with its list marker
//! turned to spaces, so a hanging indent survives. A word wider than the
//! room after the prefix sits alone on its line, never broken.

use std::borrow::Cow;
use std::num::NonZeroUsize;

use hume_core::is_space_char;
use hume_editing::edit::{Edited, Landing, Landings, edit};
use hume_editing::selection::{EditView, Facing, SelectionView};
use hume_editing::state::EditState;
use hume_editing::text::BufferText;
use hume_rope::cluster::ClusterStart;
use hume_rope::line::ContentLine;
use hume_rope::offset::{ExclusiveRange, InclusiveRange};
use hume_rope::width::str_width;

use super::comment::{CommentMarker, CommentSites, SiteComments};
use crate::word_unit::next_nonblank;

/// How [`reflow_lines`] measures a line.
#[derive(Debug, Clone, Copy)]
pub struct ReflowOpts {
    /// The widest a reflowed line may be, in display columns.
    pub width: NonZeroUsize,
    /// Columns between tab stops, for a prefix that holds a tab.
    pub tab_width: u8,
}

/// Why [`reflow_lines`] made no edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflowRefusal {
    /// Every region already reads as reflowing would leave it.
    AlreadyReflowed,
}

/// The lines one or more selections touch, merged where they share a line.
struct Region<'v> {
    lines: InclusiveRange<ContentLine>,
    selections: Vec<SelectionView<'v>>,
}

/// One region per run of selections sharing a line, in text order.
fn regions<'v>(view: &EditView<'v>) -> Vec<Region<'v>> {
    let mut regions: Vec<Region<'v>> = Vec::new();
    for sel in view.iter() {
        let lines = sel.lines();
        match regions.last_mut() {
            Some(last) if lines.start <= last.lines.end => {
                last.lines.end = last.lines.end.max(lines.end);
                last.selections.push(sel);
            }
            _ => regions.push(Region {
                lines,
                selections: vec![sel],
            }),
        }
    }
    regions
}

/// Where [`reflow_lines`] reads a comment marker for the selections of
/// `view`: the indent end of every line they touch.
pub fn reflow_comment_sites(view: EditView<'_>) -> CommentSites {
    let text = view.text();
    CommentSites::new(
        text,
        regions(&view)
            .iter()
            .flat_map(|region| region.lines.iter())
            .map(|line| text.lines().indent_end(line))
            .collect(),
    )
}

/// Reflow the lines each selection touches to `opts.width`. A region whose
/// text changes is selected whole afterwards; a region that keeps its text
/// keeps its selections.
///
/// `comments` gives the line comment marker at each site
/// [`reflow_comment_sites`] lists for the selections of `state`.
///
/// # Panics
/// Panics if `comments` were resolved for another text, or lack a site
/// this reads.
pub fn reflow_lines(
    state: EditState,
    comments: &SiteComments,
    opts: ReflowOpts,
) -> Result<Edited, ReflowRefusal> {
    let view = state.view();
    let text = state.text();
    comments.check_version(text.version(), "reflow_lines");
    let regions = regions(&view);
    // Computed before the edit so that text already reflowed records no
    // undo step and leaves a clean buffer clean.
    let reflowed: Vec<Option<String>> = regions
        .iter()
        .map(|region| {
            let new = reflow_region(text, region.lines, comments, opts);
            let range = text.lines().span(region.lines.start, region.lines.end);
            let old = String::from(text.slice(range.chars()));
            (new != old).then_some(new)
        })
        .collect();
    if reflowed.iter().all(Option::is_none) {
        return Err(ReflowRefusal::AlreadyReflowed);
    }
    Ok(edit(&state, |builder| {
        let mut landings = Vec::new();
        let mut primary = 0;
        for (region, new) in regions.iter().zip(&reflowed) {
            match new {
                Some(new) => {
                    if region.selections.iter().any(|sel| sel.is_primary()) {
                        primary = landings.len();
                    }
                    let range = text.lines().span(region.lines.start, region.lines.end);
                    let mark = builder.replace(range, new);
                    landings.push(Landing::covering(mark, Facing::Forward));
                }
                None => {
                    for sel in &region.selections {
                        if sel.is_primary() {
                            primary = landings.len();
                        }
                        landings.push(Landing::kept(sel.selection()));
                    }
                }
            }
        }
        Landings::new(landings, primary)
    }))
}

/// A line split where its words start.
struct LineParts {
    /// The indent, the comment marker, the quote markers and the list
    /// marker, each with the blanks after it.
    prefix: String,
    /// Where the list marker starts in `prefix`, on a list item.
    item_at: Option<usize>,
    marker: Option<String>,
    quote_depth: usize,
    /// The text after the prefix: empty on a blank line.
    body: String,
}

impl LineParts {
    /// Whether this line goes on with the paragraph `first` starts.
    fn continues(&self, first: &LineParts) -> bool {
        self.item_at.is_none()
            && self.marker == first.marker
            && self.quote_depth == first.quote_depth
    }

    /// The prefix with its list marker and the blanks after it turned to
    /// spaces, so a later line starts under the item's text.
    fn hanging(&self, tab_width: u8) -> Cow<'_, str> {
        let Some(at) = self.item_at else {
            return Cow::Borrowed(&self.prefix);
        };
        let (lead, item) = self.prefix.split_at(at);
        let col = str_width(lead, 0, tab_width);
        Cow::Owned(format!(
            "{lead}{}",
            " ".repeat(str_width(item, col, tab_width))
        ))
    }
}

fn line_parts(text: &BufferText, line: ContentLine, comments: &SiteComments) -> LineParts {
    let newline = text.lines().newline(line);
    let indent_end = text.lines().indent_end(line);
    let marker = comments.marker_at(indent_end).map(CommentMarker::range);
    let body_start = match marker {
        Some(marker) => next_nonblank(text, marker.end(), newline.into()).unwrap_or(newline),
        None => indent_end,
    };
    let piece = |from: ClusterStart, to: ClusterStart| {
        String::from(text.slice(ExclusiveRange::new(from.offset(), to.offset())))
    };
    let lead = piece(text.lines().start(line), body_start);
    let rest = piece(body_start, newline);
    let markers = leading_markers(&rest);
    LineParts {
        prefix: format!("{lead}{}", &rest[..markers.body_at]),
        item_at: markers.item_at.map(|at| lead.len() + at),
        marker: marker.map(|marker| String::from(text.slice(marker.chars()))),
        quote_depth: markers.quote_depth,
        body: rest[markers.body_at..].to_owned(),
    }
}

/// The quote and list markers that start a line's text.
struct LeadingMarkers {
    quote_depth: usize,
    /// Where the list marker starts.
    item_at: Option<usize>,
    /// Where the text after the markers and their blanks starts.
    body_at: usize,
}

/// The markers at the start of `text`, which starts with a non-blank or is
/// empty.
fn leading_markers(text: &str) -> LeadingMarkers {
    let mut quote_depth = 0;
    let mut at = 0;
    loop {
        let word_end = text[at..]
            .find(is_space_char)
            .map_or(text.len(), |len| at + len);
        let word = &text[at..word_end];
        let next = text[word_end..]
            .find(|c| !is_space_char(c))
            .map_or(text.len(), |len| word_end + len);
        if is_quote_marker(word) {
            quote_depth += word.len();
            at = next;
        } else {
            let item_at = is_list_marker(word).then_some(at);
            let body_at = if item_at.is_some() { next } else { at };
            return LeadingMarkers {
                quote_depth,
                item_at,
                body_at,
            };
        }
    }
}

fn is_quote_marker(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|b| b == b'>')
}

fn is_list_marker(word: &str) -> bool {
    matches!(word, "-" | "*" | "+")
        || word.strip_suffix(['.', ')']).is_some_and(|number| {
            (1..=9).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit())
        })
}

/// The text `lines` reflow to, each line with its `\n`.
fn reflow_region(
    text: &BufferText,
    lines: InclusiveRange<ContentLine>,
    comments: &SiteComments,
    opts: ReflowOpts,
) -> String {
    let mut out = String::new();
    let mut paragraph: Vec<LineParts> = Vec::new();
    for line in lines.iter() {
        let parts = line_parts(text, line, comments);
        if parts.body.is_empty() {
            fill(&paragraph, opts, &mut out);
            paragraph.clear();
            out.push_str(&parts.prefix);
            out.push('\n');
            continue;
        }
        if paragraph
            .first()
            .is_some_and(|first| !parts.continues(first))
        {
            fill(&paragraph, opts, &mut out);
            paragraph.clear();
        }
        paragraph.push(parts);
    }
    fill(&paragraph, opts, &mut out);
    out
}

/// Append `paragraph`'s words to `out`, filled greedily to `opts.width`.
fn fill(paragraph: &[LineParts], opts: ReflowOpts, out: &mut String) {
    let Some(first) = paragraph.first() else {
        return;
    };
    let later_prefix = paragraph.get(1).map_or_else(
        || first.hanging(opts.tab_width),
        |second| Cow::Borrowed(second.prefix.as_str()),
    );
    // A marker word joins the word before it, so no wrapped line starts with
    // one and reads as a list item or a quote.
    let mut words: Vec<String> = Vec::new();
    for word in paragraph
        .iter()
        .flat_map(|line| line.body.split([' ', '\t']))
        .filter(|word| !word.is_empty())
    {
        match words.last_mut() {
            Some(last) if is_quote_marker(word) || is_list_marker(word) => {
                last.push(' ');
                last.push_str(word);
            }
            _ => words.push(word.to_owned()),
        }
    }
    let width = opts.width.get();
    out.push_str(&first.prefix);
    let mut col = str_width(&first.prefix, 0, opts.tab_width);
    let mut line_has_word = false;
    for word in &words {
        if line_has_word {
            if col + 1 + str_width(word, col + 1, opts.tab_width) > width {
                out.push('\n');
                out.push_str(&later_prefix);
                col = str_width(&later_prefix, 0, opts.tab_width);
            } else {
                out.push(' ');
                col += 1;
            }
        }
        out.push_str(word);
        col += str_width(word, col, opts.tab_width);
        line_has_word = true;
    }
    out.push('\n');
}
