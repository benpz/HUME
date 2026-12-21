use super::*;

#[test]
fn strip_snippet_default_placeholder_becomes_its_default_text() {
    assert_eq!(strip_snippet("${1:foo}"), "foo");
}

#[test]
fn strip_snippet_bare_tabstop_is_dropped() {
    assert_eq!(strip_snippet("before$0after"), "beforeafter");
}

#[test]
fn strip_snippet_multi_digit_tabstop_is_dropped() {
    assert_eq!(strip_snippet("$12"), "");
}

#[test]
fn strip_snippet_empty_default_becomes_empty_string() {
    assert_eq!(strip_snippet("${1:}"), "");
}

#[test]
fn strip_snippet_placeholder_with_no_colon_becomes_empty_string() {
    assert_eq!(strip_snippet("${1}"), "");
}

#[test]
fn strip_snippet_unterminated_placeholder_consumes_to_end_of_string() {
    assert_eq!(strip_snippet("${1:foo"), "foo");
}

#[test]
fn strip_snippet_the_lsp_md_documented_example() {
    assert_eq!(
        strip_snippet("for ${1:x} in ${2:iter} {\n    $0\n}"),
        "for x in iter {\n    \n}"
    );
}

#[test]
fn strip_snippet_leaves_plain_text_untouched() {
    assert_eq!(
        strip_snippet("no snippet syntax here"),
        "no snippet syntax here"
    );
}

#[test]
fn strip_snippet_a_dollar_followed_by_a_digit_is_always_a_tabstop_reference() {
    // "$5" is a bare tabstop ref (dropped) even mid-word: "$5.00" is
    // not special-cased as currency; only the digit run after `$` is
    // consumed.
    assert_eq!(strip_snippet("$5.00"), ".00");
}

#[test]
fn strip_snippet_a_dollar_with_no_following_brace_or_digit_is_copied_literally() {
    assert_eq!(strip_snippet("price: $x"), "price: $x");
}

#[test]
fn text_edit_from_json_lenient_reads_the_edit_shape() {
    let v = serde_json::json!({
        "range": {"start": {"line": 1, "character": 2}, "end": {"line": 1, "character": 5}},
        "newText": "foo",
    });
    let te = text_edit_from_json_lenient(&v).expect("well-formed edit");
    assert_eq!(te.new_text, "foo");
    assert_eq!(te.range.start, lsp_types::Position::new(1, 2));
    assert_eq!(te.range.end, lsp_types::Position::new(1, 5));
}

#[test]
fn text_edit_from_json_lenient_prefers_the_narrower_insert_range() {
    // `InsertReplaceEdit` has both an `insert` and a wider `replace` range;
    // only `insert` is read, matching the strict-parse path's own choice
    // (see `CompletionItem::from_typed` in `hume-editor`).
    let v = serde_json::json!({
        "insert": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 2}},
        "replace": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 9}},
        "newText": "foo",
    });
    let te = text_edit_from_json_lenient(&v).expect("well-formed edit");
    assert_eq!(te.range.end, lsp_types::Position::new(0, 2));
}

#[test]
fn text_edit_from_json_lenient_drops_a_malformed_edit() {
    let v = serde_json::json!({"range": {"start": {"line": 0, "character": 0}}});
    assert!(
        text_edit_from_json_lenient(&v).is_none(),
        "missing end/newText must be dropped, not panic or fabricate a value"
    );
}

