//! Configured and bundled language fields, comment tokens among them.

use super::*;

fn tsx() -> (LanguageRegistry, LanguageId) {
    let mut reg = LanguageRegistry::for_testing();
    let id = reg
        .register_identity_no_rebuild("tsx", LanguageIdentity::default(), ConfigOrigin::Bundled)
        .0;
    (reg, id)
}

#[test]
fn configure_fields_reports_each_given_field_in_order() {
    let (mut reg, id) = tsx();
    let all = || LanguageFields {
        roots: Some(strings(&["package.json"])),
        lsp_language_id: Some("typescriptreact".to_string()),
        comment_tokens: Some(LineCommentTokens::from_strs(&["//"])),
        block_comment_tokens: Some(BlockCommentTokens::from_pairs(&[("/*", "*/")])),
    };
    let tagged = |outcome| LanguageField::ALL.map(|field| (field, outcome)).to_vec();

    assert_eq!(
        reg.configure_fields(id, all(), ConfigOrigin::User),
        tagged(WriteOutcome::Applied)
    );
    assert_eq!(
        reg.configure_fields(id, all(), ConfigOrigin::User),
        tagged(WriteOutcome::Applied)
    );
    assert_eq!(
        reg.configure_fields(id, LanguageFields::default(), ConfigOrigin::User),
        []
    );
}

fn fill_tsx_bundled(reg: &mut LanguageRegistry, id: LanguageId) {
    reg.fill_bundled(
        id,
        LanguageFields {
            roots: Some(strings(&["package.json"])),
            lsp_language_id: Some("typescriptreact".to_string()),
            ..LanguageFields::default()
        },
    );
}

#[test]
fn bundled_values_fill_a_language_with_none_configured() {
    let (mut reg, id) = tsx();
    assert!(!reg.bundled_loaded(id));

    fill_tsx_bundled(&mut reg, id);

    assert!(reg.bundled_loaded(id));
    assert_eq!(reg.roots_of(id), ["package.json"]);
    assert_eq!(reg.lsp_language_id_of(id), "typescriptreact");
}

#[test]
fn bundled_values_never_replace_configured_ones() {
    let (mut reg, id) = tsx();
    let user = ConfigOrigin::User;
    assert_eq!(
        set_roots(&mut reg, id, &["deno.json"], user),
        WriteOutcome::Applied
    );
    assert_eq!(
        set_id(&mut reg, id, "tsx-custom", user),
        WriteOutcome::Applied
    );

    fill_tsx_bundled(&mut reg, id);

    assert_eq!(reg.roots_of(id), ["deno.json"]);
    assert_eq!(reg.lsp_language_id_of(id), "tsx-custom");
}

#[test]
fn bundled_values_fill_only_the_fields_left_unset() {
    let (mut reg, id) = tsx();
    assert_eq!(
        set_roots(&mut reg, id, &["deno.json"], ConfigOrigin::User),
        WriteOutcome::Applied
    );

    fill_tsx_bundled(&mut reg, id);

    assert_eq!(reg.roots_of(id), ["deno.json"]);
    assert_eq!(reg.lsp_language_id_of(id), "typescriptreact");
}

#[test]
fn a_configured_value_replaces_a_bundled_one() {
    let (mut reg, id) = tsx();
    let user = ConfigOrigin::User;
    fill_tsx_bundled(&mut reg, id);

    assert_eq!(
        set_roots(&mut reg, id, &["deno.json"], user),
        WriteOutcome::Applied
    );
    assert_eq!(
        set_id(&mut reg, id, "tsx-custom", user),
        WriteOutcome::Applied
    );

    assert_eq!(reg.roots_of(id), ["deno.json"]);
    assert_eq!(reg.lsp_language_id_of(id), "tsx-custom");
}

#[test]
fn a_second_configured_value_replaces_the_first() {
    let (mut reg, id) = tsx();
    let user = ConfigOrigin::User;
    assert_eq!(
        set_roots(&mut reg, id, &["deno.json"], user),
        WriteOutcome::Applied
    );
    assert_eq!(set_id(&mut reg, id, "first", user), WriteOutcome::Applied);

    assert_eq!(
        set_roots(&mut reg, id, &["package.json"], user),
        WriteOutcome::Applied
    );
    assert_eq!(set_id(&mut reg, id, "second", user), WriteOutcome::Applied);

    assert_eq!(reg.roots_of(id), ["package.json"]);
    assert_eq!(reg.lsp_language_id_of(id), "second");
}

