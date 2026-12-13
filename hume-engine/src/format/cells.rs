//! Per-grapheme cell content.

use hume_rope::width::Cluster;

use crate::pane::{WhitespaceConfig, WhitespaceRender};
use crate::types::CellContent;

use super::virtual_cells::push_arena_text;

/// What the cell of one real grapheme cluster displays, with the text it
/// draws pushed onto `texts`, or for the cluster's own text read at
/// `loaded` when the line's text is already there. `class` is the cluster's
/// `hume_rope::width::classify`, which also gives its width, so this and
/// every other column computation in the workspace (editing ops, Scheme
/// decorations, UI chrome) agree on where a given cluster lands, and the
/// tab-before-placeholder ordering (a tab is also a control character) is
/// decided once instead of re-tested here.
pub(super) fn cell_content(
    grapheme_str: &str,
    class: &Cluster,
    whitespace: &WhitespaceConfig,
    is_trailing: bool,
    loaded: Option<u32>,
    texts: &mut String,
) -> CellContent {
    match class {
        Cluster::Tab { .. } => {
            if should_render_whitespace(whitespace.tab, is_trailing) {
                let (start, len) = push_arena_text(texts, whitespace.tab_char);
                CellContent::Whitespace { start, len }
            } else {
                // Tabs render as spaces when the indicator is off.
                CellContent::TabFill
            }
        }

        // A cluster the terminal must not be shown as itself: a control
        // character it would act on, or an invisible one it would
        // collapse. Renders as its codepoint, `<200b>`, the way Vim and
        // Emacs show them, never as a blank, which would leave a bidi
        // override looking exactly like a space. Not gated by any
        // `whitespace-*` setting: these are unrenderable rather than
        // merely invisible, and a reader who cannot see them cannot
        // review what they do. Same substitution `push_virtual_cells` and
        // `render::write_text_run` make, so the whole frame answers this
        // the same way.
        Cluster::Placeholder(p) => {
            let (start, len) = push_arena_text(texts, p.as_str());
            CellContent::Placeholder { start, len }
        }

        Cluster::Plain { .. } => {
            // A one-char blank cluster (`hume_core::is_space_char`; a tab is
            // `Cluster::Tab`) is gated by the `space` render mode, and every
            // blank but a space gets the nbsp glyph so a stray one stands out
            // from an ordinary space. A blank carrying a combining mark draws
            // as itself, so the mark stays visible.
            let mut chars = grapheme_str.chars();
            let blank = matches!(
                (chars.next(), chars.next()),
                (Some(ch), None) if hume_core::is_space_char(ch)
            );
            if blank && should_render_whitespace(whitespace.space, is_trailing) {
                let glyph = if grapheme_str == " " {
                    whitespace.space_char
                } else {
                    whitespace.nbsp_char
                };
                let (start, len) = push_arena_text(texts, glyph);
                CellContent::Whitespace { start, len }
            } else {
                // Regular grapheme (or a space-family one with the
                // indicator off).
                let fits = &grapheme_str[..grapheme_str.floor_char_boundary(usize::from(u16::MAX))];
                let (start, len) = match loaded {
                    Some(start) => (start, fits.len() as u16),
                    None => push_arena_text(texts, fits),
                };
                CellContent::Grapheme { start, len }
            }
        }
    }
}

/// Returns `true` if a whitespace indicator should be rendered for this cell.
///
/// `is_trailing`: this grapheme's byte offset is at/after the start of the
/// line's trailing whitespace run (see `trailing_ws_start` in `format_buffer_line`).
fn should_render_whitespace(render: WhitespaceRender, is_trailing: bool) -> bool {
    match render {
        WhitespaceRender::None => false,
        WhitespaceRender::All => true,
        WhitespaceRender::Trailing => is_trailing,
    }
}
