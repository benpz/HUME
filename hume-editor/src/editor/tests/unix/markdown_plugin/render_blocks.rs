//! How headings, lists, quotes, rules and fences draw.

use super::*;

// ── Headings ──────────────────────────────────────────────────────────

#[test]
fn plugin_activates_on_a_markdown_buffer_with_no_events_clause() {
    let (p, bid) = rendered("# Title\n");
    assert_eq!(p.conceal_starts(bid), [0]);
}

#[test]
fn atx_heading_marker_becomes_its_level_with_band_and_text_highlight() {
    // Line starts: 0, 4, 9, 15, 22, 30; each marker is followed by one
    // space and a one-letter text.
    let (p, bid) = rendered("# a\n## b\n### c\n#### d\n##### e\n###### f\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "⠈▌", Some("markup.heading.1.marker")),
            replaced(4, 6, "⠘▌", Some("markup.heading.2.marker")),
            replaced(9, 12, "⠸▌", Some("markup.heading.3.marker")),
            replaced(15, 19, "⠹▌", Some("markup.heading.4.marker")),
            replaced(22, 27, "⠻▌", Some("markup.heading.5.marker")),
            replaced(30, 36, "⠿▌", Some("markup.heading.6.marker")),
        ]
    );
    assert_eq!(
        p.bands(bid),
        (1..=6)
            .map(|n| band(n - 1, &format!("markup.heading.{n}.line")))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        p.highlights(bid),
        [
            highlight(2, 3, "markup.heading.1.text"),
            highlight(7, 8, "markup.heading.2.text"),
            highlight(13, 14, "markup.heading.3.text"),
            highlight(20, 21, "markup.heading.4.text"),
            highlight(28, 29, "markup.heading.5.text"),
            highlight(37, 38, "markup.heading.6.text"),
        ]
    );
}

#[test]
fn setext_heading_gets_its_glyph_and_underline_rule() {
    // "Title\n" 0..6, "=====\n" 6..12, "\n" 12, "Sub\n" 13..17, "---\n" 17..21.
    let (p, bid) = rendered("Title\n=====\n\nSub\n---\n");
    assert_eq!(
        p.conceals(bid),
        [
            inserted(0, "⠈▌ ", "markup.heading.1.marker").revealing(0, 12),
            replaced(6, 11, "────────", Some("punctuation.special")).revealing(0, 12),
            inserted(13, "⠘▌ ", "markup.heading.2.marker").revealing(13, 21),
            replaced(17, 20, "──────", Some("punctuation.special")).revealing(13, 21),
        ]
    );
    assert_eq!(
        p.bands(bid),
        [
            band(0, "markup.heading.1.line"),
            band(1, "markup.heading.1.line"),
            band(3, "markup.heading.2.line"),
            band(4, "markup.heading.2.line"),
        ]
    );
    assert_eq!(
        p.highlights(bid),
        [
            highlight(0, 5, "markup.heading.1.text"),
            highlight(13, 16, "markup.heading.2.text"),
        ]
    );
}

#[test]
fn an_indented_setext_heading_gets_its_glyph_and_rule_after_the_indent() {
    // "  Title\n" 0..8, "  =====\n" 8..16.
    let (p, bid) = rendered("  Title\n  =====\n");
    assert_eq!(
        p.conceals(bid),
        [
            inserted(2, "⠈▌ ", "markup.heading.1.marker").revealing(0, 16),
            replaced(10, 15, "────────", Some("punctuation.special")).revealing(0, 16),
        ]
    );
}

#[test]
fn an_indented_atx_heading_gets_its_glyph_after_the_indent() {
    // "  # a\n": the marker node takes the two leading blanks, 0..3.
    let (p, bid) = rendered("  # a\n");
    assert_eq!(
        p.conceals(bid),
        [replaced(2, 3, "⠈▌", Some("markup.heading.1.marker"))]
    );
}

