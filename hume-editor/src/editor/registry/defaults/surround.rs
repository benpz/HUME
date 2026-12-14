use crate::editor::commands::{cmd_surround_add, cmd_surround_select};
use std::borrow::Cow;

use crate::editor::registry::{
    CommandRegistry, MappableCommand, NativeCommand, SelectionBody, SelectionEffect,
};
use hume_ops::surround::{
    cmd_surround_angle, cmd_surround_brace, cmd_surround_bracket, cmd_surround_paren,
};

use super::builder::ecmd_pane_char;

impl CommandRegistry {
    pub(super) fn register_surround(&mut self) {
        // ── Surround selection ────────────────────────────────────────────
        super::selection!(
            self,
            "surround-paren",
            "Select surrounding `()` delimiters.",
            cmd_surround_paren,
            seek
        );
        super::selection!(
            self,
            "surround-bracket",
            "Select surrounding `[]` delimiters.",
            cmd_surround_bracket,
            seek
        );
        super::selection!(
            self,
            "surround-brace",
            "Select surrounding `{}` delimiters.",
            cmd_surround_brace,
            seek
        );
        super::selection!(
            self,
            "surround-angle",
            "Select surrounding `<>` delimiters.",
            cmd_surround_angle,
            seek
        );
        ecmd_pane_char(
            "surround-select",
            "Select a typed character's pair around selections.",
            cmd_surround_select,
        )
        .selection_step(SelectionEffect::Establishes)
        .reg(self);

        // ── Surround add ──────────────────────────────────────────────────────
        ecmd_pane_char(
            "surround-add",
            "Wrap each selection in a typed delimiter pair.",
            cmd_surround_add,
        )
        .repeatable()
        .clears_extend()
        .reg(self);
    }
}
