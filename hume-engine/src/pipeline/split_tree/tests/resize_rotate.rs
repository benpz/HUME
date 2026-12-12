use super::*;

#[test]
fn rotate_forward_moves_each_pane_one_place_along_its_split() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), b);

    assert_eq!(layout.rotate_focused(Rotation::Forward, 1), Ok(()));

    assert_eq!(layout.tree(), &width_split_of_three(c, a, b));
    assert_eq!(layout.focused(), b, "focus stays on the pane it was on");
}

#[test]
fn rotate_keeps_each_place_s_size_in_a_resized_row() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), a);
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 9);
    let member_rects = |layout: &FocusedLayout| {
        rects(layout.tree(), AREA)
            .into_iter()
            .map(|(_, r)| r)
            .collect::<Vec<_>>()
    };
    let before = member_rects(&layout);

    assert_eq!(layout.rotate_focused(Rotation::Forward, 1), Ok(()));

    assert_eq!(member_rects(&layout), before);
    assert_eq!(rect_of(layout.tree(), c, AREA), before[0]);
}

#[test]
fn rotate_backward_moves_each_pane_one_place_back_along_its_split() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), b);
    assert_eq!(layout.rotate_focused(Rotation::Backward, 1), Ok(()));
    assert_eq!(layout.tree(), &width_split_of_three(b, c, a));
}

#[test]
fn rotate_by_a_count_moves_each_pane_that_many_places() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut forward = FocusedLayout::from_parts(width_split_of_four(a, b, c, d), a);
    assert_eq!(forward.rotate_focused(Rotation::Forward, 2), Ok(()));
    assert_eq!(forward.tree(), &width_split_of_four(c, d, a, b));

    let mut backward = FocusedLayout::from_parts(width_split_of_four(a, b, c, d), a);
    assert_eq!(backward.rotate_focused(Rotation::Backward, 3), Ok(()));
    assert_eq!(backward.tree(), &width_split_of_four(d, a, b, c));
}

#[test]
fn rotate_by_the_member_count_leaves_the_split_unchanged() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), a);
    assert_eq!(layout.rotate_focused(Rotation::Forward, 3), Ok(()));
    assert_eq!(layout.tree(), &width_split_of_three(a, b, c));
}

#[test]
fn rotate_moves_a_perpendicular_split_as_one_member() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)]),
        a,
    );

    assert_eq!(layout.rotate_focused(Rotation::Forward, 1), Ok(()));

    assert_eq!(
        layout.tree(),
        &width_split(vec![height_split_of_two(b, c), LayoutTree::Leaf(a)])
    );
}

#[test]
fn rotate_inside_a_perpendicular_split_rotates_only_that_split() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)]),
        b,
    );

    assert_eq!(layout.rotate_focused(Rotation::Forward, 1), Ok(()));

    assert_eq!(
        layout.tree(),
        &width_split(vec![LayoutTree::Leaf(a), height_split_of_two(c, b)])
    );
}

#[test]
fn rotate_two_levels_below_a_perpendicular_split_rotates_only_the_innermost_split() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    layout.focus(c);

    assert_eq!(layout.rotate_focused(Rotation::Forward, 1), Ok(()));

    assert_eq!(
        layout.tree(),
        width_split_around_a_height_split_holding_a_width_split(a, b, d, c).tree()
    );
}

#[test]
fn rotate_refuses_a_sole_pane() {
    let [a] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::new(UnattachedPane::for_test(a));
    assert_eq!(layout.rotate_focused(Rotation::Forward, 1), Err(SinglePane));
    assert_eq!(layout.tree(), &LayoutTree::Leaf(a));
}

#[test]
fn growing_a_pane_takes_cells_from_the_next_one_only() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), b);
    assert_eq!(widths(&layout, &[a, b, c]), vec![32, 33, 33]);

    resize(&mut layout, Direction::Horizontal, Resize::Grow, 5);

    assert_eq!(widths(&layout, &[a, b, c]), vec![32, 38, 28]);
}

#[test]
fn resizing_the_last_pane_moves_the_seam_before_it() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), c);

    resize(&mut layout, Direction::Horizontal, Resize::Grow, 3);
    assert_eq!(widths(&layout, &[a, b, c]), vec![32, 30, 36]);

    resize(&mut layout, Direction::Horizontal, Resize::Shrink, 7);
    assert_eq!(widths(&layout, &[a, b, c]), vec![32, 37, 29]);
}

