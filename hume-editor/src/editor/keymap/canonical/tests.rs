use super::*;
use termina::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, Modifiers};

// ── canonical() ────────────────────────────────────────────────────────────

#[test]
fn canonical_uppercase_char_gains_shift() {
    let k = canonical(KeyEvent::new(KeyCode::Char('G'), Modifiers::NONE));
    assert_eq!(k, KeyEvent::new(KeyCode::Char('G'), Modifiers::SHIFT));
}

#[test]
fn canonical_shift_lowercase_char_becomes_uppercase() {
    let k = canonical(KeyEvent::new(KeyCode::Char('g'), Modifiers::SHIFT));
    assert_eq!(k, KeyEvent::new(KeyCode::Char('G'), Modifiers::SHIFT));
}

#[test]
fn canonical_shift_punctuation_is_unchanged() {
    // Punctuation has no case to normalize: SHIFT+':' stays distinct from
    // plain ':'. (The lone-SHIFT strip in `handle_normal` handles the
    // partially-compliant-terminal gap for punctuation; that's a separate
    // mechanism from this trie-identity normalization.)
    let k = canonical(KeyEvent::new(KeyCode::Char(':'), Modifiers::SHIFT));
    assert_eq!(k, KeyEvent::new(KeyCode::Char(':'), Modifiers::SHIFT));
}

#[test]
fn canonical_back_tab_gains_shift() {
    let k = canonical(KeyEvent::new(KeyCode::BackTab, Modifiers::NONE));
    assert_eq!(k, KeyEvent::new(KeyCode::BackTab, Modifiers::SHIFT));
}

#[test]
fn canonical_shift_tab_becomes_back_tab() {
    let k = canonical(KeyEvent::new(
        KeyCode::Tab,
        Modifiers::SHIFT | Modifiers::CONTROL,
    ));
    assert_eq!(
        k,
        KeyEvent::new(KeyCode::BackTab, Modifiers::SHIFT | Modifiers::CONTROL)
    );
}

#[test]
fn canonical_scrubs_lock_bits() {
    let k = canonical(KeyEvent::new(
        KeyCode::Char('h'),
        Modifiers::CAPS_LOCK | Modifiers::NUM_LOCK,
    ));
    assert_eq!(k, KeyEvent::new(KeyCode::Char('h'), Modifiers::NONE));
}

#[test]
fn canonical_scrubs_protocol_state() {
    let mut k = KeyEvent::new(KeyCode::Char('h'), Modifiers::NONE);
    k.state = KeyEventState::KEYPAD | KeyEventState::CAPS_LOCK;
    assert_eq!(canonical(k).state, KeyEventState::NONE);
}

#[test]
fn canonical_repeat_becomes_press() {
    let mut k = KeyEvent::new(KeyCode::Char('j'), Modifiers::NONE);
    k.kind = KeyEventKind::Repeat;
    assert_eq!(canonical(k).kind, KeyEventKind::Press);
}

#[test]
fn canonical_is_idempotent() {
    let k = KeyEvent::new(KeyCode::Char('g'), Modifiers::SHIFT);
    assert_eq!(canonical(canonical(k)), canonical(k));
}

// ── encode() injectivity ───────────────────────────────────────────────────

