// Editor-level tests for tree-sitter structural text objects (`m i f`, `m a
// c`, …), structural navigation (`goto-next-<kind>`, `goto-prev-<kind>`) and
// `#`'s tag pairing: the `SelectionBody::Structural` and
// `SelectionBody::Elements` wiring in `commands/structural.rs`,
// `registry/defaults/`, and `keymap/defaults.rs`.
//
// Requires the `rust` and `html` grammar fixtures plus their
// Helix-maintained `textobjects.scm`: run scripts/fetch-test-grammars.sh.

use super::*;
use hume_core::{OptionalQuery, QueryFiles};
use test_fixtures::{grammar_query_path, require_grammars, require_helix_query};

/// Require the `rust` grammar fixture; see
/// `test_fixtures::require_grammars`/`require_helix_query`.
fn require_fixtures() {
    require_grammars(&["rust"]);
    require_helix_query("rust", OptionalQuery::TextObjects.file_name());
}

/// Build an editor from the marker DSL with grammar `name` (plus the real
/// Helix-maintained query files `queries` lists, what `:plum-install-grammar`
/// actually fetches) attached, but the initial parse *not yet* drained: the
/// window `ensure_syntax_current`'s no-committed-tree gate covers.
pub(super) fn grammar_editor_undrained(
    name: &str,
    symbol: &str,
    queries: &[OptionalQuery],
    source: &str,
) -> Editor {
    require_grammars(&[name]);
    let files = queries
        .iter()
        .fold(QueryFiles::new(grammar_query_path(name)), |files, &kind| {
            files.with(kind, require_helix_query(name, kind.file_name()))
        });
    let mut ed = editor_from(source);
    let bid = ed.focused_buffer_id();
    attach_fixture_grammar_with(&mut ed, name, symbol, &files);
    super::language::attach_host(&mut ed, "");
    let lang = ed.state.config.languages.intern(name);
    ed.set_buffer_language(bid, Some(lang)).expect_open();
    ed
}

/// [`grammar_editor_undrained`] with the initial full parse drained.
pub(super) fn grammar_editor(
    name: &str,
    symbol: &str,
    queries: &[OptionalQuery],
    source: &str,
) -> Editor {
    let mut ed = grammar_editor_undrained(name, symbol, queries, source);
    ed.reparse_stale_buffers();
    ed
}

fn rust_editor_undrained(source: &str) -> Editor {
    grammar_editor_undrained(
        "rust",
        "tree_sitter_rust",
        &[OptionalQuery::TextObjects],
        source,
    )
}

/// Build an editor from the marker DSL with the `rust` grammar (plus its
/// real Helix-maintained `textobjects.scm`, what `:plum-install-grammar`
/// actually fetches) attached and the initial parse drained.
pub(super) fn rust_editor(source: &str) -> Editor {
    grammar_editor(
        "rust",
        "tree_sitter_rust",
        &[OptionalQuery::TextObjects],
        source,
    )
}

/// [`rust_editor`] for the `html` grammar.
fn html_editor(source: &str) -> Editor {
    grammar_editor(
        "html",
        "tree_sitter_html",
        &[OptionalQuery::TextObjects],
        source,
    )
}

/// The text covered by the focused buffer's primary selection. A slice
/// rather than the marker-annotated `state()` string: Rust source is
/// multi-line, and hand-computing exact marker offsets across a whole
/// function body is more error-prone than checking the selected substring
/// itself.
fn selected_text(ed: &Editor) -> String {
    ed.current_view().primary().slice().to_string()
}

/// The text covered by every selection, sorted by position, for
/// multi-cursor assertions.
fn selection_texts(ed: &Editor) -> Vec<String> {
    ed.current_view()
        .iter()
        .map(|sel| sel.slice().to_string())
        .collect()
}

// ── Select: `m i f` / `m a f` ────────────────────────────────────────────────

#[test]
fn inner_function_selects_the_body_inside_a_function() {
    let mut ed = rust_editor("fn target() {\n    -[l]>et y = 2;\n}\n");
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "{\n    let y = 2;\n}");
}

#[test]
fn inner_function_outside_any_function_finds_nothing() {
    let mut ed = rust_editor("-[/]>/ nothing here\nfn f() {}\n");
    let before = state(&ed);
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(before, state(&ed));
    assert!(
        status(&ed).contains("no match"),
        "status: {:?}",
        status(&ed)
    );
}

/// Cursor inside a closure nested in a function: the closure (the smallest
/// enclosing `function`-kind object) wins over the outer function.
#[test]
fn inner_function_inside_a_nested_closure_selects_the_closure() {
    let mut ed = rust_editor("fn outer_fn() {\n    let c = || {\n        -[4]>2;\n    };\n}\n");
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "{\n        42;\n    }");
}

/// `function.around`'s hull includes any immediately preceding
/// `attribute_item`s (`textobjects.rs`'s grouped-capture hull).
#[test]
fn around_function_on_an_attributed_function_includes_the_attribute() {
    let mut ed = rust_editor("#[inline]\nfn attributed() {\n    -[1]>;\n}\n");
    for ch in "maf".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(
        selected_text(&ed),
        "#[inline]\nfn attributed() {\n    1;\n}"
    );
}

// ── Extend ───────────────────────────────────────────────────────────────────

/// `e` (toggle sticky Extend) then `m i f` unions the current selection with
/// the smallest enclosing function; a second `m i f` (selection already
/// equal to that object) grows outward to the next enclosing one
/// (`apply_text_object_extend`'s past-end retry).
#[test]
fn inner_function_extend_unions_then_second_press_grows_outward() {
    let mut ed = rust_editor("fn outer_extend() {\n    let c = || {\n        -[4]>2;\n    };\n}\n");
    ed.handle_key(key('e')); // toggle sticky extend
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "{\n        42;\n    }");

    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(
        selected_text(&ed),
        "{\n    let c = || {\n        42;\n    };\n}"
    );
}

// ── Navigation: `goto-next-function` / `goto-prev-function` /
//    `goto-next-argument` ─────────────────────────────────────────────────────

