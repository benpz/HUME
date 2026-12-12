use super::*;

/// The editor of a test that runs programs by name: it searches the test
/// process's own `PATH`.
fn site_with_path(dir: &tempfile::TempDir) -> SiteHost {
    let mut editor = site(dir);
    editor.search_path = std::env::var_os("PATH");
    editor
}

#[test]
fn the_wait_on_a_program_does_not_count_against_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let (mut host, mut editor) = (process_host(), site_with_path(&dir));
    holds_on(
        &mut host,
        &mut editor,
        "(= (hashmap-ref (run-capture! \"sleep\" '(\"3\")) 'exit) 0)",
    );
}

#[test]
fn a_program_runs_in_the_cwd_joined_onto_the_editors_and_its_run_is_logged() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let (mut host, mut editor) = (process_host(), site_with_path(&dir));
    let physical = dir.path().canonicalize().unwrap().join("sub");
    holds_on(
        &mut host,
        &mut editor,
        &format!(
            "(let ((r (run-capture! \"sh\" '(\"-c\" \"pwd\") #:cwd \"sub\")))
               (and (equal? (hashmap-ref r 'stdout) {:?})
                    (= (hashmap-ref r 'exit) 0)))",
            format!("{}\n", physical.display())
        ),
    );
    assert_eq!(
        host.take_pending_messages(),
        [(
            Severity::Trace,
            "run-capture!: running sh [\"-c\", \"pwd\"]".to_string()
        )]
    );
}

#[test]
fn a_program_that_exits_non_zero_raises_naming_its_exit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut host, mut editor) = (process_host(), site_with_path(&dir));
    assert_eq!(
        refusal_on(&mut host, &mut editor, "(run-inline-output! \"false\" '())"),
        "false failed (exit code 1)"
    );
    assert_eq!(
        refusal_on(
            &mut host,
            &mut editor,
            "(run-inline-output! \"sh\" '(\"-c\" \"kill -9 $$\"))"
        ),
        "sh failed (killed by signal)"
    );
}

#[test]
fn a_captured_program_that_exits_non_zero_answers_its_exit_and_its_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let (mut host, mut editor) = (process_host(), site_with_path(&dir));
    holds_on(
        &mut host,
        &mut editor,
        "(let ((r (run-capture! \"sh\" '(\"-c\" \"echo err-msg 1>&2; exit 3\"))))
           (and (equal? (hashmap-ref r 'stderr) \"err-msg\\n\")
                (equal? (hashmap-ref r 'stdout) \"\")
                (= (hashmap-ref r 'exit) 3)))",
    );
}

#[test]
fn a_program_on_the_terminal_gets_the_env_it_is_given() {
    let dir = tempfile::tempdir().unwrap();
    let (mut host, mut editor) = (process_host(), site_with_path(&dir));
    run_on(
        &mut host,
        &mut editor,
        "(run-inline-output! \"sh\" '(\"-c\" \"test \\\"$A\\\" = b\")
                            #:env '((\"A\" . \"b\")))",
    );
    assert_eq!(editor.terminal.claims, 1);
}

#[test]
fn the_terminal_takes_the_text_the_scripts_wrote_and_not_their_messages() {
    let dir = tempfile::tempdir().unwrap();
    let (mut host, mut editor) = (process_host(), site_with_path(&dir));
    run_on(
        &mut host,
        &mut editor,
        "(run-capture! \"true\" '())
         (display \"a\\nb\")
         (run-inline-output! \"true\" '())",
    );
    assert_eq!(
        host.take_pending_messages(),
        [(Severity::Trace, "run-capture!: running true []".to_string())]
    );
}

#[test]
fn a_program_is_found_on_the_search_path() {
    let dir = tempfile::tempdir().unwrap();
    let tool = dir.path().join("tool");
    std::fs::write(&tool, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (mut host, mut editor) = (process_host(), site(&dir));
    editor.search_path = Some(dir.path().into());
    holds_on(
        &mut host,
        &mut editor,
        &format!(
            "(and (equal? (find-program \"tool\") {:?})
                  (not (find-program \"absent-tool\")))",
            tool.display().to_string()
        ),
    );
}
