use crate::editor::commands::{cmd_surround_add, cmd_surround_select};

use crate::editor::registry::{CommandRegistry, SelectionEffect};

use super::builder::ecmd_pane_char;

impl CommandRegistry {
    pub(super) fn register_surround(&mut self) {
        // ── Surround selection ────────────────────────────────────────────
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
