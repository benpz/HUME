//! # Plugin manifest clause drift
//!
//! A plugin's `manifest.scm` lists what activates the plugin lazily, one
//! clause per kind: `#:commands`, `#:typed-commands`, `#:functions` and
//! `#:text-formatters`. The lists are hand-maintained, and duplicated nowhere
//! else the compiler checks. Each clause feeds a lookup of its own, so a name
//! a file defines without a matching manifest entry never triggers lazy
//! activation (the plugin loads, but the name looks unbound until something
//! else activates it); a stale manifest entry for a deleted definition is
//! dead weight; and a name listed under the *wrong* clause registers a stub
//! the lookup of its own kind never returns: the plugin never activates for
//! it at all, with nothing at build or run time to say why.
//!
//! `plugin_manifest_clauses_match_what_the_plugin_defines` scans every
//! `runtime/plugins/core/*/manifest.scm` present, and for each entry of
//! `KINDS` asserts the manifest clause, unioned over every `declare-plugin!`
//! in the manifest, is the exact same set (both directions) as the first
//! arguments of the matching calls found across that plugin's own `*.scm`
//! files: a command's, typed command's or script function's name, or the
//! language of a `register-text-formatter!`. The aliases `#:typed-commands` pairs
//! with a name must be the `#:aliases` of its definition too. A declaration with `#:entry`
//! additionally owns only the names defined in that entry file or the files
//! it `include`s, directly or transitively: a stub claimed by one entry and
//! defined by another would activate the wrong file, and so would a module
//! that two entries both reach. A name one clause lists and another kind's
//! call defines is reported once, as a wrong-clause violation, rather than as
//! an unpaired "missing" and "stale" entry on each side. A plugin directory
//! with no `manifest.scm` (no zero-arg `declare-plugin!` activation defined)
//! is skipped, not a violation.

use arch_lints::{quoted_strings, workspace_root};

/// One manifest clause paired with the call that must back each name it
/// lists: the call's first argument is that name. Bundling them in one
/// constant (rather than two independently-indexed lists) means a call site
/// can't accidentally check `#:typed-commands` against `define-command!`.
#[derive(Debug, PartialEq)]
struct ClauseKind {
    clause: &'static str,
    definer: &'static str,
}

const COMMANDS: ClauseKind = ClauseKind {
    clause: "#:commands",
    definer: "define-command!",
};

const TYPED_COMMANDS: ClauseKind = ClauseKind {
    clause: "#:typed-commands",
    definer: "define-typed-command!",
};

const FUNCTIONS: ClauseKind = ClauseKind {
    clause: "#:functions",
    definer: "define-function!",
};

/// The names are languages: the first argument of the call.
const TEXT_FORMATTERS: ClauseKind = ClauseKind {
    clause: "#:text-formatters",
    definer: "register-text-formatter!",
};

const KINDS: [ClauseKind; 4] = [COMMANDS, TYPED_COMMANDS, FUNCTIONS, TEXT_FORMATTERS];

/// One set of names per entry of `KINDS`, in its order.
type NamesByKind = Vec<std::collections::BTreeSet<String>>;

/// The items of `manifest.scm`'s `clause '(...)` list, each the strings it
/// holds: a plain string alone, or a typed command's name then its aliases.
/// The search is scoped to that one clause so `#:languages`/the plugin name's own quoted strings
/// elsewhere in the file are never mistaken for its names. No clause of
/// `KINDS` contains another as a substring (`"#:typed-commands"` does not
/// contain `"#:commands"`), so searching for each literal independently can't
/// cross-match another's clause. Empty (not a violation by itself) if the
/// manifest declares no such clause at all. `src` must be comment-free (see
/// `code_only`): a `;`-comment may mention a clause in prose.
fn manifest_clause_items(src: &str, clause: &str) -> Vec<Vec<String>> {
    let Some(after) = src.find(clause) else {
        return Vec::new();
    };
    let after = &src[after..];
    let Some(open) = after.find('(') else {
        return Vec::new();
    };
    let Some(form) = balanced_form(after, open) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut rest = &form[1..];
    while let Some(at) = rest.find(['"', '(']) {
        rest = &rest[at..];
        let item = if rest.starts_with('(') {
            balanced_form(rest, 0)
        } else {
            rest[1..].find('"').map(|close| &rest[..close + 2])
        };
        let Some(item) = item else {
            break;
        };
        items.push(quoted_strings(item));
        rest = &rest[item.len()..];
    }
    items
}

