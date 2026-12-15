//! Inner/around quote text objects, for any quote char (`"`, `'`, `` ` ``).

use hume_editing::state::EditState;

use super::seek_text_object_by_mode;
use crate::MotionMode;
use crate::pair::{ParsedStrings, QuotePairs};

/// Select the text between the `quote` pair around each selection: the
/// quotes of a string literal `strings` finds, however many open and close
/// it, or else two of `quote` on the line, paired in order.
pub fn inner_quote(
    state: EditState,
    mode: MotionMode,
    quote: char,
    strings: &ParsedStrings<'_>,
) -> Option<EditState> {
    let pairs = QuotePairs::new(quote, strings);
    seek_text_object_by_mode(state, mode, |t, pos| pairs.enclosing(t, pos)?.inner(t))
}

/// [`inner_quote`] with the quotes included.
pub fn around_quote(
    state: EditState,
    mode: MotionMode,
    quote: char,
    strings: &ParsedStrings<'_>,
) -> Option<EditState> {
    let pairs = QuotePairs::new(quote, strings);
    seek_text_object_by_mode(state, mode, |t, pos| {
        pairs.enclosing(t, pos).map(|pair| pair.around())
    })
}
