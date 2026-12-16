# HUME demo recording assets

`record.sh` records `demo.gif`, a demo of HUME editing real files of this repository. It runs
HUME in a WezTerm window of its own, types the scenes of `scenes.sh` into it, films that window
with `film.swift` and converts the film to a GIF with `ffmpeg`, with a strip below the window
that shows the keys the scenes press. HUME starts with
`--config` and WezTerm with `--config-file`, so recording never touches your real
`~/.config/hume` or WezTerm config.

## Layout

- `record.sh` — starts the demo window, plays `scenes.sh`, films it and writes `demo.gif`. It
  defines the commands the scenes are written in: `type_keys`, `type_prompt`, `type_insert`,
  `press`, `pause`, `screen_shows`, `wait_screen` and `show`, which starts filming. The strip
  shows each key `type_keys` and `press` send on its own, the text `type_prompt` types into a
  prompt or picker as one word, and leaves out what `type_insert` types in Insert mode.
- `scenes.sh` — the recording script. It edits `hume-grid/src/geometry.rs` and, in the last two
  scenes, `user-manual/docs/getting-started.md`. `record.sh` quits HUME with `:qa!` after
  filming stops, so nothing is saved.
- `wezterm.lua` — the demo window's WezTerm config: 110×32 cells of Fira Code, with a title bar
  in the terminal's background colour.
- `film.swift` — films the demo window alone, without the mouse pointer, through macOS's
  ScreenCaptureKit, into a lossless film at 25 frames a second. The window's rounded corners
  come out black, like the title bar. It also stamps the key log `record.sh` writes to its
  stdin with the film's own clock.
- `captions.swift` — turns the stamped key log into the strip's images and the list of when
  each shows, which `ffmpeg` stacks under the film. Keys a pause of 1 s or more apart, or
  text typed in Insert mode, start a new caption.
- `init.scm` — the demo's own config: the core plugins the scenes use, rust-analyzer
  registered from `$PATH`, the git branch in the statusline, and `demo.scm` declared as a lazy
  local file that loads on the first `:demo-toc`.
- `demo.scm` — the plugin scene 7 opens through the file picker, to select its command's
  two-line docstring. `:demo-toc` inserts a bulleted list of links to the page's `##` headings
  above the first one.

## Dependencies

- macOS, with WezTerm installed in `/Applications` and the Fira Code font installed.
- Screen Recording permission (System Settings → Privacy & Security) for the terminal you run
  `record.sh` from.
- The Xcode command-line tools: `record.sh` compiles `film.swift` with `swiftc`.
- A Rust toolchain: `record.sh` runs `cargo build --release` before it opens the window.
- `rust-analyzer` on `$PATH`. It indexes the whole workspace, and the recording waits off-camera
  until the workspace symbol picker lists results.
- The `rust`, `scheme`, `markdown` and `markdown.inline` tree-sitter grammars installed
  (`:plum-install-grammar rust scheme markdown` installs `markdown.inline` with `markdown`).
  The Markdown preview needs both Markdown grammars. A `rust` grammar installed before smart indentation shipped needs
  reinstalling, or the new method in the typing scene is not indented.
- `ffmpeg` (with `ffprobe`, which comes with it) and `jq`.

## Re-recording

From the repo root, with `hume-grid/src/geometry.rs` and `user-manual/docs/getting-started.md`
unchanged (`record.sh` refuses to run otherwise, since their changes would show as git signs):

```sh
tools/demo/record.sh
```

The demo window takes focus. Leave the keyboard and mouse alone until the window closes: the
film shows a hollow cursor once another window has focus.

The first scene picks `Rect`'s definition from the workspace symbol picker with twelve Down
presses, because the picker lists its matches alphabetically and rust-analyzer's fuzzy match
returns other symbols first. A type added to or removed from the workspace whose name contains
the letters of `Rect` in order changes the match count, and `record.sh` then reopens the picker
for five minutes before it stops.
Walk the scenes by hand, recount the row, and update both the count in `rect_matches` and the
Down presses in `scenes.sh`.

To walk the scenes by hand first (recommended before touching timings in `scenes.sh`):

```sh
./target/release/hume --config tools/demo/init.scm hume-grid/src/lib.rs
```

The demo uses your machine's installed tree-sitter grammars (`XDG_DATA_HOME`).
