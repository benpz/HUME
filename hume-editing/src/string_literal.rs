//! A string literal a parser finds in a text, by its quotes: worked out once
//! from what the parse knows of it, and handed to the commands that pair
//! quotes.

use hume_rope::offset::{CharOffset, ExclusiveRange};

use crate::text::BufferText;

/// A string literal's delimiters: the chars of the run of one quote char
/// that opens it and of the run that closes it, any prefix or suffix (`r`,
/// `b`, Rust's `#`) left out. Valid for the text it was resolved against.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StringLiteral {
    quote: char,
    open: ExclusiveRange<CharOffset>,
    close: ExclusiveRange<CharOffset>,
}

impl StringLiteral {
    /// The literal a parse finds at the chars `span` of `text`, with the
    /// chars between its delimiters when the parse marks them as `content`.
    /// Its quotes are the run of the char before the content that ends
    /// there and the run of that char that starts where the content ends.
    /// Where the parse marks no content, it lies past any prefix and suffix,
    /// inside three quotes when each end holds a run of three or more and
    /// they leave room for both, else inside one. `None` when `span` is no
    /// quoted string.
    ///
    /// # Panics
    /// Panics when `content` reaches outside `span` or runs backward.
    pub fn resolve(
        text: &BufferText,
        span: ExclusiveRange<CharOffset>,
        content: Option<ExclusiveRange<CharOffset>>,
    ) -> Option<Self> {
        if let Some(content) = content {
            assert!(
                span.start <= content.start
                    && content.start <= content.end
                    && content.end <= span.end,
                "a string's content {content:?} lies within its span {span:?}"
            );
        }
        let content = content.or_else(|| unmarked_content(text, span))?;
        let (_, quote) = text
            .chars_at(content.start)
            .prev()
            .filter(|&(i, _)| span.start <= i)?;
        let open = quote_run_start(text, content.start, span.start, quote);
        let close = quote_run_end(text, content.end, span.end, quote);
        (content.end < close).then(|| Self {
            quote,
            open: ExclusiveRange::new(open, content.start),
            close: ExclusiveRange::new(content.end, close),
        })
    }

    /// The char each of its quotes is.
    pub fn quote(self) -> char {
        self.quote
    }

    /// The opening quotes.
    pub fn open(self) -> ExclusiveRange<CharOffset> {
        self.open
    }

    /// The closing quotes.
    pub fn close(self) -> ExclusiveRange<CharOffset> {
        self.close
    }

    /// The quotes and what they hold.
    pub fn around(self) -> ExclusiveRange<CharOffset> {
        ExclusiveRange::new(self.open.start, self.close.end)
    }
}

/// Whether a string literal's prefix or suffix can hold `ch` beside its
/// quotes: `r`, `b`, `f` or `u8` before them, Rust's `#`, C#'s `@` and `$`.
fn is_string_affix(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '#' | '@' | '$' | '_')
}

/// Where the run of `quote` ending at `end` starts, reading back no further
/// than `floor`.
fn quote_run_start(
    text: &BufferText,
    end: CharOffset,
    floor: CharOffset,
    quote: char,
) -> CharOffset {
    let mut cursor = text.chars_at(end);
    let mut start = end;
    while let Some((i, ch)) = cursor.prev() {
        if i < floor || ch != quote {
            break;
        }
        start = i;
    }
    start
}

/// Where the run of `quote` starting at `start` ends, reading no further
/// than `ceiling`.
fn quote_run_end(
    text: &BufferText,
    start: CharOffset,
    ceiling: CharOffset,
    quote: char,
) -> CharOffset {
    text.chars_at(start)
        .find(|&(i, ch)| ceiling <= i || ch != quote)
        .map_or(ceiling, |(i, _)| i)
}

/// The content of the string `span` whose parse marks none, quoted by its
/// first char past any prefix. `None` when the span holds no such quote at
/// each end.
fn unmarked_content(
    text: &BufferText,
    span: ExclusiveRange<CharOffset>,
) -> Option<ExclusiveRange<CharOffset>> {
    let (first, quote) = text
        .chars_at(span.start)
        .take(span.end.chars_since(span.start))
        .find(|&(_, ch)| !is_string_affix(ch))?;
    let mut back = text.chars_at(span.end);
    let last_end = std::iter::from_fn(|| back.prev())
        .take_while(|&(i, _)| first <= i)
        .find(|&(_, ch)| !is_string_affix(ch))
        .map(|(i, _)| i.shift(1))?;
    let lead = quote_run_end(text, first, last_end, quote).chars_since(first);
    let trail = last_end.chars_since(quote_run_start(text, last_end, first, quote));
    let width = last_end.chars_since(first);
    let n = if lead >= 3 && trail >= 3 && width >= 6 {
        3
    } else {
        1
    };
    (trail >= 1 && width >= 2).then(|| ExclusiveRange::new(first.shift(n), last_end.shift(-n)))
}

#[cfg(test)]
mod tests;