/// The names `manifest.scm`'s `clause` lists, a typed command's aliases left
/// out: see [`manifest_clause_items`].
fn manifest_clause_names(src: &str, clause: &str) -> Vec<String> {
    manifest_clause_items(src, clause)
        .into_iter()
        .filter_map(|item| item.into_iter().next())
        .collect()
}

/// Typed command names, each with its aliases.
type AliasesByName = std::collections::BTreeMap<String, std::collections::BTreeSet<String>>;

/// The aliases `#:typed-commands` pairs with each name, over the manifest's
/// `declare-plugin!` `forms`.
fn declared_aliases(forms: &[String]) -> AliasesByName {
    forms
        .iter()
        .flat_map(|form| manifest_clause_items(form, TYPED_COMMANDS.clause))
        .filter_map(|item| {
            let mut names = item.into_iter();
            Some((names.next()?, names.collect()))
        })
        .collect()
}

/// The `#:aliases` of each `define-typed-command!` in the comment-free
/// `sources`. A definition ends where the next form at the start of a line
/// begins.
fn defined_aliases(sources: &[String]) -> AliasesByName {
    sources
        .iter()
        .flat_map(|src| definitions(src, TYPED_COMMANDS.definer))
        .filter_map(|from| {
            let form = from.find("\n(").map_or(from, |end| &from[..end]);
            let name = quoted_strings(form).into_iter().next()?;
            let aliases = form
                .find("#:aliases")
                .and_then(|at| {
                    let list = &form[at..];
                    balanced_form(list, list.find('(')?)
                })
                .map(quoted_strings)
                .unwrap_or_default();
            Some((name, aliases.into_iter().collect()))
        })
        .collect()
}

/// The typed commands both sides name with different aliases. A name only one
/// side has is [`clause_drift`]'s to report.
fn alias_drift(declared: &AliasesByName, defined: &AliasesByName) -> Vec<Drift> {
    declared
        .iter()
        .filter_map(|(name, listed)| {
            let defined = defined.get(name)?;
            (listed != defined).then(|| Drift::Aliases {
                name: name.clone(),
                listed: listed.clone(),
                defined: defined.clone(),
            })
        })
        .collect()
}

