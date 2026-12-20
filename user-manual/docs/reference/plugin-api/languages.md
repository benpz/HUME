# Languages & Syntax

Every call here follows the Plugin API's [Conventions](../plugin-api.md#conventions).

| Call | Effect |
|------|--------|
| `define-language!` | `(define-language! name [exts] [globs] [shebangs])`{.sig} Define a language, or replace how an existing one is detected. `exts`, `globs` and `shebangs` are lists of strings that default to `'()`: file extensions without the leading dot, glob patterns matched against the end of a file's path, and the names of the interpreters a file's first line may run. Of two definitions from the same rank, the first wins and the later is ignored with a warning |
| `configure-language!` | `(configure-language! name [#:roots files] [#:language-id id] [#:comment-tokens tokens] [#:block-comment-tokens pairs])`{.sig} Set a defined language's project root markers, language server identifier and comment tokens. See [Configuring a language](#configuring-a-language) |
| `bundled-languages` | `(bundled-languages)`{.sig} Every language HUME ships language data for, sorted |
| `register-grammar!` | `(register-grammar! name grammar-path symbol highlights-path [#:injections path] [#:textobjects path] [#:indents path] [#:context path] [#:folds path] [#:locals path])`{.sig} Register an already-compiled tree-sitter grammar for language `name`. `grammar-path` is the path of the grammar's library, `symbol` the C symbol that library exposes, as a string, and `highlights-path` the path of its highlight query. Each keyword is the path of one more query file. Of two grammars from the same rank, the later replaces the earlier. See [Registering a grammar](#registering-a-grammar) |
| `language-has-grammar?` | `(language-has-grammar? name)`{.sig} `#t` if `name` has a registered grammar that hasn't failed to load |
| `syntax-captures` | `(syntax-captures buffer language query [#:ranges ranges])`{.sig} The matches a tree-sitter `query` finds in the buffer's syntax tree, as a list with one item per match. Each match is a list of `(name start-char end-char)` entries, one per node it captures, `name` being the capture's name without its `@`. See [Syntax captures](#syntax-captures) |
| `parsed-text-captures` | `(parsed-text-captures parsed language query)`{.sig} The matches `query` finds in the text a [text formatter](ui.md#formatting-popup-text) is drawing, as `syntax-captures` returns them for a buffer, over every line. `parsed` is the formatter's second argument, and names that text only while the formatter runs. See [Syntax captures](#syntax-captures) |

[Teach HUME a new language](../../syntax-highlighting.md#teach-hume-a-new-language) shows `define-language!`, `configure-language!` and `register-grammar!` with examples.

## Configuring a language

`configure-language!` takes:

- `#:roots`: the project root markers, a list of file names;
- `#:language-id`: the identifier language servers know the language by, when that differs from `name`;
- `#:comment-tokens`: its line comment tokens, a list of strings;
- `#:block-comment-tokens`: its block comment pairs, a list of `(start . end)` string pairs.

A keyword left out leaves its setting as it is. Values rank as `define-language!`'s definitions do. A `name` no language defines logs an error and changes nothing.

## Registering a grammar

During startup (`init.scm` and the plugins it loads at startup), a grammar `register-grammar!` registers loads the first time a file or an embedded block needs it. At any other time it loads at once, and the call raises if it can't.

## Syntax captures

For `syntax-captures`, `language` is the buffer's own language or one embedded in it, and the query runs over every part of the buffer parsed as it. The tree is first brought up to date with the text, which parses on the spot when the text changed since the last parse.

The order of the result:

- In a match, the entries are sorted by where their node starts. Of two nodes that start together the longer comes first, so a node comes before the nodes inside it.
- The matches are sorted by their first entry in the same way, then by their second, and so on. A match with fewer entries comes before one that begins with the same entries.
- A node two matches capture is in both: `(list (list_item) @item) @list` gives one match per item, each holding the list.
- A pattern that captures no node gives no match.

`(concatenate matches)` gives every entry in one list.

The list is empty for a buffer with no parsed syntax tree yet (one just opened) or larger than `syntax-highlight-max-bytes`.

`ranges` is a list of line ranges, each the shape `viewport-range` returns. With it, a match comes back when the node its pattern is rooted at overlaps the lines of any of them. The match comes with all of its captures, inside the ranges or not, and only once when several ranges reach it. `(buffer-viewport-ranges pane)` gives the lines every pane on the buffer shows.

`syntax-captures` raises if:

- `language` has no grammar;
- the query doesn't compile, or uses a predicate or directive other than `#eq?`, `#match?`, `#any-of?` and their `#not-` and `#any-` forms;
- `ranges` is not a list, or holds a range that is malformed or past the end of the buffer.

`parsed-text-captures` raises if `parsed` names no text, `language` has no grammar, or the query doesn't compile or uses a predicate or directive other than those `syntax-captures` accepts.

## Installed grammars

These calls name the folders where HUME keeps installed grammars, and carry out the steps that install one there. [PLUM](../../core-plugins/plum.md) installs grammars through them, and so can any plugin that fetches grammars its own way. At startup HUME registers the current install of each installed grammar of a language in `(bundled-languages)`, whichever plugin installed it and whether or not that plugin is loaded. The folders are in HUME's data directory, so each call that names one raises when `(data-dir)` is `#f`.

Each language's grammar lives in `(grammar-dir name)`, one folder per install, named by a number. An install folder holds:

- the grammar's compiled library, named `(grammar-library-file name)`;
- its queries under `queries/`: `highlights.scm`, which is required, and any of `injections.scm`, `textobjects.scm`, `indents.scm`, `context.scm`, `folds.scm` and `locals.scm`;
- `manifest.scm`, one list of `(key . value)` pairs. HUME reads `symbol`, the grammar's C symbol as a string. The archives of [treesitter.hume](https://github.com/cvlmtg/treesitter.hume) also carry `name`, `platform` and `tag`, which PLUM checks;
- `checked`, an empty file `mark-grammar-checked!` writes once the grammar has loaded from that folder.

A language's current install is its highest-numbered folder that holds `checked`. A grammar's library stays loaded until HUME exits, and on Windows the folder it was loaded from can't be deleted until then, so an installer never reuses or replaces an install folder. To install a grammar:

1. Put the library and queries into a new folder of `(grammar-dir name)`, named by a number above every name `(grammar-installs name)` returns, and write its `manifest.scm`.
2. Call `(check-grammar! name folder)`. If it raises, delete the folder: without `checked` it is never the grammar.
3. Call `(mark-grammar-checked! folder)`, which makes the folder the current install.
4. Call `(register-installed-grammar! name folder)` so this session uses it.
5. Delete the older installs `grammar-installs` returned. On Windows, a folder whose library this session loaded can't be deleted until HUME restarts.

A call that takes `folder` takes an install folder's path: `(path-join (grammar-dir name) install)` for an install `grammar-installs` names.

| Call | Effect |
|------|--------|
| `grammars-dir` | `(grammars-dir)`{.sig} The folder of every installed grammar, `grammars` in HUME's data directory |
| `grammar-dir` | `(grammar-dir name)`{.sig} The folder of `name`'s installs |
| `grammar-installs` | `(grammar-installs name)`{.sig} The names of `name`'s install folders, oldest first, checked or not. An entry of `(grammar-dir name)` that is not a number is no install |
| `grammar-installed?` | `(grammar-installed? name)`{.sig} `#t` when one of `name`'s installs holds `checked` |
| `installed-grammar-folders` | `(installed-grammar-folders)`{.sig} A `(name . folder)` pair for each installed grammar of a language in `(bundled-languages)`, sorted by name, `folder` its current install |
| `grammar-library-file` | `(grammar-library-file name)`{.sig} The file name of `name`'s library in an install folder: `name` with the platform's library extension (`dylib`, `dll` or `so`) |
| `grammar-query-file` | `(grammar-query-file file)`{.sig} The path of the query file `file` inside an install folder, `queries/` and `file` |
| `grammar-platform` | `(grammar-platform)`{.sig} The platform as a string, `<os>-<arch>` from `platform-os` and `platform-arch`, as treesitter.hume names its archives and manifests |
| `grammar-manifest` | `(grammar-manifest folder)`{.sig} The `manifest.scm` of the install folder `folder`, read as `read-data-file` reads it |
| `grammar-manifest-ref` | `(grammar-manifest-ref manifest key)`{.sig} The value of `key`, a symbol, in a manifest `grammar-manifest` returned. Raises when the manifest has none |
| `check-grammar!` | `(check-grammar! name folder)`{.sig} Load the grammar in the install folder `folder` and compile its queries, registering nothing. Raises when it can't load |
| `mark-grammar-checked!` | `(mark-grammar-checked! folder)`{.sig} Write the `checked` file in the install folder `folder` |
| `register-installed-grammar!` | `(register-installed-grammar! name folder)`{.sig} Register the grammar in the install folder `folder` with `register-grammar!`, passing each query file the folder holds |
