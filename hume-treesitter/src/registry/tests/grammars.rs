//! Registering and loading a grammar.

use super::*;

#[test]
fn register_grammar_opens_nothing() {
    let mut reg = LanguageRegistry::for_testing();

    let id = reg
        .register_grammar(
            "missing",
            GrammarSource::missing("missing"),
            ConfigOrigin::User,
        )
        .expect("an empty slot takes a grammar");

    assert!(reg.has_grammar("missing"));
    assert!(reg.grammar_available(id));
    assert!(reg.loaded_grammar(id).is_none());
    assert_eq!(reg.defined_id("missing"), Some(id));
    assert_eq!(reg.take_bundled_pending(), vec![id]);
}

#[test]
fn load_grammar_compiles_once() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let id = reg
        .register_grammar(
            "rust",
            rust_source(QueryFiles::new(grammar_query_path("rust"))),
            ConfigOrigin::User,
        )
        .expect("an empty slot takes a grammar");

    let first = reg.load_grammar(id, &mut scope_reg).expect("rust loads");
    let second = reg
        .load_grammar(id, &mut scope_reg)
        .expect("a loaded grammar loads again");

    assert!(std::sync::Arc::ptr_eq(&first, &second));
    assert!(std::sync::Arc::ptr_eq(
        &first,
        reg.loaded_grammar(id).expect("rust is loaded")
    ));
}

#[test]
fn a_failed_load_is_queued_once_then_is_unavailable() {
    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let id = reg
        .register_grammar(
            "missing",
            GrammarSource::missing("missing"),
            ConfigOrigin::User,
        )
        .expect("an empty slot takes a grammar");

    assert!(reg.load_grammar(id, &mut scope_reg).is_none());
    assert!(reg.load_grammar(id, &mut scope_reg).is_none());

    let reports = reg.take_load_reports();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].0, id);
    assert!(matches!(
        reports[0].1,
        LoadReport::Failed(super::RegisterError::GrammarLoad(_))
    ));
    assert!(reg.take_load_reports().is_empty(), "taken once");
    assert!(!reg.has_grammar("missing"));
    assert!(!reg.grammar_available(id));
}

#[test]
fn re_registering_a_failed_grammar_makes_it_available_again() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let id = reg
        .register_grammar("rust", GrammarSource::missing("rust"), ConfigOrigin::User)
        .expect("an empty slot takes a grammar");
    assert!(reg.load_grammar(id, &mut scope_reg).is_none());

    reg.register_grammar(
        "rust",
        rust_source(QueryFiles::new(grammar_query_path("rust"))),
        ConfigOrigin::User,
    );

    assert!(reg.has_grammar("rust"));
    let bundle = reg.load_grammar(id, &mut scope_reg).expect("rust loads");
    assert_eq!(bundle.language, id);
}

#[test]
fn a_failed_attach_keeps_the_prior_bundle() {
    require_grammars(&["rust"]);
    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    let prior = reg
        .attach_grammar(
            "rust",
            &rust_source(QueryFiles::new(grammar_query_path("rust"))),
            ConfigOrigin::User,
            &mut scope_reg,
        )
        .expect("rust attaches")
        .expect("no higher origin holds the grammar");

    let result = reg.attach_grammar(
        "rust",
        &GrammarSource::missing("rust"),
        ConfigOrigin::User,
        &mut scope_reg,
    );

    assert!(result.is_err());
    let id = reg.id_of("rust").expect("rust is interned");
    assert!(std::sync::Arc::ptr_eq(
        &prior,
        reg.loaded_grammar(id).expect("the prior bundle stays")
    ));
}

#[test]
fn config_gen_is_unique_across_registries() {
    require_grammars(&["rust"]);
    let attach = || {
        LanguageRegistry::for_testing()
            .attach_grammar(
                "rust",
                &rust_source(QueryFiles::new(grammar_query_path("rust"))),
                ConfigOrigin::User,
                &mut ScopeRegistry::new(),
            )
            .expect("rust attaches")
            .expect("no higher origin holds the grammar")
    };

    let first = attach();
    let second = attach();

    assert_ne!(first.config_gen, second.config_gen);
}
