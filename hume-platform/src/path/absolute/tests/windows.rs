use super::*;

#[test]
fn from_path_rejects_a_drive_relative_path() {
    let cwd = AbsolutePath::rooted(r"C:\home\u");
    let err = AbsolutePath::from_path(Path::new("D:b.txt"), &cwd).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn canonicalize_drops_the_verbatim_drive_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let canonical = AbsolutePath::canonicalize(dir.path()).unwrap();
    assert!(
        !canonical.to_string_lossy().starts_with(r"\\?\"),
        "{canonical:?}"
    );
    assert!(canonical.is_absolute());
}
