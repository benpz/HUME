//! What the scripts of a buffer's language add to opening files: the drain
//! that detects each file's language and runs what that queues, timed after
//! the session has opened the files.

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use hume_editor::testing::{LanguageScriptsBench, ScriptsPresent};

/// (files opened at once, their extension). No script ships for JSON.
const OPENED: [(usize, &str); 3] = [(1, "css"), (100, "css"), (100, "json")];

const PRESENT: [(&str, ScriptsPresent); 3] = [
    ("no_scripts", ScriptsPresent::None),
    ("shipped", ScriptsPresent::Shipped),
    ("shipped_and_user", ScriptsPresent::ShippedAndUser),
];

fn bench_language_scripts(c: &mut Criterion) {
    for (count, extension) in OPENED {
        let mut group = c.benchmark_group(format!("language_scripts/{count}_{extension}"));
        group.sample_size(20);
        for (name, present) in PRESENT {
            let dir = tempfile::tempdir().expect("a temp dir");
            let bench = LanguageScriptsBench::new(dir.path(), count, extension, present);
            group.bench_function(BenchmarkId::from_parameter(name), |b| {
                b.iter_batched(
                    || bench.open(),
                    |mut opened| {
                        opened.settle();
                        opened
                    },
                    BatchSize::PerIteration,
                );
            });
        }
        group.finish();
    }
}

criterion_group!(benches, bench_language_scripts);
criterion_main!(benches);
