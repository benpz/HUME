//! `Ctrl-p z`: the focused pane fills its tab until the zoom ends.

use super::*;
use pretty_assertions::assert_eq;

fn is_zoomed(ed: &Editor) -> bool {
    ed.view.focused_layout().is_zoomed()
}

#[test]
fn ctrl_p_z_fills_the_tab_with_the_focused_pane_and_again_shows_the_split() {
    let (mut ed, [a, b, c]) = width_split_of_three_focused_on_the_middle();

    ctrl_p(&mut ed, 'z');
    assert_eq!(ed.pane_size(b).width(), 80);
    assert_eq!(ed.view.shown_pane_ids(), vec![b]);

    ctrl_p(&mut ed, 'z');
    assert_eq!(widths(&ed, &[a, b, c]), vec![26, 26, 26]);
    assert_eq!(ed.view.shown_pane_ids(), vec![a, b, c]);
}

#[test]
fn a_hidden_pane_keeps_its_place_in_the_split_as_its_size() {
    let (mut ed, [a, _, c]) = width_split_of_three_focused_on_the_middle();
    ctrl_p(&mut ed, 'z');
    assert!(is_zoomed(&ed), "setup");
    assert_eq!(widths(&ed, &[a, c]), vec![26, 26]);
}

#[test]
fn moving_focus_while_zoomed_shows_the_split_and_focuses_the_neighbour() {
    let (mut ed, [a, b, c]) = width_split_of_three_focused_on_the_middle();
    ctrl_p(&mut ed, 'z');
    assert!(is_zoomed(&ed), "setup");

    ctrl_p(&mut ed, 'l');

    assert!(!is_zoomed(&ed));
    assert_eq!(ed.view.focused_pane(), c);
    assert_eq!(widths(&ed, &[a, b, c]), vec![26, 26, 26]);
}

#[test]
fn each_tab_keeps_its_own_zoom() {
    let (mut ed, [_, b, _]) = width_split_of_three_focused_on_the_middle();
    ctrl_p(&mut ed, 'z');

    ed.execute_typed("tabnew", None).unwrap();
    assert!(!is_zoomed(&ed), "a new tab starts unzoomed");

    ed.execute_keymap_command("tab-goto-prev", Count::UNTYPED, false);
    assert!(is_zoomed(&ed));
    assert_eq!(ed.view.focused_pane(), b);
}

#[test]
fn a_click_where_a_hidden_pane_sat_lands_in_the_zoomed_pane() {
    let (mut ed, [_, b, _]) = width_split_of_three_focused_on_the_middle();
    ctrl_p(&mut ed, 'z');
    draw(&mut ed);

    ed.handle_input(mouse_left_down(70, 0));

    assert_eq!(ed.view.focused_pane(), b);
    assert!(is_zoomed(&ed));
}

#[test]
fn a_viewport_change_fires_for_the_zoomed_pane_and_not_for_a_hidden_one() {
    use crate::testing::MockHost;
    use hume_platform::dirs::Dirs;

    let (mut ed, [a, b, _]) = width_split_of_three_focused_on_the_middle();
    let mut host = bare_host(&Dirs::none());
    host.eval_source(
        r#"(register-hook! 'on-viewport-changed
             (lambda (pane range headers) (log! 'trace "viewport-fired")))"#,
        &mut MockHost::new(),
    )
    .unwrap();
    ed.scripting = Some(host);
    ctrl_p(&mut ed, 'z');

    ed.queue_viewport_change(a);
    ed.settle();
    let log = ed.state.message_log.format_for_display();
    assert!(
        !log.contains("viewport-fired"),
        "hidden pane fired: {log:?}"
    );

    ed.queue_viewport_change(b);
    ed.settle();
    let log = ed.state.message_log.format_for_display();
    assert!(
        log.contains("viewport-fired"),
        "zoomed pane did not fire: {log:?}"
    );
}

#[test]
fn zoom_is_refused_with_one_pane() {
    let mut ed = sized_editor("-[h]>ello\n");
    ctrl_p(&mut ed, 'z');
    assert!(!is_zoomed(&ed));
    assert_eq!(ed.state.status_msg.text(), Some("no other pane to hide"));
}

#[test]
fn a_zoomed_split_draws_one_pane_edge_to_edge_and_marks_the_statusline() {
    use super::render_snapshot::render_to_styled_string;

    let mut ed = editor_from("-[a]>bc\n");
    ed.view.theme = crate::testing::build_snapshot_theme();
    ed.execute_typed("vsplit", None).unwrap();
    ctrl_p(&mut ed, 'z');

    insta::assert_snapshot!(render_to_styled_string(&mut ed, Rect::new(0, 0, 40, 4)));
}
