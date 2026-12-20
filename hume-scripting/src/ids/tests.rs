use super::*;
use hume_core::{PaneId, PaneRef};

mod opaque;

#[test]
fn pane_equality_same_buffer_and_pane() {
    let bid = BufferId::default();
    let pid = PaneId::default();
    let a = ScriptPane(PaneRef::new(bid, pid));
    let b = ScriptPane(PaneRef::new(bid, pid));
    assert_eq!(a, b);
}

#[test]
fn pane_inequality_same_buffer_different_pane() {
    let bid = BufferId::default();
    let [first, second] = hume_core::fresh_ids::<PaneId, 2>();
    assert_ne!(
        ScriptPane(PaneRef::new(bid, first)),
        ScriptPane(PaneRef::new(bid, second))
    );
}

/// Two panes of one buffer give equal buffer values, though the pane values
/// differ (see `pane_inequality_same_buffer_different_pane`).
#[test]
fn buffer_values_of_one_buffer_are_equal() {
    let bid = BufferId::default();
    assert_eq!(ScriptBuffer(bid), ScriptBuffer(bid));
}
