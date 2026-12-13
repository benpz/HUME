use std::ops::Range;

use super::{CompletionCtx, CompletionItem, MinibufArg};
use crate::editor::registry::{CommandRegistry, TypedBody, TypedCommand};

// ── Command name ──────────────────────────────────────────────────────────────

/// The source the `:` prompt completes a command name from.
pub(in crate::editor) const COMMAND_SOURCE: &str = "command";

/// The typed commands the command name typed so far could be, with the
/// word it replaces: [`command_candidates`] of the argument's prefix.
pub(super) fn complete_command(
    arg: &MinibufArg<'_>,
    ctx: &CompletionCtx<'_>,
) -> (Range<usize>, Vec<CompletionItem>) {
    (
        arg.last_word_span(),
        command_candidates(ctx.registry, arg.prefix()),
    )
}

/// Every typed command whose name starts with `typed` or that has an alias
/// equal to it, ignoring ASCII case: the one `typed` names whole first, then
/// the others by name. An alias matches only whole, so `w` does not also
/// list `toggle-soft-wrap` for its alias `wrap`.
///
/// A row shows the command's aliases beside its name and its
/// [`shown_doc`].
pub(super) fn command_candidates(registry: &CommandRegistry, typed: &str) -> Vec<CompletionItem> {
    let named = registry.get_typed(typed).map(|tc| &tc.name);
    let mut matches: Vec<_> = registry
        .typed_commands()
        .filter_map(|tc| {
            let exact = named == Some(&tc.name);
            (exact || super::prefix_matches(&tc.name, typed, false)).then_some((exact, tc))
        })
        .collect();
    matches.sort_unstable_by_key(|&(exact, tc)| (!exact, tc.name.as_ref()));
    matches
        .into_iter()
        .map(|(_, tc)| {
            let label = match tc.aliases {
                [] => tc.name.to_string(),
                aliases => format!("{} ({})", tc.name, aliases.join(", ")),
            };
            CompletionItem {
                detail: Some(shown_doc(tc)),
                ..CompletionItem::plain(label, tc.name.to_string())
            }
        })
        .collect()
}

/// The doc the `:` line shows for `tc`. A lazy stub has no doc until its
/// plugin loads, so it names the plugin instead, but not the plugin's entry
/// file that defines the command.
pub(super) fn shown_doc(tc: &TypedCommand) -> String {
    match &tc.body {
        TypedBody::Lazy(entry) => format!("({}, not loaded)", entry.plugin),
        TypedBody::Native { .. } | TypedBody::Script(_) => tc.doc.to_string(),
    }
}

// ── Buffer name ───────────────────────────────────────────────────────────────

pub(in crate::editor) const BUFFER_NAME_SOURCE: &str = "buffer-name";

/// Every open buffer's display name for `:b`.
///
/// The inserted text is the full `path`, not `display_path`: path
/// resolution does not `~`-expand. Buffers sharing a basename get their
/// parent directory appended to the label (`foo.rs  (~/a/)`).
pub(super) fn complete_buffer_name(ctx: &CompletionCtx<'_>) -> Vec<CompletionItem> {
    let mut name_count: rustc_hash::FxHashMap<String, usize> = rustc_hash::FxHashMap::default();
    for (_, buf) in ctx.buffers.iter() {
        *name_count.entry(buf.display_name()).or_insert(0) += 1;
    }

    ctx.buffers
        .iter()
        .map(|(_, buf)| {
            let base = buf.display_name();
            let insert_text = buf
                .path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| base.clone());
            let label = if *name_count.get(&base).expect("base was counted above") >= 2 {
                let dir = buf
                    .display_path()
                    .map(|p| hume_platform::path::split_path_at_sep(p).0);
                match dir {
                    Some(dir) if !dir.is_empty() => format!("{base}  ({dir})"),
                    _ => base, // scratch can't collide
                }
            } else {
                base
            };
            CompletionItem::plain(label, insert_text)
        })
        .collect()
}

// ── Theme name ────────────────────────────────────────────────────────────────

pub(in crate::editor) const THEME_SOURCE: &str = "theme";

/// Every installed theme name for `:theme`, filtered by the session.
pub(super) fn complete_theme(ctx: &CompletionCtx<'_>) -> Vec<CompletionItem> {
    super::theme_name_candidates(ctx.dirs)
        .into_iter()
        .map(|stem| CompletionItem::plain(stem.clone(), stem))
        .collect()
}

#[cfg(test)]
mod tests;