#[test]
fn a_setext_heading_draws_its_glyph_and_underline_rule() {
    let mut p = preview();
    p.open_marked("a.md", "Title\n=====\n\n-[Body]>\n");
    p.render();
    insta::assert_snapshot!(p.snapshot());
}

#[test]
fn a_setext_heading_in_a_quote_gets_its_glyph_and_rule() {
    // "> Title\n" 0..8, "> ===\n" 8..14.
    let (p, bid) = rendered("> Title\n> ===\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "┃", Some("markup.quote")),
            inserted(2, "⠈▌ ", "markup.heading.1.marker").revealing(0, 14),
            replaced(8, 9, "┃", Some("markup.quote")),
            replaced(10, 13, "──────", Some("punctuation.special")).revealing(0, 14),
        ]
    );
    assert_eq!(
        p.bands(bid),
        [
            band(0, "markup.heading.1.line"),
            band(1, "markup.heading.1.line"),
        ]
    );
    assert_eq!(
        p.highlights(bid),
        [highlight(2, 7, "markup.heading.1.text")]
    );
}

#[test]
fn a_setext_heading_in_a_list_gets_its_glyph_and_rule() {
    // "- Title\n" 0..8, "  ---\n" 8..14.
    let (p, bid) = rendered("- Title\n  ---\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "•", None),
            inserted(2, "⠘▌ ", "markup.heading.2.marker").revealing(0, 14),
            replaced(10, 13, "──────", Some("punctuation.special")).revealing(0, 14),
        ]
    );
    assert_eq!(
        p.bands(bid),
        [
            band(0, "markup.heading.2.line"),
            band(1, "markup.heading.2.line"),
        ]
    );
    assert_eq!(
        p.highlights(bid),
        [highlight(2, 7, "markup.heading.2.text")]
    );
}

// ── Lists and quotes ──────────────────────────────────────────────────

#[test]
fn bullet_becomes_a_dot() {
    // "- a\n" 0..4, "* b\n" 4..8, "+ c\n" 8..12, "1. d\n" 12..17: the
    // ordered marker stays raw.
    let (p, bid) = rendered("- a\n* b\n+ c\n1. d\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "•", None),
            replaced(4, 5, "•", None),
            replaced(8, 9, "•", None),
        ]
    );
}

#[test]
fn nested_bullets_become_dots() {
    // "- a\n" 0..4, "  - b\n" 4..10, "    - c\n" 10..18: each `-` becomes
    // the dot, its indentation stays.
    let (p, bid) = rendered("- a\n  - b\n    - c\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "•", None),
            replaced(6, 7, "•", None),
            replaced(14, 15, "•", None),
        ]
    );
}

#[test]
fn a_bullet_indented_past_its_parent_becomes_a_dot() {
    // "1. a\n" 0..5, "    - b\n" 5..13: the parent's text starts at column
    // 3, so the marker node starts on the blank before `-` at 9.
    let (p, bid) = rendered("1. a\n    - b\n");
    assert_eq!(p.conceals(bid), [replaced(9, 10, "•", None)]);
}

#[test]
fn task_boxes_become_checkboxes() {
    // "- [ ] a\n" 0..8, "- [x] b\n" 8..16: bullet and box become one glyph,
    // the space after the box stays.
    let (p, bid) = rendered("- [ ] a\n- [x] b\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 5, "☐", Some("markup.list.unchecked")),
            replaced(8, 13, "☑", Some("markup.list.checked")),
        ]
    );
}

#[test]
fn empty_task_boxes_become_checkboxes() {
    // "- [ ] \n" 0..7, "- [x]\n" 7..13: the grammar reads a box with nothing
    // after it as text, and it still becomes one glyph with its bullet.
    let (p, bid) = rendered("- [ ] \n- [x]\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 5, "☐", Some("markup.list.unchecked")),
            replaced(7, 12, "☑", Some("markup.list.checked")),
        ]
    );
}

#[test]
fn an_ordered_items_task_box_stays_raw() {
    let (p, bid) = rendered("1. [ ] a\n");
    assert_eq!(p.conceals(bid), []);
}

