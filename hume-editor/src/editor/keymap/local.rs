//! Named keymaps attached to buffers, looked up before the global keymap.

use std::rc::Rc;

use hume_core::{BindMode, BufferId, ConfigOrigin};
use hume_engine::types::EditorMode;
use rustc_hash::{FxHashMap, FxHashSet};
use termina::event::KeyEvent;

use super::{CanonicalKey, Keymap, KeymapCommand, WalkResult};
use crate::editor::input_stack::base::follow_up_mode;

/// Every named keymap, and which buffers each is attached to.
#[derive(Default)]
pub(in crate::editor) struct LocalKeymaps {
    maps: FxHashMap<Box<str>, Keymap>,
    /// Per buffer, the attached names, oldest first. Every name is a key of
    /// `maps`, and no buffer maps to an empty list.
    attached: FxHashMap<BufferId, Vec<Box<str>>>,
}

/// An attach or detach named a keymap nothing has bound into.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::editor) struct UnknownKeymap;

/// What a key sequence resolves to in a buffer.
pub(in crate::editor) struct Resolved {
    pub(in crate::editor) walk: WalkResult,
    /// The match is an Extend-mode override, which runs its command without
    /// extending.
    pub(in crate::editor) extend_override: bool,
}

/// A key sequence that runs a command in a buffer, and its binding.
pub(in crate::editor) struct BoundSequence {
    pub(in crate::editor) keys: Vec<KeyEvent>,
    pub(in crate::editor) command: KeymapCommand,
    /// The binding is an Extend-mode override, which runs its command
    /// without extending.
    pub(in crate::editor) extend_override: bool,
}

