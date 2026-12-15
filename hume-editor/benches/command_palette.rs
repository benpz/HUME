//! What opening `core:pickers`' command palette costs, from the `H` key to
//! the picker holding a row per command, configured by `init.scm.example`
//! with a buffer keymap attached and Extend mode on. Each iteration also
//! closes it with `Esc`.

use criterion::{Criterion, criterion_group, criterion_main};
use hume_editor::testing::CommandPaletteBench;

fn bench_command_palette(c: &mut Criterion) {
    let root = tempfile::tempdir().expect("a temp dir");
    let mut bench = CommandPaletteBench::new(root.path());
    c.bench_function("command_palette/open_then_close", |b| {
        b.iter(|| bench.open_then_close());
    });
}

criterion_group!(benches, bench_command_palette);
criterion_main!(benches);
