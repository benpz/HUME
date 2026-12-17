# core:lsp-install

Downloads language servers and sets them up for `core:lsp`. Each language uses the same servers Helix picks for it. Without this plugin, `core:lsp` works with servers you [register yourself](../lsp.md#registering-a-language-server).

```scheme
(load-plugin! "core:stdlib")
(load-plugin! "core:lsp-install")
```

Requires `core:stdlib` loaded first. See [Language Servers](../lsp.md#installing-servers) for the prerequisites and how the commands below behave.

## Commands

| Command | Effect |
|---------|--------|
| `:lsp-install [language or server]` | Install a server for the current buffer's language, or for the language or server you name, and register it |
| `:lsp-uninstall <name>` | Stop an installed server, unregister it, and remove it from disk |
| `:lsp-catalog` | List every server HUME knows about, with its languages and whether it's installed |
