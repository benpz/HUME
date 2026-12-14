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

use crate::editor::clipboard::{ClipboardRead, SystemClipboard};
use hume_ops::register::{CLIPBOARD_REGISTER, Pieces, RegisterSet};

/// Read text from an explicitly named register.
///
/// Returns `(pieces, warning)` where `warning` is `Some(msg)` when the OS
/// clipboard failed; it names the in-memory `'c'` mirror when the mirror
/// was used instead.
///
/// - `'c'` → OS clipboard; the in-memory mirror on failure (with a warning)
///   and when the clipboard is write-only OSC 52 (no warning). A clipboard
///   holding no text reads as an empty register.
/// - All others (`'0'`–`'9'`, etc.) → in-memory `RegisterSet`.
///
/// The kill-ring register (`'k'`) and black-hole register (`'b'`) are handled
/// upstream in `resolve_explicit_register`; this function is not called for them.
pub(in crate::editor) fn read_register_text<'a>(
    registers: &'a RegisterSet,
    clipboard: &mut SystemClipboard,
    name: char,
) -> (Option<Cow<'a, Pieces>>, Option<String>) {
    if name == CLIPBOARD_REGISTER {
        let mirror = || {
            registers
                .read(CLIPBOARD_REGISTER)
                .and_then(|r| r.as_pieces())
                .map(Cow::Borrowed)
        };
        match clipboard.read() {
            ClipboardRead::Text(text) => {
                // When the OS clipboard matches what we last wrote, the in-memory
                // 'c' register is in sync, so prefer its structured pieces, which
                // keep multi-selection boundaries and each piece's shape.  When they differ,
                // the clipboard was externally modified; use its content directly.
                if registers.is_own_clipboard(&text)
                    && let Some(mem) = mirror()
                {
                    return (Some(mem), None);
                }
                (Pieces::new(vec![text]).map(Cow::Owned), None)
            }
            ClipboardRead::Mirror => (mirror(), None),
            ClipboardRead::Failed(e) => {
                let warn = clipboard_read_warn(&e);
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

/// Write `pieces` into named register `name`, or empty it when there are
/// none, routing `'c'` through the OS clipboard, which an emptied `'c'`
/// leaves holding no text.
///
/// Returns `Some(warning)` if the native clipboard write failed; the text, or
/// the emptying, is then sent through OSC 52 instead. The in-memory mirror is
/// always updated.
pub(in crate::editor) fn write_register(
    registers: &mut RegisterSet,
    clipboard: &mut SystemClipboard,
    name: char,
    pieces: Option<Pieces>,
) -> Option<String> {
    if name != CLIPBOARD_REGISTER {
        match pieces {
            Some(pieces) => registers.write_text(name, pieces),
            None => registers.clear(name),
        }
        return None;
    }
    let (blob, outcome) = match pieces {
        Some(pieces) => (
            registers.write_clipboard(pieces),
            "sent to the terminal (OSC 52) and kept in-memory 'c'",
        ),
        None => (
            registers.clear_clipboard(),
            "emptied through the terminal (OSC 52)",
        ),
    };
    clipboard
        .write(blob)
        .err()
        .map(|e| format!("system clipboard unavailable ({e}), {outcome}"))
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
        ClipboardRead::Failed(e) => Err(clipboard_read_warn(&e)),
    }
}

fn clipboard_read_warn(err: &str) -> String {
    format!("system clipboard unavailable ({err})")
}

#[cfg(test)]
mod tests;
