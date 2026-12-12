//! How inline elements draw.

use super::*;

#[test]
fn emphasis_strikethrough_and_code_span_delimiters_are_hidden_revealing_over_their_construct() {
    // One paragraph: "x *a*\n" 0..6, "**b\n" 6..10, "c** ~~d~~ `e`\n"
    // 10..24. `*a*` lies on line 0, the strong emphasis on lines 1 and 2,
    // the strikethrough (two nested ones, a delimiter each side) and the
    // code span on line 2.
    let (p, bid) = rendered("x *a*\n**b\nc** ~~d~~ `e`\n");
    assert_eq!(
        p.conceals(bid),
        [
            hidden(2, 3).revealing(0, 6),
            hidden(4, 5).revealing(0, 6),
            hidden(6, 7).revealing(6, 24),
            hidden(7, 8).revealing(6, 24),
            hidden(11, 12).revealing(6, 24),
            hidden(12, 13).revealing(6, 24),
            hidden(14, 15).revealing(10, 24),
            hidden(15, 16).revealing(10, 24),
            hidden(17, 18).revealing(10, 24),
            hidden(18, 19).revealing(10, 24),
            hidden(20, 21).revealing(10, 24),
            hidden(22, 23).revealing(10, 24),
        ]
    );
    assert_eq!(p.bands(bid), []);
    assert_eq!(p.highlights(bid), []);
}

#[test]
fn strong_emphasis_around_emphasis_hides_every_delimiter() {
    // "***a***\n" 0..8: both spans take line 0, so every `*` reveals over it.
    let (p, bid) = rendered("***a***\n");
    assert_eq!(
        p.conceals(bid),
        [
            hidden(0, 1).revealing(0, 8),
            hidden(1, 2).revealing(0, 8),
            hidden(2, 3).revealing(0, 8),
            hidden(4, 5).revealing(0, 8),
            hidden(5, 6).revealing(0, 8),
            hidden(6, 7).revealing(0, 8),
        ]
    );
}

#[test]
fn inline_link_shows_its_text_only() {
    // `[t](http://x "ti")` 0..18 keeps `t` at 1; `![i](y)` 19..26 keeps
    // `i` at 21.
    let (p, bid) = rendered("[t](http://x \"ti\") ![i](y)\n");
    assert_eq!(
        p.conceals(bid),
        [hidden(0, 1), hidden(2, 18), hidden(19, 21), hidden(22, 26)]
    );
}

#[test]
fn reference_links_show_their_text_only() {
    // `[t][r]` 0..6 keeps `t` at 1; `[c][]` 7..12 keeps `c` at 8.
    let (p, bid) = rendered("[t][r] [c][]\n\n[r]: u\n[c]: v\n");
    assert_eq!(
        p.conceals(bid),
        [hidden(0, 1), hidden(2, 6), hidden(7, 8), hidden(9, 12)]
    );
}

#[test]
fn shortcut_link_stays_raw() {
    // `[s]` 0..3 has a definition and stays raw; `[t](u)` 4..10 is the
    // inline link beside it.
    let (p, bid) = rendered("[s] [t](u)\n\n[s]: v\n");
    assert_eq!(p.conceals(bid), [hidden(4, 5), hidden(6, 10)]);
}

#[test]
fn autolink_hides_its_brackets() {
    // `<http://a.b>` 0..12, `<me@x.y>` 13..21.
    let (p, bid) = rendered("<http://a.b> <me@x.y>\n");
    assert_eq!(
        p.conceals(bid),
        [hidden(0, 1), hidden(11, 12), hidden(13, 14), hidden(20, 21)]
    );
}

#[test]
fn backslash_escape_hides_the_backslash() {
    // `\*x\*`: backslashes at 0 and 3.
    let (p, bid) = rendered("\\*x\\*\n");
    assert_eq!(p.conceals(bid), [hidden(0, 1), hidden(3, 4)]);
}

/// `cases` joined by single spaces into one line, and the replacement each
/// one is expected to get, at its offset in that line.
fn entity_line(cases: &[(&str, Option<&str>)]) -> (String, Vec<Conceal>) {
    let mut expected = Vec::new();
    let mut at = 0;
    for (source, text) in cases {
        if let Some(text) = text {
            expected.push(replaced(at, at + source.len(), text, None));
        }
        at += source.len() + 1;
    }
    let line = cases.iter().map(|(source, _)| *source).collect::<Vec<_>>();
    (format!("{}\n", line.join(" ")), expected)
}

#[test]
fn entities_are_replaced() {
    let mut p = preview();
    let (text, expected) = entity_line(&[
        ("&amp;", Some("&")),
        ("&lt;", Some("<")),
        ("&gt;", Some(">")),
        ("&quot;", Some("\"")),
        ("&apos;", Some("'")),
        ("&nbsp;", Some("\u{a0}")),
        ("&copy;", Some("©")),
        ("&reg;", Some("®")),
        ("&trade;", Some("™")),
        ("&mdash;", Some("—")),
        ("&ndash;", Some("–")),
        ("&hellip;", Some("…")),
        ("&#65;", Some("A")),
        ("&#x41;", Some("A")),
        ("&#X41;", Some("A")),
    ]);
    let bid = p.open("a.md", &text);
    p.render();
    assert_eq!(p.conceals(bid), expected);
}

#[test]
fn unknown_or_control_entities_stay_raw() {
    let mut p = preview();
    // `&euro;` is an entity outside the plugin's table; the numeric ones
    // name a line break, NUL, a C1 control, a surrogate and a value past
    // the last code point.
    let (text, expected) = entity_line(&[
        ("&#65;", Some("A")),
        ("&bogus;", None),
        ("&euro;", None),
        ("&#10;", None),
        ("&#0;", None),
        ("&#x9F;", None),
        ("&#xD800;", None),
        ("&#1114112;", None),
    ]);
    let bid = p.open("a.md", &text);
    p.render();
    assert_eq!(p.conceals(bid), expected);
}

#[test]
fn todo_footnote_note_and_dash_task_set_no_link_conceal() {
    // "[TODO] [^1] [x](u)\n" 0..19 with the inline link at 12..18, "\n"
    // 19, "> [!NOTE]\n" 20..30, "\n" 30, "- [-] item\n" 31..42.
    let (p, bid) = rendered("[TODO] [^1] [x](u)\n\n> [!NOTE]\n\n- [-] item\n");
    assert_eq!(
        p.conceals(bid),
        [
            hidden(12, 13),
            hidden(14, 18),
            replaced(20, 21, "┃", Some("markup.quote")),
            replaced(31, 32, "•", None),
        ]
    );
}

#[test]
fn nested_constructs_set_without_an_overlap_error() {
    // "[**b** x](u\* \"&amp;\")\n" 0..23: bold inside the link text, an
    // escape (11..13) and an entity (15..20) inside the hidden tail 8..22.
    // "[![i](y)](u)\n" 23..36: an image as the link's whole text.
    let (p, bid) = rendered("[**b** x](u\\* \"&amp;\")\n[![i](y)](u)\n");
    assert_eq!(
        p.conceals(bid),
        [
            hidden(0, 1),
            hidden(1, 2).revealing(0, 23),
            hidden(2, 3).revealing(0, 23),
            hidden(4, 5).revealing(0, 23),
            hidden(5, 6).revealing(0, 23),
            hidden(8, 22),
            hidden(23, 24),
            hidden(24, 26),
            hidden(27, 31),
            hidden(31, 35),
        ]
    );
}
