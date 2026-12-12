use super::*;

#[test]
fn layout_tree_leaf_returns_single_rect() {
    let tree = LayoutTree::Leaf(PaneId::default());
    assert_eq!(
        rects(&tree, Rect::new(0, 0, 80, 24)),
        vec![(PaneId::default(), Rect::new(0, 0, 80, 24))]
    );
}

#[test]
fn an_equal_pair_gives_the_seam_and_the_odd_cell_after_the_first_half() {
    // 100 columns: 1 for the seam, 99 left, the first half rounds down.
    let [a, b] = hume_core::fresh_ids();
    let tree = width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]);
    let area = Rect::new(0, 0, 100, 50);
    assert_eq!(
        rects(&tree, area),
        vec![(a, Rect::new(0, 0, 49, 50)), (b, Rect::new(50, 0, 50, 50))]
    );
    let mut seams = Vec::new();
    tree.collect_seams_into(area, &mut seams);
    assert_eq!(seams.len(), 1);
    assert_eq!(seams[0].rect, Rect::new(49, 0, 1, 50));
    assert_eq!(seams[0].direction(), Direction::Horizontal);
}

#[test]
fn an_equal_height_split_divides_the_height() {
    let [a, b] = hume_core::fresh_ids();
    assert_eq!(
        rects(&height_split_of_two(a, b), Rect::new(0, 0, 100, 50)),
        vec![
            (a, Rect::new(0, 0, 100, 24)),
            (b, Rect::new(0, 25, 100, 25))
        ]
    );
}

#[test]
fn without_dividers_members_tile_edge_to_edge() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut out = Vec::new();
    width_split_of_three(a, b, c).collect_rects_into(Rect::new(10, 5, 100, 40), false, &mut out);
    assert_eq!(
        out,
        vec![
            (a, Rect::new(10, 5, 33, 40)),
            (b, Rect::new(43, 5, 33, 40)),
            (c, Rect::new(76, 5, 34, 40)),
        ]
    );
}

#[test]
fn an_equal_width_split_and_its_seams_tile_the_area_within_a_cell_of_each_other() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let tree = width_split_of_four(a, b, c, d);
    let area = Rect::new(3, 0, 101, 10);
    let panes = rects(&tree, area);
    let mut seams = Vec::new();
    tree.collect_seams_into(area, &mut seams);

    let mut x = area.x;
    for (k, (_, pane)) in panes.iter().enumerate() {
        assert_eq!(pane.x, x, "member {k} starts where the last cell ended");
        x += pane.width;
        if let Some(seam) = seams.get(k) {
            assert_eq!(seam.rect.x, x, "seam {k} follows member {k}");
            x += 1;
        }
    }
    assert_eq!(x, area.right());
    let widths: Vec<u16> = panes.iter().map(|(_, r)| r.width).collect();
    let (min, max) = (
        widths.iter().copied().fold(u16::MAX, u16::min),
        widths.iter().copied().fold(0, u16::max),
    );
    assert!(max - min <= 1, "widths {widths:?}");
}

#[test]
fn a_zero_area_gives_empty_rects() {
    let [a, b] = hume_core::fresh_ids();
    let tree = width_split(vec![LayoutTree::Leaf(a), LayoutTree::Leaf(b)]);
    for (_, pane) in rects(&tree, Rect::new(0, 0, 0, 0)) {
        assert_eq!(pane.width, 0);
    }
    let mut seams = Vec::new();
    tree.collect_seams_into(Rect::new(0, 0, 0, 0), &mut seams);
    assert!(seams.is_empty());
}

#[test]
fn layout_tree_collect_appends_without_clearing() {
    let tree = LayoutTree::Leaf(PaneId::default());
    let mut out = vec![(PaneId::default(), Rect::new(99, 99, 1, 1))]; // pre-existing entry
    tree.collect_rects_into(Rect::new(0, 0, 80, 24), true, &mut out);
    assert_eq!(out.len(), 2); // appended, not replaced
}

