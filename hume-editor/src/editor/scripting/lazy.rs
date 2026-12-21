//! Activating a lazily declared plugin when one of its commands, events or
//! languages is first used.

use crate::editor::Editor;
use hume_core::Severity;
use hume_scripting::PluginStatus;
use hume_treesitter::registry::LanguageId;

impl Editor {
    // ── Command execution ─────────────────────────────────────────────────────

    /// Shared core: activate `plugin` inline, report its messages, and apply
    /// its queued side effects (or report the error).
    ///
    /// Applying effects here, rather than leaving them for some later drain,
    /// is what lets a lazily-activated plugin's own `register-lsp-server!` (or
    /// `set-buffer-option!`'s `"language"`, grammar sweep, ...) take effect before this call
    /// returns, so the buffer that triggered activation isn't skipped.
    fn activate_and_register(&mut self, plugin: &hume_scripting::attribution::EntryId) {
        let init_budget = self.state.settings.script_init_budget_ms as u64;
        let result = {
            let Some((host, mut ih)) = self.scripting_with_host() else {
                return;
            };
            host.activate_plugin_inline(plugin, init_budget, &mut ih)
        };
        self.apply_script_result(result);
    }

    /// Activate `plugin`, then emit a `Severity::Trace` message if it
    /// transitioned `Declared → Loaded`. `activation` is the human-readable
    /// activation description for the log line.
    fn activate_and_trace(
        &mut self,
        plugin: &hume_scripting::attribution::EntryId,
        activation: impl std::fmt::Display,
    ) {
        let was_declared = self
            .scripting
            .as_ref()
            .is_some_and(|h| matches!(h.plugin_status(plugin), Some(PluginStatus::Declared)));
        self.activate_and_register(plugin);
        if was_declared {
            let is_loaded = self
                .scripting
                .as_ref()
                .is_some_and(|h| matches!(h.plugin_status(plugin), Some(PluginStatus::Loaded)));
            if is_loaded {
                self.report(
                    Severity::Trace,
                    format!("plugin '{plugin}' activated ({activation})"),
                );
            }
        }
    }

    /// Activate the plugin owning the lazy stub for command `name` and
    /// register its commands. The end of activation drops the plugin's
    /// remaining stubs, so `name` stays registered only when the body
    /// defined it.
    pub(in crate::editor) fn activate_lazy_plugin(
        &mut self,
        plugin: &hume_scripting::attribution::EntryId,
        name: &str,
    ) {
        self.activate_and_trace(plugin, format_args!("by command '{name}'"));
    }

    /// Activate every still-`Declared` lazy plugin registered for the event
    /// named `name`, and return whether any plugin body ran: one can close
    /// the buffer the event is about.
    ///
    /// Called before an event's handlers are looked up, so a plugin's
    /// `register-hook!` handlers are installed before the hook fires.
    pub(in crate::editor) fn activate_lazy_event_plugins(&mut self, name: &str) -> bool {
        let Some(host) = self.scripting.as_ref() else {
            return false;
        };
        let pending = host.activation_event_plugins(name);
        let any_pending = !pending.is_empty();
        self.activate_pending_plugins(pending, format_args!("by event '{name}'"));
        any_pending
    }

    /// Activate every still-`Declared` lazy plugin that declared a text
    /// formatter for `language`, before the formatter is looked up.
    pub(in crate::editor) fn activate_lazy_formatter_plugins(&mut self, language: &str) {
        let Some(host) = self.scripting.as_ref() else {
            return;
        };
        let pending = host.activation_formatter_plugins(language);
        self.activate_pending_plugins(pending, format_args!("by text formatter '{language}'"));
    }

    /// Activate every still-`Declared` lazy plugin registered for language `lang`.
    ///
    /// Called from `set_buffer_language` after it queues `OnLanguageSet` and
    /// before that event is dispatched, so a plugin's `register-hook!`
    /// handlers are installed in time to run on this very transition.
    pub(in crate::editor) fn activate_lazy_language_plugins(&mut self, lang: LanguageId) {
        let Some(host) = self.scripting.as_ref() else {
            return;
        };
        let name = self.state.config.languages.name_of(lang);
        let pending = host.activation_language_plugins(name);
        let activation = format!("by language '{name}'");
        self.activate_pending_plugins(pending, activation);
    }

    /// Activate each of `pending` in order, traced as `activation`.
    fn activate_pending_plugins(
        &mut self,
        pending: Vec<hume_scripting::attribution::EntryId>,
        activation: impl std::fmt::Display,
    ) {
        for plugin in &pending {
            self.activate_and_trace(plugin, &activation);
        }
    }
}
