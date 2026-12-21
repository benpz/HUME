//! Which origin's grammar and definition a language keeps.

use super::*;

// ── Grammar ranking ──────────────────────────────────────────────────────

/// The rust fixture grammar with its highlights query.
fn rust_grammar() -> GrammarSource {
    rust_source(QueryFiles::new(grammar_query_path("rust")))
}

/// Whether `name`'s held grammar is the rust fixture: it loads, where a
/// [`GrammarSource::missing`] one fails.
fn holds_rust(reg: &mut LanguageRegistry, name: &str) -> bool {
    let id = reg.id_of(name).expect("the name is interned");
    reg.load_grammar(id, &mut ScopeRegistry::new()).is_some()
}

#[test]
fn a_plugins_grammar_does_not_replace_the_users() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    reg.register_grammar("rust", rust_grammar(), ConfigOrigin::User);

    let shadowed =
        reg.register_grammar("rust", GrammarSource::missing("rust"), ConfigOrigin::Plugin);

    assert_eq!(shadowed, None);
    assert!(holds_rust(&mut reg, "rust"));
}

#[test]
fn a_users_grammar_replaces_a_plugins_and_a_plugins_replaces_a_bundled_one() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    reg.register_grammar("rust", rust_grammar(), ConfigOrigin::Plugin);
    let replaced = reg.register_grammar("rust", GrammarSource::missing("rust"), ConfigOrigin::User);
    assert_eq!(replaced, reg.id_of("rust"));
    assert!(!holds_rust(&mut reg, "rust"));

    reg.register_grammar("go", rust_grammar(), ConfigOrigin::Bundled);
    reg.register_grammar("go", GrammarSource::missing("go"), ConfigOrigin::Plugin);
    assert!(!holds_rust(&mut reg, "go"));
}

#[test]
fn a_second_grammar_from_one_origin_replaces_the_first() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    reg.register_grammar("rust", rust_grammar(), ConfigOrigin::User);

    let replaced = reg.register_grammar("rust", GrammarSource::missing("rust"), ConfigOrigin::User);

    assert_eq!(replaced, reg.id_of("rust"));
    assert!(!holds_rust(&mut reg, "rust"));
}

#[test]
fn a_loaded_grammar_keeps_the_origin_that_registered_it() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    reg.register_grammar("rust", rust_grammar(), ConfigOrigin::User);
    assert!(holds_rust(&mut reg, "rust"));

    let shadowed =
        reg.register_grammar("rust", GrammarSource::missing("rust"), ConfigOrigin::Plugin);

    assert_eq!(shadowed, None);
    let id = reg.id_of("rust").expect("rust is interned");
    assert!(reg.loaded_grammar(id).is_some(), "the loaded bundle stays");
}

#[test]
fn a_shadowed_attach_compiles_nothing() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    reg.register_grammar("rust", rust_grammar(), ConfigOrigin::User);

    let attached = reg
        .attach_grammar(
            "rust",
            &GrammarSource::missing("rust"),
            ConfigOrigin::Plugin,
            &mut ScopeRegistry::new(),
        )
        .expect("a shadowed attach opens no library, so it cannot fail");

    assert!(attached.is_none());
    assert!(holds_rust(&mut reg, "rust"));
}

// ── Identity ranking ─────────────────────────────────────────────────────

#[test]
fn a_user_definition_replaces_the_bundled_one_and_a_plugins_does_not_replace_it() {
    let mut reg = LanguageRegistry::for_testing();
    assert_eq!(
        define(&mut reg, "tsx", "tsx", ConfigOrigin::Bundled),
        WriteOutcome::Applied
    );
    assert_eq!(
        define(&mut reg, "tsx", "utsx", ConfigOrigin::User),
        WriteOutcome::Applied
    );
    assert_eq!(
        define(&mut reg, "tsx", "ptsx", ConfigOrigin::Plugin),
        WriteOutcome::Shadowed
    );
    let tsx = reg.id_of("tsx");
    assert_eq!(reg.by_file_name("a.utsx", None), tsx);
    assert_eq!(reg.by_file_name("a.tsx", None), None);
    assert_eq!(reg.by_file_name("a.ptsx", None), None);
}

#[test]
fn a_second_definition_from_one_tier_replaces_the_first() {
    let mut reg = LanguageRegistry::for_testing();
    assert_eq!(
        define(&mut reg, "tsx", "first", ConfigOrigin::Plugin),
        WriteOutcome::Applied
    );
    assert_eq!(
        define(&mut reg, "tsx", "second", ConfigOrigin::Plugin),
        WriteOutcome::Applied
    );
    assert_eq!(reg.by_file_name("a.second", None), reg.id_of("tsx"));
    assert_eq!(reg.by_file_name("a.first", None), None);
}

/// A grammar defines the language it names with no detection data, which
/// a later definition from any tier then gives it.
#[test]
fn a_grammar_defines_its_language_and_leaves_its_detection_to_a_definition() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_grammar(
        "zlang",
        rust_source(QueryFiles::new("unused.scm".into())),
        ConfigOrigin::User,
    );
    let zlang = reg.defined_id("zlang");
    assert!(zlang.is_some(), "a grammar defines its language");
    assert!(reg.iter_names().any(|name| name == "zlang"));

    assert_eq!(
        define(&mut reg, "zlang", "zl", ConfigOrigin::Bundled),
        WriteOutcome::Applied
    );
    assert_eq!(reg.by_file_name("a.zl", None), zlang);
}

/// Removing a language its grammar alone defined leaves it undefined, with
/// no grammar.
#[test]
fn remove_takes_away_a_language_only_its_grammar_defined() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_grammar(
        "zlang",
        rust_source(QueryFiles::new("unused.scm".into())),
        ConfigOrigin::User,
    );

    reg.remove("zlang");

    assert_eq!(reg.defined_id("zlang"), None);
    assert!(!reg.has_grammar("zlang"));
}