const NAV_SRC: &str =
    "-[/]>/ c\nfn alpha() {\n    let c = || {\n        1;\n    };\n}\n\nfn beta() {\n    2;\n}\n";

#[test]
fn goto_next_function_selects_the_whole_next_function_head_at_start() {
    let mut ed = rust_editor(NAV_SRC);
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, false);
    assert_eq!(
        selected_text(&ed),
        "fn alpha() {\n    let c = || {\n        1;\n    };\n}"
    );
    // Head at the object's start (first char of "fn").
    let sel = ed.current_view().primary();
    assert_eq!(sel.head(), sel.start());
}

/// A second press, searching forward from the current selection's end,
/// cannot re-select the closure nested inside it: the object just
/// selected is skipped, as Helix does.
#[test]
fn goto_next_function_a_second_press_skips_a_nested_closure() {
    let mut ed = rust_editor(NAV_SRC);
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, false);
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, false);
    assert_eq!(selected_text(&ed), "fn beta() {\n    2;\n}");
}

#[test]
fn goto_prev_function_from_inside_a_function_selects_that_function() {
    let mut ed = rust_editor("fn alpha() {\n    1;\n}\n\nfn beta() {\n    -[2]>;\n}\n");
    ed.execute_keymap_command("goto-prev-function", Count::UNTYPED, false);
    assert_eq!(selected_text(&ed), "fn beta() {\n    2;\n}");
}

/// `count` 2 backward: the first step lands on the enclosing function (the
/// cursor's own, per the start-keyed backward rule above), the second step
/// re-searches from *that* function's start and so does not re-select it.
#[test]
fn goto_prev_function_with_count_two_advances_two_objects_backward() {
    let mut ed = rust_editor(
        "fn first() {\n    1;\n}\n\nfn second() {\n    2;\n}\n\nfn third() {\n    -[3]>;\n}\n",
    );
    ed.execute_keymap_command("goto-prev-function", Count::typed(2), false);
    assert_eq!(selected_text(&ed), "fn second() {\n    2;\n}");
}

/// Backward search from inside a function lands on that function's own
/// start (Helix's start-keyed backward rule), so the union with the current
/// (collapsed, already-inside) selection is the whole function, the same
/// "target is the anchor's own unit" case `apply_word_select_extend`
/// selects wholly rather than partially.
#[test]
fn goto_prev_function_extend_from_inside_selects_the_whole_enclosing_function() {
    let mut ed = rust_editor("fn alpha() {\n    1;\n}\n\nfn beta() {\n    -[2]>;\n}\n");
    ed.execute_keymap_command("goto-prev-function", Count::UNTYPED, true);
    assert_eq!(selected_text(&ed), "fn beta() {\n    2;\n}");
}

/// Extending after a Move-mode result keeps the just-selected function fully
/// covered while growing onto the next one: the union with the previous
/// selection, not a plain replacement, since a Move result's own anchor sits
/// at the object's far edge (see `seek_object_motion`'s doc in `hume-ops`).
/// No nested closure here (unlike `NAV_SRC`): that case only ever absorbs
/// silently into the current selection on one press, covered instead by
/// `hume-ops`'s own `extend_forward_into_a_nested_object_does_not_shrink_the_selection`.
#[test]
fn goto_next_function_extend_after_move_keeps_both_functions_selected() {
    let mut ed = rust_editor("-[/]>/ c\nfn first() {\n    1;\n}\n\nfn second() {\n    2;\n}\n");
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, false);
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, true);
    assert_eq!(
        selected_text(&ed),
        "fn first() {\n    1;\n}\n\nfn second() {\n    2;\n}"
    );
}

/// `count` 2 from before the first function lands on the second, not the
/// third: each count step re-searches from the previous step's own end.
#[test]
fn goto_next_function_with_count_two_advances_two_objects() {
    let mut ed = rust_editor(
        "-[/]>/ c\nfn first() {\n    1;\n}\n\nfn second() {\n    2;\n}\n\nfn third() {\n    3;\n}\n",
    );
    ed.execute_keymap_command("goto-next-function", Count::typed(2), false);
    assert_eq!(selected_text(&ed), "fn second() {\n    2;\n}");
}

/// No function follows the cursor: the command is refused and the
/// selection is left unchanged.
#[test]
fn goto_next_function_at_the_last_function_finds_nothing() {
    let mut ed = rust_editor("fn only() {\n    -[3]>;\n}\n");
    let before = state(&ed);
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, false);
    assert_eq!(before, state(&ed));
    assert!(
        status(&ed).contains("no match"),
        "status: {:?}",
        status(&ed)
    );
}

#[test]
fn goto_next_function_records_a_jump_list_entry() {
    let mut ed = rust_editor(NAV_SRC);
    let before = state(&ed);
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, false);
    assert_ne!(before, state(&ed));
    ed.handle_key(key_ctrl('o')); // jump-backward
    assert_eq!(before, state(&ed));
}

/// Extend mode keeps the anchor pinned to the selection's original anchor;
/// only the head moves to the found object's edge.
#[test]
fn goto_next_function_extend_keeps_the_anchor() {
    let mut ed = rust_editor(NAV_SRC);
    let anchor_before = ed.current_view().primary().anchor().offset();
    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, true);
    let sel = ed.current_view().primary();
    assert_eq!(sel.anchor().offset(), anchor_before);
    assert_ne!(sel.head().offset(), anchor_before);
}

/// `goto-next-argument` navigates `parameter.inside` (not `.around`, whose
/// hull includes the trailing comma): the trimmed span, no comma.
#[test]
fn goto_next_argument_selects_the_trimmed_argument_with_no_comma() {
    let mut ed = rust_editor("fn call_site() {\n    foo(-[a]>aa, bbb, ccc);\n}\n");
    ed.execute_keymap_command("goto-next-argument", Count::UNTYPED, false);
    assert_eq!(selected_text(&ed), "bbb");
}

