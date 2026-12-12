//! Loading a grammar's query files, and the parts left out.

use super::*;

#[test]
fn check_grammar_of_a_grammar_that_loads_registers_nothing() {
    require_grammars(&["rust"]);
    let reg = LanguageRegistry::for_testing();

    reg.check_grammar(
        "rust",
        &rust_source(QueryFiles::new(grammar_query_path("rust"))),
    )
    .expect("the rust fixture grammar loads");

    assert!(!reg.has_grammar("rust"));
}

#[test]
fn check_grammar_with_highlights_that_do_not_compile_fails() {
    require_grammars(&["rust"]);
    let (_dir, hl_path) = write_temp_scm("highlights.scm", "(no_such_node) @keyword");
    let reg = LanguageRegistry::for_testing();

    let err = reg
        .check_grammar("rust", &rust_source(QueryFiles::new(hl_path)))
        .unwrap_err();

    assert!(
        matches!(err, super::RegisterError::QueryBuild(_)),
        "{err:?}"
    );
}

#[test]
fn attach_grammar_with_valid_injections_populates_bundle() {
    require_grammars(&["rust"]);
    let hl_path = grammar_query_path("rust");
    let (_dir, inj_path) = write_temp_scm(
        "injections.scm",
        r#"((_) @injection.content (#set! injection.language "markdown"))"#,
    );

    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let bundle = reg
        .attach_grammar(
            "rust",
            &rust_source(
                QueryFiles::new(hl_path.clone()).with(OptionalQuery::Injections, inj_path.clone()),
            ),
            ConfigOrigin::User,
            &mut scope_reg,
        )
        .expect("attach with valid injections must succeed")
        .expect("no higher origin holds the grammar");

    let injections = bundle
        .injections
        .as_ref()
        .expect("injections query must be populated");
    assert_eq!(injections.patterns.len(), 1);
    assert_eq!(
        injections.patterns[0].language.as_deref(),
        Some("markdown"),
        "static #set! injection.language must be captured"
    );
}

#[test]
fn attach_grammar_without_injections_file_leaves_injections_none() {
    require_grammars(&["rust"]);
    let hl_path = grammar_query_path("rust");

    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let bundle = reg
        .attach_grammar(
            "rust",
            &rust_source(QueryFiles::new(hl_path.clone())),
            ConfigOrigin::User,
            &mut scope_reg,
        )
        .expect("attach without injections must succeed")
        .expect("no higher origin holds the grammar");

    assert!(
        bundle.injections.is_none(),
        "no injections file given → injections must stay None"
    );
}

/// Attach rust with `kind`'s query file at `path`: the grammar loads with
/// no `kind` query, and its one report says why the file was left out.
fn attach_leaving_out(kind: OptionalQuery, path: std::path::PathBuf) -> FileSkip {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    let bundle = reg
        .attach_grammar(
            "rust",
            &rust_source(QueryFiles::new(grammar_query_path("rust")).with(kind, path)),
            ConfigOrigin::User,
            &mut ScopeRegistry::new(),
        )
        .expect("the grammar still loads")
        .expect("no higher origin holds the grammar");
    let present = match kind {
        OptionalQuery::Injections => bundle.injections.is_some(),
        OptionalQuery::TextObjects => bundle.textobjects.is_some(),
        OptionalQuery::Indents => bundle.indents.is_some(),
        OptionalQuery::Context => bundle.context.is_some(),
        OptionalQuery::Folds => bundle.folds.is_some(),
        OptionalQuery::Locals => bundle.locals.is_some(),
    };
    assert!(!present, "{} must be left out", kind.file_name());
    let mut reports = reg.take_load_reports();
    match (reports.pop(), reports.is_empty()) {
        (Some((_, LoadReport::Skipped(Skipped::File { kind: k, reason }))), true) if k == kind => {
            reason
        }
        other => panic!("expected one report leaving out {kind:?}, got {other:?}"),
    }
}

#[test]
fn an_injections_scm_that_does_not_compile_is_left_out() {
    let (_dir, path) = write_temp_scm("injections.scm", "(this is not valid query syntax");
    let reason = attach_leaving_out(OptionalQuery::Injections, path);
    assert!(matches!(reason, FileSkip::Build(_)), "{reason:?}");
}

#[test]
fn a_textobjects_scm_that_does_not_compile_is_left_out() {
    let (_dir, path) = write_temp_scm("textobjects.scm", "(this is not valid query syntax");
    let reason = attach_leaving_out(OptionalQuery::TextObjects, path);
    assert!(matches!(reason, FileSkip::Build(_)), "{reason:?}");
}

#[test]
fn a_context_scm_naming_an_unknown_node_is_left_out() {
    let (_dir, path) = write_temp_scm("context.scm", "(nonexistent_node) @context");
    let reason = attach_leaving_out(OptionalQuery::Context, path);
    assert!(matches!(reason, FileSkip::Build(_)), "{reason:?}");
}

