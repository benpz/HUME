use super::*;

fn shown(layout: &FocusedLayout) -> Vec<(PaneId, Rect)> {
    let mut out = Vec::new();
    layout.shown_rects_into(AREA, true, &mut out);
    out
}

fn shown_seams(layout: &FocusedLayout) -> Vec<Seam> {
    let mut out = Vec::new();
    layout.shown_seams_into(AREA, &mut out);
    out
}

fn zoomed_on_the_middle_of_three() -> ([PaneId; 3], FocusedLayout) {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::from_parts(width_split_of_three(a, b, c), b);
    assert_eq!(layout.toggle_zoom(), Ok(()), "setup: three panes zoom");
    ([a, b, c], layout)
}

#[test]
fn a_zoomed_layout_shows_only_the_focused_pane_over_the_whole_area() {
    let ([a, b, c], layout) = zoomed_on_the_middle_of_three();
    let tiled = width_split_of_three(a, b, c);

    assert!(layout.is_zoomed());
    assert_eq!(shown(&layout), vec![(b, AREA)]);
    assert_eq!(layout.shown_panes(), vec![b]);
    assert!(layout.shows(b));
    assert!(!layout.shows(a), "a hidden pane is not shown");
    assert!(shown_seams(&layout).is_empty());
    assert_eq!(layout.rect_of(b, AREA, true), Some(AREA));
    assert_eq!(
        layout.rect_of(a, AREA, true),
        Some(rect_of(&tiled, a, AREA)),
        "a hidden pane keeps the size it gets back on unzoom"
    );
}

#[test]
fn zooming_twice_shows_the_tiled_layout_again() {
    let ([a, b, c], mut layout) = zoomed_on_the_middle_of_three();

    assert_eq!(layout.toggle_zoom(), Ok(()));

    assert!(!layout.is_zoomed());
    assert_eq!(shown(&layout), rects(&width_split_of_three(a, b, c), AREA));
    assert_eq!(layout.shown_panes(), vec![a, b, c]);
    assert_eq!(shown_seams(&layout).len(), 2);
}

#[test]
fn a_sole_pane_refuses_to_zoom() {
    let [a] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::new(UnattachedPane::for_test(a));
    assert_eq!(layout.toggle_zoom(), Err(SinglePane));
    assert!(!layout.is_zoomed());
}

#[test]
fn every_layout_change_that_goes_through_unzooms() {
    type Change = fn(&mut FocusedLayout, [PaneId; 3]);
    let changes: [(&str, Change); 7] = [
        ("focus another pane", |layout, [a, _, _]| layout.focus(a)),
        ("split", |layout, _| {
            let [new] = hume_core::fresh_ids();
            layout.splice_beside_focused(
                UnattachedPane::for_test(new),
                Direction::Horizontal,
                None,
            );
        }),
        ("close", |layout, _| {
            let _closed = layout.close_focused().expect("three panes close one");
        }),
        ("rotate", |layout, _| {
            assert_eq!(layout.rotate_focused(Rotation::Forward, 1), Ok(()));
        }),
        ("resize", |layout, _| {
            resize(layout, Direction::Horizontal, Resize::Grow, 2);
        }),
        ("equalize", |layout, _| layout.equalize()),
        ("move a seam", |layout, _| {
            let mut seams = Vec::new();
            layout.tree().collect_seams_into(AREA, &mut seams);
            assert_eq!(
                layout.move_seam(seams[0].handle, AREA, true, Position::new(40, 7)),
                Ok(())
            );
        }),
    ];
    for (name, change) in changes {
        let (panes, mut layout) = zoomed_on_the_middle_of_three();
        change(&mut layout, panes);
        assert!(!layout.is_zoomed(), "{name} unzooms");
    }
}

#[test]
fn focusing_the_zoomed_pane_keeps_the_zoom() {
    let ([_, b, _], mut layout) = zoomed_on_the_middle_of_three();
    layout.focus(b);
    assert!(layout.is_zoomed());
}

#[test]
fn a_refused_resize_keeps_the_zoom() {
    let ([_, _, _], mut layout) = zoomed_on_the_middle_of_three();

    assert_eq!(
        layout.resize_focused(AREA, true, Direction::Vertical, Resize::Grow, 1),
        Err(ResizeRefused::NoNeighbor)
    );

    assert!(layout.is_zoomed());
}
