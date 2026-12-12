use super::*;

#[test]
fn bare_drive_letter_is_not_split_as_a_position() {
    // Split, `C` would be an ordinary file name; unsplit, `C:12` is
    // drive-relative and cannot be made absolute.
    let arg = PathBuf::from("C:12");
    let err = parse_file_arg(&arg, &AbsolutePath::rooted(std::env::temp_dir())).unwrap_err();
    assert!(err.starts_with("C:12: "), "got: {err}");
}

#[test]
fn drive_absolute_path_with_line_suffix_splits_normally() {
    let arg = PathBuf::from(r"C:\src\a.rs:12");
    let parsed = parse_file_arg(&arg, &AbsolutePath::rooted(std::env::temp_dir())).unwrap();
    assert_eq!(parsed.path, AbsolutePath::rooted(r"C:\src\a.rs"));
    assert_eq!(
        parsed.pos,
        Some(PathPosition {
            line: hume_rope::line::ContentLine::from_number(12).unwrap(),
            grapheme_col: GraphemeCol::from_number(1).unwrap()
        })
    );
}
