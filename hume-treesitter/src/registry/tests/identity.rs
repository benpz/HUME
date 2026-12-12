//! A language's identity: its name, extensions, globs, interpreters and roots.

use super::*;

#[test]
fn language_registry_by_ext_lookup_empty() {
    let reg = LanguageRegistry::for_testing();
    assert!(reg.by_file_name("f.rs", None).is_none());
}

#[test]
fn language_registry_remove_is_idempotent() {
    let mut reg = LanguageRegistry::for_testing();
    assert!(!reg.remove("rust"));
}

#[test]
fn register_identity_then_defined_id_returns_its_id() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("toml", &["toml"], &[], &[]).unwrap();
    let id = reg
        .defined_id("toml")
        .expect("identity should be registered");
    assert_eq!(reg.name_of(id), "toml");
    assert!(
        reg.by_file_name("f.toml", None).is_some(),
        "extension lookup must work after identity reg"
    );
    // Unknown ext should not match.
    assert!(reg.by_file_name("f.yaml", None).is_none());
}

#[test]
fn roots_of_returns_the_configured_markers() {
    let mut reg = LanguageRegistry::for_testing();
    let id = reg.register_identity("go", &["go"], &[], &[]).unwrap();
    assert_eq!(
        set_roots(&mut reg, id, &["go.work", "go.mod"], ConfigOrigin::User),
        WriteOutcome::Applied
    );
    assert_eq!(reg.roots_of(id), ["go.work", "go.mod"]);
}

#[test]
fn roots_of_an_interned_language_without_identity_is_empty() {
    let mut reg = LanguageRegistry::for_testing();
    let id = reg.intern("bare");
    assert!(reg.roots_of(id).is_empty());
}

#[test]
fn reregistering_an_identity_keeps_its_configured_roots() {
    let mut reg = LanguageRegistry::for_testing();
    let id = reg
        .register_identity_no_rebuild("go", LanguageIdentity::default(), ConfigOrigin::Bundled)
        .0;
    assert_eq!(
        set_roots(&mut reg, id, &["go.mod"], ConfigOrigin::User),
        WriteOutcome::Applied
    );
    applied(reg.register_identity_by("go", &["go"], &[], &[], ConfigOrigin::User));
    assert_eq!(reg.roots_of(id), ["go.mod"]);
}

#[test]
fn an_attached_bundle_names_its_language() {
    require_grammars(&["rust"]);
    let hl_path = grammar_query_path("rust");
    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    reg.intern("markdown");

    let bundle = reg
        .attach_grammar(
            "rust",
            &rust_source(QueryFiles::new(hl_path.clone())),
            ConfigOrigin::User,
            &mut scope_reg,
        )
        .expect("attach rust")
        .expect("no higher origin holds the grammar");

    assert_eq!(Some(bundle.language), reg.id_of("rust"));
}

#[test]
fn register_identity_with_globs_lookup() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("makefile", &[], &["Makefile", "GNUmakefile"], &[])
        .unwrap();
    assert_eq!(
        reg.by_glob(&AbsolutePath::rooted("/x/Makefile")),
        reg.id_of("makefile")
    );
    assert_eq!(reg.by_glob(&AbsolutePath::rooted("/x/Cargo.toml")), None);
}

#[test]
fn remove_clears_glob_and_shebang_entries() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("python", &["py"], &["*.py"], &["python"])
        .unwrap();
    assert!(reg.by_file_name("f.py", None).is_some());
    assert!(reg.by_interpreter("python").is_some());
    assert!(reg.by_glob(&AbsolutePath::rooted("/x/foo.py")).is_some());

    reg.remove("python");

    assert!(reg.by_file_name("f.py", None).is_none());
    assert!(reg.by_interpreter("python").is_none());
    assert!(reg.by_glob(&AbsolutePath::rooted("/x/foo.py")).is_none());
}

/// Dropping a shared extension from one language's definition leaves it to
/// the others.
#[test]
fn a_language_dropping_a_shared_extension_leaves_it_to_the_others() {
    for (dropping, keeping) in [("c", "cpp"), ("cpp", "c")] {
        let mut reg = LanguageRegistry::for_testing();
        reg.register_identity("c", &["c", "h"], &[], &[]).unwrap();
        reg.register_identity("cpp", &["cpp", "h"], &[], &[])
            .unwrap();
        assert_eq!(
            define(&mut reg, dropping, dropping, ConfigOrigin::User),
            WriteOutcome::Applied
        );

        assert_eq!(
            reg.by_file_name("f.h", None),
            reg.id_of(keeping),
            "{dropping} dropped .h"
        );
        assert_eq!(
            reg.by_file_name(&format!("f.{dropping}"), None),
            reg.id_of(dropping)
        );
    }
}

