use super::*;
use crate::pipeline::{FocusedLayout, LayoutTree};

/// The dividers drawn between `tree`'s panes within a 100×100 area.
fn seams_of(tree: LayoutTree) -> Vec<Seam> {
    let focus = tree.leaves()[0];
    let mut seams = Vec::new();
    FocusedLayout::from_parts(tree, focus).shown_seams_into(Rect::new(0, 0, 100, 100), &mut seams);
    seams
}

#[test]
fn focused_seam_segment_full_overlap_horizontal_adjacency() {
    // Two panes side by side with a 1-display_col seam between them at x=49.
    // Each pane spans the seam's full height, so the highlighted segment
    // is the whole seam.
    let seam = Rect::new(49, 0, 1, 50);
    let left_pane = Rect::new(0, 0, 49, 50);
    let right_pane = Rect::new(50, 0, 50, 50);
    assert_eq!(focused_seam_segment(seam, left_pane), Some(seam));
    assert_eq!(focused_seam_segment(seam, right_pane), Some(seam));
}

#[test]
fn focused_seam_segment_full_overlap_vertical_adjacency() {
    // Two panes stacked with a 1-row seam between them at y=24. Each
    // pane spans the seam's full width, so the highlighted segment is
    // the whole seam.
    let seam = Rect::new(0, 24, 100, 1);
    let top_pane = Rect::new(0, 0, 100, 24);
    let bottom_pane = Rect::new(0, 25, 100, 25);
    assert_eq!(focused_seam_segment(seam, top_pane), Some(seam));
    assert_eq!(focused_seam_segment(seam, bottom_pane), Some(seam));
}

#[test]
fn focused_seam_segment_none_for_non_adjacent_pane() {
    // A 3-pane row: a | seam | b | seam | c. The first seam does not
    // touch the third pane.
    let first_seam = Rect::new(32, 0, 1, 50);
    let pane_c = Rect::new(66, 0, 34, 50);
    assert_eq!(focused_seam_segment(first_seam, pane_c), None);
}

#[test]
fn focused_seam_segment_partial_for_shared_seam() {
    // A over B|C: A spans the full width; the horizontal seam below A
    // is shared by B (left half) and C (right half). Focusing B or C
    // should only highlight the half of the seam above that pane, not
    // the whole seam.
    let seam = Rect::new(0, 24, 100, 1);
    let pane_b = Rect::new(0, 25, 50, 25);
    let pane_c = Rect::new(50, 25, 50, 25);
    assert_eq!(
        focused_seam_segment(seam, pane_b),
        Some(Rect::new(0, 24, 50, 1)),
        "focusing B highlights only the left half of the shared seam"
    );
    assert_eq!(
        focused_seam_segment(seam, pane_c),
        Some(Rect::new(50, 24, 50, 1)),
        "focusing C highlights only the right half of the shared seam"
    );
}

#[test]
fn focused_seam_segment_full_for_full_width_pane_above_shared_seam() {
    // Same seam as above, but focusing A (the full-width pane on the
    // other side) still highlights the entire seam.
    let seam = Rect::new(0, 24, 100, 1);
    let pane_a = Rect::new(0, 0, 100, 24);
    assert_eq!(focused_seam_segment(seam, pane_a), Some(seam));
}

// ── focused_pane_corners ─────────────────────────────────────────────

#[test]
fn focused_pane_corners_interior_pane_yields_all_four() {
    // A pane at (5, 5, 10, 10) has its corners one cell diagonally outside
    // each corner: top-left (4,4), top-right (15,4), bottom-left (4,15),
    // bottom-right (15,15). Expected values derived from the geometry
    // (pane.x-1, pane.y-1) etc., independent of the helper.
    let pane = Rect::new(5, 5, 10, 10);
    let corners = focused_pane_corners(pane);
    assert_eq!(corners[0], Some((4, 4)), "top-left");
    assert_eq!(corners[1], Some((15, 4)), "top-right");
    assert_eq!(corners[2], Some((4, 15)), "bottom-left");
    assert_eq!(corners[3], Some((15, 15)), "bottom-right");
}

#[test]
fn focused_pane_corners_at_screen_origin_drops_origin_corners() {
    // A pane flush with the top-left screen edge has no seam above its
    // top edge or to the left of its left edge (the screen edge carries
    // no seam), so every corner touching one of those edges is `None`;
    // only the bottom-right corner, bounded by seams on both sides,
    // survives.
    let pane = Rect::new(0, 0, 10, 10);
    let corners = focused_pane_corners(pane);
    assert_eq!(corners[0], None, "top-left off-origin on both axes");
    assert_eq!(corners[1], None, "top-right off-origin on y");
    assert_eq!(corners[2], None, "bottom-left off-origin on x");
    assert_eq!(corners[3], Some((10, 10)), "bottom-right");
}

