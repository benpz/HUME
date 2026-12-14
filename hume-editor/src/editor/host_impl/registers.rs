//! `EditorHostImpl`'s register content reads/writes.

use crate::editor::register_ops;
use hume_core::Severity;

use super::EditorHostImpl;
use hume_ops::register::{KILL_RING_REGISTER, Pieces};
use hume_scripting::host::{RegisterReads, RegisterWrites};

impl<'a> RegisterReads for EditorHostImpl<'a> {
    fn read_register(&mut self, name: char) -> Option<Vec<String>> {
        match name {
            KILL_RING_REGISTER => self
                .state
                .kill_ring
                .head()
                .map(|pieces| pieces.iter().map(|p| p.text().to_owned()).collect()),
            // Black hole and macro registers fall out for free:
            // `RegisterSet::read` already returns `None` for the black hole,
            // and `Register::as_pieces` already returns `None` for
            // `RegisterContent::Macro`, so both read as `#f`, same as empty.
            c => {
                let (values, warn) = register_ops::read_register_text(
                    &self.state.registers,
                    &mut self.state.clipboard,
                    c,
                );
                let values =
                    values.map(|pieces| pieces.iter().map(|p| p.text().to_owned()).collect()); // end the &state.registers borrow
                if let Some(w) = warn {
                    self.state.report(Severity::Warning, w);
                }
                values
            }
        }
    }
}

impl<'a> RegisterWrites for EditorHostImpl<'a> {
    /// A script's text has no selection, so it converts as text from outside
    /// the selection model.
    fn write_register(&mut self, name: char, values: Vec<String>) {
        match (name, Pieces::new(values)) {
            (KILL_RING_REGISTER, Some(pieces)) => self.state.capture_to_ring(pieces),
            (KILL_RING_REGISTER, None) => {}
            (_, pieces) => self.state.write_register(name, pieces),
        }
    }
}
