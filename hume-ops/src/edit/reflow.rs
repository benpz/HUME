//! `:reflow`: refill the paragraphs of the lines each selection touches so
//! no line is wider than a width.
//!
//! A line's prefix is its indent, then its comment marker (a line comment
//! token, or the `*` leader of a line inside a block comment), any quote
//! markers (runs of `>`) and at most one list marker (`-`, `*`, `+`, or one
//! to nine digits then `.` or `)`) or heading marker (one to six `#`), each
//! with the blanks after it. These blanks are the ones indentation counts,
//! no-break and ideographic spaces included. A paragraph is a run of lines
//! that share one comment marker, or none, and one quote depth, and a list
//! item starts a new one. A line with nothing after its prefix, and a
//! heading, separates paragraphs and stays as it is.
//!
//! A paragraph's words are its text after each line's prefix, split at
//! spaces and tabs and filled greedily. A word stays with the word before
//! it when a wrapped line starting with it would read another prefix: a
//! quote, list or heading marker, a line comment token, or a comment marker
//! it lengthens. The first line keeps its own prefix and every later line
//! takes the second line's. A one-line paragraph continues at its own
//! prefix, with a list item's marker turned to spaces, so a hanging indent
//! survives. A word wider than the room after the prefix sits alone on its
//! line, never broken.

use std::borrow::Cow;
use std::num::NonZeroUsize;

use hume_core::{LineCommentTokens, is_space_char};
use hume_editing::edit::{Edited, Landing, Landings, edit};
use hume_editing::selection::{EditView, Facing};
use hume_editing::state::EditState;
use hume_editing::text::BufferText;
use hume_rope::cluster::ClusterStart;
use hume_rope::line::ContentLine;
use hume_rope::offset::{ExclusiveRange, InclusiveRange};
use hume_rope::width::str_width;
use unicode_segmentation::UnicodeSegmentation;

use super::comment::{CommentMarker, CommentSites, SiteComments, may_read_another_marker};
use super::line_groups;

/// How [`reflow_lines`] measures a line.
#[derive(Debug, Clone, Copy)]
pub struct ReflowOpts {
    /// The widest a reflowed line may be, in display columns.
    pub width: NonZeroUsize,
    /// Columns between tab stops, for a prefix that holds a tab.
    pub tab_width: u8,
}

/// Where [`reflow_lines`] reads a comment marker for the selections of
/// `view`: the indent end of every line they touch.
pub fn reflow_comment_sites(view: EditView<'_>) -> CommentSites {
    let text = view.text();
    CommentSites::new(
        text,
        line_groups(&view)
            .iter()
            .flat_map(|group| group.lines.iter())
            .map(|line| text.lines().indent_end(line))
            .collect(),
    )
}

/// Reflow the lines each selection touches to `opts.width`. A region whose
/// text changes is selected whole afterwards; a region that keeps its text
/// keeps its selections, so text already reflowed comes back unchanged.
///
/// `comments` gives the comment marker at each site
/// [`reflow_comment_sites`] lists for the selections of `state`.
///
/// # Panics
/// Panics if `comments` were resolved for another text, or lack a site
/// this reads.
pub fn reflow_lines(state: EditState, comments: &SiteComments, opts: ReflowOpts) -> Edited {
    let view = state.view();
    let text = state.text();
    comments.check_version(text.version(), "reflow_lines");
    edit(&state, |builder| {
        let mut landings = Vec::new();
        let mut primary = 0;
        for region in line_groups(&view) {
            let span = text.lines().span(region.lines.start, region.lines.end);
            let new = reflow_region(text, region.lines, comments, opts);
            if text.slice(span.chars()) == new.as_str() {
                for sel in &region.selections {
                    if sel.is_primary() {
                        primary = landings.len();
                    }
                    landings.push(Landing::kept(sel.selection()));
                }
            } else {
                if region.selections.iter().any(|sel| sel.is_primary()) {
                    primary = landings.len();
                }
                let mark = builder.replace(span, &new);
                landings.push(Landing::covering(mark, Facing::Forward));
            }
        }
        Landings::new(landings, primary)
    })
}

/// A line split where its words start.
struct LineParts<'c> {
    /// The indent, the comment marker, the quote markers and the list or
    /// heading marker, each with the blanks after it.
    prefix: String,
    /// Where the list marker starts in `prefix`, on a list item.
    item_at: Option<usize>,
    heading: bool,
    marker: Option<CommentMarker>,
    /// The line comment tokens of the language at the line's indent end.
    tokens: Option<&'c LineCommentTokens>,
    quote_depth: usize,
    /// The text after the prefix: empty on a blank line.
    body: String,
}