#[test]
fn a_second_plugin_value_replaces_the_first() {
    let (mut reg, id) = tsx();
    let plugin = ConfigOrigin::Plugin;
    assert_eq!(
        set_roots(&mut reg, id, &["deno.json"], plugin),
        WriteOutcome::Applied
    );

    assert_eq!(
        set_roots(&mut reg, id, &["package.json"], plugin),
        WriteOutcome::Applied
    );

    assert_eq!(reg.roots_of(id), ["package.json"]);
}

#[test]
fn a_user_value_replaces_a_plugin_value() {
    let (mut reg, id) = tsx();
    let (user, plugin) = (ConfigOrigin::User, ConfigOrigin::Plugin);
    assert_eq!(
        set_roots(&mut reg, id, &["deno.json"], plugin),
        WriteOutcome::Applied
    );
    assert_eq!(
        set_id(&mut reg, id, "plugin", plugin),
        WriteOutcome::Applied
    );

    assert_eq!(
        set_roots(&mut reg, id, &["package.json"], user),
        WriteOutcome::Applied
    );
    assert_eq!(set_id(&mut reg, id, "user", user), WriteOutcome::Applied);

    assert_eq!(reg.roots_of(id), ["package.json"]);
    assert_eq!(reg.lsp_language_id_of(id), "user");
}

#[test]
fn a_plugin_value_after_a_user_value_is_shadowed() {
    let (mut reg, id) = tsx();
    let (user, plugin) = (ConfigOrigin::User, ConfigOrigin::Plugin);
    assert_eq!(
        set_roots(&mut reg, id, &["package.json"], user),
        WriteOutcome::Applied
    );
    assert_eq!(set_id(&mut reg, id, "user", user), WriteOutcome::Applied);

    assert_eq!(
        set_roots(&mut reg, id, &["deno.json"], plugin),
        WriteOutcome::Shadowed
    );
    assert_eq!(
        set_id(&mut reg, id, "plugin", plugin),
        WriteOutcome::Shadowed
    );

    assert_eq!(reg.roots_of(id), ["package.json"]);
    assert_eq!(reg.lsp_language_id_of(id), "user");
}

#[test]
fn an_empty_bundled_fill_still_marks_the_language_loaded() {
    let mut reg = LanguageRegistry::for_testing();
    let id = reg
        .register_identity_no_rebuild("plain", LanguageIdentity::default(), ConfigOrigin::Bundled)
        .0;

    reg.fill_bundled(id, LanguageFields::default());

    assert!(reg.bundled_loaded(id));
    assert!(reg.roots_of(id).is_empty());
    assert_eq!(reg.lsp_language_id_of(id), "plain");
}

fn set_line(
    reg: &mut LanguageRegistry,
    id: LanguageId,
    tokens: &[&str],
    by: ConfigOrigin,
) -> WriteOutcome {
    let fields = LanguageFields {
        comment_tokens: Some(LineCommentTokens::from_strs(tokens)),
        ..LanguageFields::default()
    };
    configure_one(reg, id, fields, by)
}

fn set_block(
    reg: &mut LanguageRegistry,
    id: LanguageId,
    pairs: &[(&str, &str)],
    by: ConfigOrigin,
) -> WriteOutcome {
    let fields = LanguageFields {
        block_comment_tokens: Some(BlockCommentTokens::from_pairs(pairs)),
        ..LanguageFields::default()
    };
    configure_one(reg, id, fields, by)
}

fn fill_comment_tokens(reg: &mut LanguageRegistry, id: LanguageId) {
    reg.fill_bundled(
        id,
        LanguageFields {
            comment_tokens: Some(LineCommentTokens::from_strs(&["//"])),
            block_comment_tokens: Some(BlockCommentTokens::from_pairs(&[("/*", "*/")])),
            ..LanguageFields::default()
        },
    );
}

