# Hooks & Timers

Every call here follows the Plugin API's [Conventions](../plugin-api.md#conventions).

## Hooks

| Call | Effect |
|------|--------|
| `register-hook!` | `(register-hook! name proc)`{.sig} Register `proc` for lifecycle event `name`; raises for a lambda that can't take the event's arguments |

Each hook calls its handlers with the arguments listed here:

| Hook | Arguments | Fires when |
|------|-----------|------------|
| `on-buffer-open` | `(pane)` | A buffer is opened |
| `on-buffer-close` | `(pane)` | A buffer is about to close |
| `on-before-buffer-save` | `(pane)` or `(pane done)` | A buffer is about to be written to its file. A handler that takes `done` finishes when it calls `(done)`, so it can wait for a later answer. See [Before a save](../../writing-plugins/hooks.md#before-a-save) |
| `on-buffer-save` | `(pane)` | A buffer has been written to its file |
| `on-buffer-enter` | `(pane)` | The focused buffer changes |
| `on-focus-gained` | `()` | The terminal regains focus |
| `on-mode-change` | `(old new)` | The editor mode changes. Both are mode symbols (`'normal`, `'insert`, `'extend`, `'command`, `'search`, `'sift`); compare with `eq?` |
| `on-language-set` | `(pane lang)` | A buffer's language is detected or changed. `lang` is the language name, or `""` when the buffer has none |
| `on-diagnostics-changed` | `(pane)` | A buffer's LSP diagnostics change. Pull details with `diagnostics-for-buffer` |
| `on-lsp-attach` | `(pane server)` | A language server is ready for a buffer, once per server on that buffer. `server` is the server value, the same one each time for one running server |
| `on-inlay-hints-refresh` | `(pane server)` | A language server asks for fresh inlay hints, once per buffer it gives hints to. `server` is the asking server's value |
| `on-lsp-detach` | `(pane server)` | A language server stops serving a buffer that stays open: it was stopped or restarted, or the server list or the buffer's language changed so it doesn't include it |
| `on-lsp-notification` | `(server method params)` | A language server sends a notification HUME doesn't handle itself. The arguments are the sending server, the method name, and `params` as a JSON handle |
| `on-viewport-change` | `(pane range headers)` | The lines a pane shows change, the lines its scope headers show included. `range` is the value `viewport-range` returns; `headers` lists the lines the pane's scope headers show |
| `on-trigger-char` | `(pane char source)` | A registered trigger character is typed. `char` is a Scheme char, like `#\.`, and `source` the string `set-hook-triggers!` registered it under |
| `on-completion-accept` | `(pane item)` | A completion entry is accepted. `item` is that entry, as a [JSON handle](../lsp-api.md#json-handles) |
| `on-paste` | `(pane pasted previous)` | Text is about to be pasted into a buffer, by `p`, `P`, `[`, `]`, the terminal or `paste-text!`. Called for each selection with `pasted`, the text it is about to get, and `previous`, the text the paste replaces there, or `#f` when it replaces none. Return the text to paste instead, or `#f`. See [Rewriting a paste](../../writing-plugins/hooks.md#rewriting-a-paste) |
| `on-option-change` | `(key value)` | A global setting is changed (`:set global`, `set-option!`, `:theme`). `key` is a string, `value` the option's new value as `get-option` returns it |
| `on-text-changed` | `(pane changes)` | A buffer's text changes. `changes` lists what changed since the previous `on-text-changed`, as hunks shaped like those `diff-lines` returns, or is `#f` when HUME can't say. See [Text and undo changes](../../writing-plugins/hooks.md#text-and-undo-changes) |
| `on-undo-history-changed` | `(pane)` | A buffer's undo history changes: an edit is recorded, an undo, redo or jump moves to another revision, or a write changes which revision is saved. Pull the tree with `buffer-undo-tree` |
| `on-syntax-changed` | `(pane)` | A buffer's syntax tree is parsed or reparsed, or the buffer loses its tree |

Which pane a `pane` argument names depends on the hook:

- `on-buffer-enter`, `on-viewport-change`, `on-trigger-char` and `on-completion-accept`: the pane the event happened in.
- `on-paste`: the pane the text is pasted into.
- `on-before-buffer-save`: the pane the save was asked from, while it still shows the buffer.
- Every other hook is about a buffer with no pane of its own, and its value carries no particular pane.

More on three of them:

- `on-lsp-notification`: HUME handles `window/logMessage`, `window/showMessage`, `$/progress`, and `publishDiagnostics` itself. To handle only some methods, use [`register-lsp-notification-hook!`](../lsp-api.md#requests).
- `on-viewport-change`: `range` is 0-based and end-exclusive. `headers` holds one range of the same shape per header row, top row first, `'()` with none.
- `on-syntax-changed`: after a parse or reparse, `syntax-captures` answers from the new tree. A buffer loses its tree when its language is cleared or it grows past `syntax-highlight-max-bytes`, and `syntax-captures` then returns an empty list.

[Hooks](../../writing-plugins/hooks.md) shows handlers at work: before a save, on opening and closing buffers, on text and undo changes, and rewriting a paste.

## Timers

| Call | Effect |
|------|--------|
| `after!` | `(after! ms thunk)`{.sig} Call `thunk` with no args once `ms` milliseconds pass. Returns a timer for `cancel-timer!`, an opaque value: compare two with `equal?` |
| `cancel-timer!` | `(cancel-timer! timer)`{.sig} Cancel a timer `after!` made: its thunk never runs, even when already due. A no-op once the thunk has run or after an earlier cancel. Raises for anything but a timer, a job included |
| `debounce` | `(debounce ms proc)`{.sig} Wrap `proc` so each call reschedules it `ms` out, cancelling any call still pending from an earlier invocation |
| `debounce-by` | `(debounce-by ms proc [#:key proc])`{.sig} Same, but calls are grouped by the value `#:key` returns for their arguments: a call cancels only a pending call of its own group. `#:key` defaults to the first argument itself. To key by buffer when calls may carry different pane values for the same buffer, pass `#:key (lambda (pane . _) (buffer-key pane))` |
