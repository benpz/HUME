//! Register writes. A kill-ring push and a clipboard write take in the
//! clipboard first; the write with no take-in is private to this file.

use hume_core::Severity;
use hume_ops::register::{CLIPBOARD_REGISTER, KILL_RING_REGISTER, Pieces};

use super::super::{EditorState, register_ops};

impl EditorState {
    /// Write `pieces` into `name`, or empty it when there are none. `'k'`
    /// pushes them onto the kill ring, which is never emptied; `'c'` routes
    /// through the OS clipboard. A kill-ring push and a clipboard write first
    /// take in what the clipboard holds, so an outside copy HUME has not seen
    /// lands on the kill ring, below the new head, instead of being lost.
    pub(in crate::editor) fn write_register(&mut self, name: char, pieces: Option<Pieces>) {
        if matches!(
            (name, &pieces),
            (KILL_RING_REGISTER, Some(_)) | (CLIPBOARD_REGISTER, _)
        ) {
            self.take_in_clipboard_at_edit();
        }
        self.store_register(name, pieces);
    }

    /// A bare `y`: `yanked` to the clipboard and onto the kill ring, after
    /// one take-in of what the clipboard holds, so the yank reads the
    /// clipboard once.
    pub(in crate::editor::commands) fn write_bare_yank(&mut self, yanked: Pieces) {
        self.take_in_clipboard_at_edit();
        self.store_register(CLIPBOARD_REGISTER, Some(yanked.clone()));
        self.store_register(KILL_RING_REGISTER, Some(yanked));
    }

    /// [`Self::write_register`] without the take-in.
    fn store_register(&mut self, name: char, pieces: Option<Pieces>) {
        if name == KILL_RING_REGISTER {
            if let Some(pieces) = pieces {
                self.kill_ring.push(pieces);
            }
            return;
        }
        if let Some(w) =
            register_ops::write_register(&mut self.registers, &mut self.clipboard, name, pieces)
        {
            self.report(Severity::Warning, w);
        }
    }
}
