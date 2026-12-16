use hume_editing::selection::SelectionView;
use hume_rope::cluster::ClusterStart;
use hume_rope::offset::{CharOffset, ExclusiveRange};

use crate::pair::matching_bracket;
use crate::tag::{ParsedElements, matching_parsed_tag, matching_tag};

/// `%`-style jump: a bracket anywhere in `sel` goes to its partner; a cursor
/// inside a tag's markup goes to the partner tag's `<`; anything else finds
/// nothing. Tags pair by `elements` where a parser defines them for the
/// text, and by the lexical scan otherwise, so a tag-shaped run the parser
/// reads as something else (script text, a string) pairs with nothing.
/// Tags resolve from the head only, because a tag lookup is unbounded per
/// position. `elements` is asked nothing when a bracket resolves.
pub(super) fn goto_matching_pair(
    sel: SelectionView<'_>,
    elements: &dyn ParsedElements,
) -> Option<ClusterStart> {
    let whole = ExclusiveRange::new(CharOffset::default(), sel.text().end());
    matching_bracket(sel, whole).or_else(|| {
        if elements.defined() {
            matching_parsed_tag(sel.text(), sel.head(), elements)
        } else {
            matching_tag(sel.text(), sel.head())
        }
    })
}
