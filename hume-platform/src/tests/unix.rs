use super::*;

#[test]
fn hangup_exit_code_recognizes_raw_eio_and_enxio() {
    let eio = io::Error::from_raw_os_error(nix::errno::Errno::EIO as i32);
    assert_eq!(super::super::hangup_exit_code(&eio), Some(130));
    let enxio = io::Error::from_raw_os_error(nix::errno::Errno::ENXIO as i32);
    assert_eq!(super::super::hangup_exit_code(&enxio), Some(130));
}

// `EBADF` means the fd itself is invalid, never that the terminal hung up, so it
// must not be mistaken for a hangup even though it's a raw Unix errno too.
#[test]
fn hangup_exit_code_rejects_ebadf() {
    let err = io::Error::from_raw_os_error(nix::errno::Errno::EBADF as i32);
    assert_eq!(super::super::hangup_exit_code(&err), None);
}
