//! Running a language's scripts for a buffer that took it.

use hume_core::BufferId;
use hume_scripting::LanguageScript;

use crate::editor::Editor;

impl Editor {
    /// Runs the script HUME ships for `language`, then the user's, for
    /// `buffer`. Each is skipped when `buffer` is closed or has another
    /// language by its turn: another change was queued behind this one, or
    /// the script before it made one. A failure is reported and does not stop
    /// the other script.
    pub(in crate::editor) fn run_language_scripts(&mut self, buffer: BufferId, language: &str) {
        for script in [LanguageScript::Shipped, LanguageScript::User] {
            let current = self
                .state
                .buffers
                .try_get(buffer)
                .and_then(|buf| buf.language_name(&self.state.config.languages));
            if current != Some(language) {
                return;
            }
            let Some((host_scr, mut impl_host)) = self.scripting_with_host() else {
                return;
            };
            let result = host_scr.run_language_script(script, language, buffer, &mut impl_host);
            self.apply_script_result(result);
        }
    }
}
