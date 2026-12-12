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
use hume_core::{BlockCommentTokens, CommentTokens};
use hume_editing::{selection::SelectionSet, text::BufferText};
use std::sync::LazyLock;

/// The comments a test planner sees at every comment site.
#[derive(Clone, Copy)]
enum Comments<'t> {
    None,
    /// A language's comment tokens.
    Tokens(CommentTokens<'t>),
}

impl Comments<'_> {
    /// The marker at each of `sites` when every line sees `self`.
    fn resolve(self, sites: CommentSites, text: &BufferText) -> SiteComments {
        let tokens = match self {
            Self::None => None,
            Self::Tokens(tokens) => Some(tokens),
        };
        sites.resolve(text, |_| tokens)
    }
}

/// A language whose only comments are `/* */` blocks.
fn c_block_comments() -> Comments<'static> {
    static PAIRS: LazyLock<BlockCommentTokens> =
        LazyLock::new(|| BlockCommentTokens::from_pairs(&[("/*", "*/")]));
    Comments::Tokens(CommentTokens::Block(&PAIRS))
}

/// A language whose only comments are `<!-- -->` blocks.
fn html_comments() -> Comments<'static> {
    static PAIRS: LazyLock<BlockCommentTokens> =
        LazyLock::new(|| BlockCommentTokens::from_pairs(&[("<!--", "-->")]));
    Comments::Tokens(CommentTokens::Block(&PAIRS))
}

impl test_fixtures::testing::IntoTestResult for Removal {
    fn into_test_result(self) -> (BufferText, SelectionSet) {
        self.edited.into_test_result()
    }
}
