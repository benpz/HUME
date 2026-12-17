# core:lsp

<img src="/core_lsp.png" alt="core:lsp in action" />

Language server support (hover, go-to-definition, references, symbol pickers, diagnostics, rename, formatting, code actions, signature help, completions, and inlay hints), plus management of the running server processes (`:lsp-status`, `:lsp-stop`, `:lsp-restart`). Downloading the servers is `core:lsp-install`'s job.

```scheme
(load-plugin! "core:stdlib")
(load-plugin! "core:lsp")
```

Requires `core:stdlib` loaded first.

See [Language Servers](../lsp.md) for setup, how the commands below behave, and settings.

## Commands

| Command | Key | Effect |
|---------|-----|--------|
| `lsp/hover` | `K` | Show docs for the symbol under the cursor |
| `lsp/goto-definition` | `g d` | Jump to the symbol's definition |
| `lsp/goto-declaration` | `g D` | Jump to the symbol's declaration |
| `lsp/goto-type-definition` | `g y` | Jump to the definition of the symbol's type |
| `lsp/goto-implementation` | `g i` | Jump to the symbol's implementation |
| `lsp/references` | `z r` | List every reference to the symbol |
| `lsp/rename` | `G R` | Rename the symbol under the cursor everywhere it's used |
| `lsp/code-actions` | `z a` | Show fixes and refactors available at the cursor |
| `lsp/document-symbols` | `z s` | Pick a symbol of this file (functions, types, and so on) and jump to it |
| `lsp/workspace-symbols` | `z S` | Search the symbols of the whole project as you type and jump to one |
| `lsp/goto-next-diagnostic` | `g n` | Jump to the next error or warning after the cursor (wraps) |
| `lsp/goto-prev-diagnostic` | `g p` | Jump to the previous error or warning before the cursor (wraps) |
| `:diagnostics` | | List every diagnostic in the buffer, each with the tool that reported it |
| `:format-source` | | Format the selected lines if every selection spans whole lines, the whole buffer if none does, and nothing (with a message) if it's a mix of the two |
| `lsp/format-source` | | The same as `:format-source`, as an editor command you can bind to a key |
| `:toggle-inlay-hints` | | Show or hide inlay hints in the current buffer |
| `:lsp-status` | | Show every running server and its state, each buffer's servers, and the servers you stopped |
| `:lsp-stop [name]` | | Stop a server (default: every server on the focused buffer). With a name, every running copy of that server |
| `:lsp-restart [name]` | | Stop and restart a server, or start one that was stopped (default: every server on the focused buffer) |