#[test]
fn parse_additional_text_edits_lenient_collects_well_formed_entries_and_drops_malformed_ones() {
    let v = serde_json::json!({
        "additionalTextEdits": [
            {"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}, "newText": "a"},
            {"range": {"start": {"line": 1, "character": 0}}},
        ],
    });
    let edits = parse_additional_text_edits_lenient(&v);
    assert_eq!(edits.len(), 1, "the malformed second entry is dropped");
    assert_eq!(edits[0].new_text, "a");
}

#[test]
fn parse_additional_text_edits_lenient_is_empty_when_the_key_is_absent() {
    let v = serde_json::json!({});
    assert!(parse_additional_text_edits_lenient(&v).is_empty());
}

// ── completion_response_items ────────────────────────────────────────────────

#[test]
fn completion_response_items_from_a_bare_array_has_no_incomplete_flag() {
    let v = serde_json::json!([{"label": "a"}, {"label": "b"}]);
    let (items, incomplete) = completion_response_items(&v).expect("a bare array is well-formed");
    assert_eq!(items.len(), 2);
    assert_eq!(incomplete, None);
}

#[test]
fn completion_response_items_from_a_completion_list_reads_is_incomplete() {
    let v = serde_json::json!({"items": [{"label": "a"}], "isIncomplete": true});
    let (items, incomplete) =
        completion_response_items(&v).expect("a CompletionList is well-formed");
    assert_eq!(items.len(), 1);
    assert_eq!(incomplete, Some(true));
}

#[test]
fn completion_response_items_missing_is_incomplete_defaults_to_false() {
    let v = serde_json::json!({"items": []});
    let (_, incomplete) = completion_response_items(&v).expect("items alone is well-formed");
    assert_eq!(incomplete, Some(false));
}

#[test]
fn completion_response_items_non_bool_is_incomplete_defaults_to_false() {
    let v = serde_json::json!({"items": [], "isIncomplete": "yes"});
    let (_, incomplete) =
        completion_response_items(&v).expect("a malformed isIncomplete is tolerated");
    assert_eq!(incomplete, Some(false));
}

#[test]
fn completion_response_items_rejects_an_object_missing_items() {
    let v = serde_json::json!({"isIncomplete": false});
    assert!(completion_response_items(&v).is_none());
}

#[test]
fn completion_response_items_rejects_a_scalar() {
    assert!(completion_response_items(&serde_json::json!("not a response")).is_none());
    assert!(completion_response_items(&serde_json::Value::Null).is_none());
}

fn range(sl: u32, sc: u32, el: u32, ec: u32) -> lsp_types::Range {
    lsp_types::Range {
        start: lsp_types::Position::new(sl, sc),
        end: lsp_types::Position::new(el, ec),
    }
}

#[test]
fn item_defaults_edit_range_reads_a_plain_range() {
    let v = serde_json::json!({
        "isIncomplete": false,
        "itemDefaults": {"editRange": {
            "start": {"line": 1, "character": 2},
            "end": {"line": 1, "character": 5},
        }},
        "items": [],
    });
    assert_eq!(item_defaults_edit_range(&v), Some(range(1, 2, 1, 5)));
}

/// The insert half of an `{insert, replace}` pair: the same half
/// `text_edit_from_json_lenient` takes.
#[test]
fn item_defaults_edit_range_reads_the_insert_half_of_an_insert_replace_pair() {
    let v = serde_json::json!({
        "itemDefaults": {"editRange": {
            "insert": {"start": {"line": 0, "character": 1}, "end": {"line": 0, "character": 3}},
            "replace": {"start": {"line": 0, "character": 1}, "end": {"line": 0, "character": 6}},
        }},
        "items": [],
    });
    assert_eq!(item_defaults_edit_range(&v), Some(range(0, 1, 0, 3)));
}

#[test]
fn item_defaults_edit_range_is_absent_without_defaults_and_for_a_bare_array() {
    assert_eq!(
        item_defaults_edit_range(&serde_json::json!({"items": []})),
        None
    );
    assert_eq!(
        item_defaults_edit_range(
            &serde_json::json!({"itemDefaults": {"commitCharacters": ["."]}, "items": []})
        ),
        None
    );
    assert_eq!(item_defaults_edit_range(&serde_json::json!([])), None);
}

#[test]
fn a_default_edit_range_missing_its_end_is_none() {
    let list =
        serde_json::json!({"itemDefaults": {"editRange": {"start": {"line": 0, "character": 1}}}});
    assert_eq!(item_defaults_edit_range(&list), None);
}

#[test]
fn a_default_insert_replace_pair_with_a_malformed_insert_half_is_none() {
    let list = serde_json::json!({"itemDefaults": {"editRange": {
        "insert": {"start": {"line": 0}},
        "replace": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 2}},
    }}});
    assert_eq!(item_defaults_edit_range(&list), None);
}

#[test]
fn item_fields_are_the_fields_of_the_protocol_item() {
    use lsp_types::{
        Command, CompletionItem, CompletionItemKind, CompletionItemLabelDetails,
        CompletionTextEdit, Documentation, InsertTextFormat, InsertTextMode, TextEdit,
    };

    let text_edit = TextEdit {
        range: lsp_types::Range::default(),
        new_text: String::new(),
    };
    let item = CompletionItem {
        label: String::new(),
        label_details: Some(CompletionItemLabelDetails::default()),
        kind: Some(CompletionItemKind::TEXT),
        detail: Some(String::new()),
        documentation: Some(Documentation::String(String::new())),
        deprecated: Some(false),
        preselect: Some(false),
        sort_text: Some(String::new()),
        filter_text: Some(String::new()),
        insert_text: Some(String::new()),
        insert_text_format: Some(InsertTextFormat::PLAIN_TEXT),
        insert_text_mode: Some(InsertTextMode::AS_IS),
        text_edit: Some(CompletionTextEdit::Edit(text_edit.clone())),
        additional_text_edits: Some(vec![text_edit]),
        command: Some(Command::new(String::new(), String::new(), None)),
        commit_characters: Some(Vec::new()),
        data: Some(serde_json::Value::Null),
        tags: Some(Vec::new()),
    };

    let json = serde_json::to_value(item).expect("an item serializes");
    let mut written: Vec<&str> = json
        .as_object()
        .expect("an item is an object")
        .keys()
        .map(String::as_str)
        .collect();
    written.sort_unstable();
    let mut fields = ITEM_FIELDS;
    fields.sort_unstable();
    assert_eq!(written, fields);
}

#[test]
fn check_item_accepts_an_item_of_protocol_fields() {
    let item = serde_json::json!({
        "label": "a.txt",
        "filterText": "a.txt",
        "kind": 17,
        "documentation": {"kind": "markdown", "value": "*a*"},
        "textEdit": {
            "range": {"start": {"line": 0, "character": 1}, "end": {"line": 0, "character": 3}},
            "newText": "a.txt",
        },
    });
    assert_eq!(check_item(&item), Ok(()));
}

#[test]
fn check_item_refuses_a_key_that_is_no_field() {
    let item = serde_json::json!({"label": "a", "insertTex": "b"});
    assert_eq!(
        check_item(&item),
        Err("\"insertTex\" is not a CompletionItem field".to_owned())
    );
}

#[test]
fn check_item_names_the_field_whose_value_has_the_wrong_type() {
    let item = serde_json::json!({"label": "a", "detail": 5, "kind": 1});
    assert_eq!(
        check_item(&item),
        Err("\"detail\": invalid type: integer `5`, expected a string".to_owned())
    );
}