// ── Select: `m i v` / `m a v` ────────────────────────────────────────────────

/// What `keys` select on `source`, a Rust buffer in the marker DSL.
fn rust_selected(source: &str, keys: &str) -> String {
    let mut ed = rust_editor(source);
    for ch in keys.chars() {
        ed.handle_key(key(ch));
    }
    selected_text(&ed)
}

#[test]
fn inner_value_selects_the_value_at_the_cursor() {
    for (source, expected) in [
        // An array element is its own value.
        ("fn f() {\n    let v = [10, -[2]>0, 30];\n}\n", "20"),
        ("fn f() {\n    let t = (-[a]>b, cd);\n}\n", "ab"),
        // A field's value, with the cursor on it.
        ("fn f() {\n    S { a: -[1]>2, b: 3 };\n}\n", "12"),
        // The innermost value wins over the field value that holds it.
        ("fn f() {\n    S { a: [1, -[2]>2], b: 3 };\n}\n", "22"),
    ] {
        assert_eq!(rust_selected(source, "miv"), expected, "{source:?}");
    }
}

#[test]
fn around_value_selects_the_value_and_its_separator_comma() {
    for (source, expected) in [
        ("fn f() {\n    let v = [10, -[2]>0, 30];\n}\n", ", 20"),
        ("fn f() {\n    let v = [-[1]>0, 20, 30];\n}\n", "10, "),
        ("fn f() {\n    let v = [10, 20, -[3]>0];\n}\n", ", 30"),
        ("fn f() {\n    let v = [-[1]>0];\n}\n", "10"),
        // A field with its name and value. The first of a list takes the
        // blanks before it, as the first argument does.
        ("fn f() {\n    S { a: -[1]>2, b: 3 };\n}\n", " a: 12, "),
        ("fn f() {\n    S { a: 12, b: -[3]> };\n}\n", ", b: 3 "),
    ] {
        assert_eq!(rust_selected(source, "mav"), expected, "{source:?}");
    }
}

// ── Multi-cursor ─────────────────────────────────────────────────────────────

#[test]
fn inner_function_two_cursors_in_two_functions_selects_both() {
    let mut ed = rust_editor("fn one() {\n    -{1}>;\n}\n\nfn two() {\n    -[2]>;\n}\n");
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(ed.current_view().len(), 2);
    assert_eq!(
        selection_texts(&ed),
        vec!["{\n    1;\n}".to_string(), "{\n    2;\n}".to_string()]
    );
}

#[test]
fn inner_function_two_cursors_in_one_function_merge() {
    let mut ed = rust_editor("fn merge_target() {\n    let -{a}> = 1;\n    let -[b]> = 2;\n}\n");
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(ed.current_view().len(), 1);
    assert_eq!(selected_text(&ed), "{\n    let a = 1;\n    let b = 2;\n}");
}

// ── No grammar ───────────────────────────────────────────────────────────────

#[test]
fn structural_commands_are_no_ops_without_a_grammar() {
    let mut ed = editor_from("fn f() {\n    -[1]>;\n}\n");
    let before = state(&ed);

    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(before, state(&ed), "m i f without a grammar");

    for ch in "maf".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(before, state(&ed), "m a f without a grammar");

    ed.execute_keymap_command("goto-next-function", Count::UNTYPED, false);
    assert_eq!(before, state(&ed), "goto-next-function without a grammar");
}

/// Run `keys` from a clean statusline and return the message they leave.
fn message_after(ed: &mut Editor, keys: &str) -> String {
    ed.state.status_msg.clear();
    for ch in keys.chars() {
        ed.handle_key(key(ch));
    }
    ed.state.status_msg.text().unwrap_or_default().to_owned()
}

#[test]
fn a_grammar_only_kind_names_the_missing_syntax_tree() {
    let mut ed = editor_from("fn f() {\n    -[1]>;\n}\n");
    insta::assert_snapshot!(message_after(&mut ed, "gf"), @"no syntax tree for this buffer");
    insta::assert_snapshot!(message_after(&mut ed, "gA"), @"no syntax tree for this buffer");
    insta::assert_snapshot!(message_after(&mut ed, "mif"), @"no syntax tree for this buffer");
    insta::assert_snapshot!(message_after(&mut ed, "mac"), @"no syntax tree for this buffer");
}

#[test]
fn a_kind_the_grammar_leaves_out_names_the_grammar() {
    let mut ed = grammar_editor("rust", "tree_sitter_rust", &[], "fn f() {\n    -[1]>;\n}\n");
    insta::assert_snapshot!(message_after(&mut ed, "gf"), @"this buffer's grammar defines no such object");
    insta::assert_snapshot!(message_after(&mut ed, "mif"), @"this buffer's grammar defines no such object");
}

/// A kind the buffer can find, through its grammar or a lexical scan, reports
/// a failed search as every other seeking command does.
#[test]
fn a_kind_the_buffer_can_find_reports_no_match() {
    let mut ed = rust_editor("fn f() {}\n// -[e]>nd\n");
    insta::assert_snapshot!(message_after(&mut ed, "gf"), @"no match");
    insta::assert_snapshot!(message_after(&mut ed, "mif"), @"no match");

    let mut ed = editor_from("-[a]>bc\n");
    insta::assert_snapshot!(message_after(&mut ed, "gx"), @"no match");
    insta::assert_snapshot!(message_after(&mut ed, "mix"), @"no match");
    insta::assert_snapshot!(message_after(&mut ed, "mia"), @"no match");
}

/// Before the background worker's first parse lands, `ensure_syntax_current`
/// no-ops rather than blocking the UI thread on a full synchronous parse of
/// the whole buffer. The command reads as the same "no grammar" no-op until
/// the next `reparse_stale_buffers` installs the worker's result.
#[test]
fn structural_command_before_the_first_parse_lands_is_a_no_op() {
    let mut ed = rust_editor_undrained("fn target() {\n    -[l]>et y = 2;\n}\n");
    let before = state(&ed);
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(
        before,
        state(&ed),
        "m i f before the initial parse is drained"
    );

    // Draining now (as the next frame would) makes the same keys work.
    ed.reparse_stale_buffers();
    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "{\n    let y = 2;\n}");
}

