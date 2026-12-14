//! `EditorHostImpl`'s register content reads/writes.

use hume_core::Severity;

use super::EditorHostImpl;
use hume_ops::register::Pieces;
use hume_scripting::host::{RegisterReads, RegisterWrites};

impl<'a> RegisterReads for EditorHostImpl<'a> {
    /// The black-hole register and a register holding a macro read as `#f`,
    /// the same as an empty one.
    fn read_register(&mut self, name: char) -> Option<Vec<String>> {
        let (pieces, warn) = self.state.read_register(name);
        if let Some(w) = warn {
            self.state.report(Severity::Warning, w);
        }
        pieces.map(|pieces| pieces.iter().map(|p| p.text().to_owned()).collect())
    }
}

impl<'a> RegisterWrites for EditorHostImpl<'a> {
    /// A script's text has no selection, so it converts as text from outside
    /// the selection model.
    fn write_register(&mut self, name: char, values: Vec<String>) {
        self.state.write_register(name, Pieces::new(values));
    }
}
