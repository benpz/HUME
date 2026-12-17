// core:help end to end, against a small manual staged in the runtime: what a
// name finds, where the help pane opens, and following links inside it.
// Every expected line is found in the fixture page by its text.

use super::*;

const COMMAND_MODE: &str = "# Command mode

## Files

| Command | Effect |
|---------|--------|
| `:w`, `:write` | Save |
| `:w <path>` | Save as |
| `:w!` | Save, forcing |
| `:wa`, `:write-all` | Save every buffer |
| `:theme <name>` | Load a theme |
| `:sort` | Sort the selections |
| `:sort -r`, `:sort --reverse` | Sort them in reverse |
";

const SETTINGS: &str = "# Settings

| Option | Type | Default | Effect |
|---|---|---|---|
| `theme` | string | `sand` | The theme |
| `wrap-mode` | string | `word` | How lines wrap; see [Files](command-mode.md#files) |

## Statusline

| Element | Description |
|---|---|
| `\"Mode\"` | The mode |
";

const DEFAULT_KEYS: &str = "# Default Keys

| Key | Command | Effect |
|---|---|---|
| `w` | `select-next-word` | Select a word |
";

const DEMO: &str = "# core:demo

## Configuration

| Option | Type | Default | Effect |
|---|---|---|---|
| `'mode` | symbol | `'a` | The mode |
";

/// Every name the fixture defines, each place counted once.
const NAMES: usize = 10;

struct Help {
    ed: Editor,
    _guard: RuntimeDirs,
    _tmp: tempfile::TempDir,
}

/// An editor on `input`, `cols` by `rows` cells, with `core:help` loaded and
/// the fixture manual staged when `manual` is set.
fn help_editor(input: &str, cols: u16, rows: u16, manual: bool) -> Help {
    help_editor_on(editor_from(input), cols, rows, manual)
}

/// [`help_editor`] on a file `abc`, which `:q` on a help page can go back
/// to, as it skips a scratch.
fn help_editor_on_file(cols: u16, rows: u16) -> (Help, tempfile::TempPath) {
    let (ed, file) = editor_with_file("-[a]>bc\n", "abc\n");
    (help_editor_on(ed, cols, rows, true), file)
}

fn help_editor_on(mut ed: Editor, cols: u16, rows: u16, manual: bool) -> Help {
    let guard = RuntimeDirs::new();
    copy_core_plugin_files(&guard, "stdlib");
    copy_core_plugin_files(&guard, "help");
    if manual {
        let root = guard.runtime.path().join("manual");
        for (page, text) in [
            ("reference/command-mode.md", COMMAND_MODE),
            ("reference/settings.md", SETTINGS),
            ("reference/default-keys.md", DEFAULT_KEYS),
            ("core-plugins/demo.md", DEMO),
        ] {
            let path = root.join(page);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    ed.state.dirs = guard.dirs();
    ed.resize_terminal(cols, rows);
    run(
        &mut ed,
        tmp.path(),
        "(load-plugin! \"core:stdlib\")\n(load-plugin! \"core:help\")",
    );
    ed.settle();
    Help {
        ed,
        _guard: guard,
        _tmp: tmp,
    }
}

fn help(ed: &mut Editor, line: &str) {
    type_cmd(ed, line);
    ed.settle();
}

/// The focused buffer's text.
fn shown(ed: &Editor) -> String {
    ed.state
        .buffers
        .get(ed.focused_buffer_id())
        .text()
        .to_string()
}

/// The focused pane's cursor line, 0-based.
fn cursor_line(ed: &Editor) -> usize {
    let head = ed.current_view().primary().head().offset().index();
    shown(ed).chars().take(head).filter(|&c| c == '\n').count()
}

/// The 0-based line of `page` that starts with `prefix`.
fn line_of(page: &str, prefix: &str) -> usize {
    page.lines()
        .position(|line| line.starts_with(prefix))
        .unwrap_or_else(|| panic!("no line starts with {prefix}"))
}

fn tab_panes(ed: &Editor) -> Vec<hume_core::PaneId> {
    ed.view.focused_layout().tree().leaves()
}

fn picker_rows(ed: &Editor) -> Vec<String> {
    let picker = ed.state.input.picker().expect("a picker is open");
    picker
        .window(picker.total_len())
        .map(str::to_string)
        .collect()
}

#[test]
fn a_name_and_its_alias_land_on_the_same_row() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);
    let row = line_of(COMMAND_MODE, "| `:w`, `:write`");

    help(&mut h.ed, ":help write");
    assert_eq!(shown(&h.ed), COMMAND_MODE);
    assert_eq!(cursor_line(&h.ed), row);

    help(&mut h.ed, ":help w");
    assert!(
        h.ed.state.input.picker().is_none(),
        "the variant rows below `:w` and the key table are no second place"
    );
    assert_eq!(shown(&h.ed), COMMAND_MODE);
    assert_eq!(cursor_line(&h.ed), row);
}

#[test]
fn h_is_short_for_help() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);

    help(&mut h.ed, ":h write");

    assert_eq!(shown(&h.ed), COMMAND_MODE, "{:?}", error_log(&h.ed));
    assert_eq!(
        cursor_line(&h.ed),
        line_of(COMMAND_MODE, "| `:w`, `:write`")
    );
}