#[test]
fn quote_marker_becomes_a_bar() {
    // "> a\n" 0..4, "> > b\n" 4..10: one `>` per quote level, the space
    // after each kept.
    let (p, bid) = rendered("> a\n> > b\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "┃", Some("markup.quote")),
            replaced(4, 5, "┃", Some("markup.quote")),
            replaced(6, 7, "┃", Some("markup.quote")),
        ]
    );
}

#[test]
fn quote_line_without_a_marker_gets_an_inserted_bar() {
    // "> a\n" 0..4, the lazy line "b\n" 4..6, "- > c\n" 6..12, the lazy
    // line "  d\n" 12..16 whose text starts at 14.
    let (p, bid) = rendered("> a\nb\n- > c\n  d\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "┃", Some("markup.quote")),
            inserted(4, "┃ ", "markup.quote"),
            replaced(6, 7, "•", None),
            replaced(8, 9, "┃", Some("markup.quote")),
            inserted(14, "┃ ", "markup.quote"),
        ]
    );
}

#[test]
fn lazy_line_of_a_nested_quote_gets_one_bar() {
    // "> > a\n" 0..6, the lazy line "b\n" 6..8, inside both quotes.
    let (p, bid) = rendered("> > a\nb\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "┃", Some("markup.quote")),
            replaced(2, 3, "┃", Some("markup.quote")),
            inserted(6, "┃ ", "markup.quote"),
        ]
    );
}

// ── Rules and fences ──────────────────────────────────────────────────

#[test]
fn horizontal_rule_is_rule_width_dashes() {
    let mut p = preview_with(
        Some("(hashmap (make-default-comparator) 'rule-width 10)"),
        Grammars::Both,
    );
    // "a\n" 0..2, "\n" 2, "___\n" 3..7, "\n" 7, "***\n" 8..12: each rule
    // up to its line's end, never its line break.
    let bid = p.open("a.md", "a\n\n___\n\n***\n");
    p.render();
    let rule = "─".repeat(10);
    assert_eq!(
        p.conceals(bid),
        [
            replaced(3, 6, &rule, Some("punctuation.special")),
            replaced(8, 11, &rule, Some("punctuation.special")),
        ]
    );
}

#[test]
fn a_rule_longer_than_rule_width_draws_as_long_as_its_line() {
    let mut p = preview_with(
        Some("(hashmap (make-default-comparator) 'rule-width 10)"),
        Grammars::Both,
    );
    // "a\n" 0..2, "\n" 2, 15 dashes 3..18, "\n" 18.
    let bid = p.open("a.md", &format!("a\n\n{}\n", "-".repeat(15)));
    p.render();
    assert_eq!(
        p.conceals(bid),
        [replaced(
            3,
            18,
            &"─".repeat(15),
            Some("punctuation.special")
        )]
    );
}

#[test]
fn fence_lines_hide_their_fence_chars_and_info_string_and_band_the_block() {
    // "```rust\n" 0..8, "fn f() {}\n" 8..18, "```\n" 18..22.
    let (p, bid) = rendered("```rust\nfn f() {}\n```\n");
    assert_eq!(
        p.conceals(bid),
        [
            hidden(0, 3).revealing(0, 22),
            hidden(3, 7).revealing(0, 22),
            hidden(18, 21).revealing(0, 22)
        ]
    );
    assert_eq!(p.bands(bid), bands(0..3, "markup.raw.block.line"));
    assert_eq!(p.highlights(bid), []);
}

#[test]
fn an_unclosed_fence_runs_to_the_end_of_the_document() {
    // "```rust\n" 0..8, "fn f() {}\n" 8..18, "# h\n" 18..22: no closing fence,
    // so the heading line is code.
    let (p, bid) = rendered("```rust\nfn f() {}\n# h\n");
    assert_eq!(
        p.conceals(bid),
        [hidden(0, 3).revealing(0, 22), hidden(3, 7).revealing(0, 22)]
    );
    assert_eq!(p.bands(bid), bands(0..3, "markup.raw.block.line"));
    assert_eq!(p.highlights(bid), []);
}

