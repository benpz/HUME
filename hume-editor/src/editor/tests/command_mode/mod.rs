use super::*;

/// Open a second real (file-backed) buffer with content `"world\n"` and
/// return its id — a second file buffer distinct from `editor_with_file`'s.
fn open_second_file_buffer(ed: &mut Editor) -> BufferId {
    let (buf, _tmp_path) = file_buffer("world\n");
    ed.open_buffer(buf)
}

/// Helper: submit a typed command through the minibuffer.
pub(super) fn submit(ed: &mut Editor, cmd: &str) {
    ed.handle_key(key(':'));
    for ch in cmd.chars() {
        ed.handle_key(key(ch));
    }
    ed.handle_key(key_enter());
}

/// Every built-in typed command's name, in no particular order.
fn native_typed_names(ed: &Editor) -> Vec<String> {
    ed.state
        .config
        .registry
        .typed_commands()
        .filter(|tc| matches!(tc.body, crate::editor::registry::TypedBody::Native { .. }))
        .map(|tc| tc.name.to_string())
        .collect()
}

/// Evaluates `source` against a fresh `SchemeHost` and returns the error
/// it raised.
fn eval_err(ed: &mut Editor, source: &str) -> String {
    let mut host = new_host(ed);
    let result = {
        let mut ih = init_host!(ed);
        host.eval_source(source, &mut ih)
    };
    result.expect_err("the source must raise")
}

mod earlier_later;
mod entry_and_editing;
mod goto_and_sort;
mod history_and_names;
mod quit_and_write;
mod reflow;
mod typed_refusals;
mod usage;
