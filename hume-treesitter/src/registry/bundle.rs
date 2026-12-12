//! A language's loaded grammar with its compiled queries.

use super::*;

/// Tree-sitter grammar + precompiled highlight query, shared across all buffers
/// of a given language.
pub struct GrammarBundle {
    pub grammar: LoadedGrammar,
    /// Shared highlighter wrapping the compiled highlight query: one per
    /// language, not one per buffer (capture names are interned once, when
    /// the grammar loads).
    pub highlighter: Arc<TreeSitterHighlighter>,
    /// Compiled `injections.scm`, if the grammar has one. `None` means this
    /// language never injects embedded languages.
    pub injections: Option<InjectionsQuery>,
    /// Compiled `textobjects.scm`, if the grammar has one. `None` means this
    /// language ships no structural text objects or navigation.
    pub textobjects: Option<Arc<TextObjectsQuery>>,
    /// Compiled `indents.scm`, if the grammar has one. `None` means new
    /// lines in this language are never indented from its syntax tree.
    pub indents: Option<IndentQuery>,
    /// The scopes scope header rows come from: compiled `context.scm`, or
    /// without one the function and class objects of `textobjects`. `None`
    /// means this language names no scopes by query.
    pub context: Option<Arc<ContextQuery>>,
    /// The regions a pane can fold: compiled `folds.scm`, or without one
    /// the scopes of `context`. `None` means this language folds nothing.
    pub folds: Option<FoldQuery>,
    /// Compiled `locals.scm`, if the grammar has one. `None` means no node
    /// of this language is local, and no reference takes a definition's
    /// highlight.
    pub locals: Option<LocalsQuery>,
    /// Unique per bundle, issued by `next_config_gen`. Grammar-swap
    /// / staleness checks compare this instead of `Arc::ptr_eq`, a plain
    /// integer identity that survives across the worker-thread boundary.
    pub config_gen: u32,
    /// The language this grammar was loaded for.
    pub language: LanguageId,
    /// Capture queries compiled against this grammar, by source text. A
    /// re-registered grammar is a new bundle, so an entry never outlives the
    /// grammar it was compiled for. `Mutex` because a bundle is shared with
    /// the parse worker thread.
    capture_queries: Mutex<FxHashMap<Box<str>, Arc<CaptureQuery>>>,
}

impl GrammarBundle {
    /// The query `source` compiles to against this grammar: the cached one,
    /// or a fresh compile, cached when it succeeds.
    pub fn capture_query(
        &self,
        source: &str,
    ) -> Result<Arc<CaptureQuery>, tree_sitter::QueryError> {
        let mut cache = self
            .capture_queries
            .lock()
            .expect("capture query cache lock poisoned");
        if let Some(query) = cache.get(source) {
            return Ok(Arc::clone(query));
        }
        let query = Arc::new(CaptureQuery::new(self, source)?);
        cache.insert(source.into(), Arc::clone(&query));
        Ok(query)
    }
}

/// A fresh `GrammarBundle::config_gen`. Process-wide, so bundles of two
/// registries never share one: a config reload replaces the registry while
/// the parse worker may still hold a request built against the outgoing one.
fn next_config_gen() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A language's grammar as an injection resolves it.
pub(crate) enum SnapshotGrammar {
    Loaded(Arc<GrammarBundle>),
    /// Registered but not loaded: only the main thread can load it, so a
    /// parse reports the id for it to load.
    Unloaded(LanguageId),
}

/// Every language whose grammar is loaded or yet to load, by name, as of one
/// registry state. Handed to the parse worker, which resolves an injected
/// language name (a dynamically discovered info string) against it without
/// touching main-thread state. A grammar whose load failed is absent.
#[derive(Default)]
pub struct GrammarSnapshot {
    /// Process-wide and increasing: a later registry state, even of another
    /// registry, has a higher one. The empty default has 0, below all of them.
    generation: u64,
    grammars: FxHashMap<Arc<str>, SnapshotGrammar>,
}

