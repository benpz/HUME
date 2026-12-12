//! The lexical rules a datum is read by, which the printer also writes by:
//! atoms, character names, string escapes and delimiters.

use super::*;

/// The character `digits`, hexadecimal digits only, names. A value that is a
/// surrogate or past U+10FFFF, including one too large for `u32`, is
/// `NotAScalarValue`.
pub(super) fn scalar_from_hex(digits: &str) -> Result<char, ReadErrorKind> {
    u32::from_str_radix(digits, 16)
        .ok()
        .and_then(char::from_u32)
        .ok_or(ReadErrorKind::NotAScalarValue)
}

/// The character a `#\` token longer than one character names: `x` and hex
/// digits, or one of the standard names.
pub(super) fn named_character(token: &str) -> Result<char, ReadErrorKind> {
    if let Some(digits) = token.strip_prefix(['x', 'X'])
        && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return scalar_from_hex(digits);
    }
    CHARACTER_NAMES
        .iter()
        .find(|&&(name, _)| name == token)
        .map(|&(_, c)| c)
        .ok_or(ReadErrorKind::UnknownCharacterName)
}

/// The number token for `atom`, which starts at `start`, or `None` when
/// `atom` is not number syntax.
pub(super) fn number(atom: &str, start: usize) -> Option<Result<Token, ReadError>> {
    number_text::read(atom, Radix::Decimal).map(|read| number_token(read, start))
}

/// The token for a number read from the atom that starts at `start`.
pub(super) fn number_token(
    read: Result<Value, ReadErrorKind>,
    start: usize,
) -> Result<Token, ReadError> {
    read.map(|value| Token::Datum(DatumStart::Atom(value)))
        .map_err(|kind| kind.at(start))
}

/// What an atom is: the text `atom_token` scans up to the next delimiter.
/// The printer writes a symbol bare only when its name classifies as an
/// `Identifier`.
pub(crate) enum Atom {
    Dot,
    /// Number syntax: the number, or why it names no supported number.
    Number(Result<Value, ReadErrorKind>),
    Identifier,
    Invalid,
}

/// Classifies `atom` in the order the reader decides: a lone `.`, then
/// number syntax, then an identifier.
pub(crate) fn classify_atom(atom: &str) -> Atom {
    if atom == "." {
        Atom::Dot
    } else if let Some(read) = number_text::read(atom, Radix::Decimal) {
        Atom::Number(read)
    } else if is_identifier(atom) {
        Atom::Identifier
    } else {
        Atom::Invalid
    }
}

/// The characters `#\` names with a word, in `named_character`'s lookup
/// order. The printer writes these characters by these names.
pub(crate) const CHARACTER_NAMES: [(&str, char); 9] = [
    ("alarm", '\x07'),
    ("backspace", '\x08'),
    ("delete", '\x7f'),
    ("escape", '\x1b'),
    ("newline", '\n'),
    ("null", '\0'),
    ("return", '\r'),
    ("space", ' '),
    ("tab", '\t'),
];

/// The letters after a backslash that stand for one control character, with
/// that character. The printer writes these characters as these escapes.
pub(crate) const MNEMONIC_ESCAPES: [(char, char); 5] = [
    ('a', '\x07'),
    ('b', '\x08'),
    ('t', '\t'),
    ('n', '\n'),
    ('r', '\r'),
];

/// The character a string or a `|...|` identifier is enclosed in. The
/// reader takes the same escapes in both but the line continuation, which
/// only a string takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delimiter {
    /// `"`, a string.
    Quote,
    /// `|`, an identifier.
    Bar,
}

impl Delimiter {
    /// The byte that opens and closes the text.
    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::Quote => b'"',
            Self::Bar => b'|',
        }
    }

    pub(super) fn construct(self) -> Construct {
        match self {
            Self::Quote => Construct::String,
            Self::Bar => Construct::Identifier,
        }
    }

    /// Whether the text reads a raw CR or CRLF as a linefeed and takes a
    /// backslash, intraline whitespace and a line ending as a line
    /// continuation, which a string does and an identifier does not.
    pub(super) fn normalizes_line_endings(self) -> bool {
        self == Self::Quote
    }
}

pub(super) const fn is_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

/// A delimiter of R7RS §7.1.1, or a square bracket. All are ASCII, so a byte
/// equal to one is never part of a multi-byte character.
pub(super) const fn delimits(byte: u8) -> bool {
    is_whitespace(byte) || matches!(byte, b'|' | b'(' | b')' | b'[' | b']' | b'"' | b';')
}

/// [`delimits`] of every byte, so a scan tests each byte with one load.
pub(super) const DELIMITERS: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < table.len() {
        table[byte] = delimits(byte as u8);
        byte += 1;
    }
    table
};

pub(super) fn is_delimiter(byte: u8) -> bool {
    DELIMITERS[usize::from(byte)]
}

/// Whether `atom` matches the identifier grammar of R7RS §7.1.1, other than
/// the `|...|` form.
pub(super) fn is_identifier(atom: &str) -> bool {
    let mut chars = atom.chars();
    match chars.next() {
        Some(first) if is_initial(first) => chars.all(is_subsequent),
        Some('+' | '-') => match chars.next() {
            None => true,
            Some('.') => chars.next().is_some_and(is_dot_subsequent) && chars.all(is_subsequent),
            Some(second) => is_sign_subsequent(second) && chars.all(is_subsequent),
        },
        Some('.') => chars.next().is_some_and(is_dot_subsequent) && chars.all(is_subsequent),
        _ => false,
    }
}

/// A non-ASCII character is an initial when its role is [`Role::Initial`].
pub(super) fn is_initial(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphabetic()
            || matches!(
                c,
                '!' | '$' | '%' | '&' | '*' | '/' | ':' | '<' | '=' | '>' | '?' | '^' | '_' | '~'
            )
    } else {
        repertoire::role(c) == Some(Role::Initial)
    }
}

/// A non-ASCII character is a subsequent when it has a role.
pub(super) fn is_subsequent(c: char) -> bool {
    if c.is_ascii() {
        is_initial(c) || c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | '@')
    } else {
        repertoire::role(c).is_some()
    }
}

pub(super) fn is_sign_subsequent(c: char) -> bool {
    is_initial(c) || matches!(c, '+' | '-' | '@')
}

pub(super) fn is_dot_subsequent(c: char) -> bool {
    is_sign_subsequent(c) || c == '.'
}