#[test]
fn a_resize_stops_at_the_neighbor_s_minimum_size() {
    let [a, b] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(
        width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]),
        a,
    );

    resize(&mut layout, Direction::Horizontal, Resize::Grow, 1000);
    assert_eq!(widths(&layout, &[a, b]), vec![89, 10]);

    assert_eq!(
        layout.resize_focused(AREA, true, Direction::Horizontal, Resize::Grow, 1),
        Err(ResizeRefused::AtLimit)
    );
    resize(&mut layout, Direction::Horizontal, Resize::Shrink, 1000);
    assert_eq!(widths(&layout, &[a, b]), vec![10, 89]);
}

#[test]
fn a_perpendicular_member_shrinks_no_further_than_its_widest_minimum() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    layout.focus(a);

    resize(&mut layout, Direction::Horizontal, Resize::Grow, 1000);

    // The height split's bottom member needs two 10-column panes and a seam.
    assert_eq!(widths(&layout, &[a, b, c, d]), vec![78, 21, 10, 10]);
}

/// `c` keeps 15 of the inner width split's 49 usable columns. At a height
/// split width `w` it gets `⌊(w − 1) · 15 / 49⌋` columns, which stays at
/// least 10 down to `w = 34`, leaving `a` 99 − 34 columns.
#[test]
fn a_resize_stops_where_a_pane_of_a_resized_nested_split_reaches_its_minimum() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    layout.focus(c);
    resize(&mut layout, Direction::Horizontal, Resize::Shrink, 9);
    assert_eq!(widths(&layout, &[c, d]), vec![15, 34], "setup");
    layout.focus(a);

    resize(&mut layout, Direction::Horizontal, Resize::Grow, 1000);

    assert_eq!(widths(&layout, &[a, c, d]), vec![65, 10, 23]);
}

#[test]
fn dragging_a_divider_stops_where_a_pane_of_a_resized_nested_split_reaches_its_minimum() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    layout.focus(c);
    resize(&mut layout, Direction::Horizontal, Resize::Shrink, 9);
    let mut seams = Vec::new();
    layout.tree().collect_seams_into(AREA, &mut seams);
    let outer = seams
        .iter()
        .find(|seam| seam.rect == Rect::new(49, 0, 1, 50))
        .expect("setup: the divider beside a");

    assert_eq!(
        layout.move_seam(outer.handle, AREA, true, Position::new(90, 7)),
        Ok(())
    );

    assert_eq!(widths(&layout, &[a, c, d]), vec![65, 10, 23]);
    seams.clear();
    layout.tree().collect_seams_into(AREA, &mut seams);
    assert!(
        seams
            .iter()
            .any(|seam| seam.rect == Rect::new(65, 0, 1, 50))
    );
}