/// Dropping a shared interpreter from one language's definition leaves it
/// to the others.
#[test]
fn a_language_dropping_a_shared_interpreter_leaves_it_to_the_others() {
    for (dropping, keeping) in [("tcl", "wish"), ("wish", "tcl")] {
        let mut reg = LanguageRegistry::for_testing();
        reg.register_identity("tcl", &[], &[], &["tclsh"]).unwrap();
        reg.register_identity("wish", &[], &[], &["tclsh"]).unwrap();
        applied(reg.register_identity_by(dropping, &[], &[], &[], ConfigOrigin::User));

        assert_eq!(
            reg.by_interpreter("tclsh"),
            reg.id_of(keeping),
            "{dropping} dropped tclsh"
        );
    }
}

/// A language defined after another, from a lower origin, does not take
/// the interpreter they share.
#[test]
fn a_later_lower_definition_does_not_take_an_interpreter() {
    let (user, plugin, bundled) = (
        ConfigOrigin::User,
        ConfigOrigin::Plugin,
        ConfigOrigin::Bundled,
    );
    for (higher, lower) in [(user, plugin), (user, bundled), (plugin, bundled)] {
        let mut reg = LanguageRegistry::for_testing();
        for (name, by) in [("first", higher), ("later", lower)] {
            applied(reg.register_identity_by(name, &[], &[], &["swipl"], by));
        }

        assert_eq!(
            reg.by_interpreter("swipl"),
            reg.id_of("first"),
            "{higher:?} over {lower:?}"
        );
    }
}

/// A `define-language!` override in `init.scm` (e.g. adding an extension to
/// an already-grammared language) must not undo the grammar `grammars.scm`
/// attached at startup. Identity and grammar are independent facts.
///
/// If `register_identity_no_rebuild` cleared `grammars[id]`, both
/// `has_grammar` and `grammar_snapshot` would come back empty here.
#[test]
fn attached_grammar_survives_identity_re_registration() {
    require_grammars(&["rust"]);
    let hl_path = grammar_query_path("rust");

    let mut reg = LanguageRegistry::for_testing();
    let mut scope_reg = ScopeRegistry::new();
    reg.attach_grammar(
        "rust",
        &rust_source(QueryFiles::new(hl_path.clone())),
        ConfigOrigin::User,
        &mut scope_reg,
    )
    .expect("attach must succeed")
    .expect("no higher origin holds the grammar");
    assert!(reg.has_grammar("rust"), "sanity: grammar attached");

    // Re-register identity, as `define-language!` would from init.scm to add
    // an extra extension.
    applied(reg.register_identity_by("rust", &["rs", "mylang"], &[], &[], ConfigOrigin::User));

    assert!(
        reg.has_grammar("rust"),
        "identity re-registration must keep the attached grammar"
    );
    let id = reg.id_of("rust").expect("rust must still be interned");
    assert!(
        reg.loaded_grammar(id).is_some(),
        "loaded_grammar(id) must still resolve after re-registration"
    );
    assert!(
        matches!(
            reg.grammar_snapshot().get("rust"),
            Some(super::super::SnapshotGrammar::Loaded(_))
        ),
        "grammar_snapshot must still carry rust after re-registration"
    );

    // The identity replacement itself must still have taken effect.
    let detected = detect_at("/x/foo.mylang", None, &reg);
    assert_eq!(detected, reg.id_of("rust"));
}

/// With no `lsp_language_id` override, the wire `languageId` falls back to
/// the language's own name.
#[test]
fn lsp_language_id_of_falls_back_to_name_when_unset() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("rust", &["rs"], &[], &[]).unwrap();
    let id = reg.id_of("rust").unwrap();
    assert_eq!(reg.lsp_language_id_of(id), "rust");
}

/// A configured `languageId` is returned verbatim instead of the name: the
/// case the override exists for (`tsx` -> `typescriptreact`).
#[test]
fn lsp_language_id_of_returns_the_configured_override() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("tsx", &["tsx"], &[], &[]).unwrap();
    let id = reg.id_of("tsx").unwrap();
    assert_eq!(
        set_id(&mut reg, id, "typescriptreact", ConfigOrigin::User),
        WriteOutcome::Applied
    );
    assert_eq!(reg.lsp_language_id_of(id), "typescriptreact");
}

/// The `languageId` is per-language configuration, not identity:
/// `define-language!` replacing the detection data leaves it in place.
#[test]
fn identity_re_registration_keeps_the_configured_lsp_language_id() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("tsx", &["tsx"], &[], &[]).unwrap();
    let id = reg.id_of("tsx").unwrap();
    assert_eq!(
        set_id(&mut reg, id, "typescriptreact", ConfigOrigin::User),
        WriteOutcome::Applied
    );

    applied(reg.register_identity_by("tsx", &["tsx", "mytsx"], &[], &[], ConfigOrigin::User));

    assert_eq!(reg.lsp_language_id_of(id), "typescriptreact");
}
