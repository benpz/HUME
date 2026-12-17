# core:help

`:help` shows the user manual's entry for a name in a read-only `[help]` buffer, with the
cursor on the row that defines it. The manual is the only reference: this plugin reads the
pages HUME ships, compiled to plain Markdown, and holds no documentation of its own.

## Usage

```scheme
(load-plugin! "core:stdlib")
(load-plugin! "core:help")
```

- **Depends on:** `core:stdlib`, for the picker keymap, the selection helpers and
  `stdlib/open-externally!`.
- **Activates on:** `:help`, `:h` and its four editor commands (`manifest.scm`).
- **User docs:** [core:help](https://cvlmtg.github.io/HUME/core-plugins/help.html).

## Commands

| Key | Command | Effect |
|---|---|---|
| | `:help [<name>]`, `:h` | Show `name`'s entry, the selected text's, or a picker of every name |
| `Enter` | `help/follow-link` | Follow the link under the cursor in a help page |
| `Ctrl-o` | `help/back` | Show the help page shown before this one |
| `Ctrl-i` | `help/forward` | Show again the page `help/back` left |
| `z c`, `z o`, `z t`, `z C`, `z O` | `help/keep-folds-open` | Leave the page's folds open |

The keys are bound in the `help` keymap, which only the help buffer attaches.

## How it works

### Files

| File | Role |
|---|---|
| `manifest.scm` | Lazy activation on the six commands |
| `plugin.scm` | `:help`, the help buffer, where it opens, its history and keys |
| `lib/index.scm` | Reading the manual: the names its pages define and where |
| `lib/links.scm` | A link under the cursor, its target page, and the heading an anchor names |

### The manual

`runtime/manual/` holds the manual's pages compiled by `scripts/compile-manual.py`: a release
archive gets them from `scripts/stage.sh`, a build from a checkout from
`hume-editor/build.rs`. `:help` raises when the folder is missing.

### Lookup

The index is built on the first lookup and kept for the session. It reads the pages of
`manual/reference/` and `manual/core-plugins/`; guide pages repeat names in their own
tables and stay out. These are the rules a manual page follows for its names to be found:

1. **A name is defined by a table row:** a code span in the row's first cell. A row may
   define several: aliases share the cell separated by commas (`` `:w`, `:write` ``), and
   distinct names sharing one row are joined by `<br>`.
2. **A variant gets its own row, directly below the row it varies:** the same command
   with arguments (`` `:w <path>` ``) or with `!` (`` `:w!` ``), its cell starting with
   the same name. It does not repeat the aliases.
3. **Only a table whose first header is `Command`, `Call`, `Option` or `Element` defines
   names.** A key table (`Key`), a plugin's styling table and the like are skipped, so a
   key such as `w` never shadows the command `:w`.

A code span's name, and a query, read the same way: a leading `:` dropped, the first word
kept, a typed command's trailing `!` dropped, then a leading `'` and surrounding `"`
dropped. So `` `:w <path>` `` and `` `:w!` `` define `w`, `` `'mode` `` defines `mode` and
`` `"Mode"` `` defines `Mode`. Names are case-sensitive.

A name defined twice in one row, or by rows next to each other, is one place, its first
row, so `:help w` lands on `:w` with its variants below it. A name with several places opens a picker of
them; a name with none raises.

### Where help opens

When a pane of the active tab shows the help buffer, that pane is focused and reused.
Otherwise `split-pane!` opens a new pane on the help buffer below the focused pane, so a
page's wide tables keep the full width, and `:q` there closes the pane. A split the pane
is too small for leaves help in the focused pane. A help pane in another tab is left alone.

### Links

`help/follow-link` reads the link under the cursor from the page's text, code spans
masked: an inline link's destination, or an autolink's `<…>`. An `http`, `https` or
`mailto` target opens through `stdlib/open-externally!`. Any other target is a page path
read from the shown page's folder, then an optional `#anchor`.

An anchor is the website's: the heading's text with links reduced to their text,
lowercased, each run of spaces and punctuation one `-`, none at either end, and `_` before
a leading digit. A heading repeated in a page numbers its anchor `-1`, `-2` and so on. An
anchor no heading has opens the page at its top with a warning.

### History

Showing a page while a pane shows the help buffer, by a link or by `:help`, puts the page
left on the back list. Showing any page empties the forward list. A place is a page and the cursor's line.
`help/back` and `help/forward` move between the two lists. Both lists start empty once
the help buffer has been closed.

## Design decisions

- A help page's folds stay open: the help keymap binds the five fold keys to
  `help/keep-folds-open`, which only says so. An unbinding in a buffer's keymap leaves the
  global binding in force, so a binding is what blocks them.

- `Enter` follows a link, not also `g d`: with `core:markdown` loaded, the help buffer, a
  Markdown buffer, gets its keymap too, attached after the `help` keymap and so ahead of
  it, and its `g d` wins. `core:markdown` binds no Normal-mode `Enter`, `Ctrl-o` or
  `Ctrl-i`.

## Known limitations

- The fold keys are blocked as HUME binds them by default. A fold command your
  configuration binds to another key, and a click on a fold caret, still fold a help page.

- `Ctrl-i` reaches `help/forward` only under the kitty keyboard protocol. A legacy
  terminal sends it as `Tab`, which keeps its global binding.