/// Every split, resize and divider drag on a few layouts, equal and placed,
/// nested on either axis: afterwards each pane is at least 10 columns by 3
/// rows, or no smaller than it was.
#[test]
fn no_split_resize_or_drag_shrinks_a_pane_below_its_minimum() {
    let ids: [PaneId; 12] = hume_core::fresh_ids();
    let [a, b, c, d, new, five @ ..] = ids;
    let layouts: [&dyn Fn() -> FocusedLayout; 4] = [
        &|| FocusedLayout::from_parts(width_split_of_three(a, b, c), a),
        &|| {
            let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
            layout.focus(c);
            resize(&mut layout, Direction::Horizontal, Resize::Shrink, 9);
            layout
        },
        &|| {
            let mut layout = FocusedLayout::from_parts(
                height_split(vec![
                    LayoutTree::Leaf(a),
                    width_split(vec![LayoutTree::Leaf(b), height_split_of_two(c, d)]),
                ]),
                c,
            );
            resize(&mut layout, Direction::Vertical, Resize::Shrink, 7);
            layout
        },
        &|| {
            let mut layout = width_split_around_a_height_split_holding_five(five);
            resize(&mut layout, Direction::Horizontal, Resize::Shrink, 10);
            layout
        },
    ];
    let keeps_minimums = |before: &[(PaneId, Rect)], after: &[(PaneId, Rect)], what: &str| {
        for &(pid, now) in after {
            let was = before.iter().find(|&&(p, _)| p == pid).map(|&(_, r)| r);
            let width_ok = now.width >= 10 || was.is_some_and(|was| now.width >= was.width);
            let height_ok = now.height >= 3 || was.is_some_and(|was| now.height >= was.height);
            assert!(
                width_ok && height_ok,
                "{what}: {pid:?} was {was:?}, is {now:?}"
            );
        }
    };
    let axes = [Direction::Horizontal, Direction::Vertical];
    for make in layouts {
        let panes = make().tree().leaves();
        for &pane in &panes {
            for axis in axes {
                for how in [Resize::Grow, Resize::Shrink] {
                    let mut layout = make();
                    let before = rects(layout.tree(), AREA);
                    layout.focus(pane);
                    let _ = layout.resize_focused(AREA, true, axis, how, 1000);
                    let what = format!("resize {pane:?} {axis:?} {how:?}");
                    keeps_minimums(&before, &rects(layout.tree(), AREA), &what);
                }
                let mut layout = make();
                let before = rects(layout.tree(), AREA);
                layout.focus(pane);
                if layout.split_fits(AREA, true, axis, None) {
                    layout.splice_beside_focused(UnattachedPane::for_test(new), axis, None);
                }
                let what = format!("split {pane:?} {axis:?}");
                keeps_minimums(&before, &rects(layout.tree(), AREA), &what);
            }
        }
        let mut seams = Vec::new();
        make().tree().collect_seams_into(AREA, &mut seams);
        for seam in seams {
            for to in [Position::new(0, 0), Position::new(99, 49)] {
                let mut layout = make();
                let before = rects(layout.tree(), AREA);
                layout
                    .move_seam(seam.handle, AREA, true, to)
                    .expect("a seam of the layout");
                let what = format!("drag {:?} to {to:?}", seam.rect);
                keeps_minimums(&before, &rects(layout.tree(), AREA), &what);
            }
        }
    }
}

#[test]
fn a_split_whose_share_lands_on_a_seam_is_refused() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), b);
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 5);
    let share = SplitShare::from_bits(std::num::NonZeroU32::MIN);

    assert!(!layout.split_fits(AREA, true, Direction::Horizontal, Some(share)));
}

#[test]
fn a_resize_moves_a_seam_of_the_innermost_split_holding_the_pane() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    let wa = widths(&layout, &[a])[0];
    layout.focus(c);

    resize(&mut layout, Direction::Horizontal, Resize::Grow, 4);

    assert_eq!(widths(&layout, &[a])[0], wa);
    assert_eq!(widths(&layout, &[c, d]), vec![28, 21]);
}

/// `a | (b over five panes side by side)`, focused on `a`.
fn width_split_around_a_height_split_holding_five(ids: [PaneId; 7]) -> FocusedLayout {
    let [a, b, row @ ..] = ids;
    FocusedLayout::from_parts(
        width_split(vec![
            LayoutTree::Leaf(a),
            height_split(vec![
                LayoutTree::Leaf(b),
                width_split(row.map(LayoutTree::Leaf).to_vec()),
            ]),
        ]),
        a,
    )
}

#[test]
fn growing_a_pane_never_shrinks_a_pane_inside_it() {
    let ids: [PaneId; 7] = hume_core::fresh_ids();
    let [a, inside @ ..] = ids;
    let mut layout = width_split_around_a_height_split_holding_five(ids);
    resize(&mut layout, Direction::Horizontal, Resize::Shrink, 1);
    let before = widths(&layout, &inside);

    let resized = layout.resize_focused(AREA, true, Direction::Horizontal, Resize::Shrink, 1);

    assert_eq!(resized, Ok(()));
    assert_eq!(widths(&layout, &[a]), vec![47]);
    let after = widths(&layout, &inside);
    assert!(
        before.iter().zip(&after).all(|(was, now)| now >= was),
        "{before:?} became {after:?}"
    );
}

/// A 120-column screen: `a` gets 59 of the 119 columns left by the seam,
/// and the row of five gets the other 60 less its four seams.
const WIDE: Rect = Rect {
    x: 0,
    y: 0,
    width: 120,
    height: 30,
};

