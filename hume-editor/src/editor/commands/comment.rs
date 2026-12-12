//! `toggle-comment`, and the comment tokens of the language at a position,
//! the innermost syntax layer that has any: each toggle unit takes those at
//! its text, and a line break, join or reflow those at a line's text.

use hume_core::{BufferId, CommentTokens, Count};
use hume_engine::pipeline::EngineView;
use hume_engine::theme::{ScopeRegistry, fallback_chain};
use hume_ops::MotionMode;
use hume_ops::edit::{
    CommentPlanError, CommentSites, MultiLineComments, SiteComments, apply_comment_plan,
    plan_comment_toggle,
};
use hume_rope::cluster::{ClusterRange, ClusterStart};
use hume_rope::line::ContentLine;
use hume_rope::lines::char_to_line_byte;
use hume_treesitter::highlight::layer_highlights_for_line;
use hume_treesitter::registry::LanguageRegistry;

use super::{CommandPane, apply_pane_edit, ensure_writable, pane_view};
use crate::editor::EditorState;
use crate::editor::buffer::Buffer;
use crate::editor::error::CommandError;
use crate::editor::syntax::{SyntaxUse, ensure_syntax_current};

/// Comment or uncomment the lines of each selection (`G G`).
pub(in crate::editor) fn cmd_toggle_comment(
    state: &mut EditorState,
    view: &mut EngineView,
    t: CommandPane,
    _count: Count,
    _mode: MotionMode,
) -> Result<(), CommandError> {
    ensure_writable(state, view, t)?;
    let bid = t.bid(view);
    ensure_syntax_current(state, &mut view.registry, bid, SyntaxUse::InjectedLanguages);
    let buf = state.buffers.get(bid);
    let multi_line = if buf.overrides.comment_prefer_line(&state.settings) {
        MultiLineComments::Line
    } else {
        MultiLineComments::Block
    };
    let tab_width = buf.overrides.indent_width(&state.settings);
    let plan = plan_comment_toggle(pane_view(state, view, t), multi_line, tab_width, |span| {
        comment_tokens_at(buf, &state.config.languages, span)
            .ok_or_else(|| no_comment_tokens(buf, &state.config.languages))
    })
    .map_err(|e| match e {
        CommentPlanError::Tokens(e) => e,
        CommentPlanError::BlockEndInside(end) => CommandError::transient(format!(
            "Cannot comment: the text already holds the block comment end '{end}'"
        )),
    })?;
    apply_pane_edit(state, view, t, move |edit| apply_comment_plan(edit, plan))
}

fn no_comment_tokens(buf: &Buffer, languages: &LanguageRegistry) -> CommandError {
    match buf.language {
        None => CommandError::transient("No comment tokens: buffer has no language"),
        Some(id) => CommandError::transient(format!(
            "No comment tokens for language '{}'",
            languages.name_of(id)
        )),
    }
}

/// The comment marker at each of `sites` in `bid`, the one way a line break,
/// join or reflow reads them. The tree is brought current first when a
/// marker at a site can depend on it.
pub(super) fn site_comments(
    state: &mut EditorState,
    scopes: &mut ScopeRegistry,
    bid: BufferId,
    sites: CommentSites,
) -> SiteComments {
    ensure_syntax_current(state, scopes, bid, SyntaxUse::LineComments(&sites));
    let buf = state.buffers.get(bid);
    sites.resolve(
        buf.text(),
        |at| comment_tokens_at_cluster(buf, &state.config.languages, at),
        |at| in_comment_at(buf, scopes, at),
    )
}

/// Whether the highlight scope at `at` is a comment in the current tree,
/// `false` without one. Grammars name their comment nodes their own way,
/// but their highlight queries agree on the `comment` scope.
fn in_comment_at(buf: &Buffer, scopes: &ScopeRegistry, at: ClusterStart) -> bool {
    let Some(layers) = buf.current_layers() else {
        return false;
    };
    let rope = buf.text().rope();
    let (line, byte) = char_to_line_byte(rope, at.offset());
    // A cluster start is never on the phantom trailing line.
    let line = ContentLine::new(line.index());
    let mut spans = Vec::new();
    layer_highlights_for_line(
        layers,
        line,
        rope,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut spans,
    );
    spans
        .iter()
        .find(|(range, _)| range.contains(byte))
        .is_some_and(|&(_, scope)| {
            fallback_chain(scopes.name_of(scope)).any(|name| name == "comment")
        })
}

/// The comment tokens of the language at `at`, as [`comment_tokens_at`]
/// resolves it for that one cluster.
fn comment_tokens_at_cluster<'a>(
    buf: &Buffer,
    languages: &'a LanguageRegistry,
    at: ClusterStart,
) -> Option<CommentTokens<'a>> {
    comment_tokens_at(
        buf,
        languages,
        ClusterRange::of(buf.text().full_slice(), at),
    )
}

/// The tokens of the innermost layer holding `span` whose language has
/// any. Without a parse of the current text, the buffer's own language.
fn comment_tokens_at<'a>(
    buf: &Buffer,
    languages: &'a LanguageRegistry,
    span: ClusterRange,
) -> Option<CommentTokens<'a>> {
    let text = buf.text();
    let layered = buf.current_layers().and_then(|layers| {
        let chars = span.chars();
        let bytes = text.char_to_byte(chars.start)..text.char_to_byte(chars.end);
        layers
            .languages_containing(bytes)
            .into_iter()
            .find_map(|id| languages.comment_tokens_of(id))
    });
    layered.or_else(|| languages.comment_tokens_of(buf.language?))
}
