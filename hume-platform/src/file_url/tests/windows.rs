use super::*;

#[test]
fn puts_the_host_before_a_drive_letter_path() {
    assert_eq!(
        path_to_file_url(Path::new(r"D:\test"), "box").as_deref(),
        Ok("file://box/D:/test")
    );
}

#[test]
fn keeps_a_unc_server_as_the_authority() {
    assert_eq!(
        path_to_file_url(Path::new(r"\\srv\share\x"), "box").as_deref(),
        Ok("file://srv/share/x")
    );
}