#[test]
fn a_name_twice_in_one_row_is_one_place() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);

    help(&mut h.ed, ":help sort");

    assert!(
        h.ed.state.input.picker().is_none(),
        "{:?}",
        picker_rows(&h.ed)
    );
    assert_eq!(cursor_line(&h.ed), line_of(COMMAND_MODE, "| `:sort`"));
}

#[test]
fn a_name_in_two_places_opens_a_picker_of_both() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);

    help(&mut h.ed, ":help theme");

    let rows = picker_rows(&h.ed);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows.iter().any(|row| row.contains("Command mode")),
        "{rows:?}"
    );
    assert!(rows.iter().any(|row| row.contains("Settings")), "{rows:?}");
}

#[test]
fn an_option_and_an_element_are_found_without_their_quotes() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);

    help(&mut h.ed, ":help mode");
    assert_eq!(shown(&h.ed), DEMO);
    assert_eq!(cursor_line(&h.ed), line_of(DEMO, "| `'mode`"));

    help(&mut h.ed, ":help Mode");
    assert_eq!(shown(&h.ed), SETTINGS);
    assert_eq!(cursor_line(&h.ed), line_of(SETTINGS, "| `\"Mode\"`"));
}

#[test]
fn a_picker_row_shows_its_page_in_italics() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);

    help(&mut h.ed, ":help theme");
    frame(&mut h.ed, 200, 61);

    assert_eq!(
        picker_rows(&h.ed),
        ["theme  (Command mode)", "theme  (Settings)"]
    );
    assert_picker_styles(
        &mut h.ed,
        &[
            (None, &[(7, 21, "markup.italic", None)][..]),
            (None, &[(7, 17, "markup.italic", None)][..]),
        ],
    );
}

#[test]
fn an_unknown_name_is_an_error() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);

    help(&mut h.ed, ":help nope");

    assert!(
        has_error(&h.ed, "no manual entry for nope"),
        "{:?}",
        error_log(&h.ed)
    );
}

#[test]
fn a_bare_cursor_opens_a_picker_of_every_name() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);

    help(&mut h.ed, ":help");

    assert_eq!(picker_rows(&h.ed).len(), NAMES);
}

#[test]
fn a_selection_is_looked_up() {
    let mut h = help_editor("-[write]> it\n", 200, 61, true);

    help(&mut h.ed, ":help");

    assert_eq!(shown(&h.ed), COMMAND_MODE);
    assert_eq!(
        cursor_line(&h.ed),
        line_of(COMMAND_MODE, "| `:w`, `:write`")
    );
}