#[test]
fn markdown_fence_sets_conceals_for_its_two_fence_lines_only() {
    // "```markdown\n" 0..12, "# h\n" 12..16, "**b**\n" 16..22, "- c\n"
    // 22..26, "```\n" 26..30.
    let (mut p, bid) = rendered("```markdown\n# h\n**b**\n- c\n```\n");
    let markdown = p.ed.state.config.languages.intern("markdown");
    assert!(
        p.ed.state
            .buffers
            .get(bid)
            .syntax
            .as_ref()
            .and_then(|syn| syn.layers())
            .is_some_and(|layers| layers
                .layers
                .iter()
                .any(|l| l.depth > 0 && l.bundle.language == markdown)),
        "premise: the fence's content is parsed as an injected markdown layer"
    );
    assert_eq!(
        p.conceals(bid),
        [
            hidden(0, 3).revealing(0, 30),
            hidden(3, 11).revealing(0, 30),
            hidden(26, 29).revealing(0, 30)
        ]
    );
    assert_eq!(p.bands(bid), bands(0..5, "markup.raw.block.line"));
    assert_eq!(p.highlights(bid), []);
}

#[test]
fn a_table_inside_a_markdown_fence_draws_no_border() {
    // "```markdown\n" 0..12, "| a |\n" 12..18, "|---|\n" 18..24, "```\n"
    // 24..28.
    let (p, bid) = rendered("```markdown\n| a |\n|---|\n```\n");
    assert_eq!(
        p.conceals(bid),
        [
            hidden(0, 3).revealing(0, 28),
            hidden(3, 11).revealing(0, 28),
            hidden(24, 27).revealing(0, 28)
        ]
    );
    assert_eq!(p.bands(bid), bands(0..4, "markup.raw.block.line"));
}

#[test]
fn quote_lines_inside_a_code_block_get_no_inserted_bar() {
    // "> ```\n" 0..6, "> code\n" 6..13, "> ```\n" 13..19. Every line has its
    // marker, so none gets an inserted bar.
    let (p, bid) = rendered("> ```\n> code\n> ```\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "┃", Some("markup.quote")),
            hidden(2, 5).revealing(0, 19),
            replaced(6, 7, "┃", Some("markup.quote")),
            replaced(13, 14, "┃", Some("markup.quote")),
            hidden(15, 18).revealing(0, 19),
        ]
    );
}

#[test]
fn every_line_of_a_code_block_inside_a_quote_gets_its_bar() {
    // "> ```\n" 0..6, "> a\n" 6..10, "> b\n" 10..14, "> ```\n" 14..20: the
    // markers of the lines after the first content line lie inside the
    // block's content.
    let (p, bid) = rendered("> ```\n> a\n> b\n> ```\n");
    assert_eq!(
        p.conceals(bid),
        [
            replaced(0, 1, "┃", Some("markup.quote")),
            hidden(2, 5).revealing(0, 20),
            replaced(6, 7, "┃", Some("markup.quote")),
            replaced(10, 11, "┃", Some("markup.quote")),
            replaced(14, 15, "┃", Some("markup.quote")),
            hidden(16, 19).revealing(0, 20),
        ]
    );
}

#[test]
fn a_quoted_code_block_inside_a_markdown_fence_sets_no_bar() {
    // "````markdown\n" 0..13, "> ```\n" 13..19, "> x\n" 19..23, "> ```\n"
    // 23..29, "````\n" 29..34: the quote and its code block are the
    // injected layer's.
    let (p, bid) = rendered("````markdown\n> ```\n> x\n> ```\n````\n");
    assert_eq!(
        p.conceals(bid),
        [
            hidden(0, 4).revealing(0, 34),
            hidden(4, 12).revealing(0, 34),
            hidden(29, 33).revealing(0, 34)
        ]
    );
}