#[test]
fn a_folds_scm_capturing_no_fold_is_left_out() {
    let (_dir, path) = write_temp_scm("folds.scm", "(block) @region");
    let reason = attach_leaving_out(OptionalQuery::Folds, path);
    assert!(
        matches!(reason, FileSkip::NamesNothing("a @fold capture")),
        "{reason:?}"
    );
}

#[test]
fn a_context_scm_capturing_no_context_is_left_out() {
    let (_dir, path) = write_temp_scm("context.scm", "(function_item) @scope");
    let reason = attach_leaving_out(OptionalQuery::Context, path);
    assert!(
        matches!(
            reason,
            FileSkip::NamesNothing(r#"a @context capture or a #make-range! "context""#)
        ),
        "{reason:?}"
    );
}

#[test]
fn an_injections_scm_capturing_no_content_is_left_out() {
    let (_dir, path) = write_temp_scm(
        "injections.scm",
        r#"((macro_invocation (token_tree) @block) (#set! injection.language "rust"))"#,
    );
    let reason = attach_leaving_out(OptionalQuery::Injections, path);
    assert!(
        matches!(
            reason,
            FileSkip::NamesNothing("an @injection.content capture")
        ),
        "{reason:?}"
    );
}

#[test]
fn a_textobjects_scm_capturing_no_object_is_left_out() {
    let (_dir, path) = write_temp_scm("textobjects.scm", "(function_item) @function");
    let reason = attach_leaving_out(OptionalQuery::TextObjects, path);
    assert!(
        matches!(
            reason,
            FileSkip::NamesNothing(
                "an object capture such as @function.inside, or a #make-range! naming one"
            )
        ),
        "{reason:?}"
    );
}

#[test]
fn an_indents_scm_capturing_no_indent_is_left_out() {
    let (_dir, path) = write_temp_scm("indents.scm", "(block) @scope");
    let reason = attach_leaving_out(OptionalQuery::Indents, path);
    assert!(
        matches!(
            reason,
            FileSkip::NamesNothing("an indent capture such as @indent or @outdent")
        ),
        "{reason:?}"
    );
}

#[test]
fn a_missing_injections_scm_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let reason = attach_leaving_out(OptionalQuery::Injections, dir.path().join("injections.scm"));
    assert!(matches!(reason, FileSkip::Read(_)), "{reason:?}");
}

#[test]
fn a_locals_scm_that_does_not_compile_is_left_out() {
    let (_dir, path) = write_temp_scm("locals.scm", "(nonexistent_node) @local.scope");
    let reason = attach_leaving_out(OptionalQuery::Locals, path);
    assert!(matches!(reason, FileSkip::Build(_)), "{reason:?}");
}

#[test]
fn a_locals_scm_capturing_nothing_it_reads_is_left_out() {
    let (_dir, path) = write_temp_scm("locals.scm", "(identifier) @name");
    let reason = attach_leaving_out(OptionalQuery::Locals, path);
    assert!(
        matches!(
            reason,
            FileSkip::NamesNothing("a @local.scope, @local.definition or @local.reference capture")
        ),
        "{reason:?}"
    );
}

#[test]
fn every_fixture_locals_scm_loads_with_nothing_skipped() {
    for name in ["c", "python", "rust"] {
        require_grammars(&[name]);
        let highlights = std::fs::read_to_string(grammar_query_path(name))
            .expect("read the fixture highlights.scm");
        let bundle = crate::test_support::make_bundle(
            name,
            &format!("tree_sitter_{name}"),
            &highlights,
            &[(
                OptionalQuery::Locals,
                &crate::test_support::fixture_query(name, OptionalQuery::Locals),
            )],
        );
        assert!(bundle.locals.is_some(), "{name}'s locals.scm names locals");
    }
}

#[test]
fn a_skipped_part_reads_as_its_file_and_why() {
    let (_dir, path) = write_temp_scm("folds.scm", "(block) @region");
    let reason = attach_leaving_out(OptionalQuery::Folds, path);
    let skipped = Skipped::File {
        kind: OptionalQuery::Folds,
        reason,
    };
    assert_eq!(
        skipped.to_string(),
        "folds.scm is left out: it names nothing to use, it needs a @fold capture"
    );
}

#[test]
fn a_highlights_pattern_with_an_unsupported_predicate_is_skipped() {
    let skipped = crate::test_support::rust_skips(
        "(identifier) @variable\n\n((identifier) @function (#frobnicate! @function))\n",
        &[],
    );
    let [skip @ Skipped::Pattern { file, .. }] = skipped.as_slice() else {
        panic!("expected one skipped pattern, got {skipped:?}");
    };
    assert_eq!(*file, QueryFile::Highlights);
    assert_eq!(
        skip.to_string(),
        "highlights.scm: Query error at 3:1. Invalid predicate: #frobnicate! is not supported; \
         the pattern is left out"
    );
}

