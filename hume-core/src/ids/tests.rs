use super::*;

#[test]
fn a_targets_pane_ref_pairs_its_pane_with_its_buffer_and_is_none_without_a_pane() {
    let [buffer] = fresh_ids::<BufferId, 1>();
    let [pane] = fresh_ids::<PaneId, 1>();
    assert_eq!(
        BufferTarget::with_pane(buffer, pane).pane_ref(),
        Some(PaneRef::new(buffer, pane))
    );
    assert_eq!(BufferTarget::buffer_only(buffer).pane_ref(), None);
}
