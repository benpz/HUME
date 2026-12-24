//! The scripts a buffer runs when it takes a language: which file is one,
//! what it runs in and as, and how it ends.

use hume_core::OsWait;

use super::entry::{HurriedHost, dir_with, messages};
use super::*;
use crate::testing::test_support::default_bid;
use crate::types::EvalError;

/// A host whose shipped and user scripts are the `runtime/languages/` and
/// `config/languages/` files among `files`, with a config file that is
/// missing, as for a user who has none.
fn script_host(files: &[(&str, &str)]) -> (SchemeHost, tempfile::TempDir) {
    let dir = dir_with(files);
    let dirs = Dirs {
        runtime: Some(dir.path().join("runtime")),
        ..Dirs::none()
    };
    let mut host = SchemeHost::new(TestClock::new(), &dirs, &OsWait::default());
    let init = dir.path().join("config").join("init.scm");
    let evaluated = host
        .eval_init(&init, None, 1000, &mut NullHost)
        .expect("a missing file is no error");
    assert!(evaluated.is_empty(), "{evaluated:?}");
    (host, dir)
}

/// The end of `script`'s run for the default buffer in `language`.
fn run_script(
    host: &mut SchemeHost,
    script: LanguageScript,
    language: &str,
) -> Result<Vec<Effect>, EvalError> {
    host.run_language_script(script, language, default_bid(), &mut NullHost)
}

/// The texts `script` logs when it runs for `language` without failing.
fn logged(host: &mut SchemeHost, script: LanguageScript, language: &str) -> Vec<String> {
    let effects = run_script(host, script, language)
        .unwrap_or_else(|error| panic!("the {script:?} script fails: {}", error.message));
    assert!(effects.is_empty(), "{effects:?}");
    messages(host).into_iter().map(|(_, text)| text).collect()
}

/// The first line of the message `script`'s failed run for `language` ends in.
fn failure(host: &mut SchemeHost, script: LanguageScript, language: &str) -> String {
    let error = run_script(host, script, language).expect_err("the script fails");
    let line = error.message.lines().next();
    line.expect("a report has a line").to_owned()
}

/// Asserts that `(language-script-buffer)` is `#f` in a command's run and in
/// `init.scm`'s.
fn assert_no_script_buffer(host: &mut SchemeHost) {
    holds_on(host, &mut NullHost, "(not (language-script-buffer))");
    host.eval_source(
        r#"(when (language-script-buffer) (error "init.scm has a script buffer"))"#,
        &mut NullHost,
    )
    .expect("init.scm's code has no script buffer");
}

