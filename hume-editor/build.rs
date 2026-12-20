//! Compiles the user manual into `runtime/manual/`, which `:help` reads, so a
//! build run from a checkout has the manual its release archive would carry.
//! Cargo reruns this only when a page, the sidebar or the compiler changes.

use std::path::Path;
use std::process::Command;

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR set by cargo");
    let workspace = Path::new(&manifest)
        .parent()
        .expect("manifest dir has a parent");
    let docs = workspace.join("user-manual/docs");
    let sidebar = workspace.join("user-manual/.vitepress/sidebar.json");
    let compiler = workspace.join("scripts/compile-manual.py");
    println!("cargo:rerun-if-changed={}", docs.display());
    println!("cargo:rerun-if-changed={}", sidebar.display());
    println!("cargo:rerun-if-changed={}", compiler.display());

    // The new manual is built beside the old one and swapped in whole, so
    // a failed compile leaves the previous manual in place.
    let manual = workspace.join("runtime/manual");
    let fresh = workspace.join(format!("runtime/.manual-{}", std::process::id()));
    remove_dir(&fresh);
    let status = Command::new(python())
        .arg(&compiler)
        .arg(&docs)
        .arg(&fresh)
        .arg(&sidebar)
        .status()
        .expect("run scripts/compile-manual.py");
    if !status.success() {
        remove_dir(&fresh);
        panic!("scripts/compile-manual.py failed to compile user-manual/docs");
    }
    remove_dir(&manual);
    std::fs::rename(&fresh, &manual).expect("move the compiled manual into runtime/manual");
}

/// The Python 3 interpreter: `python3`, or `python` where only that name
/// exists, as with a python.org install on Windows.
fn python() -> &'static str {
    ["python3", "python"]
        .into_iter()
        .find(|name| {
            Command::new(name)
                .args(["-c", "import sys; sys.exit(sys.version_info[0] != 3)"])
                .output()
                .is_ok_and(|out| out.status.success())
        })
        .expect("Python 3 is needed to compile the user manual: install it as python3 or python")
}

fn remove_dir(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
            panic!("remove {}: {err}", dir.display())
        }
        _ => {}
    }
}