impl GrammarSnapshot {
    pub(super) fn new(grammars: FxHashMap<Arc<str>, SnapshotGrammar>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            grammars,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn get(&self, name: &str) -> Option<&SnapshotGrammar> {
        self.grammars.get(name)
    }

    /// This snapshot plus `name` as registered but not loaded.
    #[cfg(any(test, feature = "test-util"))]
    pub fn with_unloaded(self, name: &str, id: LanguageId) -> Self {
        let mut grammars = self.grammars;
        grammars.insert(Arc::from(name), SnapshotGrammar::Unloaded(id));
        Self::new(grammars)
    }
}

/// A snapshot of loaded grammars, for tests that build bundles by hand.
#[cfg(any(test, feature = "test-util"))]
impl FromIterator<(String, Arc<GrammarBundle>)> for GrammarSnapshot {
    fn from_iter<I: IntoIterator<Item = (String, Arc<GrammarBundle>)>>(iter: I) -> Self {
        Self::new(
            iter.into_iter()
                .map(|(name, bundle)| (Arc::from(name), SnapshotGrammar::Loaded(bundle)))
                .collect(),
        )
    }
}

/// The grammar ABI versions the linked tree-sitter loads, both included.
pub(super) const GRAMMAR_ABI: std::ops::RangeInclusive<usize> =
    tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION..=tree_sitter::LANGUAGE_VERSION;

/// Refuses grammar `name`'s `abi` unless the linked tree-sitter loads it.
fn require_abi(name: &str, abi: usize) -> Result<(), RegisterError> {
    if GRAMMAR_ABI.contains(&abi) {
        Ok(())
    } else {
        Err(RegisterError::AbiIncompatible {
            name: name.to_owned(),
            abi,
        })
    }
}

/// Opens `source`'s library through `library_wait`, checks its ABI, and
/// reads and compiles its queries, with what the compile left out. An
/// optional query file that cannot be read is left out. `scope_reg` is
/// touched only once everything else succeeded.
pub(super) fn compile_source(
    name: &str,
    source: &GrammarSource,
    library_wait: &OsWait,
    scope_reg: &mut ScopeRegistry,
) -> Result<(LoadedGrammar, CompiledQueries, Vec<Skipped>), RegisterError> {
    let grammar = library_wait
        .waiting(|| LoadedGrammar::open(&source.path, &source.symbol))
        .map_err(RegisterError::GrammarLoad)?;
    require_abi(name, grammar.language().abi_version())?;
    let queries = &source.queries;
    let highlights_src =
        std::fs::read_to_string(queries.highlights()).map_err(RegisterError::HighlightsRead)?;
    let mut optional_src = Vec::new();
    let mut skipped = Vec::new();
    for kind in OptionalQuery::ALL {
        if let Some(path) = queries.get(kind) {
            match std::fs::read_to_string(path) {
                Ok(src) => optional_src.push((kind, src)),
                Err(error) => skipped.push(Skipped::File {
                    kind,
                    reason: FileSkip::Read(error),
                }),
            }
        }
    }
    let optional: Vec<(OptionalQuery, &str)> = optional_src
        .iter()
        .map(|(kind, src)| (*kind, src.as_str()))
        .collect();
    let (compiled, compile_skipped) =
        compile_queries(grammar.language(), &highlights_src, &optional, scope_reg)?;
    skipped.extend(compile_skipped);
    Ok((grammar, compiled, skipped))
}

/// `compiled` stored in `slot`, and `needs`, what its kind needs to name
/// anything, when it is `None`.
fn store<T>(
    slot: &mut Option<T>,
    compiled: Option<T>,
    needs: &'static str,
) -> Option<&'static str> {
    *slot = compiled;
    slot.is_none().then_some(needs)
}

/// What compiling one query file left out, until `take_skips` reports it.
#[derive(Default)]
pub(crate) struct QuerySkips {
    pub(crate) patterns: Vec<QueryError>,
    pub(crate) captures: Vec<(Box<str>, ScopeLimitReached)>,
}

impl QuerySkips {
    /// `scope`'s id in `registry`, or `None` with the refusal kept against
    /// `capture`, the capture name that styles it.
    pub(crate) fn intern(
        &mut self,
        registry: &mut ScopeRegistry,
        capture: &str,
        scope: &str,
    ) -> Option<ScopeId> {
        registry
            .intern_name(scope)
            .map_err(|error| self.captures.push((capture.into(), error)))
            .ok()
    }
}

/// Everything `skips` holds, left out of `file`, as skips in `skipped`.
fn take_skips(skipped: &mut Vec<Skipped>, file: QueryFile, skips: &mut QuerySkips) {
    skipped.extend(
        skips
            .patterns
            .drain(..)
            .map(|error| Skipped::Pattern { file, error }),
    );
    skipped.extend(
        skips
            .captures
            .drain(..)
            .map(|(name, error)| Skipped::Capture { file, name, error }),
    );
}