/// A parse that *failed* for the current generation advances `parsed_gen`
/// without advancing `tree_gen` or replacing `layers`. `ensure_syntax_current`
/// must still reparse in that state: the committed layers describe the
/// pre-edit text, so reading them would resolve spans against byte offsets
/// the buffer no longer has.
///
/// A gate on `parsed_gen() == Some(generation)` in place of `Syntax::is_current`
/// would return early here and leave `m i f` collecting from the stale gen-0
/// tree, selecting the pre-edit body text (or tripping `collect_hulls`'s
/// `end_byte <= len_bytes` debug assert).
#[test]
fn structural_command_after_a_failed_parse_reparses_instead_of_reading_stale_layers() {
    use hume_treesitter::parse_worker::{ParseDone, ParseOutcome};

    let mut ed = rust_editor("fn target() {\n    -[l]>et y = 2;\n}\n");
    let bid = ed.focused_buffer_id();

    // `x d` deletes the `let` line, so the committed gen-0 layers no longer
    // describe the buffer. `feed_key` bypasses `settle`, so nothing drains.
    ed.feed_key(key('x'));
    ed.feed_key(key('d'));
    assert_eq!(ed.doc().text().to_string(), "fn target() {\n}\n");

    // That generation's parse fails: parsed_gen advances, layers do not.
    let generation = ed.state.buffers.get(bid).text().generation();
    let bundle = {
        let syn = ed.state.buffers.get(bid).syntax.as_ref().expect("syntax");
        std::sync::Arc::clone(syn.bundle())
    };
    ed.state
        .buffers
        .get_mut(bid)
        .syntax
        .as_mut()
        .expect("syntax")
        .install(
            ParseDone {
                bid,
                generation,
                bundle,
                snapshot_generation: ed.state.config.languages.grammar_snapshot().generation(),
                outcome: ParseOutcome::ParseFailed,
            },
            generation,
            &ed.state.config.languages.grammar_snapshot(),
        );
    let syn = ed.state.buffers.get(bid).syntax.as_ref().expect("syntax");
    assert_eq!(syn.parsed_gen(), Some(generation));
    assert!(
        !syn.is_current(generation),
        "layers must still predate the edit, otherwise this test proves nothing"
    );

    for ch in "mif".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(
        selected_text(&ed),
        "{\n}",
        "m i f must reflect the post-edit tree, not the stale gen-0 layers"
    );
}

/// A buffer over the syntax size cap is never reparsed on demand, so after an
/// edit its layers describe the old text. A structural command then finds
/// nothing rather than reading them.
#[test]
fn structural_command_over_the_size_cap_after_an_edit_is_a_no_op() {
    let mut ed = rust_editor("fn target() {\n    -[l]>et y = 2;\n}\n");
    ed.state.settings.syntax_highlight_max_bytes =
        std::num::NonZeroUsize::new(8).expect("8 is not zero");

    ed.feed_key(key('x'));
    ed.feed_key(key('d'));
    let before = state(&ed);
    for ch in "mif".chars() {
        ed.feed_key(key(ch));
    }
    assert_eq!(state(&ed), before);
}

// ── Dot-repeat ───────────────────────────────────────────────────────────────

/// `m a f` `d` deletes the function under the cursor; `.` replays both steps
/// from a fresh cursor, deleting whatever function is under it now.
#[test]
fn dot_repeat_of_around_function_deletes_the_function_under_the_new_cursor() {
    let mut ed = rust_editor("fn del_one() {\n    -[1]>;\n}\n\nfn del_two() {\n    2;\n}\n");
    for ch in "maf".chars() {
        ed.feed_key(key(ch));
    }
    ed.feed_key(key('d'));
    let after_first = ed.doc().text().to_string();
    assert_eq!(after_first, "\n\nfn del_two() {\n    2;\n}\n");

    // Move the cursor into del_two's body, then replay `m a f` + `d`.
    let pos = after_first.find('2').expect("del_two's body");
    set_cursor(&mut ed, pos);
    ed.feed_key(key('.'));
    assert_eq!(ed.doc().text().to_string(), "\n\n\n");
}

// ── Macro-replay freshness ───────────────────────────────────────────────────

/// A macro that deletes a line inside a function (`x d`) and then selects
/// and deletes that function's now-current body (`m i f d`), replayed in one
/// `drain_replay_queue()` batch, must see the post-edit tree for its second
/// step, not the pre-edit byte ranges the first step invalidated.
///
/// Without the `ensure_syntax_current` call in `seek_structural`, the
/// `m i f` step would compute its span from the stale pre-`x d` tree,
/// either mismatching `direct`'s result or tripping the
/// `end_byte <= text.len_bytes()` debug_assert in `hume-treesitter`'s hull
/// collector.
#[test]
fn macro_replay_reparses_before_each_structural_step() {
    const SRC: &str = "fn macro_fn() {\n    -[l]>et a = 1;\n    let b = 2;\n}\n";
    const MACRO: &str = "xdmifd";

    let mut direct = rust_editor(SRC);
    for k in MACRO.chars().map(key) {
        direct.feed_event(k);
    }

    let mut recorded = rust_editor(SRC);
    recorded.state.registers.write_text('q', ps(&[MACRO]));
    recorded.handle_key(key('q'));
    recorded.handle_key(key('q'));
    recorded.drain_replay_queue();

    assert_eq!(state(&recorded), state(&direct));
    assert_eq!(direct.doc().text().to_string(), "fn macro_fn() \n");
}

