//! The keys listed after a key that starts a sequence: which keys can follow
//! and what each does.

use super::*;
use crate::editor::key_hints::HintTarget;
use hume_core::{BindMode, ConfigOrigin};
use hume_grid::Rect;
use pretty_assertions::assert_eq;

/// The listed keys as `(key, command)`, `"+"` for a key that opens a
/// further group, or `None` with no list.
fn listed(ed: &Editor) -> Option<Vec<(String, String)>> {
    let hints = ed.key_hints()?;
    Some(
        hints
            .into_iter()
            .map(|hint| {
                let target = match hint.target {
                    HintTarget::Command(name) => name.to_string(),
                    HintTarget::Group => "+".to_owned(),
                };
                (hume_scripting::key_name(&hint.key), target)
            })
            .collect(),
    )
}

fn pairs(expected: &[(&str, &str)]) -> Option<Vec<(String, String)>> {
    Some(
        expected
            .iter()
            .map(|(key, target)| ((*key).to_owned(), (*target).to_owned()))
            .collect(),
    )
}

fn bind_global(ed: &mut Editor, mode: BindMode, keys: &[KeyEvent], command: &'static str) {
    ed.state
        .config
        .keymap
        .bind(mode, keys, command.into(), false, ConfigOrigin::User);
}

#[test]
fn a_prefix_lists_its_commands_and_groups_sorted() {
    let mut ed = editor_from("-[a]>bc\n");
    ed.feed_key(key('m'));
    assert_eq!(
        listed(&ed),
        pairs(&[
            ("/", "select-all-matches"),
            ("a", "+"),
            ("i", "+"),
            ("m", "select-word"),
            ("s", "surround-select"),
            ("u", "undo-selection-change"),
            ("U", "redo-selection-change"),
            ("w", "surround-add"),
        ])
    );
}

#[test]
fn a_ctrl_prefix_lists_its_keys() {
    let mut ed = editor_from("-[a]>bc\n");
    ed.feed_key(key_ctrl('p'));
    let listed = listed(&ed).expect("ctrl-p is a prefix");
    assert!(listed.contains(&("s".to_owned(), "pane-split".to_owned())));
    assert!(listed.contains(&("P".to_owned(), "pane-focus-prev".to_owned())));
}

#[test]
fn a_local_keymap_adds_to_a_global_prefix() {
    let mut ed = editor_from("-[a]>bc\n");
    let bid = ed.focused_buffer_id();
    let local = &mut ed.state.config.local_keymaps;
    local.bind(
        "test".into(),
        BindMode::Normal,
        &[key('M'), key('x')],
        "move-left".into(),
        false,
        ConfigOrigin::User,
    );
    local.attach(bid, "test").expect("bound above");
    ed.feed_key(key('M'));
    assert_eq!(
        listed(&ed),
        pairs(&[("M", "select-uppercase-word"), ("x", "move-left")])
    );
}

#[test]
fn an_unbound_key_is_not_listed() {
    let mut ed = editor_from("-[a]>bc\n");
    ed.state
        .config
        .keymap
        .unbind(BindMode::Normal, &[key('m'), key('u')], ConfigOrigin::User);
    ed.feed_key(key('m'));
    let listed = listed(&ed).expect("m is a prefix");
    assert!(!listed.iter().any(|(key, _)| key == "u"), "{listed:?}");
    assert!(listed.iter().any(|(key, _)| key == "U"), "{listed:?}");
}

#[test]
fn a_key_bound_to_an_unknown_name_is_listed_by_that_name() {
    let mut ed = editor_from("-[a]>bc\n");
    bind_global(
        &mut ed,
        BindMode::Normal,
        &[key('M'), key('q')],
        "no-such-command",
    );
    ed.feed_key(key('M'));
    assert_eq!(
        listed(&ed),
        pairs(&[("M", "select-uppercase-word"), ("q", "no-such-command")])
    );
}

#[test]
fn extend_mode_lists_an_override_in_place_of_the_normal_command() {
    let mut ed = editor_from("-[a]>bc\n");
    bind_global(
        &mut ed,
        BindMode::Extend,
        &[key('M'), key('M')],
        "move-left",
    );
    ed.feed_key(key('e'));
    ed.feed_key(key('M'));
    assert_eq!(listed(&ed), pairs(&[("M", "move-left")]));
}

#[test]
fn nothing_is_listed_without_a_pending_prefix() {
    let mut ed = editor_from("-[a]>bc\n");
    assert_eq!(listed(&ed), None);
    ed.feed_key(key('M'));
    ed.feed_key(key('M'));
    assert_eq!(listed(&ed), None);
}

#[test]
fn nothing_is_listed_with_key_hints_off() {
    let mut ed = editor_from("-[a]>bc\n");
    ed.state.settings.key_hints = false;
    ed.feed_key(key('m'));
    assert_eq!(listed(&ed), None);
}

#[test]
fn nothing_is_listed_once_another_buffer_has_focus() {
    let mut ed = editor_from("-[a]>bc\n");
    ed.feed_key(key('m'));
    open_other_buffer(&mut ed, "xyz\n");
    assert!(
        !ed.state.pending.keys().is_empty(),
        "the sequence is still pending"
    );
    assert_eq!(listed(&ed), None);
}

#[test]
fn the_box_shows_while_a_prefix_is_pending() {
    let mut ed = open_headless(None);
    ed.feed_key(key('m'));
    frame(&mut ed, 80, 24);
    assert!(ed.state.views.key_hints.read().is_some());

    ed.feed_key(key_esc());
    frame(&mut ed, 80, 24);
    assert!(ed.state.views.key_hints.read().is_none());
}

#[test]
fn the_box_renders_in_the_bottom_right_corner() {
    let mut ed = open_headless(None);
    ed.view.theme = crate::testing::build_snapshot_theme();
    ed.feed_key(key('m'));
    let snap = render_snapshot::render_to_styled_string(&mut ed, Rect::new(0, 0, 80, 24));
    insta::assert_snapshot!(snap);
}

#[test]
fn the_box_renders_without_a_border() {
    let mut ed = open_headless(None);
    ed.view.theme = crate::testing::build_snapshot_theme();
    ed.state.settings.popup_border = false;
    ed.feed_key(key('M'));
    let snap = render_snapshot::render_to_styled_string(&mut ed, Rect::new(0, 0, 40, 10));
    insta::assert_snapshot!(snap);
}

#[test]
fn a_picker_opened_over_a_prefix_ends_it() {
    let mut ed = editor_from("-[a]>bc\n");
    ed.feed_key(key('m'));
    open_test_picker(&mut ed, &["x"]);
    assert_eq!(listed(&ed), None);
    assert!(ed.state.pending.keys().is_empty());
}

#[test]
fn a_drawer_opened_over_a_prefix_keeps_it() {
    let mut ed = editor_from("-[a]>bc\n");
    ed.feed_key(key('m'));
    open_drawer_via_host(&mut ed, &["x"]);
    let listed = listed(&ed).expect("the drawer leaves the prefix pending");
    assert!(listed.contains(&("m".to_owned(), "select-word".to_owned())));
}

#[test]
fn a_one_shot_ctrl_prefix_is_titled_as_pressed() {
    let mut ed = open_headless(None);
    ed.kitty_enabled = true;
    ed.feed_key(key_ctrl('g'));
    frame(&mut ed, 80, 24);
    let view = ed.state.views.key_hints.read();
    let title = &view.as_ref().expect("g is a prefix").title;
    insta::assert_snapshot!(title, @"ctrl-g");
}