/// The balanced parenthesised form of `src` that opens at byte `open`, `None`
/// when it never closes.
fn balanced_form(src: &str, open: usize) -> Option<&str> {
    let mut depth = 0i32;
    for (i, c) in src[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&src[open..open + i + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

/// `src` without its `;`-comment lines: a doc comment mentioning a
/// `define-*!` or `include` form in prose must never be mistaken for one.
fn code_only(src: &str) -> String {
    src.lines()
        .filter(|line| !line.trim_start().starts_with(';'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn read_scm(dir: &std::path::Path, file: &str) -> String {
    let path = dir.join(file);
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    code_only(&src)
}

/// Every `*.scm` file inside `dir` and its `lib/` subdirectory, as paths
/// relative to `dir`.
fn scm_files(dir: &std::path::Path) -> Vec<String> {
    let mut files = Vec::new();
    for (sub, prefix) in [(dir.to_path_buf(), ""), (dir.join("lib"), "lib/")] {
        let Ok(rd) = std::fs::read_dir(sub) else {
            continue;
        };
        files.extend(
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("scm"))
                .filter_map(|p| {
                    p.file_name()
                        .map(|n| format!("{prefix}{}", n.to_string_lossy()))
                }),
        );
    }
    files.sort();
    files
}

/// The rest of comment-free `src` from each `(definer ...)` call on. The
/// match is anchored on the opening paren (`(define-typed-command!`, not the
/// bare word) so a call that mentions the definer only as a quoted string
/// argument is never mistaken for a defining call.
fn definitions<'a>(src: &'a str, definer: &str) -> Vec<&'a str> {
    src.match_indices(&format!("({definer}"))
        .map(|(at, _)| &src[at..])
        .collect()
}

/// Every name in a `(definer "name" ...)` call of comment-free `src`.
fn defined_names(src: &str, definer: &str) -> Vec<String> {
    definitions(src, definer)
        .into_iter()
        .filter_map(|from| quoted_strings(from).into_iter().next())
        .collect()
}

/// Every drift between a manifest's `declare-plugin!` `forms` and the
/// comment-free `sources` of its plugin.
fn plugin_drift(forms: &[String], sources: &[String]) -> Vec<Drift> {
    let mut drift = clause_drift(&declared_by_kind(forms), &defined_by_kind(sources));
    drift.extend(alias_drift(
        &declared_aliases(forms),
        &defined_aliases(sources),
    ));
    drift
}

/// What each kind's clause lists, unioned over `forms`, the manifest's
/// `declare-plugin!` forms.
fn declared_by_kind(forms: &[String]) -> NamesByKind {
    KINDS
        .iter()
        .map(|kind| {
            forms
                .iter()
                .flat_map(|form| manifest_clause_names(form, kind.clause))
                .collect()
        })
        .collect()
}

/// What each kind's definer defines across the comment-free `sources`.
fn defined_by_kind(sources: &[String]) -> NamesByKind {
    KINDS
        .iter()
        .map(|kind| {
            sources
                .iter()
                .flat_map(|src| defined_names(src, kind.definer))
                .collect()
        })
        .collect()
}

/// One name on which a manifest and its plugin's files disagree.
#[derive(Debug, PartialEq)]
enum Drift {
    /// Listed in `listed`'s clause, defined by `defined`'s definer.
    WrongClause {
        name: String,
        listed: &'static ClauseKind,
        defined: &'static ClauseKind,
    },
    /// Listed in `kind`'s clause, defined by nothing.
    Undefined {
        name: String,
        kind: &'static ClauseKind,
    },
    /// Defined by `kind`'s definer, listed nowhere.
    Unlisted {
        name: String,
        kind: &'static ClauseKind,
    },
    /// A typed command `manifest.scm` pairs with the aliases `listed`,
    /// defined with the aliases `defined`.
    Aliases {
        name: String,
        listed: std::collections::BTreeSet<String>,
        defined: std::collections::BTreeSet<String>,
    },
}

impl std::fmt::Display for Drift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Drift::WrongClause {
                name,
                listed,
                defined,
            } => write!(
                f,
                "\"{name}\" is listed in manifest.scm's {} but is defined by {}: \
                 it belongs in {}",
                listed.clause, defined.definer, defined.clause
            ),
            Drift::Undefined { name, kind } => write!(
                f,
                "\"{name}\" is in manifest.scm's {} but no {} defines it",
                kind.clause, kind.definer
            ),
            Drift::Unlisted { name, kind } => write!(
                f,
                "\"{name}\" is defined via {} but missing from manifest.scm's {}",
                kind.definer, kind.clause
            ),
            Drift::Aliases {
                name,
                listed,
                defined,
            } => write!(
                f,
                "\"{name}\" has the aliases {listed:?} in manifest.scm but {defined:?} in its \
                 definition"
            ),
        }
    }
}

/// Where what a manifest lists (`declared`) and what its plugin's files
/// define (`defined`) disagree. A name one kind's clause lists without a
/// definition and another kind's definer defines without a listing is one
/// [`Drift::WrongClause`], not an unpaired `Undefined` and `Unlisted` on each
/// side.
fn clause_drift(declared: &NamesByKind, defined: &NamesByKind) -> Vec<Drift> {
    let undefined: Vec<Vec<&String>> = declared
        .iter()
        .zip(defined)
        .map(|(declared, defined)| declared.difference(defined).collect())
        .collect();
    let unlisted: Vec<Vec<&String>> = declared
        .iter()
        .zip(defined)
        .map(|(declared, defined)| defined.difference(declared).collect())
        .collect();
    let mut drift = Vec::new();
    for (i, kind) in KINDS.iter().enumerate() {
        for &name in &undefined[i] {
            let definers: Vec<&'static ClauseKind> = KINDS
                .iter()
                .zip(&unlisted)
                .filter(|(_, unlisted)| unlisted.contains(&name))
                .map(|(definer, _)| definer)
                .collect();
            if definers.is_empty() {
                drift.push(Drift::Undefined {
                    name: name.clone(),
                    kind,
                });
            }
            drift.extend(definers.into_iter().map(|defined| Drift::WrongClause {
                name: name.clone(),
                listed: kind,
                defined,
            }));
        }
        for &name in &unlisted[i] {
            if !undefined.iter().any(|names| names.contains(&name)) {
                drift.push(Drift::Unlisted {
                    name: name.clone(),
                    kind,
                });
            }
        }
    }
    drift
}

