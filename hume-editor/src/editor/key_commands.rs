//! The editor commands a key can run in a buffer, each with the key
//! sequences that run it: what `key-commands` lists, and how
//! `run-command-as-key!` runs one.

use std::rc::Rc;

use hume_core::BufferId;
use hume_engine::types::EditorMode;
use hume_scripting::host::KeyCommand;
use rustc_hash::FxHashMap;

use super::ConfigState;
use super::input_stack::base::key_extends;
use super::key_hints::key_order;
use super::registry::MappableCommand;

impl ConfigState {
    /// The commands a key press in `buffer` can run with the editor in
    /// `mode`: first each command a bound sequence runs, sorted by its first
    /// sequence, with its sequences in key order; then each built-in command
    /// no key runs, sorted by name. A binding that names no editor command is
    /// left out.
    pub(in crate::editor) fn key_commands(
        &self,
        buffer: BufferId,
        mode: EditorMode,
    ) -> Vec<KeyCommand> {
        let mut rows: Vec<KeyCommand> = Vec::new();
        let mut row_of: FxHashMap<Rc<str>, usize> = FxHashMap::default();
        for bound in self
            .local_keymaps
            .bound_sequences(&self.keymap, buffer, mode)
        {
            let Some(cmd) = self.registry.get_mappable(&bound.command.name) else {
                continue;
            };
            let row = *row_of.entry(cmd.name().clone()).or_insert_with(|| {
                rows.push(row(cmd));
                rows.len() - 1
            });
            let keys: Vec<String> = bound.keys.iter().map(hume_scripting::key_name).collect();
            rows[row].keys.push(keys.join(" "));
        }
        for row in &mut rows {
            row.keys.sort_by_cached_key(|keys| key_order(keys));
        }
        // Every row made above holds the sequence that made it.
        rows.sort_by_cached_key(|row| key_order(&row.keys[0]));
        let mut unbound: Vec<KeyCommand> = self
            .registry
            .natives()
            .filter(|cmd| !row_of.contains_key(cmd.name()))
            .map(row)
            .collect();
        unbound.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        rows.extend(unbound);
        rows
    }

    /// Whether a key press in `buffer` with the editor in `mode` runs the
    /// command `name` extending, for a command run by its name rather than
    /// one of its keys: in Extend mode, for a command that can extend,
    /// unless every key that runs it there is an Extend-mode override, a
    /// command of its own.
    pub(in crate::editor) fn extends_as_key(
        &self,
        buffer: BufferId,
        mode: EditorMode,
        name: &str,
    ) -> bool {
        if mode != EditorMode::Extend {
            return false;
        }
        let Some(cmd) = self.registry.get_mappable(name) else {
            return false;
        };
        let mut keys = self
            .local_keymaps
            .bound_sequences(&self.keymap, buffer, mode)
            .into_iter()
            .filter(|bound| {
                self.registry
                    .get_mappable(&bound.command.name)
                    .is_some_and(|bound| bound.name() == cmd.name())
            })
            .peekable();
        let only_overrides = keys.peek().is_some() && keys.all(|bound| bound.extend_override);
        key_extends(&self.registry, name, only_overrides, true)
    }
}

/// `cmd`'s row, with no keys yet.
fn row(cmd: &MappableCommand) -> KeyCommand {
    KeyCommand {
        name: cmd.name().to_string(),
        keys: Vec::new(),
        doc: cmd
            .shown_doc()
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned(),
    }
}