#[test]
fn a_file_whose_only_capturing_pattern_is_skipped_names_nothing() {
    for (kind, src) in [
        (
            OptionalQuery::Injections,
            "((macro_invocation (token_tree) @injection.content) (#frobnicate! @injection.content))",
        ),
        (
            OptionalQuery::TextObjects,
            "((function_item) @function.around (#frobnicate! @function.around))",
        ),
        (
            OptionalQuery::Indents,
            "((block) @indent (#frobnicate! @indent))",
        ),
        (
            OptionalQuery::Context,
            "((function_item) @context (#frobnicate! @context))",
        ),
        (OptionalQuery::Folds, "((block) @fold (#frobnicate! @fold))"),
        (
            OptionalQuery::Locals,
            "((block) @local.scope (#frobnicate! @local.scope))",
        ),
    ] {
        let skipped = crate::test_support::rust_skips("", &[(kind, src)]);
        let [
            Skipped::Pattern { file, .. },
            Skipped::File {
                kind: left_out,
                reason: FileSkip::NamesNothing(_),
            },
        ] = skipped.as_slice()
        else {
            panic!("{kind:?}: expected the pattern and the file left out, got {skipped:?}");
        };
        assert_eq!(*file, QueryFile::Optional(kind));
        assert_eq!(*left_out, kind);
    }
}

#[test]
fn a_highlights_pattern_both_local_and_not_is_skipped() {
    let skipped = crate::test_support::rust_skips(
        "(identifier) @variable\n((identifier) @function (#is? local) (#is-not? local))\n",
        &[],
    );
    let [skip @ Skipped::Pattern { file, .. }] = skipped.as_slice() else {
        panic!("expected one skipped pattern, got {skipped:?}");
    };
    assert_eq!(*file, QueryFile::Highlights);
    assert_eq!(
        skip.to_string(),
        "highlights.scm: Query error at 2:1. Invalid predicate: #is? local and #is-not? local \
         never hold together; the pattern is left out"
    );
}

#[test]
fn a_highlights_pattern_reading_locals_is_not_skipped() {
    let skipped = crate::test_support::rust_skips(
        "((identifier) @function (#is-not? local))\n((identifier) @variable (#is? local))\n",
        &[],
    );
    assert!(skipped.is_empty(), "{skipped:?}");
}

#[test]
fn check_grammar_passes_a_grammar_with_a_skipped_part() {
    require_grammars(&["rust"]);
    let (_dir, path) = write_temp_scm("folds.scm", "((block) @fold (#frobnicate! @fold))");
    let reg = LanguageRegistry::for_testing();
    reg.check_grammar(
        "rust",
        &rust_source(QueryFiles::new(grammar_query_path("rust")).with(OptionalQuery::Folds, path)),
    )
    .expect("a skipped pattern leaves the grammar loading");
}

#[test]
fn attach_grammar_with_valid_textobjects_populates_bundle() {
    require_grammars(&["rust"]);
    let hl_path = grammar_query_path("rust");
    let to_path = require_helix_query("rust", OptionalQuery::TextObjects.file_name());

    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let bundle = reg
        .attach_grammar(
            "rust",
            &rust_source(
                QueryFiles::new(hl_path.clone()).with(OptionalQuery::TextObjects, to_path.clone()),
            ),
            ConfigOrigin::User,
            &mut scope_reg,
        )
        .expect("attach with valid textobjects must succeed")
        .expect("no higher origin holds the grammar");

    let textobjects = bundle
        .textobjects
        .as_ref()
        .expect("textobjects query must be populated");
    assert!(
        textobjects.defines(
            crate::textobjects::ObjectKind::Function,
            crate::textobjects::ObjectSpan::Around
        ),
        "function.around must be defined by the real rust textobjects query"
    );
}

#[test]
fn attach_grammar_without_textobjects_file_leaves_textobjects_none() {
    require_grammars(&["rust"]);
    let hl_path = grammar_query_path("rust");

    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let bundle = reg
        .attach_grammar(
            "rust",
            &rust_source(QueryFiles::new(hl_path.clone())),
            ConfigOrigin::User,
            &mut scope_reg,
        )
        .expect("attach without textobjects must succeed")
        .expect("no higher origin holds the grammar");

    assert!(
        bundle.textobjects.is_none(),
        "no textobjects file given → textobjects must stay None"
    );
}

#[test]
fn query_files_get_returns_what_with_stored_per_kind() {
    let files = QueryFiles::new("hl.scm".into());
    assert_eq!(files.highlights(), Path::new("hl.scm"));
    for kind in OptionalQuery::ALL {
        assert_eq!(files.get(kind), None, "{kind:?} is unset on a fresh set");
    }

    for kind in OptionalQuery::ALL {
        let path = format!("{}-path", kind.name());
        let files = QueryFiles::new("hl.scm".into()).with(kind, path.clone().into());
        assert_eq!(files.get(kind), Some(Path::new(&path)));
        for other in OptionalQuery::ALL.into_iter().filter(|&k| k != kind) {
            assert_eq!(files.get(other), None, "{other:?} stays unset");
        }
    }
}
