//! A position query answers the same from a scan of the line, which stores
//! nothing and steps over plain runs, as from the cells of its full layout.

use hume_rope::cluster::ClusterStart;
use hume_rope::lines::{LineWalk, PlainRun};

use super::*;
use crate::display_lines::DisplayColTarget;
use crate::format::probe::{ByteProbe, ColProbe, Probe, ScanSink};

const POLICIES: [DisplayColTarget; 3] = [
    DisplayColTarget::Cell,
    DisplayColTarget::NearestContent,
    DisplayColTarget::NearestInsertionPoint,
];

fn params() -> crate::display_lines::line_store::FormatParams {
    crate::display_lines::line_store::FormatParams {
        wrap: WrapMode::None.resolve(std::num::NonZeroU16::MIN),
        tab_width: 4,
        whitespace: WhitespaceConfig::default(),
    }
}

/// A sink that takes every cluster as its own cell: `S` with no plain runs.
struct NoRuns<S>(S);

impl<S: ScanSink> ScanSink for NoRuns<S> {
    fn done(&self, col: DisplayLineCol) -> bool {
        self.0.done(col)
    }
    fn keeps(&self, col: DisplayLineCol, width: u32) -> bool {
        self.0.keeps(col, width)
    }
    fn keeps_every_cell(&self) -> bool {
        self.0.keeps_every_cell()
    }
    fn plain_limit(&self, _pos: ClusterStart, _col: DisplayLineCol) -> usize {
        0
    }
    fn plain(&mut self, run: &PlainRun, col: DisplayLineCol) {
        self.0.plain(run, col);
    }
    fn text_cluster(&mut self, pos: ClusterStart, col: DisplayLineCol, width: u8) -> bool {
        self.0.text_cluster(pos, col, width)
    }
    fn cells(&mut self, cells: &mut Vec<Grapheme>, texts: &mut String) {
        self.0.cells(cells, texts);
    }
}

/// Line 0 of `rope` scanned into `sink`: the sink, and the column the scan
/// ended at.
fn scanned<S: ScanSink>(
    rope: &Rope,
    inserts: &[InlineInsert],
    conceals: &[Conceal],
    mut sink: S,
) -> (S, DisplayLineCol) {
    let mut scratch = LineFormat::new();
    let end = scan_line(
        rope,
        RopeyLine::new(0),
        &params(),
        inserts,
        conceals,
        &mut sink,
        &mut scratch,
    );
    (sink, end)
}

/// The lines the matrix runs over, each with its inserts and conceals: plain
/// runs broken by a tab, wide and combining clusters, a control char, and
/// every kind of decoration at the line's start, middle and end.
fn corpus() -> Vec<(String, Vec<InlineInsert>, Vec<Conceal>)> {
    let plain = "abcdefghij".repeat(4);
    vec![
        (format!("{plain}\n"), vec![], vec![]),
        ("\n".into(), vec![], vec![]),
        (format!("ab\tc漢d e\u{301}f\u{1}g{plain}\n"), vec![], vec![]),
        (
            format!("{plain}xy\n"),
            vec![
                inline_insert(0, "<<"),
                inline_insert(7, "hint: "),
                inline_insert(42, " end"),
            ],
            vec![],
        ),
        (
            format!("**{plain}__tail\n"),
            vec![inline_insert(20, "::")],
            vec![
                hidden(0, 2),
                replaced(42, 44, "▉▉▉", None),
                inserted(46, "•"),
            ],
        ),
        (
            format!("{plain}\n"),
            vec![],
            vec![hidden(10, 30), inserted(40, "¶")],
        ),
        ("  \t \n".into(), vec![inline_insert(4, "ghost")], vec![]),
    ]
}