#[test]
fn each_script_is_read_from_its_own_directory() {
    let (mut host, _dir) = script_host(&[
        ("runtime/languages/css.scm", r#"(log! 'info "shipped")"#),
        ("config/languages/css.scm", r#"(log! 'info "user")"#),
    ]);
    assert_eq!(
        logged(&mut host, LanguageScript::Shipped, "css"),
        ["shipped"]
    );
    assert_eq!(logged(&mut host, LanguageScript::User, "css"), ["user"]);
}

#[test]
fn a_script_is_refused_the_calls_a_hook_body_is() {
    const REFUSAL: &str =
        "only valid during init.scm or plugin load, not from a script command body";
    for call in [
        "(register-hook! 'on-buffer-open (lambda (buffer) buffer))",
        r#"(bind-key! 'normal "Q" "move-left")"#,
    ] {
        let (mut host, _dir) = script_host(&[("config/languages/css.scm", call)]);
        let line = failure(&mut host, LanguageScript::User, "css");
        assert!(line.contains(REFUSAL), "{call}: {line}");
    }
}

#[test]
fn a_name_that_is_not_in_the_listing_as_spelled_runs_nothing() {
    let raises = r#"(error "the script ran")"#;
    let (mut host, _dir) = script_host(&[
        ("runtime/outside.scm", raises),
        ("runtime/languages/css.scm", raises),
        ("config/outside.scm", raises),
        ("config/languages/css.scm", raises),
    ]);
    for script in [LanguageScript::Shipped, LanguageScript::User] {
        for language in ["../outside", "CSS", "rust"] {
            assert_eq!(logged(&mut host, script, language), [""; 0], "{language}");
        }
    }
    assert!(!host.layered, "the interpreter ran");
}

#[test]
fn a_missing_directory_runs_nothing() {
    let (mut host, _dir) = script_host(&[]);
    for script in [LanguageScript::Shipped, LanguageScript::User] {
        assert_eq!(logged(&mut host, script, "css"), [""; 0]);
    }
}

#[test]
fn a_directory_that_cannot_be_listed_is_an_error_naming_it() {
    let (mut host, dir) = script_host(&[("config/languages", "a file")]);
    let line = failure(&mut host, LanguageScript::User, "css");
    let languages = dir.path().join("config").join("languages");
    let expected = format!("languages/css.scm: reading {}: ", languages.display());
    assert!(line.starts_with(&expected), "{line}");
}

#[test]
fn a_definition_is_visible_to_no_other_script_and_no_later_run() {
    let source = r#"
        (define seen (guard (e (#t "none")) leaked))
        (define users (guard (e (#t "none")) from-init))
        (define leaked "leaked")
        (log! 'info seen)
        (log! 'info users)"#;
    let (mut host, _dir) = script_host(&[
        ("runtime/languages/css.scm", source),
        ("config/languages/css.scm", source),
        ("config/languages/scss.scm", source),
    ]);
    host.eval_source(r#"(define from-init "leaked")"#, &mut NullHost)
        .expect("init.scm's code defines");
    for (script, language) in [
        (LanguageScript::Shipped, "css"),
        (LanguageScript::Shipped, "css"),
        (LanguageScript::User, "css"),
        (LanguageScript::User, "scss"),
    ] {
        assert_eq!(
            logged(&mut host, script, language),
            ["none", "none"],
            "{script:?} {language}"
        );
    }
    let refused = refusal_on(&mut host, &mut NullHost, "leaked");
    assert_eq!(refused, "unbound variable leaked");
}

#[test]
fn an_include_resolves_beside_the_file_that_holds_it() {
    let (mut host, _dir) = script_host(&[
        (
            "config/languages/scss.scm",
            r#"(include "shared/base.scm")"#,
        ),
        (
            "config/languages/shared/base.scm",
            r#"(include "leaf.scm")"#,
        ),
        ("config/languages/shared/leaf.scm", r#"(log! 'info "leaf")"#),
    ]);
    assert_eq!(logged(&mut host, LanguageScript::User, "scss"), ["leaf"]);
}

#[test]
fn the_script_buffer_is_the_buffer_of_the_run_and_nothing_outside_one() {
    let (mut host, _dir) = script_host(&[(
        "config/languages/css.scm",
        r#"(log! 'info (if (buffer? (language-script-buffer)) "buffer" "none"))"#,
    )]);
    assert_no_script_buffer(&mut host);
    assert_eq!(logged(&mut host, LanguageScript::User, "css"), ["buffer"]);
    assert_no_script_buffer(&mut host);
}

#[test]
fn a_script_that_raises_is_named_and_leaves_no_script_buffer() {
    let (mut host, _dir) = script_host(&[
        ("runtime/languages/css.scm", r#"(error "boom" 7)"#),
        ("config/languages/css.scm", "(error"),
    ]);
    assert_eq!(
        failure(&mut host, LanguageScript::Shipped, "css"),
        "runtime/languages/css.scm: boom 7"
    );
    assert_no_script_buffer(&mut host);
    let line = failure(&mut host, LanguageScript::User, "css");
    assert!(line.starts_with("languages/css.scm: "), "{line}");
}

#[test]
fn a_script_past_the_command_budget_is_named_and_leaves_no_script_buffer() {
    let (mut host, _dir) = script_host(&[(
        "config/languages/css.scm",
        "(dynamic-wind (lambda () 1) (lambda () (let loop () (loop))) (lambda () 1))",
    )]);
    let error = host
        .run_language_script(
            LanguageScript::User,
            "css",
            default_bid(),
            &mut HurriedHost::default(),
        )
        .expect_err("the budget stops the script");
    assert_eq!(
        error.message,
        "languages/css.scm: interrupted: ran past its 100 ms budget"
    );
    assert_no_script_buffer(&mut host);
}