impl LineParts<'_> {
    /// Whether this line separates paragraphs and stays as it is: it holds
    /// nothing after its prefix, or it is a heading.
    fn stays(&self) -> bool {
        self.body.is_empty() || self.heading
    }

    /// Whether this line goes on with the paragraph `first` starts.
    fn continues(&self, first: &LineParts<'_>, text: &BufferText) -> bool {
        let same_marker = match (self.marker, first.marker) {
            (Some(marker), Some(first)) => marker.same_text(first, text),
            (marker, first) => marker.is_none() && first.is_none(),
        };
        self.item_at.is_none() && same_marker && self.quote_depth == first.quote_depth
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

fn line_parts<'c>(
    text: &BufferText,
    line: ContentLine,
    comments: &'c SiteComments,
) -> LineParts<'c> {
    let newline = text.lines().newline(line);
    let indent_end = text.lines().indent_end(line);
    let marker = comments.marker_at(indent_end);
    let body_start = match marker {
        Some(marker) => marker.text_start(text, newline),
        None => indent_end,
    };
    let piece = |from: ClusterStart, to: ClusterStart| {
        String::from(text.slice(ExclusiveRange::new(from.offset(), to.offset())))
    };
    let mut prefix = piece(text.lines().start(line), body_start);
    let mut body = piece(body_start, newline);
    let markers = leading_markers(&body);
    let item_at = markers.item_at.map(|at| prefix.len() + at);
    prefix.push_str(&body[..markers.body_at]);
    body.drain(..markers.body_at);
    LineParts {
        prefix,
        item_at,
        heading: markers.heading,
        marker,
        tokens: comments.line_tokens_at(indent_end),
        quote_depth: markers.quote_depth,
        body,
    }
}

/// The quote, list and heading markers that start a line's text.
struct LeadingMarkers {
    quote_depth: usize,
    /// Where the list marker starts.
    item_at: Option<usize>,
    /// A `#` to `######` marker starts the text after the quote markers.
    heading: bool,
    /// Where the text after the markers and their blanks starts.
    body_at: usize,
}

impl LeadingMarkers {
    /// Whether a line starting this way reads a marker.
    fn any(&self) -> bool {
        self.quote_depth > 0 || self.item_at.is_some() || self.heading
    }
}

/// The markers at the start of `text`. Text that starts with a blank has
/// none.
fn leading_markers(text: &str) -> LeadingMarkers {
    let mut quote_depth = 0;
    let mut at = 0;
    loop {
        let word_end = run_end(text, at, false);
        let word = &text[at..word_end];
        let next = run_end(text, word_end, true);
        if is_quote_marker(word) {
            quote_depth += word.len();
            at = next;
        } else {
            let item_at = is_list_marker(word).then_some(at);
            let heading = is_heading_marker(word);
            let body_at = if item_at.is_some() || heading {
                next
            } else {
                at
            };
            return LeadingMarkers {
                quote_depth,
                item_at,
                heading,
                body_at,
            };
        }
    }
}

/// Where the run of clusters from `at` that are blank, or not blank, ends.
/// A cluster is blank when its first char is, the rule indentation uses.
fn run_end(text: &str, at: usize, blank: bool) -> usize {
    text[at..]
        .grapheme_indices(true)
        .find(|(_, cluster)| cluster.starts_with(is_space_char) != blank)
        .map_or(text.len(), |(len, _)| at + len)
}

/// The words of `body`: the runs between clusters that are one space or one
/// tab, so a space carrying a combining mark stays inside its word.
fn words(body: &str) -> impl Iterator<Item = &str> {
    let mut start = 0;
    body.grapheme_indices(true)
        .filter(|&(_, cluster)| matches!(cluster, " " | "\t"))
        .map(|(at, cluster)| (at, at + cluster.len()))
        .chain(std::iter::once((body.len(), body.len())))
        .filter_map(move |(at, end)| {
            let word = &body[start..at];
            start = end;
            (!word.is_empty()).then_some(word)
        })
}

fn is_quote_marker(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|b| b == b'>')
}

fn is_heading_marker(word: &str) -> bool {
    (1..=6).contains(&word.len()) && word.bytes().all(|b| b == b'#')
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
        if parts.stays() {
            fill(&paragraph, opts, &mut out);
            paragraph.clear();
            out.push_str(&parts.prefix);
            out.push_str(&parts.body);
            out.push('\n');
            continue;
        }
        if paragraph
            .first()
            .is_some_and(|first| !parts.continues(first, text))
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
fn fill(paragraph: &[LineParts<'_>], opts: ReflowOpts, out: &mut String) {
    let Some(first) = paragraph.first() else {
        return;
    };
    let (later, later_prefix) = match paragraph.get(1) {
        Some(second) => (second, Cow::Borrowed(second.prefix.as_str())),
        None => (first, first.hanging(opts.tab_width)),
    };
    let lead = &later_prefix[run_end(&later_prefix, 0, true)..];
    let words: Vec<&str> = paragraph
        .iter()
        .flat_map(|line| words(&line.body))
        .collect();
    let width = opts.width.get();
    let later_width = str_width(&later_prefix, 0, opts.tab_width);
    out.push_str(&first.prefix);
    let mut col = str_width(&first.prefix, 0, opts.tab_width);
    // A word joins the word before it when a wrapped line starting with it
    // would read another prefix than `later_prefix`.
    let groups = words.chunk_by(|_, word| {
        leading_markers(word).any()
            || later
                .tokens
                .is_some_and(|tokens| may_read_another_marker(lead, word, tokens))
    });
    for (index, group) in groups.enumerate() {
        // A word holds no tab, so its width does not depend on its column.
        let group_width = group
            .iter()
            .map(|word| str_width(word, 0, opts.tab_width))
            .sum::<usize>()
            + group.len()
            - 1;
        if index > 0 {
            if col + 1 + group_width > width {
                out.push('\n');
                out.push_str(&later_prefix);
                col = later_width;
            } else {
                out.push(' ');
                col += 1;
            }
        }
        for (at, word) in group.iter().enumerate() {
            if at > 0 {
                out.push(' ');
            }
            out.push_str(word);
        }
        col += group_width;
    }
    out.push('\n');
}
