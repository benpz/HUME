# Completion

Every call here follows the Plugin API's [Conventions](../plugin-api.md#conventions).

A plugin registers a completion *source*; the editor drives it. A request goes to:

- every source registered for the buffer, on `Ctrl-Space` in Insert mode (the `completion-trigger` editor command);
- the source a trigger character was registered for, when you type that character;
- the source a typed command declared, on the first `Tab` on its argument;
- the source for the shell the `shell` option runs, on the first `Tab` on the `|` prompt.

All answers are ranked together in one menu, each against its own source's token, the word being completed; no source renders its own UI.

[Completion sources](../../writing-plugins/completion.md#completion-sources) has the full walkthrough (a static source, richer items, trigger characters, an asynchronous typed-command argument source) and every option `register-completion-source!` takes. [Hooks](../../writing-plugins/hooks.md) has the `on-trigger-char` and `on-completion-accept` lambda signatures. The per-server variants of the two trigger calls are under [Attachment triggers](../lsp-api.md#attachment-triggers).

`#:complete` on `define-typed-command!` also accepts a built-in source such as `"path"`.

| Call | Effect |
|------|--------|
| `register-completion-source!` | `(register-completion-source! name proc #:target target [#:match kind] [#:priority n] [#:resolve bool] [#:token-chars chars] [#:cancel proc])`{.sig} Register `proc` as completion source `name`, a string. `#:target` is `'buffer` for Insert mode, or `'minibuf` for the `:` and `\|` prompts. HUME calls `proc` with a request id, and `proc` answers with `completion-emit!`. See [Completion sources](#completion-sources) |
| `completion-emit!` | `(completion-emit! id items [#:incomplete bool] [#:more bool] [#:span span] [#:prefix text])`{.sig} Answer request `id` with `items`, a list, or with part of the answer when `#:more` is `#t`. Returns `#f` if the answer was dropped: it was out of date, or the request was already answered without `#:more`. An `id` of `#f` is out of date the same way. See [Completion answers](#completion-answers) |
| `register-shell-dialect!` | `(register-shell-dialect! name #:programs names [#:program-extensions exts] #:parse proc #:write proc)`{.sig} How `Tab` on the `\|` prompt reads and writes a word for the shells `#:programs` names. `#:program-extensions` defaults to `'(".exe")`. See [Shell dialects](#shell-dialects) |
| `shell-word`<br>`shell-word?` | `(shell-word start end command? typed dir open prefix)`{.sig} `(shell-word? v)`{.sig} Build the word a dialect's `#:parse` returns, and tell one from any other value. [Shell dialects](#shell-dialects) lists the fields |
| `shell-word-start`<br>`shell-word-end`<br>`shell-word-command?`<br>`shell-word-typed`<br>`shell-word-dir`<br>`shell-word-open`<br>`shell-word-prefix` | `(shell-word-start word)`{.sig} The field of `word`, a `shell-word`, that each one names |
| `shell/posix-parse`<br>`shell/posix-write` | `(shell/posix-parse input cursor)`{.sig} `(shell/posix-write word name close?)`{.sig} The `#:parse` and `#:write` procedures of the shipped dialect for `sh` and the shells that read words as it does, for a dialect of your own to reuse |
| `shell/fish-parse`<br>`shell/fish-write`<br>`shell/pwsh-parse`<br>`shell/pwsh-write`<br>`shell/cmd-parse`<br>`shell/cmd-write` | The same two procedures for the shipped fish, PowerShell and `cmd` dialects |
| `set-completion-triggers!` | `(set-completion-triggers! language source chars)`{.sig} Characters, a list of chars like `'(#\.)`, that invoke `'buffer` source `source` when typed in a `language` buffer. Replaces the previous set; `'()` removes it. An unknown `source` is reported in the message log |
| `set-hook-triggers!` | `(set-hook-triggers! language source chars)`{.sig} Characters that fire the `on-trigger-char` hook, tagged `source`, when typed in a `language` buffer, for features other than completion such as signature help. Replaces the previous set; `'()` removes it |
| `completion-top` | `(completion-top n)`{.sig} The top `n` ranked items of the open menu, each a hashmap of `'label`, `'kind`, `'detail` and `'source`, the name of the source that offered it. `'kind` and `'detail` are `#f` for an item with none |
| `completion-accept!` | `(completion-accept! idx)`{.sig} Accept item `idx` in `completion-top`'s ranked order, firing the `on-completion-accept` hook. Raises when no Insert-mode completion menu is open |
| `completion-dismiss!` | `(completion-dismiss!)`{.sig} Close the open menu; a no-op if none is open |

## Completion sources

`register-completion-source!` takes:

- `#:target` (required): `'buffer` or `'minibuf`.
  - A `'buffer` source serves Insert mode and is called as `(proc id pane prefix)`, where `prefix` is the word before the cursor.
  - A `'minibuf` source serves the `:` and `|` prompts and is called as `(proc id input cursor)`, where `input` is the whole line and `cursor` the cursor's place in it, counted in characters.
- `#:match`: how items are matched against what is typed: `'fuzzy` (default), `'string`, which keeps only the items that start with it, or `'delegated`, which takes the answer as already filtered and keeps its order.
- `#:priority` (`'buffer` sources only, default `0`): an integer that breaks score ties between sources, higher first.
- `#:token-chars` (`'buffer` sources only, default `""`): a string of characters that count as part of the word being completed, on top of the buffer's `word-chars`.
- `#:resolve #t` (`'buffer` sources only): the items come from the buffer's language server, so highlighting or accepting one may send `completionItem/resolve` for it.
- `#:cancel`: a procedure called as `(cancel id)` when HUME stops waiting for request `id` before its last answer.

`'buffer` and `'minibuf` sources have separate names. Registering `name` again under the same target replaces the earlier source. [Source options](../../writing-plugins/completion.md#source-options) covers each option in full.

## Completion answers

A source answers request `id` by calling `completion-emit!` with it, at once or later from a callback. Each of `items` is one of:

- a string, an item with only a label;
- a hashmap with the fields of an LSP `CompletionItem` as string keys: `"label"`, which is required, and any of `"detail"`, `"insertText"`, `"filterText"`, `"sortText"`, `"kind"` and `"documentation"`;
- a server's whole `textDocument/completion` response, as `lsp-request!` or `lsp-request-all!` delivered it.

`completion-emit!` takes:

- `#:incomplete #t` (`'buffer` sources only): call the source again as the user keeps typing, instead of filtering the first answer.
- `#:more #t`: more of the answer follows. Each part replaces the one before, so send every item found so far, and send the last part without `#:more`.
- `#:span` (`'minibuf` sources registered with `#:match 'delegated` only): a hashmap of `'start-char` and `'end-char`, the part of the line the answer completes, in place of the argument the cursor is in.
- `#:prefix` (the same sources only): what the first `Tab` inserts when the answer has several items: a string, or `#f` for nothing. Left out, `Tab` inserts what the items' insert texts all start with.

## Shell dialects

`register-shell-dialect!` takes:

- `#:programs`: a list of the names of the shells the dialect is for, matched against the file name of the `shell` option's program.
- `#:program-extensions`: on Windows, the file extensions that make a file a program.
- `#:parse`: `(parse input cursor)` reads the word around `cursor` in the line `input` and returns a `shell-word`.
- `#:write`: `(write word name close?)` returns the string that replaces the word with `name`. With `close?` true the name is complete, and the result closes any quote it is in.

The fields of a `shell-word`:

- `start`, `end`: where the word starts and ends in `input`, in characters.
- `command?`: whether the shell reads the word as a program name.
- `typed`: the word as typed, from its start to past its last directory separator before the cursor.
- `dir`: what the shell reads for `typed`: the directory to list.
- `open`: the quote still open at the end of `typed`, or `#f`.
- `prefix`: what the shell reads from the end of `typed` up to the cursor: the start of the name.

[Shell dialects](../../writing-plugins/completion.md#shell-dialects) explains each in full.
