use std::collections::{BTreeMap, BTreeSet};

use super::editor::editor_host;
use super::gates::list::CALLS;
use super::*;
use crate::testing::pane_probes::{PaneNeed, pane_probes};
use crate::testing::recording_host::RecordingHost;

/// The calls of the matrix list that name a procedure that checks a pane
/// value.
fn pane_calls() -> Vec<(&'static str, &'static str)> {
    let needs: BTreeSet<&str> = pane_probes().into_iter().map(|(name, _, _)| name).collect();
    CALLS
        .iter()
        .copied()
        .filter(|(name, _)| needs.contains(name))
        .collect()
}

#[test]
fn the_list_calls_each_procedure_that_checks_a_pane() {
    let expected: BTreeSet<&str> = pane_probes().into_iter().map(|(name, _, _)| name).collect();
    let called: BTreeSet<&str> = pane_calls().into_iter().map(|(name, _)| name).collect();
    assert_eq!(called, expected);
}

/// The parameter a call names its buffer or pane by in its refusal.
fn pane_parameter(name: &str, need: PaneNeed) -> &'static str {
    match name {
        "lsp-stop!" | "lsp-restart!" => "target",
        _ if need >= PaneNeed::Shown => "pane",
        _ => "buffer",
    }
}

#[test]
fn each_pane_call_refuses_a_pane_of_a_closed_buffer() {
    let mut host = editor_host();
    let mut editor = RecordingHost::new();
    run_on(
        &mut host,
        &mut editor,
        "(import (hume text)) (define p (closed-pane)) (define k (lsp-supersede-key))",
    );
    let needs: BTreeMap<&str, PaneNeed> = pane_probes()
        .into_iter()
        .map(|(name, need, _)| (name, need))
        .collect();
    for (name, call) in pane_calls() {
        let text = refusal_on(&mut host, &mut editor, call);
        let parameter = pane_parameter(name, needs[name]);
        assert!(
            text.starts_with(&format!("{parameter}: invalid buffer id ")),
            "{name}: {text}"
        );
    }
}

/// The manual names a call's first parameter `buffer` when the procedure
/// needs only the buffer and `pane` when it acts through a pane, and says
/// "`pane` must be the focused pane" in the entry of a call that needs the
/// focused one.
#[test]
fn the_manual_names_each_parameter_by_what_the_procedure_needs() {
    const FOCUSED: &str = "`pane` must be the focused pane";
    let pages = [
        include_str!("../../../../user-manual/docs/reference/plugin-api.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/plugins.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/commands.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/hooks.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/settings.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/buffers.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/editing.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/languages.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/decorations.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/completion.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/ui.md"),
        include_str!("../../../../user-manual/docs/reference/plugin-api/files-and-processes.md"),
        include_str!("../../../../user-manual/docs/reference/lsp-api.md"),
    ];
    // Each documented call's first parameter, and whether its entry asks
    // for the focused pane.
    let mut documented: BTreeMap<&str, (&str, bool)> = BTreeMap::new();
    for row in pages
        .iter()
        .flat_map(|page| page.lines())
        .filter(|line| line.starts_with("| `"))
    {
        for signature in row.split("`(").skip(1) {
            let Some((signature, _)) = signature.split_once(")`{.sig}") else {
                continue;
            };
            let mut words = signature.split_whitespace();
            if let (Some(name), Some(parameter)) = (words.next(), words.next()) {
                documented.insert(name, (parameter, row.contains(FOCUSED)));
            }
        }
    }
    for (name, need, _) in pane_probes() {
        let expected = (pane_parameter(name, need), need == PaneNeed::Focused);
        assert_eq!(documented.get(name), Some(&expected), "{name}");
    }
    let focused: BTreeSet<&str> = documented
        .iter()
        .filter(|(_, (_, focused))| *focused)
        .map(|(name, _)| *name)
        .collect();
    let needed: BTreeSet<&str> = pane_probes()
        .into_iter()
        .filter(|&(_, need, _)| need == PaneNeed::Focused)
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(focused, needed);
}
