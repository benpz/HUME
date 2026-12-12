use super::*;

#[test]
fn puts_the_host_in_the_authority() {
    assert_eq!(
        path_to_file_url(Path::new("/tmp/a b"), "box").as_deref(),
        Ok("file://box/tmp/a%20b")
    );
}

#[test]
fn percent_encodes_the_host() {
    assert_eq!(
        path_to_file_url(Path::new("/tmp"), "my box").as_deref(),
        Ok("file://my%20box/tmp")
    );
}