/// The paths in `(include "x.scm")` forms of `src`, relative to the including file.
fn included_names(src: &str) -> Vec<String> {
    src.match_indices("(include \"")
        .filter_map(|(idx, needle)| {
            quoted_strings(&src[idx + needle.len() - 1..])
                .into_iter()
                .next()
        })
        .collect()
}

/// `entry` plus every file it `include`s, directly or transitively, as paths
/// relative to `dir`. An `include` resolves against the including file's own
/// directory.
fn entry_closure(dir: &std::path::Path, entry: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut pending = vec![entry.to_string()];
    while let Some(file) = pending.pop() {
        if seen.contains(&file) || !dir.join(&file).exists() {
            continue;
        }
        let parent = file.rsplit_once('/').map_or("", |(parent, _)| parent);
        pending.extend(
            included_names(&read_scm(dir, &file))
                .into_iter()
                .map(|name| {
                    if parent.is_empty() {
                        name
                    } else {
                        format!("{parent}/{name}")
                    }
                }),
        );
        seen.push(file);
    }
    seen
}

/// The text of every balanced `(declare-plugin! ...)` form in comment-free
/// `src`.
fn declare_forms(src: &str) -> Vec<String> {
    src.match_indices("(declare-plugin!")
        .filter_map(|(start, _)| balanced_form(src, start).map(str::to_string))
        .collect()
}

/// The file a `declare-plugin!` form's `#:entry` names, `plugin.scm` when it
/// has none.
fn form_entry(form: &str) -> String {
    form.find("#:entry")
        .and_then(|at| quoted_strings(&form[at..]).into_iter().next())
        .unwrap_or_else(|| "plugin.scm".to_string())
}

/// The entries other than `entry` whose closure also defines `name`. Each item
/// pairs an entry file with every name of one kind its closure defines. A
/// module shared by two closures runs under whichever entry loads first, so a
/// name defined there is claimed by the wrong entry half the time.
fn other_entries_defining<'a>(
    entries: &'a [(String, std::collections::BTreeSet<String>)],
    entry: &str,
    name: &str,
) -> Vec<&'a str> {
    entries
        .iter()
        .filter(|(other, defined)| other != entry && defined.contains(name))
        .map(|(other, _)| other.as_str())
        .collect()
}