#[test]
fn a_scan_answers_every_position_as_the_full_layout_does() {
    for (text, inserts, conceals) in corpus() {
        let rope = Rope::from_str(&text);
        let mut full = LineFormat::new();
        format_buffer_line(
            &rope,
            RopeyLine::new(0),
            &params(),
            None,
            &inserts,
            &conceals,
            &mut full,
        );
        let end = full.graphemes.last().map_or(dc(0), |last| {
            last.display_col.advance_saturating(u32::from(last.width))
        });
        let line_start = LineWalk::new(&rope, RopeyLine::new(0))
            .break_pos()
            .expect("every corpus line ends in a break");
        let line_start = full
            .graphemes
            .first()
            .and_then(|g| g.pos)
            .unwrap_or(line_start);

        let mut positions: Vec<ClusterStart> = LineWalk::new(&rope, RopeyLine::new(0))
            .map(|cluster| cluster.start)
            .collect();
        positions.extend(LineWalk::new(&rope, RopeyLine::new(0)).break_pos());
        let from_layout = |targets: &[ClusterStart]| {
            let mut probe = ByteProbe::new(targets);
            full.graphemes.iter().for_each(|cell| probe.feed(cell));
            probe.finish(end)
        };
        let expected: Vec<_> = positions
            .iter()
            .flat_map(|&pos| from_layout(&[pos]))
            .collect();
        for (i, &pos) in positions.iter().enumerate() {
            let target = &positions[i..=i];
            let (probe, end) = scanned(&rope, &inserts, &conceals, ByteProbe::new(target));
            assert_eq!(
                probe.finish(end),
                [expected[i]],
                "{text:?}: column of {pos:?}"
            );
            let (probe, end) = scanned(&rope, &inserts, &conceals, NoRuns(ByteProbe::new(target)));
            assert_eq!(
                probe.0.finish(end),
                [expected[i]],
                "{text:?}: column of {pos:?}, cluster by cluster"
            );
        }
        let (probe, end) = scanned(&rope, &inserts, &conceals, ByteProbe::new(&positions));
        assert_eq!(
            probe.finish(end),
            expected,
            "{text:?}: every position in one scan"
        );

        let cols: Vec<DisplayLineCol> = (0..=end.get() + 3).map(dc).collect();
        for policy in POLICIES {
            let from_layout = |targets: &[DisplayLineCol]| {
                let mut probe = ColProbe::new(targets, policy);
                full.graphemes.iter().for_each(|cell| probe.feed(cell));
                probe.finish(line_start)
            };
            let expected: Vec<_> = cols.iter().flat_map(|&col| from_layout(&[col])).collect();
            for (i, &col) in cols.iter().enumerate() {
                let target = &cols[i..=i];
                let (probe, _) = scanned(&rope, &inserts, &conceals, ColProbe::new(target, policy));
                assert_eq!(
                    probe.finish(line_start),
                    [expected[i]],
                    "{text:?}: {policy:?} at {col:?}"
                );
                let (probe, _) = scanned(
                    &rope,
                    &inserts,
                    &conceals,
                    NoRuns(ColProbe::new(target, policy)),
                );
                assert_eq!(
                    probe.0.finish(line_start),
                    [expected[i]],
                    "{text:?}: {policy:?} at {col:?}, cluster by cluster"
                );
            }
            let (probe, _) = scanned(&rope, &inserts, &conceals, ColProbe::new(&cols, policy));
            assert_eq!(
                probe.finish(line_start),
                expected,
                "{text:?}: {policy:?}, every column in one scan"
            );
            let descending: Vec<DisplayLineCol> = cols.iter().rev().copied().collect();
            let (probe, _) = scanned(
                &rope,
                &inserts,
                &conceals,
                ColProbe::new(&descending, policy),
            );
            let expected_descending: Vec<_> = expected.iter().rev().copied().collect();
            assert_eq!(
                probe.finish(line_start),
                expected_descending,
                "{text:?}: {policy:?}, every column in one scan, given in descending order"
            );
        }
    }
}

/// A column past the end of a line of plain text lands on its last char:
/// the scan steps over the whole line as one run and still knows where it
/// ended.
#[test]
fn a_column_past_a_plain_line_lands_on_its_last_char() {
    let rope = Rope::from_str("abcdefgh\n");
    let last = LineWalk::new(&rope, RopeyLine::new(0))
        .last()
        .expect("the line has clusters")
        .start;
    let target = [dc(40)];
    let (probe, _) = scanned(
        &rope,
        &[],
        &[],
        ColProbe::new(&target, DisplayColTarget::NearestContent),
    );
    assert_eq!(probe.finish(last), [last]);
    assert_eq!(last.offset().index(), 7);
}

/// A window right of an inline insert 300 columns wide: the text after the
/// insert starts at column 300, so columns 310..330 show chars 10..30.
#[test]
fn an_insert_left_of_the_window_shifts_the_text_by_its_whole_width() {
    let rope = Rope::from_str(&format!("{}\n", "0123456789".repeat(4)));
    let mut fmt = LineFormat::new();
    format_buffer_line(
        &rope,
        RopeyLine::new(0),
        &params(),
        Some(dc(310)..dc(330)),
        &[inline_insert(0, &"x".repeat(300))],
        &[],
        &mut fmt,
    );
    let cells: Vec<(usize, u32)> = fmt
        .graphemes
        .iter()
        .map(|g| (off(g), g.display_col.get()))
        .collect();
    let expected: Vec<(usize, u32)> = (10..30).map(|i| (i, 300 + i as u32)).collect();
    assert_eq!(cells, expected);
}