/// A macro that deletes a line (`x d`) and then presses `#` on the tag that
/// moved up, replayed in one `drain_replay_queue()` batch, pairs it from the
/// post-edit tree. The html grammar pairs `<DIV>` with `</div>` where the
/// lexical scan finds nothing, so pairing from a stale tree (no current
/// layers, so no elements) would leave the cursor where `x d` put it.
#[test]
fn macro_replay_reparses_before_matching_pair() {
    const SRC: &str = "-[z]>zz\n<DIV>a</div>\n";
    const MACRO: &str = "xd#";

    let mut direct = html_editor(SRC);
    for k in MACRO.chars().map(key) {
        direct.feed_event(k);
    }

    let mut recorded = html_editor(SRC);
    recorded.state.registers.write_text('q', ps(&[MACRO]));
    recorded.handle_key(key('q'));
    recorded.handle_key(key('q'));
    recorded.drain_replay_queue();

    assert_eq!(state(&recorded), state(&direct));
    assert_eq!(state(&direct), "<DIV>a-[<]>/div>\n");
}

// ── Unified argument (`m i a` / `m a a`) ─────────────────────────────────────

/// A sibling argument's `,` inside a string literal must not fool the
/// separator scan: the tree span for the whole string-literal argument
/// wins outright.
#[test]
fn around_argument_ignores_a_comma_inside_a_sibling_string_literal() {
    let mut ed = rust_editor("fn call_site() {\n    foo(\"-[a]>,b\", second);\n}\n");
    for ch in "maa".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "\"a,b\", ");
}

/// `m a a` on the last parameter eats the preceding `, ` rather than leaving
/// a dangling separator.
#[test]
fn around_argument_on_the_last_parameter_eats_the_preceding_separator() {
    let mut ed = rust_editor("fn call_site2() {\n    bar(first, -[s]>econd);\n}\n");
    for ch in "maa".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), ", second");
}

/// A top-level array literal has no `parameter` capture (its elements are
/// `entry` objects), so `m i a` falls back to the lexical scan.
#[test]
fn inner_argument_in_a_top_level_array_falls_back_to_the_lexical_scan() {
    let mut ed = rust_editor("fn holds_array() {\n    let arr = [-[1]>, 2, 3];\n}\n");
    for ch in "mia".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "1");
}

/// An array literal that IS a call argument is itself the `parameter` (its
/// elements are not), so the tree span wins over the lexical scan, selecting
/// the whole array rather than the element under the cursor.
#[test]
fn inner_argument_on_an_array_literal_argument_selects_the_whole_array() {
    let mut ed = rust_editor("fn call_with_array() {\n    foo([1, -[2]>, 3]);\n}\n");
    for ch in "mia".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "[1, 2, 3]");
}

/// The lexical fallback still works with no grammar attached at all.
#[test]
fn inner_argument_in_a_scratch_buffer_with_no_grammar_still_works() {
    let mut ed = editor_from("foo(-[a]>aa, bbb);\n");
    for ch in "mia".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(state(&ed), "foo(-[aaa]>, bbb);\n");
}

/// A grammar attached but with no `textobjects.scm` at all (a `QueryFiles`
/// with no textobjects path): `object_spans` finds nothing, so `m i a`
/// falls back to the lexical scan as the no-grammar case does, and
/// `ensure_syntax_current`'s gate for a grammar that defines no such object
/// must not break that fallback along the way.
#[test]
fn inner_argument_with_a_grammar_but_no_textobjects_query_falls_back_to_the_lexical_scan() {
    require_fixtures();
    let mut ed = editor_from("fn f() {\n    foo(-[a]>aa, bbb);\n}\n");
    let bid = ed.focused_buffer_id();
    super::language::attach_host(&mut ed, "");
    attach_fixture_grammar(&mut ed, "rust", "tree_sitter_rust");
    let lang = ed.state.config.languages.intern("rust");
    ed.set_buffer_language(bid, Some(lang)).expect_open();
    ed.reparse_stale_buffers();

    for ch in "mia".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "aaa");
}

// ── Other kinds: class / comment / unit test / value ────────────────────────
//
// Only `Function` and `Parameter` get exercised above; these cover the
// remaining four `STRUCTURAL_OBJECTS` rows through the real Helix rust
// `textobjects.scm`, one representative select + navigate case per kind.

#[test]
fn inner_class_selects_the_body_inside_a_struct() {
    let mut ed = rust_editor("struct Widget {\n    -[n]>ame: String,\n}\n");
    for ch in "mit".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "{\n    name: String,\n}");
}

#[test]
fn around_class_on_a_struct_includes_the_declaration() {
    let mut ed = rust_editor("struct Widget {\n    -[n]>ame: String,\n}\n");
    for ch in "mat".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "struct Widget {\n    name: String,\n}");
}

#[test]
fn goto_next_class_selects_the_whole_next_struct() {
    let mut ed =
        rust_editor("-[/]>/ c\nstruct Alpha {\n    a: i32,\n}\n\nstruct Beta {\n    b: i32,\n}\n");
    ed.execute_keymap_command("goto-next-class", Count::UNTYPED, false);
    assert_eq!(selected_text(&ed), "struct Alpha {\n    a: i32,\n}");
    let sel = ed.current_view().primary();
    assert_eq!(sel.head(), sel.start());
}

/// `comment.inside` captures a single `line_comment` node with no grouping
/// quantifier (unlike `comment.around`'s `(line_comment)+`), so `m i c` selects
/// only the line under the cursor, never the whole contiguous block.
#[test]
fn inner_comment_selects_only_the_line_at_the_cursor() {
    let mut ed = rust_editor("// line -[o]>ne\n// line two\nstruct S {}\n");
    for ch in "mic".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "// line one");
}

#[test]
fn around_comment_selects_the_whole_contiguous_block() {
    let mut ed = rust_editor("// line -[o]>ne\n// line two\nstruct S {}\n");
    for ch in "mac".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "// line one\n// line two");
}

#[test]
fn goto_next_comment_selects_the_whole_block() {
    let mut ed = rust_editor("-[s]>truct S {}\n\n// line one\n// line two\n");
    ed.execute_keymap_command("goto-next-comment", Count::UNTYPED, false);
    assert_eq!(selected_text(&ed), "// line one\n// line two");
}