/// A name a plugin defines and its manifest leaves out is reported as
/// missing. A name listed under another kind's clause, such as a typed
/// command under `#:commands`, is reported once, as being in the wrong
/// clause.
#[test]
fn plugin_manifest_clauses_match_what_the_plugin_defines() {
    let workspace_root = workspace_root();
    let plugins_root = workspace_root.join("runtime/plugins/core");

    let mut violations: Vec<String> = Vec::new();

    let Ok(rd) = std::fs::read_dir(&plugins_root) else {
        panic!("cannot read {}", plugins_root.display());
    };
    let mut plugin_dirs: Vec<std::path::PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    plugin_dirs.sort();

    for dir in plugin_dirs {
        let manifest_path = dir.join("manifest.scm");
        if !manifest_path.exists() {
            continue; // no zero-arg declare-plugin! activation, nothing to check
        }
        let plugin_name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let manifest_src = code_only(
            &std::fs::read_to_string(&manifest_path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", manifest_path.display())),
        );
        let forms = declare_forms(&manifest_src);
        let files = scm_files(&dir);

        let sources: Vec<String> = files.iter().map(|file| read_scm(&dir, file)).collect();
        let defined = defined_by_kind(&sources);

        let closures: Vec<(String, Vec<String>)> = forms
            .iter()
            .map(|form| {
                let entry = form_entry(form);
                let closure = entry_closure(&dir, &entry);
                (entry, closure)
            })
            .collect();

        for (i, kind) in KINDS.iter().enumerate() {
            let per_entry: Vec<(String, std::collections::BTreeSet<String>)> = closures
                .iter()
                .map(|(entry, closure)| {
                    let in_entry = closure
                        .iter()
                        .flat_map(|file| defined_names(&read_scm(&dir, file), kind.definer))
                        .collect();
                    (entry.clone(), in_entry)
                })
                .collect();
            for (form, (entry, in_entry)) in forms.iter().zip(&per_entry) {
                for name in manifest_clause_names(form, kind.clause) {
                    if defined[i].contains(&name) && !in_entry.contains(&name) {
                        violations.push(format!(
                            "  {plugin_name}: \"{name}\" is declared for entry {entry} \
                             but {} defines it outside that file and what it includes",
                            kind.definer
                        ));
                    }
                    for other in other_entries_defining(&per_entry, entry, &name) {
                        violations.push(format!(
                            "  {plugin_name}: \"{name}\" is declared for entry {entry} \
                             but {other}'s includes also reach a {} for it",
                            kind.definer
                        ));
                    }
                }
            }
        }

        violations.extend(
            plugin_drift(&forms, &sources)
                .iter()
                .map(|drift| format!("  {plugin_name}: {drift}")),
        );
    }

    assert!(
        violations.is_empty(),
        "\nPlugin manifest.scm clauses drifted from what the plugin's own files define.\n\
         A missing manifest entry means that name never triggers lazy activation;\n\
         a stale one is dead weight; a name in the wrong clause registers a stub the\n\
         lookup of its own kind never returns, so the plugin never activates for it.\n\
         Keep manifest and definitions in sync.\n\
         Violations:\n{}\n",
        violations.join("\n")
    );
}

#[test]
fn declare_forms_splits_a_manifest_and_reads_each_entry() {
    let src = "(declare-plugin! \"p\" #:languages '(\"*\"))\n\
               (declare-plugin! \"p\" #:entry \"x.scm\" #:typed-commands '(\"c\"))";
    let forms = declare_forms(src);
    assert_eq!(forms.len(), 2);
    assert_eq!(form_entry(&forms[0]), "plugin.scm");
    assert_eq!(form_entry(&forms[1]), "x.scm");
    assert_eq!(
        manifest_clause_names(&forms[1], "#:typed-commands"),
        vec!["c"]
    );
    assert!(manifest_clause_names(&forms[0], "#:typed-commands").is_empty());
}

#[test]
fn included_names_reads_every_include() {
    let src = "(include \"a.scm\")\n(include \"b.scm\")\n(define x 1)";
    assert_eq!(included_names(src), vec!["a.scm", "b.scm"]);
}

#[test]
fn other_entries_defining_finds_a_name_shared_through_another_closure() {
    let defs = |names: &[&str]| -> std::collections::BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    };
    let entries = vec![
        ("plugin.scm".to_string(), defs(&["a", "c"])),
        ("x.scm".to_string(), defs(&["c", "d"])),
    ];
    assert_eq!(
        other_entries_defining(&entries, "x.scm", "c"),
        vec!["plugin.scm"]
    );
    assert!(other_entries_defining(&entries, "x.scm", "d").is_empty());
    assert!(other_entries_defining(&entries, "plugin.scm", "a").is_empty());
}

/// The drift between a manifest and the one source file of its plugin.
fn drift_of(manifest: &str, source: &str) -> Vec<Drift> {
    plugin_drift(&declare_forms(manifest), &[source.to_string()])
}

/// The [`Drift::Aliases`] of `name`.
fn aliases_drift(name: &str, listed: &[&str], defined: &[&str]) -> Drift {
    let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    Drift::Aliases {
        name: name.to_string(),
        listed: set(listed),
        defined: set(defined),
    }
}

