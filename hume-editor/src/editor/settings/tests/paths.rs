//! The settings that name directories.

use super::*;

// ── StoreDirectory ───────────────────────────────────────────────────────

#[test]
fn store_directory_empty_is_the_named_folder_under_the_state_dir() {
    let state = AbsolutePath::rooted("/state/hume");
    let dirs = hume_platform::dirs::Dirs {
        state: Some(state.to_path_buf()),
        ..hume_platform::dirs::Dirs::none()
    };
    let parsed = StoreDirectory::parse("").unwrap();
    assert_eq!(parsed, StoreDirectory::Default);
    assert_eq!(parsed.to_text(), "");
    let work = AbsolutePath::rooted("/work");
    assert_eq!(
        parsed.location(&dirs, &work, "undo"),
        Ok(state.join("undo"))
    );
    assert_eq!(
        parsed.location(&dirs, &work, "sessions"),
        Ok(state.join("sessions"))
    );
}

#[test]
fn store_directory_default_has_no_location_without_a_state_dir() {
    let none = hume_platform::dirs::Dirs::none();
    assert!(
        StoreDirectory::Default
            .location(&none, &AbsolutePath::rooted("/work"), "undo")
            .is_err()
    );
}

#[test]
fn store_directory_takes_a_path_from_the_home_dir_or_the_root_and_reads_it_back() {
    let typed = StoreDirectory::parse("~/undo").unwrap();
    assert_eq!(typed.to_text(), "~/undo");
    let home = hume_platform::dirs::home_dir().expect("tests run with a home directory");
    let work = AbsolutePath::rooted("/work");
    assert_eq!(
        typed.location(&hume_platform::dirs::Dirs::none(), &work, "sessions"),
        Ok(home.join("undo"))
    );
    let rooted = AbsolutePath::rooted("/var/undo");
    let at = StoreDirectory::parse(&rooted.to_string_lossy()).unwrap();
    assert_eq!(
        at.location(&hume_platform::dirs::Dirs::none(), &work, "undo"),
        Ok(rooted.to_path_buf())
    );
}

#[test]
fn store_directory_rejects_a_relative_path() {
    assert!(StoreDirectory::parse("undo").is_err());
}

// ── SessionRoot ──────────────────────────────────────────────────────────

#[test]
fn session_root_defaults_to_the_directory_hume_started_in() {
    let start = AbsolutePath::rooted("/start/here");
    let settings = EditorSettings::new(&start);
    assert_eq!(settings.session_root, SessionRoot::Path(start.clone()));
    assert_eq!(settings.session_root.to_text(), start.to_string_lossy());
}

#[test]
fn session_root_takes_only_an_absolute_path() {
    assert!(SessionRoot::parse("").is_err());
    assert!(SessionRoot::parse("project").is_err());
    let typed = SessionRoot::parse("~/project").unwrap();
    assert_eq!(typed.to_text(), "~/project");
}
