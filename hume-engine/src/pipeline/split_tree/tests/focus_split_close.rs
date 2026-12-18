use super::*;

#[test]
fn a_new_layout_is_its_pane_alone_and_focused() {
    let [a] = hume_core::fresh_ids();
    let layout = FocusedLayout::new(UnattachedPane::for_test(a));
    assert_eq!(layout.tree(), &LayoutTree::Leaf(a));
    assert_eq!(layout.focused(), a);
}

#[test]
fn focus_moves_to_a_leaf() {
    let [a, b] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(height_split_of_two(a, b), a);

    layout.focus(b);

    assert_eq!(layout.focused(), b);
}

#[test]
#[should_panic(expected = "a focus target is a leaf of the tree")]
fn focus_refuses_a_pane_outside_the_tree() {
    let [a, b, missing] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(height_split_of_two(a, b), a);

    layout.focus(missing);
}

#[test]
fn next_cycled_pane_follows_leaf_order_and_wraps() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), a);
    assert_eq!(layout.pane_cycled_from_focused(Cycle::Next), Some(b));

    layout.focus(c);

    assert_eq!(layout.pane_cycled_from_focused(Cycle::Next), Some(a));
}

#[test]
fn prev_cycled_pane_follows_reverse_leaf_order_and_wraps() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), c);
    assert_eq!(layout.pane_cycled_from_focused(Cycle::Prev), Some(b));

    layout.focus(a);

    assert_eq!(layout.pane_cycled_from_focused(Cycle::Prev), Some(c));
}

#[test]
fn cycled_pane_is_none_for_a_sole_pane() {
    let [a] = hume_core::fresh_ids();
    let layout = FocusedLayout::new(UnattachedPane::for_test(a));
    assert_eq!(layout.pane_cycled_from_focused(Cycle::Next), None);
    assert_eq!(layout.pane_cycled_from_focused(Cycle::Prev), None);
}

/// `a` fills the left half; the right half stacks a short `b` (center row 7)
/// over a tall `c` (center row 32). Both touch `a`'s right edge, so they tie
/// on gap, and `a`'s center row 25 is nearer `c`'s center. Ranking by the
/// panes' top rows instead (0 for `b`, 15 for `c`) would pick `b`.
#[test]
fn focused_neighbor_tie_breaks_on_center_distance() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)]),
        b,
    );
    resize(&mut layout, Direction::Vertical, Resize::Shrink, 10);
    assert_eq!(rect_of(layout.tree(), b, AREA), Rect::new(50, 0, 50, 14));
    layout.focus(a);

    assert_eq!(layout.focused_neighbor(AREA, true, Side::Right), Some(c));
}

#[test]
fn split_focused_adds_the_pane_beside_the_focus_and_keeps_focus() {
    let [a, b] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::new(UnattachedPane::for_test(a));

    let new_pane =
        layout.splice_beside_focused(UnattachedPane::for_test(b), Direction::Vertical, None);

    assert_eq!(new_pane, b);
    assert_eq!(layout.tree(), &height_split_of_two(a, b));
    assert_eq!(layout.focused(), a);
}

#[test]
fn a_split_along_a_split_joins_it_after_the_focused_pane() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::new(UnattachedPane::for_test(a));
    layout.splice_beside_focused(UnattachedPane::for_test(b), Direction::Horizontal, None);
    layout.splice_beside_focused(UnattachedPane::for_test(c), Direction::Horizontal, None);

    assert_eq!(layout.tree(), &width_split_of_three(a, c, b));
}

#[test]
fn a_split_across_a_split_stacks_the_focused_pane_with_the_new_one() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]),
        b,
    );

    layout.splice_beside_focused(UnattachedPane::for_test(c), Direction::Vertical, None);

    assert_eq!(
        layout.tree(),
        &width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)])
    );
}

#[test]
fn a_split_in_a_resized_split_halves_only_the_focused_pane() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]),
        a,
    );
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 10);
    assert_eq!(widths(&layout, &[a, b]), vec![59, 40]);

    layout.splice_beside_focused(UnattachedPane::for_test(c), Direction::Horizontal, None);

    // The new seam takes a cell of `a`'s 59, and `a` and `c` share the rest.
    assert_eq!(widths(&layout, &[a, c, b]), vec![29, 29, 40]);
}

#[test]
fn a_split_and_a_close_in_a_resized_split_leave_it_as_it_was() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]),
        a,
    );
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 10);
    let before = layout.tree().clone();
    let new_pane =
        layout.splice_beside_focused(UnattachedPane::for_test(c), Direction::Horizontal, None);
    layout.focus(new_pane);

    let detached = layout.close_focused().expect("three panes");

    assert_eq!(detached.pane_id(), c);
    assert_eq!(layout.tree(), &before);
    assert_eq!(
        layout.focused(),
        a,
        "focus goes to the pane that took the space"
    );
}

#[test]
fn closing_the_first_pane_of_a_resized_split_gives_its_space_to_the_next() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), b);
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 6);
    assert_eq!(widths(&layout, &[a, b, c]), vec![32, 39, 27]);
    layout.focus(a);

    let detached = layout.close_focused().expect("three panes");

    assert_eq!(detached.pane_id(), a);
    // `b` takes `a`'s 32 columns and the seam between them; `c` keeps its 27.
    assert_eq!(widths(&layout, &[b, c]), vec![72, 27]);
    assert_eq!(layout.focused(), b);
}

