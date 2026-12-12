use super::super::shells::{NASTY_NAME, shells_host, write};
use super::*;

#[test]
fn powershell_reads_a_written_name_as_the_name() {
    let mut host = shells_host();
    for typed in ["", "\"", "'"] {
        let written = write(&mut host, "pwsh", typed, NASTY_NAME, true);
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("Write-Output {written}")])
            .output()
            .expect("powershell runs");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim_end_matches(['\r', '\n']),
            NASTY_NAME,
            "{typed:?} → {written:?}"
        );
    }
}
