//! The keys that can follow the keys pressed so far, which the key-hint box
//! lists.

use std::rc::Rc;

use hume_core::BindMode;
use hume_engine::pipeline::ScreenLayout;
use hume_engine::types::EditorMode;
use hume_ui::key_hints::{KeyHintRow, resolve_key_hints};
use termina::event::KeyEvent;

use super::Editor;
use super::dispatch::unknown_command_text;
use super::input_stack::base::follow_up_mode;
use super::keymap::WalkResult;

/// A key that can follow the pending ones, and what pressing it does.
pub(in crate::editor) struct KeyHint {
    pub(in crate::editor) key: KeyEvent,
    pub(in crate::editor) target: HintTarget,
}

pub(in crate::editor) enum HintTarget {
    /// The key runs the command of this name, which may name no command.
    Command(Rc<str>),
    /// The key opens a further group of keys.
    Group,
}

impl Editor {
    /// What each key that can follow the pending keys does, sorted by key
    /// with a lowercase letter before its uppercase one. `None` with no
    /// sequence pending, with the `key-hints` setting off, or once another
    /// buffer has focus, where the next key drops the sequence.
    ///
    /// Each key resolves as the next key press would, so a key an unbinding,
    /// a shorter binding or a higher keymap hides is left out.
    pub(in crate::editor) fn key_hints(&self) -> Option<Vec<KeyHint>> {
        let pending = &self.state.pending;
        if !self.state.settings.key_hints
            || pending.keys().is_empty()
            || pending.started_outside(self.focused_buffer_id())
        {
            return None;
        }
        let mode = self.state.mode();
        let listed_mode = match mode {
            EditorMode::Extend => BindMode::Extend,
            _ => BindMode::Normal,
        };
        let config = &self.state.config;
        let children = config.local_keymaps.child_keys(
            &config.keymap,
            self.focused_buffer_id(),
            listed_mode,
            pending.keys(),
        );
        let mut sequence = pending.keys().to_vec();
        let mut hints: Vec<KeyHint> = children
            .into_iter()
            .filter_map(|child| {
                let key = child.key();
                sequence.push(key);
                let walk = self
                    .resolve_keys(follow_up_mode(mode, &key), &sequence)
                    .walk;
                sequence.pop();
                let target = match walk {
                    WalkResult::Leaf(cmd) => HintTarget::Command(cmd.name),
                    WalkResult::Interior => HintTarget::Group,
                    WalkResult::NoMatch => return None,
                };
                Some(KeyHint { key, target })
            })
            .collect();
        hints.sort_by_cached_key(|hint| {
            let name = hume_scripting::key_name(&hint.key);
            (name.to_lowercase(), name.chars().any(char::is_uppercase))
        });
        Some(hints)
    }

    /// Lay out [`Self::key_hints`] in the key-hint box, or clear it. Each
    /// row shows its command's doc, the plugin of one not loaded yet, or
    /// that the name is no command; a further group shows `+…`. The title
    /// is the keys pressed so far.
    pub(in crate::editor) fn sync_key_hints_view(&self, screen: &ScreenLayout) {
        let view = self
            .key_hints()
            .filter(|hints| !hints.is_empty())
            .map(|hints| {
                let registry = &self.state.config.registry;
                let rows: Vec<KeyHintRow> = hints
                    .iter()
                    .map(|hint| KeyHintRow {
                        key: hume_scripting::key_name(&hint.key),
                        doc: match &hint.target {
                            HintTarget::Command(name) => registry.get_mappable(name).map_or_else(
                                || unknown_command_text(name),
                                |cmd| cmd.shown_doc().into_owned(),
                            ),
                            HintTarget::Group => "+…".to_owned(),
                        },
                    })
                    .collect();
                let title: Vec<String> = self
                    .state
                    .pending
                    .keys()
                    .iter()
                    .map(hume_scripting::key_name)
                    .collect();
                resolve_key_hints(
                    &title.join(" "),
                    &rows,
                    screen.area_above_statusline(),
                    self.state.settings.popup_border,
                )
            });
        let slot = &self.state.views.key_hints;
        // Written only when it holds a view or is about to, so a frame with
        // no sequence pending takes no write-lock.
        if view.is_some() || slot.read().is_some() {
            slot.set(view);
        }
    }
}
