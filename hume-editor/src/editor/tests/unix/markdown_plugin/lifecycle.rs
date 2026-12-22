//! Turning the plugin on and off, and its grammar.

use super::*;

/// A heading (conceal, band, highlight) and a fence (conceals, band).
const ELEMENTS: &str = "# a\n\n```\nc\n```\n";

#[test]
fn toggle_off_clears_every_source_and_on_renders_again() {
    let (mut p, bid) = rendered(ELEMENTS);
    let (conceals, bands, highlights) = (p.conceals(bid), p.bands(bid), p.highlights(bid));
    assert!(!p.is_blank(bid), "premise: the buffer renders");

    p.ed.execute_typed("toggle-markdown-preview", None).unwrap();
    p.ed.settle();
    assert!(p.is_blank(bid));

    call(&mut p.ed, "markdown/toggle-preview");
    p.ed.settle();
    assert_eq!(p.conceals(bid), conceals);
    assert_eq!(p.bands(bid), bands);
    assert_eq!(p.highlights(bid), highlights);
}

#[test]
fn toggle_in_a_buffer_outside_the_plugins_languages_is_refused() {
    let mut p = preview();
    let bid = p.open("a.txt", ELEMENTS);

    let refused = p.ed.execute_typed("toggle-markdown-preview", None);

    assert!(
        refused.is_err_and(|e| e.message().contains("not a Markdown buffer")),
        "the toggle names the buffer it refuses"
    );
    let markdown = p.ed.state.config.languages.intern("markdown");
    p.ed.set_buffer_language_explicit(
        bid,
        Some(markdown),
        hume_core::Behalf::Own(ConfigOrigin::User),
    )
    .expect_open();
    p.render_logging();
    assert!(!p.is_blank(bid), "the preview starts enabled");
}

#[test]
fn buffer_close_clears_the_sources() {
    let (mut p, bid) = rendered(ELEMENTS);
    assert!(!p.is_blank(bid), "premise: the buffer renders");

    // An edit whose syntax hook has armed the render debounce, then the
    // close before it runs out.
    for k in [key('o'), key('x'), key_esc()] {
        p.ed.feed_key(k);
    }
    drain_until(&mut p.ed, |ed| {
        ed.state.buffers.get(bid).current_layers().is_some()
    });
    p.ed.settle();
    p.ed.execute_typed("bd!", None).unwrap();
    p.wait();
    p.wait();

    assert!(p.is_blank(bid));
    assert_eq!(error_log(&p.ed), Vec::<String>::new());
}

#[test]
fn language_change_away_from_markdown_clears_the_sources() {
    let (mut p, bid) = rendered(ELEMENTS);
    assert!(!p.is_blank(bid), "premise: the buffer renders");

    p.ed.set_buffer_language(bid, None).expect_open();
    p.ed.settle();
    assert!(p.is_blank(bid));
}

#[test]
fn missing_inline_grammar_draws_the_block_elements_alone() {
    let mut p = preview_with(None, Grammars::BlockOnly);
    // "# a *b*\n": the marker 0..1; the emphasis delimiters
    // at 4 and 6 stay raw.
    let bid = p.open("a.md", "# a *b*\n");
    p.render();
    assert_eq!(
        p.conceals(bid),
        [replaced(0, 1, "⠈▌", Some("markup.heading.1.marker"))]
    );
}

#[test]
fn missing_grammar_warns_once_naming_the_install_command() {
    let mut p = preview_with(None, Grammars::BlockOnly);
    p.open("a.md", "# a\n");
    p.render();
    p.open("b.md", "# b\n");
    p.render();
    let warned = warnings(&p);
    assert_eq!(warned.len(), 1, "got {warned:?}");
    assert!(
        warned[0].contains(":plum-install-grammar markdown.inline"),
        "got {warned:?}"
    );
}

#[test]
fn enabled_false_renders_nothing_until_toggled() {
    let mut p = preview_with(
        Some("(hashmap (make-default-comparator) 'preview #f)"),
        Grammars::Both,
    );
    let bid = p.open("a.md", ELEMENTS);
    p.render();
    assert!(p.is_blank(bid));

    p.ed.execute_typed("toggle-markdown-preview", None).unwrap();
    p.ed.settle();
    assert!(!p.conceals(bid).is_empty());
}
