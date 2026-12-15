use super::{around, around_in, inner, inner_in, marked, unmarked};
use test_fixtures::{assert_finds_nothing, assert_state};

// ── Quotes ────────────────────────────────────────────────────────────────

#[test]
fn inner_double_quote_cursor_inside() {
    assert_state!("\"hel-[l]>o\"\n", inner('"'), "\"-[hello]>\"\n");
}

#[test]
fn around_double_quote_cursor_inside() {
    // around includes both quote chars; head = closing `"`.
    assert_state!("\"hel-[l]>o\"\n", around('"'), "-[\"hello\"]>\n");
}

#[test]
fn inner_double_quote_cursor_on_open() {
    assert_state!("-[\"]>hello\"\n", inner('"'), "\"-[hello]>\"\n");
}

#[test]
fn inner_double_quote_cursor_on_close() {
    assert_state!("\"hello-[\"]>\n", inner('"'), "\"-[hello]>\"\n");
}

#[test]
fn inner_double_quote_empty_finds_nothing() {
    assert_finds_nothing!("-[\"]>\"foo\n", inner('"'));
}

#[test]
fn inner_double_quote_second_pair() {
    // Two pairs on the same line: cursor in second pair selects second.
    assert_state!("\"a\" \"b-[c]>\"\n", inner('"'), "\"a\" \"-[bc]>\"\n");
}

#[test]
fn inner_single_quote_basic() {
    assert_state!("'hel-[l]>o'\n", inner('\''), "'-[hello]>'\n");
}

#[test]
fn inner_backtick_basic() {
    assert_state!("`hel-[l]>o`\n", inner('`'), "`-[hello]>`\n");
}

#[test]
fn inner_double_quote_not_inside_finds_nothing() {
    assert_finds_nothing!("hel-[l]>o\n", inner('"'));
}

// ── around_quote variants ─────────────────────────────────────────────────

#[test]
fn around_single_quote_basic() {
    assert_state!("'hel-[l]>o'\n", around('\''), "-['hello']>\n");
}

#[test]
fn around_backtick_basic() {
    assert_state!("`hel-[l]>o`\n", around('`'), "-[`hello`]>\n");
}

#[test]
fn inner_double_quote_starts_after_an_opening_quote_that_carries_a_combining_mark() {
    assert_state!("\"\u{301}-[a]>b\"\n", inner('"'), "\"\u{301}-[ab]>\"\n");
}

#[test]
fn inner_double_quote_from_a_quote_joined_to_a_prepend_mark() {
    assert_state!("-[\u{600}\"]>x\"\n", inner('"'), "\u{600}\"-[x]>\"\n");
}

// ── Escaped quotes ────────────────────────────────────────────────────────

#[test]
fn around_single_quote_skips_a_backslash_escaped_quote() {
    assert_state!(
        "foo = 'surrounded -[w]>ith \\' character'\n",
        around('\''),
        "foo = -['surrounded with \\' character']>\n"
    );
}

#[test]
fn inner_single_quote_skips_a_backslash_escaped_quote() {
    assert_state!(
        "foo = 'surrounded -[w]>ith \\' character'\n",
        inner('\''),
        "foo = '-[surrounded with \\' character]>'\n"
    );
}

#[test]
fn around_single_quote_closes_after_an_escaped_backslash() {
    assert_state!("'-[a]>\\\\' 'b'\n", around('\''), "-['a\\\\']> 'b'\n");
}

#[test]
fn around_single_quote_from_the_escaped_quote_selects_the_enclosing_string() {
    assert_state!("'a\\-[']>b'\n", around('\''), "-['a\\'b']>\n");
}

// ── Strings a parser finds ────────────────────────────────────────────────

#[test]
fn around_double_quote_in_a_string_closes_on_its_quote_after_a_backslash() {
    assert_state!(
        "r\"-[C]>:\\\" \"x\"\n",
        around_in('"', &[unmarked(0, 6), unmarked(7, 10)]),
        "r-[\"C:\\\"]> \"x\"\n"
    );
}

#[test]
fn around_double_quote_in_a_prefixed_string_keeps_a_quote_inside() {
    assert_state!(
        "r#\"-[x]>\"y\"#\n",
        around_in('"', &[unmarked(0, 8)]),
        "r#-[\"x\"y\"]>#\n"
    );
}

#[test]
fn around_double_quote_in_a_string_of_another_quote_pairs_its_inner_quotes() {
    assert_state!(
        "'say \"-[h]>i\"'\n",
        around_in('"', &[unmarked(0, 10)]),
        "'say -[\"hi\"]>'\n"
    );
}