#[cfg(test)]
thread_local! {
    /// Every sequence [`LocalKeymaps::resolve`] resolved on this thread, for
    /// the tests that count them.
    pub(in crate::editor) static RESOLVED: std::cell::RefCell<Vec<Vec<CanonicalKey>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

impl LocalKeymaps {
    /// Bind `keys` in the keymap `name` from `by`, creating the keymap if
    /// needed. Returns whether a higher origin hides the binding there
    /// ([`Keymap::bind`]).
    pub(in crate::editor) fn bind(
        &mut self,
        name: String,
        mode: BindMode,
        keys: &[KeyEvent],
        command: Rc<str>,
        force_extend: bool,
        by: ConfigOrigin,
    ) -> bool {
        self.maps
            .entry(name.into_boxed_str())
            .or_insert_with(Keymap::empty)
            .bind(mode, keys, command, force_extend, by)
    }

    /// Unbind `keys` in the keymap `name` from `by`, which never creates the
    /// keymap. An unbinding hides the keymap's lower-origin bindings, and
    /// the keymaps below it, the global one included, still apply. Returns
    /// whether a higher origin decides the sequence there anyway.
    pub(in crate::editor) fn unbind(
        &mut self,
        name: &str,
        mode: BindMode,
        keys: &[KeyEvent],
        by: ConfigOrigin,
    ) -> bool {
        self.maps
            .get_mut(name)
            .is_some_and(|keymap| keymap.unbind(mode, keys, by))
    }

    /// Attach the keymap `name` to `buffer` as its newest keymap. Attaching
    /// one that is already attached keeps its place.
    pub(in crate::editor) fn attach(
        &mut self,
        buffer: BufferId,
        name: &str,
    ) -> Result<(), UnknownKeymap> {
        let (name, _) = self.maps.get_key_value(name).ok_or(UnknownKeymap)?;
        let names = self.attached.entry(buffer).or_default();
        if !names.contains(name) {
            names.push(name.clone());
        }
        Ok(())
    }

    /// Detach the keymap `name` from `buffer`, if it is attached.
    pub(in crate::editor) fn detach(
        &mut self,
        buffer: BufferId,
        name: &str,
    ) -> Result<(), UnknownKeymap> {
        if !self.maps.contains_key(name) {
            return Err(UnknownKeymap);
        }
        if let Some(names) = self.attached.get_mut(&buffer) {
            names.retain(|n| n.as_ref() != name);
            if names.is_empty() {
                self.attached.remove(&buffer);
            }
        }
        Ok(())
    }

    pub(in crate::editor) fn forget_buffer(&mut self, buffer: BufferId) {
        self.attached.remove(&buffer);
    }

    /// The names attached to `buffer`, oldest first.
    #[cfg(test)]
    pub(in crate::editor) fn attached(&self, buffer: BufferId) -> Vec<&str> {
        self.attached
            .get(&buffer)
            .into_iter()
            .flatten()
            .map(AsRef::as_ref)
            .collect()
    }

    /// Resolve `keys` in `buffer`: its attached keymaps, newest first, then
    /// `global`. The first keymap the keys match in, as a binding or as the
    /// start of one, decides. `BindMode::Extend` looks keys up as Extend mode
    /// does: each keymap's extend overrides, then its normal bindings.
    pub(in crate::editor) fn resolve(
        &self,
        global: &Keymap,
        buffer: BufferId,
        mode: BindMode,
        keys: &[KeyEvent],
    ) -> Resolved {
        #[cfg(test)]
        RESOLVED.with_borrow_mut(|resolved| {
            resolved.push(keys.iter().copied().map(CanonicalKey::from).collect());
        });
        self.lookup_order(global, buffer)
            .find_map(|keymap| keymap.resolve(mode, keys))
            .unwrap_or(Resolved {
                walk: WalkResult::NoMatch,
                extend_override: false,
            })
    }

    /// The keys that follow `keys` in `buffer` in any keymap [`Self::resolve`]
    /// walks. A key here may still resolve to nothing, where a higher keymap
    /// or layer hides it; resolve each to learn what it does.
    fn child_keys(
        &self,
        global: &Keymap,
        buffer: BufferId,
        mode: BindMode,
        keys: &[KeyEvent],
    ) -> FxHashSet<CanonicalKey> {
        let mut out = FxHashSet::default();
        for keymap in self.lookup_order(global, buffer) {
            keymap.child_keys(mode, keys, &mut out);
        }
        out
    }

    /// Each key that can follow `prefix` in `buffer` with the editor in
    /// `mode`, and what it resolves to there, as the next key press resolves
    /// it ([`follow_up_mode`]). A key an unbinding, a shorter binding or a
    /// higher keymap hides resolves to [`WalkResult::NoMatch`].
    pub(in crate::editor) fn following_keys(
        &self,
        global: &Keymap,
        buffer: BufferId,
        mode: EditorMode,
        prefix: &[KeyEvent],
    ) -> Vec<(KeyEvent, Resolved)> {
        let listed_mode = match mode {
            EditorMode::Extend => BindMode::Extend,
            _ => BindMode::Normal,
        };
        let mut sequence = prefix.to_vec();
        self.child_keys(global, buffer, listed_mode, prefix)
            .into_iter()
            .map(|child| {
                let key = child.key();
                sequence.push(key);
                let resolved = self.resolve(global, buffer, follow_up_mode(mode, &key), &sequence);
                sequence.pop();
                (key, resolved)
            })
            .collect()
    }

    /// Every key sequence that runs a command in `buffer` with the editor in
    /// `mode`, with its binding: [`Self::following_keys`] from the first key
    /// down, so each sequence resolves once, as a key press would resolve
    /// it.
    pub(in crate::editor) fn bound_sequences(
        &self,
        global: &Keymap,
        buffer: BufferId,
        mode: EditorMode,
    ) -> Vec<BoundSequence> {
        let mut bound = Vec::new();
        self.collect_bound(global, buffer, mode, &mut Vec::new(), &mut bound);
        bound
    }

    fn collect_bound(
        &self,
        global: &Keymap,
        buffer: BufferId,
        mode: EditorMode,
        prefix: &mut Vec<KeyEvent>,
        bound: &mut Vec<BoundSequence>,
    ) {
        for (key, resolved) in self.following_keys(global, buffer, mode, prefix) {
            prefix.push(key);
            match resolved.walk {
                WalkResult::Leaf(command) => bound.push(BoundSequence {
                    keys: prefix.clone(),
                    command,
                    extend_override: resolved.extend_override,
                }),
                WalkResult::Interior => self.collect_bound(global, buffer, mode, prefix, bound),
                WalkResult::NoMatch => {}
            }
            prefix.pop();
        }
    }

    /// The keymaps a key in `buffer` is looked up in, first to last: its
    /// attached keymaps, newest first, then `global`.
    fn lookup_order<'a>(
        &'a self,
        global: &'a Keymap,
        buffer: BufferId,
    ) -> impl Iterator<Item = &'a Keymap> {
        let attached = self.attached.get(&buffer).into_iter().flatten().rev();
        attached
            .map(|name| &self.maps[name])
            .chain(std::iter::once(global))
    }
}

impl crate::editor::Editor {
    /// Resolve `keys` in the focused buffer. Every key handler looks keys up
    /// here.
    pub(in crate::editor) fn resolve_keys(&self, mode: BindMode, keys: &[KeyEvent]) -> Resolved {
        let config = &self.state.config;
        config
            .local_keymaps
            .resolve(&config.keymap, self.focused_buffer_id(), mode, keys)
    }
}

#[cfg(test)]
mod tests;