#[test]
fn an_alias_on_one_side_only_is_drift() {
    let plain = "(declare-plugin! \"p\" #:typed-commands '(\"run\" \"walk\"))";
    let paired = "(declare-plugin! \"p\" #:typed-commands '((\"run\" \"r\") \"walk\"))";
    let without = "(define-typed-command! \"run\" \"Run.\" (lambda () 1))\n\
                   (define-typed-command! \"walk\" \"Walk.\" (lambda () 1))";
    let with = "(define-typed-command! \"run\" \"Run.\" (lambda () 1)\n  #:aliases '(\"r\"))\n\
                (define-typed-command! \"walk\" \"Walk.\" (lambda () 1))";

    assert_eq!(
        drift_of(plain, with),
        vec![aliases_drift("run", &[], &["r"])]
    );
    assert_eq!(
        drift_of(paired, without),
        vec![aliases_drift("run", &["r"], &[])]
    );
    assert_eq!(drift_of(paired, with), vec![]);
}

#[test]
fn an_alias_paired_with_another_command_is_drift_on_both() {
    assert_eq!(
        drift_of(
            "(declare-plugin! \"p\" #:typed-commands '((\"run\" \"r\") \"walk\"))",
            "(define-typed-command! \"run\" \"Run.\" (lambda () 1))\n\
             (define-typed-command! \"walk\" \"Walk.\" (lambda () 1) #:aliases '(\"r\"))",
        ),
        vec![
            aliases_drift("run", &["r"], &[]),
            aliases_drift("walk", &[], &["r"]),
        ]
    );
}

#[test]
fn a_formatter_the_manifest_lists_and_no_file_registers_is_undefined() {
    assert_eq!(
        drift_of(
            "(declare-plugin! \"p\" #:text-formatters '(\"markdown\"))",
            "(define x 1)",
        ),
        vec![Drift::Undefined {
            name: "markdown".to_string(),
            kind: &TEXT_FORMATTERS,
        }]
    );
}

#[test]
fn a_formatter_a_file_registers_and_the_manifest_leaves_out_is_unlisted() {
    assert_eq!(
        drift_of(
            "(declare-plugin! \"p\" #:languages '(\"markdown\"))",
            "(register-text-formatter! \"markdown\"\n  (lambda (text parsed) (hash)))",
        ),
        vec![Drift::Unlisted {
            name: "markdown".to_string(),
            kind: &TEXT_FORMATTERS,
        }]
    );
}

#[test]
fn a_function_listed_under_commands_is_in_the_wrong_clause() {
    assert_eq!(
        drift_of(
            "(declare-plugin! \"p\" #:commands '(\"p/helper\"))",
            "(define-function! \"p/helper\" \"Help.\" (lambda () 1))",
        ),
        vec![Drift::WrongClause {
            name: "p/helper".to_string(),
            listed: &COMMANDS,
            defined: &FUNCTIONS,
        }]
    );
}

#[test]
fn a_name_one_kind_lists_and_defines_hides_no_other_kinds_drift() {
    assert_eq!(
        drift_of(
            "(declare-plugin! \"p\" #:typed-commands '(\"markdown\"))",
            "(define-typed-command! \"markdown\" \"Preview.\" (lambda () 1))\n\
             (register-text-formatter! \"markdown\" (lambda (text parsed) (hash)))",
        ),
        vec![Drift::Unlisted {
            name: "markdown".to_string(),
            kind: &TEXT_FORMATTERS,
        }]
    );
}

#[test]
fn a_manifest_that_lists_what_its_files_define_has_no_drift() {
    assert_eq!(
        drift_of(
            "(declare-plugin! \"p\" #:commands '(\"p/run\") #:typed-commands '(\"run\")\n\
             #:functions '(\"p/helper\") #:text-formatters '(\"markdown\"))",
            "(define-command! \"p/run\" \"Run.\" (lambda (pane) 1))\n\
             (define-typed-command! \"run\" \"Run.\" (lambda (pane) 1))\n\
             (define-function! \"p/helper\" \"Help.\" (lambda () 1))\n\
             (register-text-formatter! \"markdown\" (lambda (text parsed) (hash)))",
        ),
        vec![]
    );
}
