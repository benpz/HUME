//! The text formatter of each language: the procedure
//! `(register-text-formatter! language proc)` named, which the editor calls
//! to draw a popup's text of that language.
//!
//! A language has one formatter. Registrations rank by whose behalf they
//! are made, and the later of two from the same rank replaces the earlier.

use std::rc::Rc;

use hume_core::{LaterWins, Ranked, WriteOutcome};
use rustc_hash::FxHashMap;

use crate::Callback;
use crate::attribution::EntryId;

/// A language's formatter, run as the code that registered it.
/// `activation` is the plugin body that was running when it was registered
/// (`None`: none was), which removes it if that body fails.
#[derive(Debug)]
struct Formatter {
    proc: Callback,
    activation: Option<Rc<EntryId>>,
}

/// The formatter each language has, held on [`super::SchemeHost`].
#[derive(Debug, Default)]
pub(crate) struct TextFormatters {
    by_language: FxHashMap<String, Ranked<Formatter, LaterWins>>,
}

impl TextFormatters {
    /// Makes `proc`, registered while `activation`'s body ran, the formatter
    /// of `language`, unless the language's formatter outranks it. Returns
    /// what the write did.
    pub(crate) fn register(
        &mut self,
        language: &str,
        proc: Callback,
        activation: Option<Rc<EntryId>>,
    ) -> WriteOutcome {
        let by = proc.provenance().behalf;
        self.by_language
            .entry(language.to_owned())
            .or_default()
            .write(Formatter { proc, activation }, by)
            .outcome
    }

    /// The formatter of `language`, if it has one.
    pub(crate) fn get(&self, language: &str) -> Option<&Callback> {
        self.by_language
            .get(language)
            .and_then(Ranked::get)
            .map(|formatter| &formatter.proc)
    }

    /// Removes every formatter registered while `activation`'s body ran.
    /// Called when that body fails, so a `Failed` plugin formats no text.
    /// A language whose formatter one of them replaced is left with none,
    /// since a slot holds no earlier formatter.
    pub(crate) fn remove_registered_in(&mut self, activation: &EntryId) {
        self.by_language.retain(|_, slot| {
            slot.get()
                .is_none_or(|formatter| formatter.activation.as_deref() != Some(activation))
        });
    }
}

#[cfg(test)]
mod tests;
