use super::*;

#[test]
fn a_real_file_named_with_a_colon_opens_literally() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("weird:12");
    std::fs::write(&path, "hello\n").unwrap();
    let parsed = parse_file_arg(&path, &AbsolutePath::rooted(tmp.path())).unwrap();
    assert_eq!(parsed.path, AbsolutePath::rooted(&path));
    assert_eq!(
        parsed.pos, None,
        "an existing literal path must never be split"
    );
}

#[test]
fn a_broken_symlink_named_with_a_colon_opens_literally() {
    // `symlink_metadata` (not `.exists()`, which follows symlinks and would
    // report this one absent) is the deliberate disambiguation probe here:
    // a dangling symlink still names a path the user chose on disk, so it
    // must win over splitting the same as a real file does.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("weird:12");
    std::os::unix::fs::symlink(tmp.path().join("does-not-exist-target"), &path).unwrap();
    let parsed = parse_file_arg(&path, &AbsolutePath::rooted(tmp.path())).unwrap();
    assert_eq!(parsed.path, AbsolutePath::rooted(&path));
    assert_eq!(
        parsed.pos, None,
        "a broken symlink still counts as the user's chosen path: must never be split"
    );
}

#[test]
fn non_utf8_path_is_always_literal() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let raw = OsStr::from_bytes(b"weird-\xff-path:12");
    let path = PathBuf::from(raw);
    let parsed = parse_file_arg(&path, &AbsolutePath::rooted(std::env::temp_dir())).unwrap();
    assert_eq!(
        parsed.path,
        AbsolutePath::rooted(std::env::temp_dir().join(&path))
    );
    assert_eq!(parsed.pos, None);
}
