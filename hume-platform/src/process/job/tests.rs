use std::path::Path;

use super::*;
use crate::wake::no_op_wake;

#[test]
fn a_missing_binary_fails_to_spawn_naming_the_program() {
    let Err(e) = spawn_job(
        "definitely-not-a-real-binary-xyz",
        &[],
        Launch::with_process_path(Path::new(".")),
        Vec::new(),
        no_op_wake(),
    ) else {
        panic!("a missing binary cannot spawn");
    };
    assert_eq!(e.kind(), io::ErrorKind::NotFound);
    assert!(
        e.to_string()
            .starts_with("cannot run 'definitely-not-a-real-binary-xyz': "),
        "got: {e}"
    );
}

#[test]
fn nonexistent_cwd_is_reported_as_the_missing_directory() {
    let Err(e) = spawn_job(
        "sh",
        &[],
        Launch::with_process_path(Path::new("hume-no-such-dir")),
        Vec::new(),
        no_op_wake(),
    ) else {
        panic!("a missing working directory cannot spawn");
    };
    insta::assert_snapshot!(e, @"cannot run 'sh': directory 'hume-no-such-dir' does not exist");
}

#[cfg(unix)]
mod unix;