#[test]
fn help_opens_in_a_stacked_split_and_reuses_its_pane() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);
    let first = h.ed.view.focused_pane();

    help(&mut h.ed, ":help write");
    let help_pane = h.ed.view.focused_pane();
    assert_eq!(tab_panes(&h.ed).len(), 2);
    let size = h.ed.state.pane_size(&h.ed.view, help_pane);
    assert_eq!(size.width(), 200, "stacked, even in a wide pane: {size:?}");
    assert!(size.height() < 50, "stacked: {size:?}");

    h.ed.state.focus.set_for_test(&mut h.ed.view, first);
    help(&mut h.ed, ":help wa");
    assert_eq!(tab_panes(&h.ed).len(), 2, "the help pane is reused");
    assert_eq!(h.ed.view.focused_pane(), help_pane, "and focused");
    assert_eq!(cursor_line(&h.ed), line_of(COMMAND_MODE, "| `:wa`"));
}

#[test]
fn q_on_the_help_pane_closes_it() {
    let (mut h, _file) = help_editor_on_file(200, 61);
    let file = h.ed.focused_buffer_id();
    help(&mut h.ed, ":help write");
    assert_eq!(tab_panes(&h.ed).len(), 2, "setup");

    help(&mut h.ed, ":q");

    assert_eq!(tab_panes(&h.ed).len(), 1, "{:?}", error_log(&h.ed));
    assert_eq!(h.ed.focused_buffer_id(), file);
}

/// A pane too small to split shows the page itself, and `:q` takes it back
/// to the file.
#[test]
fn help_shows_in_a_pane_too_small_to_split() {
    let (mut h, _file) = help_editor_on_file(80, 7);
    let file = h.ed.focused_buffer_id();
    frame(&mut h.ed, 80, 7);

    help(&mut h.ed, ":help write");
    assert_eq!(tab_panes(&h.ed).len(), 1);
    assert_eq!(shown(&h.ed), COMMAND_MODE, "{:?}", error_log(&h.ed));

    help(&mut h.ed, ":q");
    assert_eq!(h.ed.focused_buffer_id(), file);
}

#[test]
fn a_link_is_followed_and_history_goes_back_and_forward() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);
    let wrap_row = line_of(SETTINGS, "| `wrap-mode`");
    let files = line_of(COMMAND_MODE, "## Files");

    help(&mut h.ed, ":help wrap-mode");
    assert_eq!(cursor_line(&h.ed), wrap_row);
    press(&mut h.ed, "f[");
    h.ed.feed_event(key_enter());
    h.ed.settle();
    assert_eq!(shown(&h.ed), COMMAND_MODE, "{:?}", error_log(&h.ed));
    assert_eq!(cursor_line(&h.ed), files);

    h.ed.feed_event(key_ctrl('o'));
    h.ed.settle();
    assert_eq!(shown(&h.ed), SETTINGS);
    assert_eq!(cursor_line(&h.ed), wrap_row);

    h.ed.feed_event(key_ctrl('i'));
    h.ed.settle();
    assert_eq!(shown(&h.ed), COMMAND_MODE);
    assert_eq!(cursor_line(&h.ed), files);
}

#[test]
fn a_missing_manual_is_an_error() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, false);

    help(&mut h.ed, ":help write");

    assert!(
        has_error(&h.ed, "the manual is missing"),
        "{:?}",
        error_log(&h.ed)
    );
}

