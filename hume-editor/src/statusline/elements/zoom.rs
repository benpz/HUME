use hume_engine::types::ResolvedStyle;
use std::borrow::Cow;

use super::StatuslineElement;
use crate::statusline::HumeStatusline;
use crate::statusline::colors::EditorColors;

pub(in crate::statusline) struct ZoomElement;

impl StatuslineElement for ZoomElement {
    type Data<'a> = bool;

    fn read<'a>(editor: &'a HumeStatusline<'_>) -> Self::Data<'a> {
        editor.zoomed
    }

    fn format<'a>(zoomed: Self::Data<'a>, colors: &EditorColors) -> (Cow<'a, str>, ResolvedStyle) {
        let label = if zoomed { "[zoom]" } else { "" };
        (Cow::Borrowed(label), colors.statusline)
    }
}
