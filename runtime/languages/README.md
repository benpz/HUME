# `runtime/languages/`

The language scripts HUME ships. A buffer that takes a language runs `<language>.scm` from here,
then the user's own from `languages/` beside `init.scm`. The language data in
`../scheme/languages/` is something else: generated records that HUME reads and never runs.

A script runs as HUME's own code, so what it sets gives way to a plugin's value and to the user's
script, hook or `:set buffer`. It still beats the user's *global* option, because a buffer option
beats a global one. So a script sets only what the language or its standard tools dictate, never a
matter of taste. None sets `indent-width`: that would undo a user's `(set-option! "indent-width" 4)`.

| Languages | Option | Why |
|---|---|---|
| `make` | `indent-style` `"hard"` | `make` rejects a recipe line indented with spaces |
| `go`, `gomod`, `gowork` | `indent-style` `"hard"` | the Go tools format with tabs |
| `yaml`, `docker-compose`, `github-action`, `gitlab-ci`, `woodpecker-ci`, `helm` | `indent-style` `"soft"` | YAML forbids tabs in indentation |
| `elm`, `nim`, `fsharp` | `indent-style` `"soft"` | the compiler rejects tabs |
| `css`, `scss`, `less` | `word-chars` `"-"` | `-` is part of an identifier |
| `scheme`, `racket`, `common-lisp`, `elisp`, `clojure`, `fennel`, `hy`, `janet`, `yuck` | `word-chars` `"-!$%&*+/<=>?"` | they are part of a symbol |

- `"soft"` is HUME's default. Those scripts are for a user who sets `"hard"` globally.
- The Lisp value leaves out `@`, `~` and `^`, which some of these languages read as syntax in front of
  a symbol (`,@x`, `~x`, `^x`), and `.` and `:`, which separate names.
- Languages with the same settings share one file: the others `include` it. `include` takes a path
  from the folder of the file it is in.

`SHIPPED` in `hume-editor/src/editor/tests/language_scripts.rs` lists every script here with the
value it sets, so a new script needs a row there.