/// Every link the pages `:help` reads hold, outside code, names a page of
/// the compiled manual and, with an anchor, one of its headings.
#[test]
fn every_link_of_the_lookup_pages_names_a_page_and_heading() {
    let guard = RuntimeDirs::new();
    copy_core_plugin_files(&guard, "stdlib");
    let manual = Path::new(env!("CARGO_MANIFEST_DIR")).join("../runtime/manual");
    copy_tree(&manual, &guard.runtime.path().join("manual"));
    let probe = r##"(include "../help/lib/index.scm")
(include "../help/lib/links.scm")
(define (targets page)
  (append-map
    (lambda (line)
      (filter (lambda (target) (and target (not (help/external? target))))
              (map (lambda (span) (help/link-at line (car span)))
                   (string-matches (help/without-code line) help/link-pattern))))
    (help/page-lines page)))
(define (broken? page target)
  (guard (e (#t #t))
    (and (string-contains target "#") (zero? (cdr (help/link-place page target))))))
(define-typed-command! "check-links" ""
  (lambda (pane page)
    (let* ([links (map (lambda (t) (cons page t)) (targets page))]
           [broken (filter (lambda (link) (broken? (car link) (cdr link))) links)])
      (log! 'info (string-append (number->string (length links)) " links; broken:"
                                 (string-join (map (lambda (link) (string-append (car link) " " (cdr link)))
                                                   broken)
                                              ", "))))))"##;
    write_core_plugin(&guard, "help-probe", probe);
    copy_core_plugin_files(&guard, "help");
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>bc\n");
    ed.state.dirs = guard.dirs();
    run(
        &mut ed,
        tmp.path(),
        "(load-plugin! \"core:stdlib\")\n(load-plugin! \"core:help-probe\")",
    );
    let mut checked = 0;
    let mut broken = Vec::new();
    for folder in ["reference", "core-plugins"] {
        for entry in std::fs::read_dir(manual.join(folder)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            type_cmd(&mut ed, &format!(":check-links {folder}/{name}"));
            ed.settle();
            let report = ed.state.status_msg.text().unwrap_or_default().to_owned();
            let (count, page_broken) = report
                .split_once(" links; broken:")
                .unwrap_or_else(|| panic!("{name}: {report:?} {:?}", error_log(&ed)));
            checked += count.parse::<usize>().unwrap();
            if !page_broken.is_empty() {
                broken.push(page_broken.to_owned());
            }
        }
    }
    assert!(
        broken.is_empty(),
        "links naming no page or heading: {broken:?}"
    );
    assert!(checked > 100, "{checked} links checked");
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// With `core:markdown` loaded, its keymap joins the help buffer's, and
/// `Enter`, `Ctrl-o` and `Ctrl-i` still move through help.
#[test]
fn help_keys_work_with_core_markdown_loaded() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);
    copy_core_plugin_files(&h._guard, "markdown");
    run(&mut h.ed, h._tmp.path(), "(load-plugin! \"core:markdown\")");
    h.ed.settle();
    let files = line_of(COMMAND_MODE, "## Files");

    help(&mut h.ed, ":help wrap-mode");
    press(&mut h.ed, "f[");
    h.ed.feed_event(key_enter());
    h.ed.settle();
    assert_eq!(shown(&h.ed), COMMAND_MODE, "{:?}", error_log(&h.ed));
    assert_eq!(cursor_line(&h.ed), files);

    h.ed.feed_event(key_ctrl('o'));
    h.ed.settle();
    assert_eq!(shown(&h.ed), SETTINGS);

    h.ed.feed_event(key_ctrl('i'));
    h.ed.settle();
    assert_eq!(cursor_line(&h.ed), files);
}

/// Closing the help pane keeps the `[help]` buffer open, shown nowhere:
/// `:help` opens a new pane on it.
#[test]
fn help_opens_again_after_its_pane_is_closed() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);
    help(&mut h.ed, ":help write");
    h.ed.execute_keymap_command("pane-close", Count::UNTYPED, false);
    h.ed.settle();
    assert_eq!(tab_panes(&h.ed).len(), 1, "setup: the help pane is closed");

    help(&mut h.ed, ":help wa");

    assert_eq!(shown(&h.ed), COMMAND_MODE, "{:?}", error_log(&h.ed));
    assert_eq!(cursor_line(&h.ed), line_of(COMMAND_MODE, "| `:wa`"));
}

#[test]
fn the_fold_keys_do_nothing_in_a_help_page() {
    let mut h = help_editor("-[a]>bc\n", 200, 61, true);
    help(&mut h.ed, ":help write");

    for keys in ["zc", "zo", "zt", "zC", "zO"] {
        press(&mut h.ed, keys);
        h.ed.settle();
        assert_eq!(
            h.ed.state.status_msg.text(),
            Some("help: folds stay open in a help page"),
            "{keys}: {:?}",
            error_log(&h.ed)
        );
    }
}
