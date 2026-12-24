//! Tree-sitter structural text objects (`m i f`, `m a c`, …) and navigation
//! (`goto-next-<kind>`, `goto-prev-<kind>`): the `SelectionBody::Structural`
//! interpreter, the `ObjectSpans` collection a `StructuralBody` probes, and
//! the lexical scans a kind falls back to without one. Also the element
//! spans `goto-matching-pair` pairs tags by (`SelectionBody::Elements`),
//! the ones `goto-next-tag` reads.
//!
//! Tree *freshness* before a query is `syntax::ensure_syntax_current`, next to
//! the per-frame reparse path it mirrors rather than here.

use std::cell::OnceCell;
use std::sync::Arc;

use hume_editing::state::EditState;
use hume_editing::text::BufferText;
use hume_engine::pipeline::EngineView;
use hume_ops::MotionMode;
use hume_ops::motion::{ParsedElements, adjacent_tag, seek_object_motion};
use hume_ops::text_object::{
    around_argument, around_from_inner, around_tag, inner_argument, inner_tag,
    seek_text_object_by_mode,
};
use hume_rope::cluster::{ClusterRange, ClusterStart};
use hume_treesitter::textobjects::{Direction, ObjectKind, ObjectSpan, ObjectSpans, SpanSelector};

use super::super::EditorState;
use super::super::buffer::Buffer;
use super::super::error::CommandError;
use super::super::registry::StructuralBody;
use super::super::syntax::{SyntaxUse, ensure_syntax_current};
use super::target::CommandPane;
use super::{seek_buffer_motion, seek_pane_motion};

/// The spans this body probes.
///
/// `Argument` resolves to `parameter.inside`, not `.around`, which Helix
/// hulls with the trailing comma `m i a`/`m a a` reject, and the
/// same span the lexical `inner_argument` fallback produces.
fn selector_for(body: StructuralBody) -> SpanSelector {
    match body {
        StructuralBody::Select { kind, span } => SpanSelector::Exact(kind, span),
        StructuralBody::Goto { kind, .. } => SpanSelector::Navigation(kind),
        StructuralBody::Argument { .. } => {
            SpanSelector::Exact(ObjectKind::Parameter, ObjectSpan::Inside)
        }
        StructuralBody::Value { around: false } => SpanSelector::Content(ObjectKind::Entry),
        StructuralBody::Value { around: true } => {
            SpanSelector::Exact(ObjectKind::Entry, ObjectSpan::Around)
        }
    }
}

type FindObject = fn(&BufferText, ClusterStart) -> Option<ClusterRange>;

/// A kind's lexical form, defined once for both of its uses: `Select` falls
/// back to `inner`/`around` where no captured object encloses the cursor,
/// and `Goto` walks `adjacent` in a buffer whose grammar does not define the
/// kind at all. Navigation never mixes the two per step, or a forward and a
/// backward walk would visit different objects.
#[derive(Clone, Copy)]
struct LexicalObject {
    inner: FindObject,
    around: FindObject,
    adjacent: fn(&BufferText, ClusterStart, bool) -> Option<ClusterRange>,
}

/// `None` for a kind found only through a grammar. `Parameter` is one of
/// those here: its lexical scan belongs to `Argument`'s own rule, whose
/// "around" is derived from the inside span.
fn lexical_object(kind: ObjectKind) -> Option<LexicalObject> {
    match kind {
        ObjectKind::XmlElement => Some(LexicalObject {
            inner: inner_tag,
            around: around_tag,
            adjacent: adjacent_tag,
        }),
        ObjectKind::Function
        | ObjectKind::Class
        | ObjectKind::Parameter
        | ObjectKind::Comment
        | ObjectKind::Test
        | ObjectKind::Entry => None,
    }
}

/// The `ObjectSpans` `selector` names. Shared borrows only: a caller still
/// holds `&state.buffers` when it calls this, and the memo behind
/// `for_selector` is why that stays true.
///
/// An empty set (via `Arc<ObjectSpans>::default`) when the buffer has no
/// syntax, no layers yet, or layers of an older text (a buffer over the size
/// cap is never reparsed on demand): `enclosing`/`adjacent` then answer
/// "nothing here" through the same code path every other probe uses, with
/// no early return. A body with a lexical scan falls back to it; any other
/// finds nothing.
fn object_spans(buf: &Buffer, selector: SpanSelector) -> Arc<ObjectSpans> {
    let Some(layers) = buf.current_layers() else {
        return Arc::default();
    };
    ObjectSpans::for_selector(layers, buf.text(), selector)
}

/// Run `body` on `t`'s selections against the spans it probes.
pub(super) fn seek_structural(
    state: &mut EditorState,
    view: &mut EngineView,
    t: CommandPane,
    body: StructuralBody,
    count: usize,
    mode: MotionMode,
) -> Result<(), CommandError> {
    let buf = t.bid(view);
    let selector = selector_for(body);
    // Bring the tree up to date before collecting spans from it: `settle`'s
    // async reparse tick only posts a request, and the worker may still be
    // parsing it when this runs (most reliably during macro replay, which
    // dispatches the next key faster than tree-sitter finishes), so a stale
    // tree would yield wrong spans (or a panic on an out-of-range byte
    // offset).
    ensure_syntax_current(
        state,
        &mut view.registry,
        buf,
        SyntaxUse::TextObjects(selector),
    );
    // Collected before `seek_pane_motion`'s call below, which needs
    // `&state.buffers` and `&mut state.panes.entries` at once. `ObjectSpans`
    // is owned so its tree borrow ends here, before that call.
    let spans = object_spans(state.buffers.get(buf), selector);
    seek_pane_motion(state, view, t, |st| body.apply(st, count, mode, &spans)).map_err(|no_match| {
        body.unfindable_in(state.buffers.get(buf), &spans)
            .unwrap_or(no_match)
    })
}

