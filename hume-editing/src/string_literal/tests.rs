use pretty_assertions::assert_eq;

use super::*;

fn chars((start, end): (usize, usize)) -> ExclusiveRange<CharOffset> {
    ExclusiveRange::new(CharOffset::new(start), CharOffset::new(end))
}

/// A literal's quote char and the `(start, end)` chars of its opening and
/// closing quotes.
type Quotes = (char, (usize, usize), (usize, usize));

/// The quotes of the string a parse finds at the chars `span` of `source`,
/// with `content` when it marks the chars between its delimiters.
fn quotes(source: &str, span: (usize, usize), content: Option<(usize, usize)>) -> Option<Quotes> {
    let text = BufferText::from(source);
    let bounds = |quotes: ExclusiveRange<CharOffset>| (quotes.start.index(), quotes.end.index());
    StringLiteral::resolve(&text, chars(span), content.map(chars)).map(|literal| {
        (
            literal.quote(),
            bounds(literal.open()),
            bounds(literal.close()),
        )
    })
}

#[test]
fn marked_content_gives_the_quote_runs_on_each_side_of_it() {
    for (source, span, content, expected) in [
        ("\"abc\"\n", (0, 5), (1, 4), ('"', (0, 1), (4, 5))),
        ("x = 'a'\n", (4, 7), (5, 6), ('\'', (4, 5), (6, 7))),
        ("b\"abc\"\n", (0, 6), (2, 5), ('"', (1, 2), (5, 6))),
        ("r#\"x\"y\"#\n", (0, 8), (3, 6), ('"', (2, 3), (6, 7))),
        ("\"\"\"abc\"\"\"\n", (0, 9), (3, 6), ('"', (0, 3), (6, 9))),
        ("\"\"\"\"a\"\"\"\n", (0, 8), (3, 5), ('"', (0, 3), (5, 8))),
        ("\"\"\n", (0, 2), (1, 1), ('"', (0, 1), (1, 2))),
    ] {
        assert_eq!(
            quotes(source, span, Some(content)),
            Some(expected),
            "{source:?}"
        );
    }
}

#[test]
fn a_quote_run_stops_at_the_span_s_edges() {
    assert_eq!(
        quotes("\"\"a\"\n", (1, 4), Some((2, 3))),
        Some(('"', (1, 2), (3, 4)))
    );
    assert_eq!(
        quotes("\"a\"\"\n", (0, 3), Some((1, 2))),
        Some(('"', (0, 1), (2, 3)))
    );
}

#[test]
fn unmarked_content_lies_inside_one_quote_or_three_past_any_affix() {
    for (source, span, expected) in [
        ("\"abc\"\n", (0, 5), ('"', (0, 1), (4, 5))),
        ("'it'\n", (0, 4), ('\'', (0, 1), (3, 4))),
        ("r#\"x\"y\"#\n", (0, 8), ('"', (2, 3), (6, 7))),
        ("\"\"\"abc\"\"\"\n", (0, 9), ('"', (0, 3), (6, 9))),
        ("\"\"\"\"a\"\"\"\"\n", (0, 9), ('"', (0, 3), (6, 9))),
        ("\"\"\n", (0, 2), ('"', (0, 1), (1, 2))),
        ("\"\"\"\"\"\"\n", (0, 6), ('"', (0, 3), (3, 6))),
    ] {
        assert_eq!(quotes(source, span, None), Some(expected), "{source:?}");
    }
}

#[test]
fn an_unmarked_span_with_no_quote_at_each_end_is_no_literal() {
    for (source, span) in [
        (":foo\n", (0, 4)),
        ("<stdio.h>\n", (0, 9)),
        ("\"abc\n", (0, 4)),
        ("\"a b\n", (0, 4)),
        ("abc\n", (0, 3)),
        ("\"\n", (0, 1)),
    ] {
        assert_eq!(quotes(source, span, None), None, "{source:?}");
    }
}

#[test]
fn marked_content_with_no_quote_on_a_side_is_no_literal() {
    for (source, span, content) in [
        ("x abc\n", (2, 5), (2, 5)),
        ("\"abc\n", (0, 4), (1, 4)),
        ("\"ab\\ncd\"\n", (0, 8), (3, 5)),
    ] {
        assert_eq!(quotes(source, span, Some(content)), None, "{source:?}");
    }
}

#[test]
fn around_runs_from_the_first_opening_quote_to_the_last_closing_one() {
    let text = BufferText::from("r#\"x\"y\"#\n");
    let literal = StringLiteral::resolve(&text, chars((0, 8)), None).expect("a raw string");
    assert_eq!(literal.around(), chars((2, 7)));
}

#[test]
#[should_panic(expected = "lies within its span")]
fn content_reaching_past_its_span_panics() {
    quotes("\"abc\" x\n", (0, 5), Some((1, 6)));
}