#[test]
fn inner_unit_test_selects_the_functions_body() {
    let mut ed = rust_editor("#[test]\nfn it_works() {\n    -[a]>ssert!(true);\n}\n");
    for ch in "miu".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "{\n    assert!(true);\n}");
}

#[test]
fn around_unit_test_includes_the_test_attribute() {
    let mut ed = rust_editor("#[test]\nfn it_works() {\n    -[a]>ssert!(true);\n}\n");
    for ch in "mau".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(
        selected_text(&ed),
        "#[test]\nfn it_works() {\n    assert!(true);\n}"
    );
}

/// `test.around`'s `(#eq? @_test_attribute "test")` predicate must actually
/// filter: a plain function ahead of the real `#[test]` one is skipped.
#[test]
fn goto_next_unit_test_skips_a_plain_function_and_lands_on_the_test() {
    let mut ed = rust_editor(
        "-[/]>/ c\nfn plain() {\n    1;\n}\n\n#[test]\nfn it_works() {\n    assert!(true);\n}\n",
    );
    ed.execute_keymap_command("goto-next-test", Count::UNTYPED, false);
    assert_eq!(
        selected_text(&ed),
        "#[test]\nfn it_works() {\n    assert!(true);\n}"
    );
}

/// `entry.inside`/`entry.around` on a struct's `field_declaration`: a
/// different pattern from the array/tuple case below (one match per named
/// child, each its own inside span; the same enclosing `field_declaration`
/// as the around span). Command names/key say "value"; see
/// `STRUCTURAL_OBJECTS`'s entry row for why the capture stays `entry`.
#[test]
fn inner_value_selects_a_struct_fields_name() {
    let mut ed = rust_editor("struct Point {\n    -[x]>: i32,\n}\n");
    for ch in "miv".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "x");
}

/// The whole `field_declaration`, with the comma after it and, as the first
/// of its list, the blanks before it.
#[test]
fn around_value_selects_the_whole_field_declaration_and_its_comma() {
    let mut ed = rust_editor("struct Point {\n    -[x]>: i32,\n}\n");
    for ch in "mav".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), "\n    x: i32,");
}

#[test]
fn goto_next_value_walks_array_elements() {
    let mut ed = rust_editor("fn make_arr2() {\n    let arr = [-[1]>0, 20, 30];\n}\n");
    ed.execute_keymap_command("goto-next-value", Count::UNTYPED, false);
    assert_eq!(selected_text(&ed), "20");
}

/// Reproduces the `gu`/`gU` bug: with two `#[test]` fns in the buffer, the
/// underlying tree-sitter query for `test.around` also reports a spurious
/// match spanning from the first test's `#[test]` attribute through the
/// *last* test's closing brace (see
/// `test_around_two_sequential_tests_has_no_spurious_merged_span` in
/// `hume-treesitter`). `goto-next-test` from before the first test lands on
/// that merged span (selecting every test at once) instead of just the
/// first one. This is the mechanism behind `gu` extending toward the end of
/// a file like `hume-editing/src/lines/tests.rs`, which has many
/// `#[test]` fns.
#[test]
fn goto_next_test_with_two_tests_lands_on_the_first_test_only() {
    let mut ed = rust_editor(
        "-[u]>se super::*;\n\n#[test]\nfn one() {\n    assert!(true);\n}\n\n#[test]\nfn two() {\n    assert!(true);\n}\n",
    );
    ed.execute_keymap_command("goto-next-test", Count::UNTYPED, false);
    assert_eq!(
        selected_text(&ed),
        "#[test]\nfn one() {\n    assert!(true);\n}"
    );
}

/// `gU`'s half of the same bug: `adjacent`'s backward tie-break also picks
/// the spurious merged span when the cursor sits in the gap right after the
/// first test. From the blank line between the two tests, `goto-prev-test`
/// must land on the first test alone.
#[test]
fn goto_prev_test_from_the_gap_between_two_tests_lands_on_the_first_test_only() {
    let mut ed = rust_editor(
        "#[test]\nfn one() {\n    assert!(true);\n}\n-[\n]>#[test]\nfn two() {\n    assert!(true);\n}\n",
    );
    ed.execute_keymap_command("goto-prev-test", Count::UNTYPED, false);
    assert_eq!(
        selected_text(&ed),
        "#[test]\nfn one() {\n    assert!(true);\n}"
    );
}

/// `enclosing`'s half of the same bug: from the gap between two tests,
/// `around-test` (`m a u`) must find no enclosing test at all, not the
/// spurious merged span that (wrongly) contains the gap position.
#[test]
fn around_test_from_the_gap_between_two_tests_is_a_no_op() {
    let mut ed = rust_editor(
        "#[test]\nfn one() {\n    assert!(true);\n}\n-[\n]>#[test]\nfn two() {\n    assert!(true);\n}\n",
    );
    let before = selected_text(&ed);
    for ch in "mau".chars() {
        ed.handle_key(key(ch));
    }
    assert_eq!(selected_text(&ed), before);
}

// ── Tags: `m i x` / `m a x` / `g x` / `g X` ─────────────────────────────────

const TAG_CHILDREN: &str = "<div>\n  <a>1</a>\n  te-[x]>t\n  <b>2</b>\n</div>\n";

#[test]
fn inner_tag_selects_every_child_of_the_element() {
    let mut ed = html_editor(TAG_CHILDREN);
    type_chars(&mut ed, "mix");
    assert_eq!(selected_text(&ed), "<a>1</a>\n  text\n  <b>2</b>");
}

/// The cursor on a child's own markup is outside that child's content, so
/// the parent's content is selected.
#[test]
fn inner_tag_on_a_child_markup_selects_the_parent_content() {
    let mut ed = html_editor("<div>\n  <a>1</a>\n  text\n  <b>2</-[b]>>\n</div>\n");
    type_chars(&mut ed, "mix");
    assert_eq!(selected_text(&ed), "<a>1</a>\n  text\n  <b>2</b>");
}

