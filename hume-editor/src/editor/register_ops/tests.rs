use super::read_register_text;
use crate::editor::clipboard::SystemClipboard;
use hume_ops::register::{CLIPBOARD_REGISTER, Pieces, RegisterSet};

/// Registers after HUME wrote `values` to the clipboard.
fn seeded_registers(values: &[&str]) -> RegisterSet {
    let mut regs = RegisterSet::new();
    regs.write_clipboard(Pieces::of(values.iter().copied()));
    regs
}

fn mock_clipboard(content: &str) -> SystemClipboard {
    let mut cb = SystemClipboard::new_unavailable();
    cb.set_mock_content(content);
    cb
}

#[test]
fn clipboard_in_sync_prefers_structured() {
    let mut regs = seeded_registers(&["a", "b", "c"]);
    let mut cb = mock_clipboard("a\nb\nc");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 3);
    assert_eq!(values[0], "a");
    assert_eq!(values[1], "b");
    assert_eq!(values[2], "c");
}

#[test]
fn clipboard_externally_modified_uses_clipboard() {
    let mut regs = seeded_registers(&["a", "b", "c"]);
    let mut cb = mock_clipboard("xyz");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0], "xyz");
}

#[test]
fn clipboard_externally_modified_with_crlf_normalizes() {
    // Text copied from outside HUME can carry any line-ending convention;
    // the value handed back must be LF like every other register.
    let mut regs = seeded_registers(&["a", "b", "c"]);
    let mut cb = mock_clipboard("x\r\ny");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0], "x\ny");
}

#[test]
fn clipboard_no_blob_fresh_session_uses_clipboard() {
    let mut regs = RegisterSet::new();
    let mut cb = mock_clipboard("xyz");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0], "xyz");
}

// ── OSC 52 backend ───────────────────────────────────────────────────────

#[test]
fn osc52_read_with_empty_mirror_is_none_without_warning() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::osc52();

    let (values, warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    assert!(values.is_none());
    assert!(warn.is_none());
}