/// The spans `#` pairs tags by: the tag elements `goto-next-tag` navigates.
const TAG_ELEMENTS: SpanSelector = SpanSelector::Navigation(ObjectKind::XmlElement);

/// A buffer's tag elements, collected the first time a selection asks: a
/// whole-tree walk after each edit, which a `#` that pairs only brackets
/// never pays. The reparse before it is paid by every `#` in a buffer whose
/// grammar defines elements, brackets included, since it runs before any
/// selection is tried.
struct LazyElements<'a> {
    buffer: &'a Buffer,
    spans: OnceCell<Arc<ObjectSpans>>,
}

impl LazyElements<'_> {
    fn spans(&self) -> &ObjectSpans {
        self.spans
            .get_or_init(|| object_spans(self.buffer, TAG_ELEMENTS))
    }
}

impl ParsedElements for LazyElements<'_> {
    fn defined(&self) -> bool {
        self.spans().grammar_defines()
    }

    fn enclosing(&self, pos: ClusterStart) -> Option<ClusterRange> {
        self.spans().enclosing(pos)
    }
}

/// Seek `t`'s selections with `f`, handing it the tag elements of the
/// buffer's current tree: none defined without a tree (no grammar, a buffer
/// over the size cap) or where no grammar defines the element object, and
/// no reparse where none does.
pub(super) fn seek_elements(
    state: &mut EditorState,
    view: &mut EngineView,
    t: CommandPane,
    f: impl FnOnce(EditState, &dyn ParsedElements) -> Option<EditState>,
) -> Result<(), CommandError> {
    let buf = t.bid(view);
    ensure_syntax_current(
        state,
        &mut view.registry,
        buf,
        SyntaxUse::TextObjects(TAG_ELEMENTS),
    );
    seek_buffer_motion(state, view, t, |buffer, st| {
        f(
            st,
            &LazyElements {
                buffer,
                spans: OnceCell::new(),
            },
        )
    })
}

impl StructuralBody {
    /// Why this body finds nothing anywhere in `buf`, whose `spans` it probed:
    /// its kind has no lexical scan, and `buf` has no syntax tree of its
    /// current text or no layer's grammar defines the kind. `None` where a
    /// search of the buffer can succeed.
    fn unfindable_in(self, buf: &Buffer, spans: &ObjectSpans) -> Option<CommandError> {
        let kind = match self {
            StructuralBody::Select { kind, .. } | StructuralBody::Goto { kind, .. } => kind,
            StructuralBody::Value { .. } => ObjectKind::Entry,
            StructuralBody::Argument { .. } => return None,
        };
        if spans.grammar_defines() || lexical_object(kind).is_some() {
            return None;
        }
        Some(CommandError::transient(if buf.current_layers().is_some() {
            "this buffer's grammar defines no such object"
        } else {
            "no syntax tree for this buffer"
        }))
    }

    /// Interpret this body against `spans`: the one place `Select`, `Goto`,
    /// and `Argument` become an actual selection transform, in place of a
    /// near-identical thin command function per structural command name.
    ///
    /// The `Argument` fallback to the lexical scan is per-probe, not per
    /// buffer: a comma list the query doesn't cover (a top-level array
    /// literal), a region under a syntax error, and a scratch buffer with no
    /// grammar all use the lexical scan. Where a
    /// tree span exists it wins outright: `m i a` on `2` in `foo([1, 2,
    /// 3])` selects the whole array (the call's argument), not the lexical
    /// scan's `2`; array/tuple/struct members are `entry`-kind objects,
    /// exposed as the `value` text object (`m i v`).
    pub(in crate::editor) fn apply(
        self,
        state: EditState,
        count: usize,
        mode: MotionMode,
        spans: &ObjectSpans,
    ) -> Option<EditState> {
        let enclosing = |_: &BufferText, p: ClusterStart| spans.enclosing(p);
        match self {
            StructuralBody::Select { kind, span } => {
                let lexical = lexical_object(kind).and_then(|l| match span {
                    ObjectSpan::Inside => Some(l.inner),
                    ObjectSpan::Around => Some(l.around),
                    ObjectSpan::Movement => None,
                });
                seek_text_object_by_mode(state, mode, |t, p| {
                    enclosing(t, p).or_else(|| lexical.and_then(|find| find(t, p)))
                })
            }
            StructuralBody::Goto { kind, dir } => {
                let backward = dir == Direction::Backward;
                let lexical = lexical_object(kind).filter(|_| !spans.grammar_defines());
                seek_object_motion(state, mode, count, backward, |t, p| match lexical {
                    Some(l) => (l.adjacent)(t, p, backward),
                    None => spans.adjacent(p, dir),
                })
            }
            StructuralBody::Argument { around: false } => {
                seek_text_object_by_mode(state, mode, |t, p| {
                    enclosing(t, p).or_else(|| inner_argument(t, p))
                })
            }
            StructuralBody::Argument { around: true } => {
                seek_text_object_by_mode(state, mode, |t, p| {
                    enclosing(t, p)
                        .map(|s| around_from_inner(t, s))
                        .or_else(|| around_argument(t, p))
                })
            }
            StructuralBody::Value { around: false } => {
                seek_text_object_by_mode(state, mode, enclosing)
            }
            StructuralBody::Value { around: true } => {
                seek_text_object_by_mode(state, mode, |t, p| {
                    enclosing(t, p).map(|s| around_from_inner(t, s))
                })
            }
        }
    }
}