#[test]
fn inner_tag_trims_the_surrounding_whitespace() {
    let mut ed = html_editor("<p>\n  hel-[l]>o\n</p>\n");
    type_chars(&mut ed, "mix");
    assert_eq!(selected_text(&ed), "hello");
}

#[test]
fn around_tag_selects_the_element_from_its_content_and_both_tags() {
    for source in [
        "<div><p>-[x]></p></div>\n",
        "<div><p-[>]>x</p></div>\n",
        "<div><p>x</-[p]>></div>\n",
    ] {
        let mut ed = html_editor(source);
        type_chars(&mut ed, "max");
        assert_eq!(selected_text(&ed), "<p>x</p>", "from {source:?}");
    }
}

#[test]
fn around_tag_on_a_void_or_self_closing_tag_selects_the_tag() {
    let mut ed = html_editor("<p>a<b-[r]>><i>b</i></p>\n");
    type_chars(&mut ed, "max");
    assert_eq!(selected_text(&ed), "<br>");
    let mut ed = html_editor("<p>a<im-[g]>/>b</p>\n");
    type_chars(&mut ed, "max");
    assert_eq!(selected_text(&ed), "<img/>");
}

/// The html grammar ends a void element only at the next `<` or the end of
/// the file, so text and whitespace right after `<br>` belong to its tree
/// element.
#[test]
fn around_tag_on_a_void_tag_runs_to_the_next_tag_as_the_grammar_parses_it() {
    let mut ed = html_editor("<p>a<b-[r]>>b</p>\n");
    type_chars(&mut ed, "max");
    assert_eq!(selected_text(&ed), "<br>b");
    let mut ed = html_editor("<p>a<b-[r]>>\n</p>\n");
    type_chars(&mut ed, "max");
    assert_eq!(selected_text(&ed), "<br>\n");
}

#[test]
fn inner_tag_on_a_void_tag_selects_the_parent_content() {
    let mut ed = html_editor("<p>a<b-[r]>>b</p>\n");
    type_chars(&mut ed, "mix");
    assert_eq!(selected_text(&ed), "a<br>b");
}

#[test]
fn inner_tag_extend_grows_to_the_parent_content() {
    let mut ed = html_editor("<div><p>-[x]>y</p></div>\n");
    ed.handle_key(key('e')); // toggle sticky extend
    type_chars(&mut ed, "mix");
    assert_eq!(selected_text(&ed), "xy");
    type_chars(&mut ed, "mix");
    assert_eq!(selected_text(&ed), "<p>xy</p>");
}

const TAG_NAV: &str = "-[a]>\n<p>1</p>\n<ul><li>2</li></ul>\n<b>3</b>\n";

#[test]
fn goto_next_tag_walks_elements_and_skips_children_of_the_selected_one() {
    let mut ed = html_editor(TAG_NAV);
    type_chars(&mut ed, "gx");
    assert_eq!(selected_text(&ed), "<p>1</p>");
    let sel = ed.current_view().primary();
    assert_eq!(sel.head(), sel.start());
    type_chars(&mut ed, "gx");
    assert_eq!(selected_text(&ed), "<ul><li>2</li></ul>");
    type_chars(&mut ed, "gx");
    assert_eq!(selected_text(&ed), "<b>3</b>");
}

#[test]
fn goto_prev_tag_walks_back_into_the_last_child() {
    let mut ed = html_editor("<p>1</p>\n<ul><li>2</li></ul>\n-[a]>\n");
    type_chars(&mut ed, "gX");
    assert_eq!(selected_text(&ed), "<li>2</li>");
}

#[test]
fn goto_next_tag_with_count_two() {
    let mut ed = html_editor(TAG_NAV);
    ed.execute_keymap_command("goto-next-tag", Count::typed(2), false);
    assert_eq!(selected_text(&ed), "<ul><li>2</li></ul>");
}

#[test]
fn goto_next_tag_extend_unions_with_the_selection() {
    let mut ed = html_editor(TAG_NAV);
    ed.execute_keymap_command("goto-next-tag", Count::UNTYPED, true);
    assert_eq!(selected_text(&ed), "a\n<p>1</p>");
}

/// The grammar defines the element object, so navigation follows the tree
/// throughout the buffer and never reaches into a script's raw text, where
/// the lexical scan would find `<b>`.
#[test]
fn goto_next_tag_in_a_markup_buffer_skips_tags_inside_script_text() {
    let mut ed = html_editor("<script>var s = \"-[a]> <b>x</b>\";</script>\n<p>y</p>\n");
    type_chars(&mut ed, "gx");
    assert_eq!(selected_text(&ed), "<p>y</p>");
}

// ── Tags without a markup grammar: the lexical scan ──────────────────────────

#[test]
fn tag_objects_without_a_grammar_use_the_lexical_scan() {
    let mut ed = editor_from("<div><p>-[x]></p></div>\n");
    type_chars(&mut ed, "mix");
    assert_eq!(selected_text(&ed), "x");
    type_chars(&mut ed, "max");
    assert_eq!(selected_text(&ed), "<p>x</p>");
}

#[test]
fn tag_navigation_without_a_grammar_uses_the_lexical_scan() {
    let mut ed = editor_from(TAG_NAV);
    type_chars(&mut ed, "gx");
    assert_eq!(selected_text(&ed), "<p>1</p>");
    type_chars(&mut ed, "gx");
    assert_eq!(selected_text(&ed), "<ul><li>2</li></ul>");
    type_chars(&mut ed, "gX");
    assert_eq!(selected_text(&ed), "<p>1</p>");
}

/// The rust grammar defines no element object, so tags inside a string are
/// found by the lexical scan for both selection and navigation.
#[test]
fn tags_in_a_rust_string_use_the_lexical_scan() {
    let mut ed = rust_editor("fn f() {\n    let s = \"<p>-[x]></p>\";\n}\n");
    type_chars(&mut ed, "max");
    assert_eq!(selected_text(&ed), "<p>x</p>");

    let mut ed = rust_editor("-[f]>n f() {\n    let s = \"<p>x</p>\";\n}\n");
    type_chars(&mut ed, "gx");
    assert_eq!(selected_text(&ed), "<p>x</p>");
}

