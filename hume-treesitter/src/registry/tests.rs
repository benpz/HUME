use std::path::Path;

use super::{
    DetectPaths, FileSkip, LanguageId, LanguageRegistry, LoadReport, RegisterError, Skipped,
    detect_language,
};
use hume_core::{
    BlockCommentTokens, ConfigOrigin, FileExtension, GrammarSource, LanguageField, LanguageFields,
    LanguageIdentity, LineCommentTokens, OptionalQuery, QueryFile, QueryFiles, WriteOutcome,
};
use hume_engine::theme::ScopeRegistry;
use hume_platform::path::AbsolutePath;
use ropey::Rope;
use test_fixtures::{
    grammar_parser_path, grammar_query_path, require_grammars, require_helix_query,
};

/// Write `src` to `<tmp>/<filename>` and return its path (kept alive via the
/// returned `TempDir`).
fn write_temp_scm(filename: &str, src: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(filename);
    std::fs::write(&path, src).unwrap();
    (dir, path)
}

/// The language `reg` detects for a file opened at `as_opened` that resolves
/// to `resolved`, both root-anchored literals, with `first_line` as its first
/// line.
fn detect_linked(
    as_opened: &str,
    resolved: &str,
    first_line: Option<&str>,
    reg: &LanguageRegistry,
) -> Option<LanguageId> {
    let as_opened = AbsolutePath::rooted(as_opened);
    let resolved = AbsolutePath::rooted(resolved);
    let paths = DetectPaths {
        as_opened: &as_opened,
        resolved: &resolved,
    };
    detect_language(
        Some(paths),
        &Rope::from_str(first_line.unwrap_or_default()),
        reg,
    )
}

/// The language `reg` detects for a file opened at `path`, a root-anchored
/// literal that is also its resolved path, with `first_line` as its first line.
fn detect_at(path: &str, first_line: Option<&str>, reg: &LanguageRegistry) -> Option<LanguageId> {
    detect_linked(path, path, first_line, reg)
}

/// The id a registration gave, which must have applied.
fn applied(written: Result<(LanguageId, WriteOutcome), RegisterError>) -> LanguageId {
    let (id, outcome) = written.expect("the test detection data is valid");
    assert_eq!(outcome, WriteOutcome::Applied);
    id
}

/// The rust fixture grammar with `queries`.
fn rust_source(queries: QueryFiles) -> GrammarSource {
    GrammarSource {
        path: grammar_parser_path("rust"),
        symbol: "tree_sitter_rust".to_owned(),
        queries,
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn set_roots(
    reg: &mut LanguageRegistry,
    id: LanguageId,
    roots: &[&str],
    by: ConfigOrigin,
) -> WriteOutcome {
    let fields = LanguageFields {
        roots: Some(strings(roots)),
        ..LanguageFields::default()
    };
    configure_one(reg, id, fields, by)
}

fn set_id(
    reg: &mut LanguageRegistry,
    id: LanguageId,
    lsp_language_id: &str,
    by: ConfigOrigin,
) -> WriteOutcome {
    let fields = LanguageFields {
        lsp_language_id: Some(lsp_language_id.to_string()),
        ..LanguageFields::default()
    };
    configure_one(reg, id, fields, by)
}

/// `name`'s detection data, as `define-language!` from `by` would set it,
/// with one extension.
fn define(
    reg: &mut LanguageRegistry,
    name: &str,
    extension: &str,
    by: ConfigOrigin,
) -> WriteOutcome {
    let identity = LanguageIdentity {
        extensions: vec![FileExtension::new(extension.to_owned()).unwrap()],
        ..LanguageIdentity::default()
    };
    reg.register_identity_no_rebuild(name, identity, by).1
}

/// The outcome of a write that gives one field.
fn configure_one(
    reg: &mut LanguageRegistry,
    id: LanguageId,
    fields: LanguageFields,
    by: ConfigOrigin,
) -> WriteOutcome {
    match reg.configure_fields(id, fields, by).as_slice() {
        [(_, outcome)] => *outcome,
        outcomes => panic!("one field given, outcomes {outcomes:?}"),
    }
}

mod configure;
mod detection;
mod grammars;
mod identity;
mod queries;
mod ranking;
#[cfg(unix)]
mod unix;