pub(crate) fn new_bundle(
    language: LanguageId,
    grammar: LoadedGrammar,
    compiled: CompiledQueries,
) -> Arc<GrammarBundle> {
    let CompiledQueries {
        highlighter,
        injections,
        textobjects,
        indents,
        context,
        folds,
        locals,
    } = compiled;
    Arc::new(GrammarBundle {
        grammar,
        highlighter,
        injections,
        textobjects,
        indents,
        context,
        folds,
        locals,
        config_gen: next_config_gen(),
        language,
        capture_queries: Mutex::default(),
    })
}

/// The compiled queries of one grammar, ready to become a `GrammarBundle`.
pub(crate) struct CompiledQueries {
    pub(crate) highlighter: Arc<TreeSitterHighlighter>,
    pub(crate) injections: Option<InjectionsQuery>,
    pub(crate) textobjects: Option<Arc<TextObjectsQuery>>,
    pub(crate) indents: Option<IndentQuery>,
    pub(crate) context: Option<Arc<ContextQuery>>,
    pub(crate) folds: Option<FoldQuery>,
    pub(crate) locals: Option<LocalsQuery>,
}

/// Compiles a grammar's queries, with what the compile left out. This is
/// the one place query sources become compiled queries. Only a
/// `highlights.scm` that does not compile fails the grammar: a pattern using
/// a predicate or directive HUME does not apply is disabled, and an optional
/// file that does not compile or names nothing its kind reads is left out.
/// `highlights.scm` compiles before `scope_reg` is touched, so a failure
/// leaves it unchanged.
pub(crate) fn compile_queries(
    language: &tree_sitter::Language,
    highlights_src: &str,
    optional: &[(OptionalQuery, &str)],
    scope_reg: &mut ScopeRegistry,
) -> Result<(CompiledQueries, Vec<Skipped>), RegisterError> {
    for (i, &(kind, _)) in optional.iter().enumerate() {
        assert!(
            optional[..i].iter().all(|&(earlier, _)| earlier != kind),
            "{} given twice",
            kind.file_name()
        );
    }
    let highlights =
        tree_sitter::Query::new(language, highlights_src).map_err(RegisterError::QueryBuild)?;
    let mut skipped = Vec::new();
    let mut skips = QuerySkips::default();
    let highlighter = Arc::new(TreeSitterHighlighter::new(
        highlights,
        highlights_src,
        scope_reg,
        &mut skips,
    ));
    take_skips(&mut skipped, QueryFile::Highlights, &mut skips);
    let mut injections = None;
    let mut textobjects = None;
    let mut indents = None;
    let mut context = None;
    let mut folds = None;
    let mut locals = None;
    for &(kind, src) in optional {
        let query = match tree_sitter::Query::new(language, src) {
            Ok(query) => query,
            Err(error) => {
                skipped.push(Skipped::File {
                    kind,
                    reason: FileSkip::Build(error),
                });
                continue;
            }
        };
        let names_nothing = match kind {
            OptionalQuery::Injections => store(
                &mut injections,
                InjectionsQuery::new(query, src, &mut skips.patterns),
                InjectionsQuery::NEEDS,
            ),
            OptionalQuery::TextObjects => store(
                &mut textobjects,
                TextObjectsQuery::new(query, src, &mut skips.patterns).map(Arc::new),
                TextObjectsQuery::NEEDS,
            ),
            OptionalQuery::Indents => store(
                &mut indents,
                IndentQuery::new(query, src, language, &mut skips.patterns),
                IndentQuery::NEEDS,
            ),
            OptionalQuery::Context => store(
                &mut context,
                ContextQuery::new(query, src, &mut skips.patterns),
                ContextQuery::NEEDS,
            ),
            OptionalQuery::Folds => store(
                &mut folds,
                FoldQuery::new(query, src, &mut skips.patterns),
                FoldQuery::NEEDS,
            ),
            OptionalQuery::Locals => store(
                &mut locals,
                LocalsQuery::new(query, src, scope_reg, &mut skips),
                LocalsQuery::NEEDS,
            ),
        };
        take_skips(&mut skipped, QueryFile::Optional(kind), &mut skips);
        if let Some(needs) = names_nothing {
            skipped.push(Skipped::File {
                kind,
                reason: FileSkip::NamesNothing(needs),
            });
        }
    }
    let context = context
        .or_else(|| {
            textobjects
                .as_ref()
                .and_then(ContextQuery::from_textobjects)
        })
        .map(Arc::new);
    let folds = folds.or_else(|| context.clone().map(FoldQuery::Scopes));
    let compiled = CompiledQueries {
        highlighter,
        injections,
        textobjects,
        indents,
        context,
        folds,
        locals,
    };
    Ok((compiled, skipped))
}

#[cfg(test)]
mod tests;
