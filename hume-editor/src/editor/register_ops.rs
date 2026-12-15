//! Free functions for register and clipboard operations.
//!
//! Free functions (not `impl Editor` methods) so the same logic can be
//! called by both the `Editor` methods (thin delegators) and command bodies
//! that hold disjoint borrows from other `Editor` fields, avoiding the
//! whole-struct `&mut self` lock that forces callers to clone captured text.
//!
//! Each function that may emit a clipboard warning returns `Option<String>`
//! (the warning message). Callers report it via `ed.report(Severity::Warning, …)`.

use std::borrow::Cow;

use crate::editor::clipboard::{self, ClipboardRead, SystemClipboard};
use hume_ops::register::{CLIPBOARD_REGISTER, Pieces, RegisterSet};

/// Read text from an explicitly named register.
///
/// Returns `(pieces, warning)` where `warning` is `Some(msg)` when the OS
/// clipboard failed; it names the in-memory `'c'` mirror when the mirror
/// was used instead.
///
/// - `'c'` → OS clipboard; the in-memory mirror on failure (with a warning)
///   and when the clipboard is write-only OSC 52 (no warning). A clipboard
///   holding no text reads as an empty register. Reading back the text
///   HUME wrote makes the text a failed write left an outside copy again.
/// - All others (`'0'`–`'9'`, etc.) → in-memory `RegisterSet`.
///
/// The kill-ring register (`'k'`) is not read here: `EditorState::read_register`
/// reads the ring's head. The black-hole register (`'b'`) holds nothing in the
/// `RegisterSet`, so it reads as empty.
pub(in crate::editor) fn read_register_text<'a>(
    registers: &'a mut RegisterSet,
    clipboard: &mut SystemClipboard,
    name: char,
) -> (Option<Cow<'a, Pieces>>, Option<String>) {
    if name == CLIPBOARD_REGISTER {
        let read = clipboard.read();
        let own = matches!(&read, ClipboardRead::Text(text) if registers.recognize_clipboard(text));
        let registers: &'a RegisterSet = registers;
        let mirror = || {
            registers
                .read(CLIPBOARD_REGISTER)
                .and_then(|r| r.as_pieces())
                .map(Cow::Borrowed)
        };
        match read {
            ClipboardRead::Text(text) => {
                // When the OS clipboard holds what HUME last wrote or took in, or
                // what a failed write left, the in-memory 'c' register holds the
                // text meant for it, so prefer its pieces, which keep
                // multi-selection boundaries and each piece's shape. Any other
                // text is an outside copy; use its content directly.
                if own && let Some(mem) = mirror() {
                    return (Some(mem), None);
                }
                (Pieces::new([text]).map(Cow::Owned), None)
            }
            ClipboardRead::Mirror => (mirror(), None),
            ClipboardRead::Failed(e) => {
                let warn = clipboard::unavailable(&e);
                match mirror() {
                    Some(mem) => (Some(mem), Some(format!("{warn}, using in-memory 'c'"))),
                    None => (None, Some(warn)),
                }
            }
        }
    } else {
        let v = registers
            .read(name)
            .and_then(|r| r.as_pieces())
            .map(Cow::Borrowed);
        (v, None)
    }
}

/// Take in the OS clipboard when it holds text HUME has not seen (see
/// [`RegisterSet::take_in_clipboard`]), returning its pieces for the kill
/// ring. An OSC 52 clipboard cannot be read, so it never holds anything new.
///
/// `Err` holds the warning when the OS clipboard could not be read.
pub(in crate::editor) fn take_in_clipboard(
    registers: &mut RegisterSet,
    clipboard: &mut SystemClipboard,
) -> Result<Option<Pieces>, String> {
    match clipboard.read() {
        ClipboardRead::Text(raw) => Ok(registers.take_in_clipboard(raw)),
        ClipboardRead::Mirror => Ok(None),
        ClipboardRead::Failed(e) => Err(clipboard::unavailable(&e)),
    }
}

#[cfg(test)]
mod tests;