// ── `#` on tags ──────────────────────────────────────────────────────────────

/// The state `#` leaves from each `(from, to)` state, in an editor `editor`
/// builds.
fn assert_matching_pair(editor: fn(&str) -> Editor, cases: &[(&str, &str)]) {
    for &(from, to) in cases {
        let mut ed = editor(from);
        type_chars(&mut ed, "#");
        assert_eq!(state(&ed), to, "from {from:?}");
    }
}

/// `#` from each state finds nothing: the selection stays and the command
/// says so.
fn assert_matching_pair_finds_nothing(editor: fn(&str) -> Editor, sources: &[&str]) {
    for &source in sources {
        let mut ed = editor(source);
        type_chars(&mut ed, "#");
        assert_eq!(state(&ed), source);
        assert!(status(&ed).contains("no match"), "from {source:?}");
    }
}

#[test]
fn matching_pair_pairs_tags_by_the_grammars_elements() {
    assert_matching_pair(
        html_editor,
        &[
            ("-[<]>div><p>x</p></div>\n", "<div><p>x</p>-[<]>/div>\n"),
            ("<d-[i]>v><p>x</p></div>\n", "<div><p>x</p>-[<]>/div>\n"),
            (
                "<div cl-[a]>ss=\"a\">x</div>\n",
                "<div class=\"a\">x-[<]>/div>\n",
            ),
            (
                "<div title=\"a>b\"-[>]>x</div>\n",
                "<div title=\"a>b\">x-[<]>/div>\n",
            ),
            ("<div><p>x</p></di-[v]>>\n", "-[<]>div><p>x</p></div>\n"),
            (
                "<div>-[<]>div>x</div></div>\n",
                "<div><div>x-[<]>/div></div>\n",
            ),
            (
                "<div><div>x</div></div-[>]>\n",
                "-[<]>div><div>x</div></div>\n",
            ),
        ],
    );
}

/// The html grammar reads a `<script>`'s body as raw text, so a tag-shaped
/// run in it pairs with nothing, where the lexical scan would pair it.
#[test]
fn matching_pair_on_a_tag_in_script_text_finds_nothing() {
    assert_matching_pair_finds_nothing(
        html_editor,
        &["<script>var s = \"-[<]>b>x</b>\";</script>\n"],
    );
}

#[test]
fn matching_pair_pairs_tags_the_grammar_pairs_whatever_their_case() {
    assert_matching_pair(
        html_editor,
        &[
            ("-[<]>DIV>x</div>\n", "<DIV>x-[<]>/div>\n"),
            ("<DIV>x</-[d]>iv>\n", "-[<]>DIV>x</div>\n"),
        ],
    );
}

#[test]
fn matching_pair_on_a_tag_without_its_own_end_tag_finds_nothing() {
    assert_matching_pair_finds_nothing(
        html_editor,
        &[
            "<p>a<b-[r]>>b</p>\n",
            "<p>a<im-[g]>/>b</p>\n",
            "<div>-[x]></div>\n",
            "<ul><-[l]>i><b>x</b></ul>\n",
        ],
    );
}

#[test]
fn matching_pair_on_the_last_child_of_an_implicitly_closed_element_pairs_its_tags() {
    assert_matching_pair(
        html_editor,
        &[("<ul><li><b>x</-[b]>></ul>\n", "<ul><li>-[<]>b>x</b></ul>\n")],
    );
}

#[test]
fn matching_pair_on_a_bracket_in_a_markup_buffer_pairs_the_bracket() {
    assert_matching_pair(html_editor, &[("<p>-[(]>x)</p>\n", "<p>(x-[)]></p>\n")]);
}

/// A buffer with no grammar, and one whose grammar defines no element
/// object, pair tags by the lexical scan.
#[test]
fn matching_pair_without_a_markup_grammar_uses_the_lexical_scan() {
    assert_matching_pair(editor_from, &[("-[<]>b>x</b>\n", "<b>x-[<]>/b>\n")]);
    assert_matching_pair(
        rust_editor,
        &[(
            "fn f() {\n    let s = \"-[<]>b>x</b>\";\n}\n",
            "fn f() {\n    let s = \"<b>x-[<]>/b>\";\n}\n",
        )],
    );
}

/// `#` reads the element spans `g x`/`g X` collect, so the three keep
/// agreeing in one buffer.
#[test]
fn matching_pair_between_tag_navigations() {
    let mut ed = html_editor("-[a]> <p>x</p>\n");
    type_chars(&mut ed, "gx");
    assert_eq!(state(&ed), "a <[<p>x</p>]-\n");
    type_chars(&mut ed, "#");
    assert_eq!(state(&ed), "a <p>x-[<]>/p>\n");
    type_chars(&mut ed, "gX");
    assert_eq!(state(&ed), "a <[<p>x</p>]-\n");
}

#[test]
fn matching_pair_ignores_a_count() {
    let mut ed = editor_from("-[(]>hello)\n");
    type_chars(&mut ed, "2#");
    assert_eq!(state(&ed), "(hello-[)]>\n");
}

/// `#` reparses before reading the element spans only where a grammar
/// defines them: in a rust buffer, a `#` right after an edit pairs its
/// bracket without bringing the tree up to date.
#[test]
fn matching_pair_without_an_element_grammar_does_not_reparse() {
    let mut ed = rust_editor("fn f() {\n    -[l]>et y = (1);\n}\n");
    let bid = ed.focused_buffer_id();
    // `feed_key` bypasses `settle`, so no reparse is posted or drained.
    ed.feed_key(key('x'));
    ed.feed_key(key('d'));
    select_marked(&mut ed, "fn f() -[{]>\n}\n");
    ed.feed_key(key('#'));
    assert_eq!(state(&ed), "fn f() {\n-[}]>\n");
    let buf = ed.state.buffers.get(bid);
    let syn = buf.syntax.as_ref().expect("syntax");
    assert!(!syn.is_current(buf.text().generation()));
}