#[test]
fn a_split_across_a_resized_split_leaves_its_seams() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]),
        a,
    );
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 10);
    layout.focus(b);

    layout.splice_beside_focused(UnattachedPane::for_test(c), Direction::Vertical, None);

    assert_eq!(widths(&layout, &[a, b, c]), vec![59, 40, 40]);
}

#[test]
fn a_split_with_a_share_places_the_seam_in_the_focused_pane_s_space() {
    let [a, b] = hume_core::fresh_ids();
    let quarter = SplitShare::from_bits(std::num::NonZeroU32::new(1 << 30).expect("not zero"));
    let mut layout = FocusedLayout::new(UnattachedPane::for_test(a));

    layout.splice_beside_focused(
        UnattachedPane::for_test(b),
        Direction::Horizontal,
        Some(quarter),
    );

    // A quarter of the 99 columns left once the seam takes one, rounded down.
    assert_eq!(widths(&layout, &[a, b]), vec![24, 75]);
}

#[test]
fn split_and_close_in_an_equal_split_keep_it_equal() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]),
        b,
    );
    layout.splice_beside_focused(UnattachedPane::for_test(c), Direction::Horizontal, None);
    assert_eq!(widths(&layout, &[a, b, c]), vec![32, 33, 33]);
    layout.focus(c);

    let detached = layout.close_focused().expect("three panes");

    assert_eq!(detached.pane_id(), c);
    assert_eq!(
        layout.tree(),
        &width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)])
    );
    assert_eq!(layout.focused(), b);
}

#[test]
fn a_perpendicular_member_counts_as_one_share_of_an_equal_split() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)]),
        a,
    );

    layout.splice_beside_focused(UnattachedPane::for_test(d), Direction::Horizontal, None);

    assert_eq!(widths(&layout, &[a, d, b, c]), vec![32, 33, 33, 33]);
}

#[test]
fn close_focused_collapses_the_parent_onto_the_sibling() {
    let [a, b] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(height_split_of_two(a, b), a);
    let detached = layout.close_focused().expect("two panes");
    assert_eq!(detached.pane_id(), a);
    assert_eq!(layout.tree(), &LayoutTree::Leaf(b));
    assert_eq!(layout.focused(), b);
}

#[test]
fn close_focused_moves_focus_to_the_neighbor_subtree_leftmost_leaf() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)]),
        a,
    );
    let detached = layout.close_focused().expect("three panes");
    assert_eq!(detached.pane_id(), a);
    assert_eq!(layout.tree(), &height_split_of_two(b, c));
    assert_eq!(layout.focused(), b);
}

#[test]
fn close_focused_refuses_a_sole_pane() {
    let [a] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::new(UnattachedPane::for_test(a));
    assert_eq!(layout.close_focused().err(), Some(SinglePane));
    assert_eq!(layout.tree(), &LayoutTree::Leaf(a));
    assert_eq!(layout.focused(), a);
}

#[test]
fn a_collapse_into_a_split_of_the_same_direction_joins_it() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);

    let detached = layout.close_focused().expect("four panes");

    assert_eq!(detached.pane_id(), b);
    assert_eq!(layout.tree(), &width_split_of_three(a, c, d));
    assert_eq!(layout.focused(), c);
}

#[test]
fn a_collapse_into_a_resized_split_keeps_every_seam_where_it_was() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    layout.focus(a);
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 10);
    assert_eq!(widths(&layout, &[a, c, d]), vec![59, 19, 20]);
    layout.focus(b);

    let detached = layout.close_focused().expect("four panes");

    assert_eq!(detached.pane_id(), b);
    // Each seam keeps its fraction of the split. The split now has one more
    // seam, so one column less to share, and `a` ends a column sooner.
    assert_eq!(widths(&layout, &[a, c, d]), vec![58, 20, 20]);
}

#[test]
fn a_collapse_into_a_resized_split_before_its_last_member_keeps_every_seam_where_it_was() {
    let [a, b, c, d, e] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![
            LayoutTree::Leaf(a),
            height_split(vec![
                LayoutTree::Leaf(b),
                width_split(vec![LayoutTree::Leaf(c), LayoutTree::Leaf(d)]),
            ]),
            LayoutTree::Leaf(e),
        ]),
        a,
    );
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 10);
    assert_eq!(widths(&layout, &[a, c, d, e]), vec![42, 11, 11, 33]);
    layout.focus(b);

    let detached = layout.close_focused().expect("five panes");

    assert_eq!(detached.pane_id(), b);
    let LayoutTree::Split(split) = layout.tree() else {
        panic!("four panes stay split");
    };
    assert_eq!(
        split.members(),
        &[a, c, d, e].map(LayoutTree::Leaf),
        "the collapsed split joins its parent"
    );
    // Each seam keeps its fraction of the split. The split now has one more
    // seam, so one column less to share, every seam lands a column sooner
    // and `e` takes the column left over.
    assert_eq!(widths(&layout, &[a, c, d, e]), vec![41, 11, 11, 34]);
}

#[test]
fn a_layout_without_some_panes_is_the_one_closing_each_of_them_leaves() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 10);
    layout.focus(b);

    let without = layout.without(|pid| pid == b || pid == d);

    for closed in [b, d] {
        layout.focus(closed);
        let _detached = layout.close_focused().expect("more than one pane");
    }
    assert_eq!(without, Some((layout.tree().clone(), c)));
}

#[test]
fn a_layout_without_every_pane_is_none() {
    let [a, b] = hume_core::fresh_ids();
    let layout = FocusedLayout::from_parts(height_split_of_two(a, b), a);
    assert_eq!(layout.without(|_| true), None);
}
