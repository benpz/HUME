use super::super::shells::{NASTY_NAME, shells_host, write};

#[test]
fn sh_reads_a_written_name_as_the_name() {
    let mut host = shells_host();
    for typed in ["", "\"", "'"] {
        let written = write(&mut host, "posix", typed, NASTY_NAME, true);
        let output = std::process::Command::new("sh")
            .args(["-c", &format!("printf %s {written}")])
            .output()
            .expect("sh runs");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            NASTY_NAME,
            "{typed:?} → {written:?}"
        );
    }
}
