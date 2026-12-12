use super::super::dump_restore::editor_that_opened;
use pretty_assertions::assert_eq;

#[test]
fn a_dump_that_is_a_symlink_is_ignored_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("foo.txt");
    std::fs::write(&path, "disk\n").unwrap();
    let secret = dir.path().join("secret");
    std::fs::write(&secret, "private\n").unwrap();
    std::os::unix::fs::symlink(&secret, dir.path().join("foo.txt.dump")).unwrap();

    let ed = editor_that_opened(&path);

    assert!(ed.state.input.confirm().is_none());
    assert_eq!(ed.doc().text().to_string(), "disk\n");
    assert!(
        ed.state
            .message_log
            .entries()
            .any(|m| m.text.contains("foo.txt.dump")),
        "a warning names the ignored dump"
    );
}
