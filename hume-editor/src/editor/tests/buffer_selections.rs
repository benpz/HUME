// A buffer's selections as the host reports them, read directly and
// through `buffer-selections`.

use super::*;
use hume_scripting::host::CursorHost;
use pretty_assertions::assert_eq;

fn sel_info(
    anchor: usize,
    head: usize,
    start: usize,
    end: usize,
    primary: bool,
) -> hume_scripting::host::SelectionInfo {
    hume_scripting::host::SelectionInfo {
        anchor,
        head,
        start,
        end,
        primary,
    }
}

/// `buffer_selections` reports the exclusive `end` of a selection over a
/// multi-char cluster past all of its chars, so a script never adds 1 to a
/// head.
#[test]
fn buffer_selections_end_covers_a_whole_multi_char_cluster() {
    // "e" + U+0301 is one cluster of two chars: anchor = head = 0, end = 2.
    let mut ed = editor_from("-[e\u{301}]>x\n");
    let pane = focused_pane(&ed);
    let host = live_host!(ed);
    let sels = host
        .buffer_selections(hume_scripting::host::ShownHandle::for_test(pane))
        .expect("pane state must be seeded");
    assert_eq!(sels, vec![sel_info(0, 0, 0, 2, true)]);
}

/// `buffer_selections` returns all selections sorted by start, one per cursor.
#[test]
fn buffer_selections_sorted_multi_cursor() {
    // "-[ab]>c -[de]>f\n": text "abc def\n": selection 1 anchor=0 head=1,
    // selection 2 anchor=4 head=5 (hand-counted from the annotated buffer).
    let mut ed = editor_from("-{ab}>c -[de]>f\n");
    let _bid = ed.focused_buffer_id();
    let pane = focused_pane(&ed);
    let host = live_host!(ed);
    let sels = host
        .buffer_selections(hume_scripting::host::ShownHandle::for_test(pane))
        .expect("pane state must be seeded");
    assert_eq!(
        sels,
        vec![sel_info(0, 1, 0, 2, true), sel_info(4, 5, 4, 6, false)],
        "selections must be sorted by start, primary flagged on the first"
    );
}

/// `buffer_selections` must preserve backward direction (anchor > head),
/// never normalize it.
#[test]
fn buffer_selections_preserves_backward_direction() {
    // "<[ab]-c\n": backward selection: head=0, anchor=1 (hand-counted).
    let mut ed = editor_from("<[ab]-c\n");
    let _bid = ed.focused_buffer_id();
    let pane = focused_pane(&ed);
    let host = live_host!(ed);
    let sels = host
        .buffer_selections(hume_scripting::host::ShownHandle::for_test(pane))
        .expect("pane state must be seeded");
    assert_eq!(
        sels,
        vec![sel_info(1, 0, 0, 2, true)],
        "backward selection must report anchor > head, not normalized"
    );
}

/// The `primary?` flag must follow `SelectionSet`'s `primary_index`, not
/// always the first (start-sorted) selection.
#[test]
fn buffer_selections_primary_flag_follows_primary_index() {
    let mut ed = editor_from("-[a]>bcde\n");
    select(&mut ed, &[(0, 0), (4, 4)], 1);
    let _bid = ed.focused_buffer_id();
    let pane = focused_pane(&ed);
    let host = live_host!(ed);
    let sels = host
        .buffer_selections(hume_scripting::host::ShownHandle::for_test(pane))
        .expect("pane state must be seeded");
    assert_eq!(
        sels,
        vec![sel_info(0, 0, 0, 1, false), sel_info(4, 4, 4, 5, true)],
        "primary flag must follow primary_index, not selection order"
    );
}

/// End-to-end: a script command reads `(buffer-selections bid)` and compares
/// it against a literal quoted list: the ints/bools/list shape that crosses
/// the script boundary, not just the Rust-side tuple data. The `unless` runs
/// `delete` on a mismatch, so the buffer text carries the comparison's result.
#[test]
fn buffer_selections_script_roundtrip() {
    let mut ed = editor_from("-[a]>bc\n");

    let mut host = bare_host(&Dirs::none());

    let mut init_host = live_host!(ed);
    host.eval_source(
        r#"(define-command! "probe-selections-roundtrip" ""
             (lambda (bid)
               (unless (equal? (buffer-selections bid) (list (list 0 0 0 1 #t)))
                 (call! "delete" bid #:count 1))))"#,
        &mut init_host,
    )
    .expect("define-command! must succeed");

    ed.scripting = Some(host);
    ed.execute_keymap_command("probe-selections-roundtrip", Count::typed(1), false);

    assert_eq!(
        state(&ed),
        "-[a]>bc\n",
        "buffer must be untouched: (buffer-selections bid) must equal ((0 0 0 1 #t))"
    );
}
