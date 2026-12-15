//! What one frame costs on very long lines: the scroll pass and the render
//! at 200x60, on minified JSON with wrapping off and on, the cursor at the
//! line's start (on its opening `{`, then one char right of it) and at its
//! end. Further rows search `,`, put a selection on each of 200 members
//! (the frame alone, then a `j`/`k` before it), show three long lines
//! scrolled to their ends, a line of double-width chars, a line under the
//! syntax size limit with its highlights and fold column, and a line of
//! Markdown whose delimiters and link targets are concealed. That line sits
//! below the cursor's, which would reveal it: with wrapping off, under a line
//! as long whose end the cursor is on, so the scan reaches its end too.
//! The `quote_pair` group times `m a "` and `m i "`, alternating, on the
//! line under the syntax size limit, from one string and from 200, and
//! `m a "` from outside any string, which finds none.

use criterion::{Criterion, criterion_group, criterion_main};
use hume_editor::testing::{Keys, LONG_LINE_MARKS, LongLineBench, LongLineSample};

const M: usize = 1_000_000;

const WRAPS: [(&str, bool); 2] = [("wrap_off", false), ("wrap_on", true)];

/// A cursor row's id suffix and the keys that put the cursor there.
const CURSORS: [(&str, &str); 3] = [
    ("start_on_bracket", ""),
    ("start_off_bracket", "l"),
    ("line_end", "gl"),
];

fn json(lines: usize, chars: usize) -> LongLineSample {
    LongLineSample::Json { lines, chars }
}

fn bench_long_line(c: &mut Criterion) {
    let root = tempfile::tempdir().expect("a temp dir");
    test_fixtures::install_fixture_grammars(&root.path().join("data/grammars"), &["json"]);
    let mut group = c.benchmark_group("long_line");
    group.sample_size(10);
    let mut row = |id: String, sample, wrap, syntax, keys: &str| {
        let mut bench = LongLineBench::new(root.path(), sample, wrap, syntax, keys);
        group.bench_function(id, |b| b.iter(|| bench.frame()));
    };

    for (wrap_name, wrap) in WRAPS {
        for (size_name, chars) in [("1M", M), ("5M", 5 * M)] {
            for (cursor_name, keys) in CURSORS {
                row(
                    format!("frame/{wrap_name}/{size_name}/{cursor_name}"),
                    json(1, chars),
                    wrap,
                    false,
                    keys,
                );
            }
        }
        row(
            format!("frame/{wrap_name}/5M/searched"),
            json(1, 5 * M),
            wrap,
            false,
            "/,<ret>",
        );
        row(
            format!("frame/{wrap_name}/900K/syntax"),
            json(1, 900_000),
            wrap,
            true,
            "",
        );
    }
    row(
        "frame/wrap_off/3x2M/line_end".into(),
        json(3, 2 * M),
        false,
        false,
        "gl",
    );
    row(
        "frame/wrap_off/1M_cjk/line_end".into(),
        LongLineSample::Cjk { chars: M },
        false,
        false,
        "gl",
    );

    row(
        "frame/wrap_off/1M_markdown/below_line_end".into(),
        LongLineSample::Markdown { lead: M, chars: M },
        false,
        false,
        "gl",
    );
    row(
        "frame/wrap_on/1M_markdown/below_cursor".into(),
        LongLineSample::Markdown { lead: 0, chars: M },
        true,
        false,
        "",
    );

    let mut bench = LongLineBench::new(root.path(), json(2, M), false, false, "xsQ<ret>");
    assert_eq!(bench.selection_count(), LONG_LINE_MARKS);
    group.bench_function("frame/wrap_off/1M/200_selections", |b| {
        b.iter(|| bench.frame());
    });
    group.bench_function("j_then_frame/wrap_off/1M/200_selections", |b| {
        b.iter(|| bench.j_or_k_then_frame());
    });

    group.finish();
}

fn bench_quote_pair(c: &mut Criterion) {
    let root = tempfile::tempdir().expect("a temp dir");
    test_fixtures::install_fixture_grammars(&root.path().join("data/grammars"), &["json"]);
    let mut group = c.benchmark_group("quote_pair");
    group.sample_size(10);
    let around = Keys::parse("ma\"");
    let inner = Keys::parse("mi\"");
    for (id, keys, selections) in [
        ("900K/1_selection", "/Q<ret>", 1),
        ("900K/200_selections", "xsQ<ret>", LONG_LINE_MARKS),
    ] {
        let mut bench = LongLineBench::new(root.path(), json(1, 900_000), false, true, keys);
        assert_eq!(bench.selection_count(), selections);
        bench.press(&around);
        assert_eq!(bench.primary_text(), "\"Q\"");
        bench.press(&inner);
        assert_eq!(bench.primary_text(), "Q");
        let mut flip = false;
        group.bench_function(id, |b| {
            b.iter(|| {
                flip = !flip;
                bench.press(if flip { &around } else { &inner });
            });
        });
    }
    let mut bench = LongLineBench::new(root.path(), json(1, 900_000), false, true, "/:<ret>");
    bench.press(&around);
    assert_eq!(bench.primary_text(), ":");
    group.bench_function("900K/outside_strings", |b| b.iter(|| bench.press(&around)));
    group.finish();
}

criterion_group!(benches, bench_long_line, bench_quote_pair);
criterion_main!(benches);
