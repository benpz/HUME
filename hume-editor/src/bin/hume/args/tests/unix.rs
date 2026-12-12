use super::*;

#[test]
fn resolve_output_expands_a_variable() {
    let dir = tempfile::tempdir().unwrap();
    let home = hume_platform::dirs::home_dir().expect("HOME must be set for this test");
    let mut cli = make_headless(vec![PathBuf::from("in.txt")]);
    cli.output = Some(PathBuf::from("$HOME/out.txt"));

    let inv = resolve(
        cli,
        &hume_platform::path::AbsolutePath::canonicalize(dir.path()).unwrap(),
    )
    .expect("headless invocation should resolve");

    let Mode::Headless { output, .. } = inv.mode else {
        panic!("expected headless mode");
    };
    assert_eq!(output, home.join("out.txt"));
}

// `File::open` (not a bare `fs::metadata` stat) is what makes an
// unreadable path a startup error too, not just a missing one.
#[test]
fn resolve_config_unreadable_file_errors() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alt.scm");
    std::fs::write(&path, "").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();

    let result = resolve_here(make_normal(vec![], Some(path.clone())));

    // Restore permissions before any assertion can panic and leak an
    // unreadable file for the tempdir's own `Drop` cleanup to trip over.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

    assert!(
        result.is_err(),
        "an unreadable --config path must be rejected"
    );
}