#[test]
fn encoding_is_injective_across_key_code_variants() {
    use termina::event::{MediaKeyCode, ModifierKeyCode};

    // One representative `KeyEvent` per `encode_key_code` tag, including
    // every `Media`/`Modifier` payload value, since those two tags each
    // cover a whole sub-enum. `encode`'s own doc argues the tag/payload
    // split can't let two DIFFERENT tags collide; what it can't rule out is
    // a duplicated tag *within* the hand-numbered match, a mistake the
    // compiler stays silent on. This test is the check that catches it:
    // every value below must produce a distinct `CanonicalKey`.
    let media = [
        MediaKeyCode::Play,
        MediaKeyCode::Pause,
        MediaKeyCode::PlayPause,
        MediaKeyCode::Reverse,
        MediaKeyCode::Stop,
        MediaKeyCode::FastForward,
        MediaKeyCode::Rewind,
        MediaKeyCode::TrackNext,
        MediaKeyCode::TrackPrevious,
        MediaKeyCode::Record,
        MediaKeyCode::LowerVolume,
        MediaKeyCode::RaiseVolume,
        MediaKeyCode::MuteVolume,
    ];
    let modifier = [
        ModifierKeyCode::LeftShift,
        ModifierKeyCode::LeftControl,
        ModifierKeyCode::LeftAlt,
        ModifierKeyCode::LeftSuper,
        ModifierKeyCode::LeftHyper,
        ModifierKeyCode::LeftMeta,
        ModifierKeyCode::RightShift,
        ModifierKeyCode::RightControl,
        ModifierKeyCode::RightAlt,
        ModifierKeyCode::RightSuper,
        ModifierKeyCode::RightHyper,
        ModifierKeyCode::RightMeta,
        ModifierKeyCode::IsoLevel3Shift,
        ModifierKeyCode::IsoLevel5Shift,
    ];

    let mut codes = vec![
        KeyCode::Char('a'),
        KeyCode::Function(1),
        KeyCode::Enter,
        KeyCode::Backspace,
        KeyCode::Tab,
        KeyCode::Escape,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::BackTab,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Insert,
        KeyCode::Delete,
        KeyCode::KeypadBegin,
        KeyCode::CapsLock,
        KeyCode::ScrollLock,
        KeyCode::NumLock,
        KeyCode::PrintScreen,
        KeyCode::Pause,
        KeyCode::Menu,
        KeyCode::Null,
    ];
    codes.extend(media.into_iter().map(KeyCode::Media));
    codes.extend(modifier.into_iter().map(KeyCode::Modifier));

    let mut seen = std::collections::HashSet::new();
    for code in codes {
        let key = CanonicalKey::from(KeyEvent::new(code, Modifiers::NONE));
        assert!(
            seen.insert(key),
            "{code:?} collided with an earlier variant"
        );
    }
}

// ── CanonicalKey Hash/Eq ─────────────────────────────────────────────────

#[test]
fn equal_canonical_keys_hash_equally() {
    // Two raw KeyEvents that canonicalization collapses to the same binding
    // identity must also collapse to the same CanonicalKey, and produce
    // equal hashes. Eq and Hash both read `encode`, so this is exactly the
    // contract a derived Eq would carry only because `canonical` happens
    // to pin the fields it would otherwise also compare.
    let a = CanonicalKey::from(KeyEvent::new(KeyCode::Char('G'), Modifiers::NONE));
    let b = CanonicalKey::from(KeyEvent::new(KeyCode::Char('G'), Modifiers::SHIFT));
    assert_eq!(a, b);

    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher_a = DefaultHasher::new();
    a.hash(&mut hasher_a);
    let mut hasher_b = DefaultHasher::new();
    b.hash(&mut hasher_b);
    assert_eq!(hasher_a.finish(), hasher_b.finish());
}

/// Two keys share a name in the key-hint box if and only if a binding lookup
/// takes them for the same key.
#[test]
fn key_names_tell_binding_identities_apart() {
    let codes = [
        KeyCode::Char('a'),
        KeyCode::Char('g'),
        KeyCode::Char('G'),
        KeyCode::Char('é'),
        KeyCode::Char('É'),
        KeyCode::Char('<'),
        KeyCode::Char('>'),
        KeyCode::Char(':'),
        KeyCode::Char('-'),
        KeyCode::Char(' '),
        KeyCode::Char('1'),
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Backspace,
        KeyCode::Delete,
        KeyCode::Insert,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Function(1),
        KeyCode::Function(12),
        KeyCode::Function(13),
        KeyCode::Menu,
    ];
    let modifier_sets = [
        Modifiers::NONE,
        Modifiers::SHIFT,
        Modifiers::CONTROL,
        Modifiers::ALT,
        Modifiers::CONTROL | Modifiers::SHIFT,
        Modifiers::CONTROL | Modifiers::ALT,
        Modifiers::SUPER,
    ];
    let keys: Vec<(KeyEvent, CanonicalKey, String)> = codes
        .iter()
        .flat_map(|&code| {
            modifier_sets.iter().map(move |&modifiers| {
                let raw = KeyEvent::new(code, modifiers);
                let identity = CanonicalKey::from(raw);
                (raw, identity, hume_scripting::key_name(&identity.key()))
            })
        })
        .collect();
    for (raw_a, identity_a, name_a) in &keys {
        for (raw_b, identity_b, name_b) in &keys {
            assert_eq!(
                identity_a == identity_b,
                name_a == name_b,
                "{raw_a:?} is named {name_a:?} and {raw_b:?} is named {name_b:?}"
            );
        }
    }
}
