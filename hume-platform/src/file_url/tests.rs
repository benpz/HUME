use super::*;

#[test]
fn rejects_relative_path() {
    assert_eq!(
        path_to_file_url(Path::new("rel/dir"), "box"),
        Err(FileUrlError::NotAbsolute)
    );
}

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