#[test]
fn around_double_quote_after_a_string_pairs_the_quotes_past_it() {
    assert_state!(
        "r\"C:\\\" \"-[y]>\"\n",
        around_in('"', &[unmarked(0, 6)]),
        "r\"C:\\\" -[\"y\"]>\n"
    );
}

#[test]
fn around_double_quote_in_nested_strings_selects_the_innermost() {
    assert_state!(
        "f\"{x[\"-[k]>\"]}\"\n",
        around_in('"', &[unmarked(0, 11), unmarked(5, 8)]),
        "f\"{x[-[\"k\"]>]}\"\n"
    );
}

#[test]
fn around_double_quote_in_a_string_reaching_past_its_line_selects_it_whole() {
    assert_state!(
        "\"a\n-[b]>\" \"c\"\n",
        around_in('"', &[unmarked(0, 5)]),
        "-[\"a\nb\"]> \"c\"\n"
    );
}

#[test]
fn inner_double_quote_on_a_docstring_s_middle_line_selects_its_lines() {
    assert_state!(
        "\"\"\"\n-[x]>\n\"\"\"\n",
        inner_in('"', &[marked((0, 9), (3, 6))]),
        "\"\"\"-[\nx\n]>\"\"\"\n"
    );
}

#[test]
fn inner_double_quote_in_a_triple_quoted_string_selects_its_content() {
    assert_state!(
        "\"\"\"a-[b]>c\"\"\"\n",
        inner_in('"', &[marked((0, 9), (3, 6))]),
        "\"\"\"-[abc]>\"\"\"\n"
    );
}

#[test]
fn around_double_quote_in_a_triple_quoted_string_selects_all_its_quotes() {
    assert_state!(
        "\"\"\"a-[b]>c\"\"\"\n",
        around_in('"', &[marked((0, 9), (3, 6))]),
        "-[\"\"\"abc\"\"\"]>\n"
    );
}

#[test]
fn inner_double_quote_in_a_triple_quoted_string_keeps_a_quote_beside_its_delimiter() {
    assert_state!(
        "\"\"\"\"-[a]>\"\"\"\n",
        inner_in('"', &[marked((0, 8), (3, 5))]),
        "\"\"\"-[\"a]>\"\"\"\n"
    );
}

#[test]
fn around_double_quote_in_a_marked_prefixed_string_leaves_out_its_affixes() {
    assert_state!(
        "r#\"-[x]>\"y\"#\n",
        around_in('"', &[marked((0, 8), (3, 6))]),
        "r#-[\"x\"y\"]>#\n"
    );
}

#[test]
fn inner_double_quote_in_a_marked_prefixed_string_selects_its_content() {
    assert_state!(
        "r#\"-[x]>\"y\"#\n",
        inner_in('"', &[marked((0, 8), (3, 6))]),
        "r#\"-[x\"y]>\"#\n"
    );
}

#[test]
fn around_double_quote_in_a_string_marked_by_other_quotes_pairs_its_inner_quotes() {
    assert_state!(
        "'say \"-[h]>i\"'\n",
        around_in('"', &[marked((0, 10), (1, 9))]),
        "'say -[\"hi\"]>'\n"
    );
}

#[test]
fn inner_double_quote_in_an_unmarked_triple_quoted_string_selects_its_content() {
    assert_state!(
        "\"\"\"a-[b]>c\"\"\"\n",
        inner_in('"', &[unmarked(0, 9)]),
        "\"\"\"-[abc]>\"\"\"\n"
    );
}

#[test]
fn inner_double_quote_in_an_unmarked_string_of_four_quote_runs_takes_three() {
    assert_state!(
        "\"\"\"\"-[a]>\"\"\"\"\n",
        inner_in('"', &[unmarked(0, 9)]),
        "\"\"\"-[\"a\"]>\"\"\"\n"
    );
}

#[test]
fn around_double_quote_in_an_unmarked_empty_string_selects_its_two_quotes() {
    assert_state!(
        "x -[\"]>\" y\n",
        around_in('"', &[unmarked(2, 4)]),
        "x -[\"\"]> y\n"
    );
}

#[test]
fn around_double_quote_in_an_unmarked_empty_triple_quoted_string_selects_its_six_quotes() {
    assert_state!(
        "x \"\"-[\"]>\"\"\" y\n",
        around_in('"', &[unmarked(2, 8)]),
        "x -[\"\"\"\"\"\"]> y\n"
    );
}
