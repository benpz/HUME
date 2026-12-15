//! Parse human-readable key-sequence strings into `Vec<KeyEvent>`, for
//! `bind-key!` and the `:bind` typed command, and spell a key back
//! ([`key_name`]) for the editor to show.
//!
//! A key string is whitespace-separated tokens of the form
//! `[modifier-]* key_name`:
//! - Modifiers: `ctrl-`/`c-`, `shift-`/`s-`, `alt-`/`a-` (case-insensitive,
//!   any order).
//! - Named keys: `esc`, `tab`, `enter`, `space`, `backspace`, `delete`, `insert`,
//!   `home`, `end`, `pageup`, `pagedown`, `up`, `down`, `left`, `right`, `f1`–`f12`.
//! - Otherwise any single Unicode character (`f`, `G`, `<`).
//!
//! ```text
//! "ctrl-x"    -> [Char('x') | CONTROL]
//! "shift-tab" -> [BackTab | SHIFT]
//! "g h"       -> [Char('g'), Char('h')]
//! ```

use termina::event::{KeyCode, KeyEvent, Modifiers};

/// Parse a key-sequence string into a `Vec<KeyEvent>`.
///
/// The string is a whitespace-separated list of key tokens.  Each token has
/// the form `[modifier-]* key_name` where modifiers are `ctrl-`/`c-`,
/// `shift-`/`s-`, or `alt-`/`a-` (case-insensitive) and `key_name` is either
/// a named key or a single Unicode character.
///
/// Returns an error string if the sequence is empty or any token is
/// unrecognised.
pub(crate) fn parse_key_sequence(s: &str) -> Result<Vec<KeyEvent>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("key sequence must not be empty".to_string());
    }
    s.split_whitespace().map(parse_single_key).collect()
}

/// A key spec (`bind-key!`'s own syntax, decoded via [`parse_key_sequence`])
/// that must name exactly one chord, not a sequence. `ctx_name` names the
/// argument in the error. Shared by `insert-key!` (one key, no destination
/// for a sequence) and `picker!`/`live-picker!`'s keymap (one chord
/// dispatched at a time).
pub(crate) fn single_key(spec: &str, ctx_name: &str) -> Result<KeyEvent, String> {
    let mut keys = parse_key_sequence(spec)
        .map_err(|e| format!("{ctx_name}: invalid key spec '{spec}': {e}"))?;
    if keys.len() != 1 {
        return Err(format!(
            "{ctx_name}: key spec '{spec}' must name exactly one key, not a sequence"
        ));
    }
    Ok(keys.remove(0))
}

/// Each modifier the parser takes: its long spelling (`bind-key!`), which
/// [`key_name`] shows, then its short golf form (inside `<…>`), in the
/// order [`key_name`] writes them. No long form starts with a short one
/// (`"ctrl-"` does not begin `"c-"`), so match order carries no meaning.
const MODIFIER_PREFIXES: &[(Modifiers, &str, &str)] = &[
    (Modifiers::CONTROL, "ctrl-", "c-"),
    (Modifiers::ALT, "alt-", "a-"),
    (Modifiers::SHIFT, "shift-", "s-"),
];

/// Each named key's spellings, matched case-insensitively. A key's first
/// spelling is the one [`key_name`] shows; `lt` names `<` for the golf form,
/// and [`key_name`] shows a character other than space as itself.
const NAMED_KEYS: &[(&str, KeyCode)] = &[
    ("space", KeyCode::Char(' ')),
    ("tab", KeyCode::Tab),
    ("enter", KeyCode::Enter),
    ("return", KeyCode::Enter),
    ("cr", KeyCode::Enter),
    ("ret", KeyCode::Enter),
    ("esc", KeyCode::Escape),
    ("escape", KeyCode::Escape),
    ("lt", KeyCode::Char('<')),
    ("backspace", KeyCode::Backspace),
    ("bs", KeyCode::Backspace),
    ("del", KeyCode::Delete),
    ("delete", KeyCode::Delete),
    ("ins", KeyCode::Insert),
    ("insert", KeyCode::Insert),
    ("home", KeyCode::Home),
    ("end", KeyCode::End),
    ("pageup", KeyCode::PageUp),
    ("pagedown", KeyCode::PageDown),
    ("up", KeyCode::Up),
    ("down", KeyCode::Down),
    ("left", KeyCode::Left),
    ("right", KeyCode::Right),
];

/// Split a key token into its modifier set and the key name that follows.
///
/// The name is returned as a slice of the *original* `token` so single-char
/// case survives (`"G"` stays `'G'`, not `'g'`).
fn split_modifiers(token: &str) -> (Modifiers, &str) {
    let lower = token.to_ascii_lowercase();
    let mut rest = lower.as_str();
    let mut modifiers = Modifiers::NONE;

    while let Some((modifier, tail)) =
        MODIFIER_PREFIXES
            .iter()
            .find_map(|&(modifier, long, short)| {
                rest.strip_prefix(long)
                    .or_else(|| rest.strip_prefix(short))
                    .map(|tail| (modifier, tail))
            })
    {
        modifiers |= modifier;
        rest = tail;
    }

    // `to_ascii_lowercase` preserves byte length, so bytes consumed from
    // `lower` index the same point in `token`.
    (modifiers, &token[token.len() - rest.len()..])
}

/// Parse a single key token (no spaces) into a [`KeyEvent`].
fn parse_single_key(token: &str) -> Result<KeyEvent, String> {
    let (modifiers, key_name) = split_modifiers(token);

    if key_name.is_empty() {
        return Err(format!(
            "key token '{token}' has no key name after modifiers"
        ));
    }

    let code = parse_key_code(key_name)?;
    let (code, modifiers) = normalise_shift_tab(code, modifiers);
    Ok(KeyEvent::new(code, modifiers))
}

