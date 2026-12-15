use hume_editing::selection::SelectionSet;
use hume_editing::state::EditState;
use hume_editing::string_literal::StringLiteral;
use hume_editing::text::BufferText;
use hume_rope::offset::{CharOffset, ExclusiveRange};

use super::{around_quote, inner_quote};
use crate::MotionMode;
use crate::pair::ParsedStrings;

mod argument;
mod bracket;
mod corpus;
mod line;
mod paragraph;
mod quote;
mod tag;
mod word;

/// A string a parser finds at the chars `span`, with the chars between its
/// delimiters when the parse marks them.
#[derive(Clone, Copy)]
struct Parsed {
    span: (usize, usize),
    content: Option<(usize, usize)>,
}

/// A string at the chars `start..end` whose parse marks no content.
fn unmarked(start: usize, end: usize) -> Parsed {
    Parsed {
        span: (start, end),
        content: None,
    }
}

/// A string at the chars `span` whose parse marks `content`.
fn marked(span: (usize, usize), content: (usize, usize)) -> Parsed {
    Parsed {
        span,
        content: Some(content),
    }
}

fn chars((start, end): (usize, usize)) -> ExclusiveRange<CharOffset> {
    ExclusiveRange::new(CharOffset::new(start), CharOffset::new(end))
}

/// `inner_quote` with `quote`, where no parser finds a string.
fn inner(quote: char) -> impl Fn((BufferText, SelectionSet)) -> Option<EditState> {
    quote_object(inner_quote, quote, &[])
}

/// `around_quote` with `quote`, where no parser finds a string.
fn around(quote: char) -> impl Fn((BufferText, SelectionSet)) -> Option<EditState> {
    quote_object(around_quote, quote, &[])
}

/// `inner_quote` with `quote`, where a parser finds `strings`.
fn inner_in(
    quote: char,
    strings: &[Parsed],
) -> impl Fn((BufferText, SelectionSet)) -> Option<EditState> {
    quote_object(inner_quote, quote, strings)
}

/// `around_quote` with `quote`, where a parser finds `strings`.
fn around_in(
    quote: char,
    strings: &[Parsed],
) -> impl Fn((BufferText, SelectionSet)) -> Option<EditState> {
    quote_object(around_quote, quote, strings)
}

/// `object` with `quote` in Move mode on the state an `assert_state!` hands
/// it, where a parser finds `strings`, each a literal of the text when it is
/// a quoted string.
fn quote_object(
    object: fn(EditState, MotionMode, char, &ParsedStrings<'_>) -> Option<EditState>,
    quote: char,
    strings: &[Parsed],
) -> impl Fn((BufferText, SelectionSet)) -> Option<EditState> + use<> {
    let strings = strings.to_vec();
    move |(text, sels)| {
        let literals: Vec<StringLiteral> = strings
            .iter()
            .filter_map(|parsed| {
                StringLiteral::resolve(&text, chars(parsed.span), parsed.content.map(chars))
            })
            .collect();
        let reaching_into = |window: ExclusiveRange<CharOffset>| {
            literals
                .iter()
                .copied()
                .filter(|literal| literal.around().intersection(window).is_some())
                .collect()
        };
        object(
            test_fixtures::testing::state(text, sels),
            MotionMode::Move,
            quote,
            &reaching_into,
        )
    }
}
