//! Position queries on an unwrapped line, which scan it and store nothing.

use super::*;

/// How many cells the store holds for `line`, read after the map that
/// filled it is gone.
fn stored_graphemes(store: &PaneLineStore, line: ContentLine) -> usize {
    store
        .find(line)
        .map_or(0, |i| store.entry(i).format.graphemes.len())
}

/// Whether `line` has an entry that was never laid out: the state a no-wrap
/// line sits in when only its block shape was ever asked for.
fn is_unformatted(store: &PaneLineStore, line: ContentLine) -> bool {
    store
        .find(line)
        .is_some_and(|i| !store.entry(i).format.laid_out)
}

/// One unwrapped line far longer than any query needs to scan. Pure ASCII, so
/// column == char offset and the expected answers are plain arithmetic.
fn long_unwrapped_line() -> Rope {
    Rope::from_str(&("a".repeat(70_000) + "\n"))
}

#[test]
fn locate_on_an_unwrapped_line_stores_no_cells() {
    let rope = long_unwrapped_line();
    let providers = ProviderSet::new();
    let mut s = PaneLineStore::new();
    let mut dlm = map(&rope, WrapMode::None, &providers, &mut s);

    assert_eq!(
        dlm.locate(at(&rope, 60_000)).1,
        dc(60_000),
        "pure ASCII: column equals char offset"
    );

    // Dropping the map releases its borrow of the store, letting the test
    // read what the store holds, rather than anything `DisplayLineMap`
    // reports about itself.
    drop(dlm);
    assert_eq!(stored_graphemes(&s, ContentLine::new(0)), 0);
}

#[test]
fn char_at_on_an_unwrapped_line_stores_no_cells() {
    let rope = long_unwrapped_line();
    let providers = ProviderSet::new();
    let mut s = PaneLineStore::new();
    let mut dlm = map(&rope, WrapMode::None, &providers, &mut s);

    assert_eq!(
        dlm.char_at(
            DisplayLinePos::new(ContentLine::new(0), 0),
            dc(60_000),
            DisplayColTarget::Cell
        ),
        at(&rope, 60_000)
    );

    drop(dlm);
    assert_eq!(stored_graphemes(&s, ContentLine::new(0)), 0);
}

/// A position query leaves the window's layout as the render pass cut it.
#[test]
fn a_query_outside_the_window_keeps_the_windowed_layout() {
    let rope = long_unwrapped_line();
    let providers = ProviderSet::new();
    let mut s = PaneLineStore::new();
    let mut dlm =
        map(&rope, WrapMode::None, &providers, &mut s).with_h_window(Some(dc(100)..dc(180)));
    let pos = DisplayLinePos::new(ContentLine::new(0), 0);
    let rendered = dlm.render_display_line(pos);
    let window: Vec<u32> = rendered.graphemes[rendered.display_line.graphemes.clone()]
        .iter()
        .map(|g| g.display_col.get())
        .collect();
    assert_eq!(window, (100..180).collect::<Vec<_>>());

    assert_eq!(dlm.locate(at(&rope, 60_000)).1, dc(60_000));
    assert_eq!(
        dlm.char_at(pos, dc(5), DisplayColTarget::Cell),
        at(&rope, 5)
    );

    drop(dlm);
    assert_eq!(stored_graphemes(&s, ContentLine::new(0)), 80);
}

#[test]
fn queries_at_different_offsets_and_columns_each_scan_afresh() {
    let rope = long_unwrapped_line();
    let providers = ProviderSet::new();
    let mut s = PaneLineStore::new();
    let mut dlm = map(&rope, WrapMode::None, &providers, &mut s);

    assert_eq!(dlm.locate(at(&rope, 3)).1, dc(3));
    assert_eq!(dlm.locate(at(&rope, 50)).1, dc(50));
    let (pos, _) = dlm.locate(at(&rope, 3));
    assert_eq!(
        dlm.char_at(pos, dc(40), DisplayColTarget::Cell),
        at(&rope, 40)
    );
}

#[test]
fn locate_display_line_answers_without_formatting_in_no_wrap() {
    let rope = long_unwrapped_line();
    let mut providers = ProviderSet::new();
    providers.add_decoration_source(Box::new(VirtualLineBlock::uniform(
        Side::Before,
        ContentLine::new(0),
        2,
        "V",
    )));
    let mut s = PaneLineStore::new();
    let mut dlm = map(&rope, WrapMode::None, &providers, &mut s);

    assert_eq!(
        dlm.locate_display_line(at(&rope, 5)),
        DisplayLinePos::new(ContentLine::new(0), 2),
        "the line's own display line sits after the two Before display lines above it"
    );

    // The entry exists (`block` built its shape) but carries no format at
    // all, which is exactly the claim: the display line came from the breakdown.
    drop(dlm);
    assert!(
        is_unformatted(&s, ContentLine::new(0)),
        "a no-wrap display line comes from the block breakdown, with no formatting"
    );
}

#[test]
fn locate_display_line_agrees_with_locate_in_both_wrap_modes() {
    // `locate` is the reference here. The claim *is* that the two agree, and
    // `locate`'s own answers are pinned separately by the `locate_*` tests
    // above.
    //
    // "a\n\nébc\n" covers an empty line, a line with Before display lines above it,
    // and a multi-byte grapheme. The text end past the last `\n` is not a
    // cluster start, so neither function can be asked about it.
    let rope = Rope::from_str("a\n\nébc\n");
    let mut providers = ProviderSet::new();
    providers.add_decoration_source(Box::new(VirtualLineBlock::uniform(
        Side::Before,
        ContentLine::new(1),
        2,
        "V",
    )));

    for wrap in [WrapMode::None, WrapMode::Soft { width: 2 }] {
        let mut s = PaneLineStore::new();
        let mut dlm = map(&rope, wrap, &providers, &mut s);
        for offset in 0..rope.len_chars() {
            // `locate_display_line` first, so it has to be right without a previous
            // `locate` having warmed the scratch.
            let pos = dlm.locate_display_line(at(&rope, offset));
            let via_locate = dlm.locate(at(&rope, offset)).0;
            assert_eq!(pos, via_locate, "{wrap:?}, offset {offset}");
        }
    }
}