/// Map a bare key name to a [`KeyCode`].
///
/// Named keys match case-insensitively. Single-character keys keep their
/// case, so `"G"` → `Char('G')` and `"g"` → `Char('g')` stay distinct.
fn parse_key_code(key_name: &str) -> Result<KeyCode, String> {
    let lower = key_name.to_ascii_lowercase();
    if let Some(&(_, code)) = NAMED_KEYS.iter().find(|(name, _)| *name == lower) {
        return Ok(code);
    }

    // F-keys: f1 … f12.
    if let Some(n) = lower
        .strip_prefix('f')
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|&n| (1..=12).contains(&n))
    {
        return Ok(KeyCode::Function(n));
    }

    let mut chars = key_name.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => Ok(KeyCode::Char(ch)),
        _ => Err(format!("unrecognised key name '{key_name}'")),
    }
}

/// Parse a continuous golf-style key stream into a `Vec<KeyEvent>`.
///
/// Unlike `parse_key_sequence` (whitespace-separated tokens where space is a
/// separator), this format is a raw stream where every character is a
/// keystroke.  Space is a literal `Char(' ')`.
///
/// ## Format
///
/// - Bare printable characters → `Char(c)` each.
/// - `<name>` → named or modified key, using the same names and modifier
///   prefixes (short or long) as `parse_key_sequence`, plus:
///   - `<ret>` → Enter (alias for `<enter>` / `<cr>`).
///   - `<lt>` → literal `<`.
///
/// ## Examples
///
/// ```text
/// "i"           → [Char('i')]
/// "wbc<esc>"    → [Char('w'), Char('b'), Char('c'), Escape]
/// "<c-a>"       → [Char('a') | CONTROL]
/// "a b"         → [Char('a'), Char(' '), Char('b')]   (space is literal)
/// "<lt>"        → [Char('<')]
/// "<ret>"       → [Enter]
/// ```
pub fn parse_key_stream(s: &str) -> Result<Vec<KeyEvent>, String> {
    let mut keys = Vec::new();
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < s.len() {
        if bytes[i] == b'<' {
            // Scan forward for the closing '>'.  Both '<' and '>' are ASCII
            // (one byte), so byte indexing into the str slice is safe here.
            let start = i + 1;
            let close = bytes[start..]
                .iter()
                .position(|&b| b == b'>')
                .ok_or_else(|| format!("unclosed '<' at position {i}"))?;
            let inner = &s[start..start + close];
            keys.push(parse_single_key(inner)?);
            i = start + close + 1; // advance past '>'
        } else {
            // Literal character: may be multi-byte UTF-8.
            let ch = s[i..]
                .chars()
                .next()
                .expect("i is on a char boundary: advanced by len_utf8 each iteration");
            keys.push(KeyEvent::new(KeyCode::Char(ch), Modifiers::NONE));
            i += ch.len_utf8();
        }
    }
    Ok(keys)
}

/// The spelling `bind-key!` takes for `key`, the inverse of
/// `parse_key_sequence` on one token: modifiers in `ctrl-alt-shift-`
/// order, one name per key where the parser takes aliases. An uppercase
/// ASCII letter's SHIFT is implied by its case, so `G | SHIFT` is `G`. A key
/// or modifier the parser has no name for, which only a Rust binding can
/// make, keeps its lowercase termina name (`f13`, `super-`, `menu`), so no
/// two keys share a name.
pub fn key_name(key: &KeyEvent) -> String {
    let mut modifiers = key.modifiers;
    let name = match key.code {
        KeyCode::Char(c) if c != ' ' => {
            if c.is_ascii_uppercase() {
                modifiers -= Modifiers::SHIFT;
            }
            c.to_string()
        }
        KeyCode::BackTab => {
            modifiers |= Modifiers::SHIFT;
            "tab".to_owned()
        }
        KeyCode::Function(n) => format!("f{n}"),
        code => NAMED_KEYS
            .iter()
            .find(|&&(_, named)| named == code)
            .map_or_else(
                || format!("{code:?}").to_lowercase(),
                |(name, _)| (*name).to_owned(),
            ),
    };
    let unparsed = [
        (Modifiers::SUPER, "super-"),
        (Modifiers::HYPER, "hyper-"),
        (Modifiers::META, "meta-"),
    ];
    let mut spelled: String = MODIFIER_PREFIXES
        .iter()
        .map(|&(modifier, long, _)| (modifier, long))
        .chain(unparsed)
        .filter(|(modifier, _)| modifiers.contains(*modifier))
        .map(|(_, prefix)| prefix)
        .collect();
    spelled.push_str(&name);
    spelled
}

/// The spelling `bind-key!` takes for the sequence `keys`: each key's
/// [`key_name`], separated by a space.
pub fn key_sequence_name(keys: impl IntoIterator<Item = KeyEvent>) -> String {
    let names: Vec<String> = keys.into_iter().map(|key| key_name(&key)).collect();
    names.join(" ")
}

/// Terminal input reports Shift-Tab as `BackTab`, not `Tab | SHIFT`.
fn normalise_shift_tab(code: KeyCode, mods: Modifiers) -> (KeyCode, Modifiers) {
    if code == KeyCode::Tab && mods.contains(Modifiers::SHIFT) {
        (KeyCode::BackTab, mods)
    } else {
        (code, mods)
    }
}

#[cfg(test)]
mod tests;