#[test]
fn find_rect_matches_collect_rects_into_for_each_pane() {
    // A 4th id from the same slotmap as id_a/id_b/id_c (never inserted into
    // the tree below). Per `pane_ids`'s own doc, a *fresh* map's first key can
    // coincide with another fresh map's first key, so "unknown" must come
    // from this same call, not a separate one.
    let [id_a, id_b, id_c, unknown] = hume_core::fresh_ids();
    let tree = width_split(vec![
        LayoutTree::Leaf(id_a),
        height_split_of_two(id_b, id_c),
    ]);
    let area = Rect::new(0, 0, 100, 50);

    for (pid, expected_rect) in rects(&tree, area) {
        assert_eq!(
            tree.find_rect(pid, area, true),
            Some(expected_rect),
            "find_rect must agree with collect_rects_into for {pid:?}"
        );
    }
    assert_eq!(tree.find_rect(unknown, area, true), None);
}

#[test]
fn collect_seams_leaf_has_no_seams() {
    let tree = LayoutTree::Leaf(PaneId::default());
    let mut out = Vec::new();
    tree.collect_seams_into(Rect::new(0, 0, 80, 24), &mut out);
    assert!(out.is_empty());
}

#[test]
fn collect_seams_yields_one_seam_between_each_two_members() {
    let [a, b, c, d] = hume_core::fresh_ids();
    let tree = width_split(vec![
        LayoutTree::Leaf(a),
        height_split_of_two(b, c),
        LayoutTree::Leaf(d),
    ]);
    let mut out = Vec::new();
    tree.collect_seams_into(Rect::new(0, 0, 100, 100), &mut out);
    let directions: Vec<Direction> = out.iter().map(Seam::direction).collect();
    assert_eq!(
        directions,
        vec![
            Direction::Horizontal,
            Direction::Horizontal,
            Direction::Vertical
        ]
    );
}

/// `contains_leaf` must recurse through splits, so a leaf nested two levels
/// down is still found.
#[test]
fn contains_leaf_finds_a_leaf_at_any_depth() {
    let [a, b, c, missing] = hume_core::fresh_ids();
    let tree = width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)]);
    assert!(tree.contains_leaf(a));
    assert!(tree.contains_leaf(c));
    assert!(!tree.contains_leaf(missing));
}

/// `into_detached` must recurse through splits and yield a token for every
/// nested leaf, not just the top level.
#[test]
fn into_detached_yields_one_token_per_leaf() {
    let [a, b, c] = hume_core::fresh_ids();
    let tree = width_split(vec![LayoutTree::Leaf(a), height_split_of_two(b, c)]);
    let ids: Vec<PaneId> = tree
        .into_detached()
        .into_iter()
        .map(|d| d.pane_id())
        .collect();
    assert_eq!(ids.len(), 3);
    for expected in [a, b, c] {
        assert!(ids.contains(&expected));
    }
}

#[test]
fn leaves_collects_every_pane_in_a_split_tree() {
    let [a, b, c] = hume_core::fresh_ids();
    let mut layout = FocusedLayout::new(UnattachedPane::for_test(a));
    layout.splice_beside_focused(UnattachedPane::for_test(b), Direction::Horizontal, None);
    layout.splice_beside_focused(UnattachedPane::for_test(c), Direction::Vertical, None);
    let tree = layout.tree();

    // Order-independent: `leaves` promises a depth-first walk, not a
    // specific one, and `PaneId` has no `Ord` to sort by.
    let out: std::collections::HashSet<_> = tree.leaves().into_iter().collect();
    assert_eq!(out, std::collections::HashSet::from([a, b, c]));
}

#[test]
fn leaves_of_a_sole_leaf_is_just_itself() {
    let [a] = hume_core::fresh_ids();
    let tree = LayoutTree::Leaf(a);

    assert_eq!(tree.leaves(), vec![a]);
}