// ── junction_glyph ───────────────────────────────────────────────────

#[test]
fn junction_glyph_resolves_every_reachable_mask() {
    // Expected glyphs derived by hand from the compass-bit meaning of
    // each mask, independent of `junction_glyph`'s own match arms.
    assert_eq!(junction_glyph(ARM_N | ARM_S), "│", "vertical line");
    assert_eq!(junction_glyph(ARM_E | ARM_W), "─", "horizontal line");
    assert_eq!(
        junction_glyph(ARM_E | ARM_S | ARM_W),
        "┬",
        "horizontal line with a downward stem"
    );
    assert_eq!(
        junction_glyph(ARM_N | ARM_E | ARM_W),
        "┴",
        "horizontal line with an upward stem"
    );
    assert_eq!(
        junction_glyph(ARM_N | ARM_E | ARM_S),
        "├",
        "vertical line with a rightward stem"
    );
    assert_eq!(
        junction_glyph(ARM_N | ARM_S | ARM_W),
        "┤",
        "vertical line with a leftward stem"
    );
    assert_eq!(
        junction_glyph(ARM_N | ARM_E | ARM_S | ARM_W),
        "┼",
        "full cross"
    );
}

// ── collect_seam_arms ────────────────────────────────────────────────

#[test]
fn collect_seam_arms_t_junction() {
    // A over (B|C): the seam below A meets the seam between B and C in a
    // T. The height split's 100 rows leave 99 to the panes, landing the
    // horizontal seam at row 49; the 100-wide width split below it lands
    // its vertical seam at column 49.
    let [a, b, c] = hume_core::fresh_ids();
    let tree = LayoutTree::split(
        Direction::Vertical,
        vec![
            LayoutTree::Leaf(a),
            LayoutTree::split(
                Direction::Horizontal,
                vec![LayoutTree::Leaf(b), LayoutTree::Leaf(c)],
            ),
        ],
    );
    let seams = seams_of(tree);

    let mut arms = FxHashMap::default();
    collect_seam_arms(&seams, &mut arms);

    // The B|C seam starts one row below the A|BC seam, so it contributes
    // a southward arm to the cell where it meets the horizontal line.
    assert_eq!(arms.get(&(49, 49)), Some(&ARM_S));
}

#[test]
fn collect_seam_arms_cross_junction() {
    // (A|D) over (B|C), both width splits equal so their vertical seams
    // land in the same column (49). The horizontal seam between them is
    // sandwiched by both, producing a full cross.
    let [a, b, c, d] = hume_core::fresh_ids();
    let tree = LayoutTree::split(
        Direction::Vertical,
        vec![
            LayoutTree::split(
                Direction::Horizontal,
                vec![LayoutTree::Leaf(a), LayoutTree::Leaf(d)],
            ),
            LayoutTree::split(
                Direction::Horizontal,
                vec![LayoutTree::Leaf(b), LayoutTree::Leaf(c)],
            ),
        ],
    );
    let seams = seams_of(tree);

    let mut arms = FxHashMap::default();
    collect_seam_arms(&seams, &mut arms);

    // The top row's seam ends just above the crossing (northward arm);
    // the bottom row's seam starts just below it (southward arm).
    assert_eq!(arms.get(&(49, 49)), Some(&(ARM_N | ARM_S)));
}

#[test]
fn junction_glyph_at_t_and_cross_scenarios_matches_collect_seam_arms() {
    // Integration check bridging the two unit-tested pieces: feed real
    // arms-map output through `junction_glyph` and confirm the resolved
    // glyphs match what a human reading the layout would expect.
    let [a, b, c] = hume_core::fresh_ids();
    let t_tree = LayoutTree::split(
        Direction::Vertical,
        vec![
            LayoutTree::Leaf(a),
            LayoutTree::split(
                Direction::Horizontal,
                vec![LayoutTree::Leaf(b), LayoutTree::Leaf(c)],
            ),
        ],
    );
    let seams = seams_of(t_tree);
    let mut arms = FxHashMap::default();
    collect_seam_arms(&seams, &mut arms);
    // The A|BC seam is horizontal (Direction::Vertical), base E|W.
    let base = ARM_E | ARM_W;
    let mask = base | arms.get(&(49, 49)).copied().unwrap_or(0);
    assert_eq!(junction_glyph(mask), "┬");
}