#[test]
fn a_language_without_comment_tokens_has_none() {
    let (reg, id) = tsx();
    assert_eq!(reg.comment_tokens_of(id), None);
}

#[test]
fn all_comment_tokens_lists_every_language_that_has_some() {
    let (mut reg, tsx) = tsx();
    let (lua, _) =
        reg.register_identity_no_rebuild("lua", LanguageIdentity::default(), ConfigOrigin::User);
    let (_, plain) =
        reg.register_identity_no_rebuild("plain", LanguageIdentity::default(), ConfigOrigin::User);
    assert_eq!(plain, WriteOutcome::Applied);
    for (id, token) in [(tsx, "//"), (lua, "--")] {
        assert_eq!(
            set_line(&mut reg, id, &[token], ConfigOrigin::User),
            WriteOutcome::Applied
        );
    }

    let mut lines: Vec<String> = reg
        .all_comment_tokens()
        .filter_map(|tokens| tokens.line().map(|line| line.primary().to_owned()))
        .collect();
    lines.sort();

    assert_eq!(lines, ["--", "//"]);
}

#[test]
fn bundled_comment_tokens_fill_both_kinds() {
    let (mut reg, id) = tsx();

    fill_comment_tokens(&mut reg, id);

    let tokens = reg.comment_tokens_of(id).expect("comment tokens");
    assert_eq!(tokens.line(), Some(&LineCommentTokens::from_strs(&["//"])));
    assert_eq!(
        tokens.block(),
        Some(&BlockCommentTokens::from_pairs(&[("/*", "*/")]))
    );
}

#[test]
fn configured_line_tokens_keep_the_bundled_block_tokens() {
    let (mut reg, id) = tsx();
    assert_eq!(
        set_line(&mut reg, id, &["#"], ConfigOrigin::User),
        WriteOutcome::Applied
    );

    fill_comment_tokens(&mut reg, id);

    let tokens = reg.comment_tokens_of(id).expect("comment tokens");
    assert_eq!(tokens.line(), Some(&LineCommentTokens::from_strs(&["#"])));
    assert_eq!(
        tokens.block(),
        Some(&BlockCommentTokens::from_pairs(&[("/*", "*/")]))
    );
}

#[test]
fn configured_comment_tokens_replace_bundled_ones() {
    let (mut reg, id) = tsx();
    let user = ConfigOrigin::User;
    fill_comment_tokens(&mut reg, id);

    assert_eq!(set_line(&mut reg, id, &["#"], user), WriteOutcome::Applied);
    assert_eq!(
        set_block(&mut reg, id, &[("<!--", "-->")], user),
        WriteOutcome::Applied
    );

    let tokens = reg.comment_tokens_of(id).expect("comment tokens");
    assert_eq!(tokens.line(), Some(&LineCommentTokens::from_strs(&["#"])));
    assert_eq!(
        tokens.block(),
        Some(&BlockCommentTokens::from_pairs(&[("<!--", "-->")]))
    );
}

#[test]
fn comment_tokens_follow_the_configurer_tiers() {
    let (mut reg, id) = tsx();
    let (user, plugin) = (ConfigOrigin::User, ConfigOrigin::Plugin);
    assert_eq!(
        set_block(&mut reg, id, &[("/*", "*/")], user),
        WriteOutcome::Applied
    );
    assert_eq!(
        set_block(&mut reg, id, &[("(*", "*)")], user),
        WriteOutcome::Applied
    );
    assert_eq!(
        set_block(&mut reg, id, &[("{-", "-}")], plugin),
        WriteOutcome::Shadowed
    );
    assert_eq!(
        set_line(&mut reg, id, &["--"], plugin),
        WriteOutcome::Applied
    );
    assert_eq!(
        set_line(&mut reg, id, &[";"], plugin),
        WriteOutcome::Applied
    );

    let tokens = reg.comment_tokens_of(id).expect("comment tokens");
    assert_eq!(tokens.line(), Some(&LineCommentTokens::from_strs(&[";"])));
    assert_eq!(
        tokens.block(),
        Some(&BlockCommentTokens::from_pairs(&[("(*", "*)")]))
    );
}
