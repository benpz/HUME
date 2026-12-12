mod align;
mod case;
mod comment;
mod corpus;
mod delete;
mod electric;
mod increment;
mod indent;
mod insert;
mod join;
mod paste;
mod pipe;
mod reflow;
mod replace;
mod sort;

use super::*;
use hume_core::CommentTokens;
use hume_editing::{selection::SelectionSet, text::BufferText};

/// The comments a test planner sees at every comment site.
#[derive(Clone, Copy)]
enum Comments<'t> {
    None,
    /// A language's line comment tokens.
    Line(CommentTokens<'t>),
    /// Inside a block comment, in a language without line comment tokens.
    InBlock,
}

impl Comments<'_> {
    /// The marker at each of `sites` when every line sees `self`.
    fn resolve(self, sites: CommentSites, text: &BufferText) -> SiteComments {
        let (tokens, in_comment) = match self {
            Self::None => (None, false),
            Self::Line(tokens) => (Some(tokens), false),
            Self::InBlock => (None, true),
        };
        sites.resolve(text, |_| tokens, |_| in_comment)
    }
}

impl test_fixtures::testing::IntoTestResult for Removal {
    fn into_test_result(self) -> (BufferText, SelectionSet) {
        self.edited.into_test_result()
    }
}