#[test]
fn narrowing_a_pane_widens_one_pane_of_the_row_beside_it_per_column() {
    let ids: [PaneId; 7] = hume_core::fresh_ids();
    let [a, _, row @ ..] = ids;
    let mut layout = width_split_around_a_height_split_holding_five(ids);
    assert_eq!(widths_in(WIDE, &layout, &[a]), vec![59]);
    assert_eq!(widths_in(WIDE, &layout, &row), vec![11, 11, 11, 11, 12]);

    for step in 1..=12 {
        let before = widths_in(WIDE, &layout, &row);
        let resized = layout.resize_focused(WIDE, true, Direction::Horizontal, Resize::Shrink, 1);

        assert_eq!(resized, Ok(()), "step {step}");
        assert_eq!(
            widths_in(WIDE, &layout, &[a]),
            vec![59 - step],
            "step {step}"
        );
        let after = widths_in(WIDE, &layout, &row);
        let gains: Vec<i32> = before
            .iter()
            .zip(&after)
            .map(|(&was, &now)| i32::from(now) - i32::from(was))
            .collect();
        assert_eq!(
            gains.iter().filter(|&&gain| gain == 1).count(),
            1,
            "step {step}: {gains:?}"
        );
        assert!(
            gains.iter().all(|&gain| gain >= 0),
            "step {step}: {gains:?}"
        );
    }
    assert_eq!(widths_in(WIDE, &layout, &row), vec![13, 13, 14, 14, 14]);
}

#[test]
fn widening_a_pane_stops_when_every_pane_of_the_row_beside_it_is_at_its_minimum() {
    let ids: [PaneId; 7] = hume_core::fresh_ids();
    let [a, _, row @ ..] = ids;
    let mut layout = width_split_around_a_height_split_holding_five(ids);

    let resized = layout.resize_focused(WIDE, true, Direction::Horizontal, Resize::Grow, 40);

    assert_eq!(resized, Ok(()));
    // Five 10-column panes and their four seams leave `a` 119 - 54 columns.
    assert_eq!(widths_in(WIDE, &layout, &row), vec![10; 5]);
    assert_eq!(widths_in(WIDE, &layout, &[a]), vec![65]);
    assert_eq!(
        layout.resize_focused(WIDE, true, Direction::Horizontal, Resize::Grow, 1),
        Err(ResizeRefused::AtLimit)
    );
}

#[test]
fn a_resize_with_no_split_on_its_axis_is_refused() {
    let [a, b] = hume_core::fresh_ids();
    let mut sole = FocusedLayout::new(UnattachedPane::for_test(a));
    assert_eq!(
        sole.resize_focused(AREA, true, Direction::Horizontal, Resize::Grow, 1),
        Err(ResizeRefused::NoNeighbor)
    );
    let mut stacked = FocusedLayout::from_parts(height_split_of_two(a, b), a);
    assert_eq!(
        stacked.resize_focused(AREA, true, Direction::Horizontal, Resize::Grow, 1),
        Err(ResizeRefused::NoNeighbor)
    );
}

#[test]
fn equalize_spreads_every_seam_evenly_again() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let mut layout = width_split_around_a_height_split_holding_a_width_split(a, b, c, d);
    let equal = layout.tree().clone();
    resize(&mut layout, Direction::Vertical, Resize::Grow, 5);
    layout.focus(a);
    resize(&mut layout, Direction::Horizontal, Resize::Grow, 5);

    layout.equalize();

    assert_eq!(layout.tree(), &equal);
}

#[test]
fn moving_a_seam_lands_it_on_the_cell_and_moves_no_other() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), a);
    let mut seams = Vec::new();
    layout.tree().collect_seams_into(AREA, &mut seams);
    assert_eq!(seams.len(), 2);

    assert_eq!(
        layout.move_seam(seams[1].handle, AREA, true, Position::new(80, 7)),
        Ok(())
    );

    assert_eq!(rect_of(layout.tree(), c, AREA).x, 81);
    assert_eq!(widths(&layout, &[a, b, c]), vec![32, 47, 19]);
}

#[test]
fn a_seam_handle_does_not_resolve_between_panes_that_are_not_adjacent() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), b);
    let mut seams = Vec::new();
    layout.tree().collect_seams_into(AREA, &mut seams);
    layout
        .rotate_focused(Rotation::Backward, 1)
        .expect("three panes");

    assert_eq!(
        layout.move_seam(seams[0].handle, AREA, true, Position::new(40, 7)),
        Err(StaleSeam)
    );
}
