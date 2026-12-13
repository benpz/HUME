//! The docs of every typed command HUME ships, as the `:` line shows them.

use super::*;

/// Every core plugin with a manifest, loaded and then activated, so each of
/// its typed commands carries the doc its definition gives.
fn editor_with_every_core_typed_command() -> (Editor, Vec<tempfile::TempDir>) {
    let runtime_dir = repo_runtime_dir();
    let (mut ed, dirs) = setup_editor_with_init_scripting(
        r#"(load-plugin! "core:stdlib")
           (load-plugin! "core:lsp")
           (load-plugin! "core:lsp-install")
           (load-plugin! "core:plum")
           (load-plugin! "core:git-diff")
           (load-plugin! "core:markdown")
           (load-plugin! "core:colorizer")
           (load-plugin! "core:undotree")"#,
        Some(&runtime_dir),
    );
    for (name, plugin, _) in ed.state.config.registry.lazy_stubs() {
        ed.activate_lazy_plugin(&plugin, &name);
    }
    let errors = error_log(&ed);
    assert!(
        errors.is_empty(),
        "loading the core plugins logged {errors:?}"
    );
    (ed, dirs)
}

/// The `:` menu shows a doc on one row beside its command, and the help box
/// shows the usage on its own line, so a doc is one line that neither
/// repeats the command's name nor spells out its usage.
#[test]
fn every_shipped_typed_command_has_a_one_line_doc_without_its_usage() {
    let (ed, _dirs) = editor_with_every_core_typed_command();
    let registry = &ed.state.config.registry;
    assert!(
        registry.get_typed("lsp-status").is_some(),
        "the core plugins' typed commands must be registered"
    );
    let bad: Vec<String> = registry
        .typed_commands()
        .filter(|tc| {
            let doc = tc.doc.as_ref();
            doc.is_empty()
                || doc.contains('\n')
                || doc.starts_with(':')
                || doc.contains(&format!(":{}", tc.name))
        })
        .map(|tc| format!("{}: {:?}", tc.name, tc.doc))
        .collect();
    assert!(bad.is_empty(), "docs not in shape: {bad:#?}");
}
