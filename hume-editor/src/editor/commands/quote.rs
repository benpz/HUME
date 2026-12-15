//! Quote pairs (`m i`/`m a` with a quote, `m s` with a non-bracket char):
//! the seek both run through.

use hume_editing::state::EditState;
use hume_engine::pipeline::EngineView;
use hume_ops::pair::ParsedStrings;
use hume_treesitter::highlight::string_literals;

use super::super::EditorState;
use super::super::syntax::{SyntaxUse, ensure_syntax_current};
use super::target::CommandPane;
use super::{CommandError, seek_buffer_motion};

/// Seek `t`'s selections with `f`, handing it the string literals the
/// highlight queries of the buffer's tree capture over the chars it asks
/// for: none without a current tree (no grammar, a buffer over the size
/// cap).
pub(super) fn seek_quote_pair(
    state: &mut EditorState,
    view: &mut EngineView,
    t: CommandPane,
    f: impl FnOnce(EditState, &ParsedStrings<'_>) -> Option<EditState>,
) -> Result<(), CommandError> {
    let buf = t.bid(view);
    ensure_syntax_current(state, &mut view.registry, buf, SyntaxUse::Strings);
    seek_buffer_motion(state, view, t, |buffer, st| {
        let layers = buffer.current_layers();
        let text = buffer.text();
        f(st, &|window| {
            layers.map_or_else(Vec::new, |layers| string_literals(layers, text, window))
        })
    })
}
