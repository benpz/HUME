# core:vim-keybind

Vim keys: `$`, `^`, `0`, `C` and `D` (change/delete to end of line), `Ctrl-6` (alternate buffer), and `o` in Extend mode to swap the selection's ends. It doesn't bind `G`, which is HUME's own prefix (`G L`/`G U`/`G C`/`G G`/`G A`/`G S`, plus `G R` with `core:lsp`); `g e` already goes to the last line.

```scheme
(load-plugin! "core:stdlib")
(load-plugin! "core:vim-keybind")
```

Requires `core:stdlib` loaded first.

## Commands

| Command | Key | Effect |
|---------|-----|--------|
| `vim-keybind/change-to-eol` | `C`, with `'change-to-eol` set to `'on` | Change from the cursor to the end of the line |
| `vim-keybind/change-to-eol-or-copy-line` | `C` | On a bare cursor with no count, change to the end of the line, as in Vim. With a real selection or any count prefix (e.g. `3C`), run HUME's own `copy-selection-on-next-line`, so that command stays reachable |
| `vim-keybind/delete-to-eol` | `D` | Delete from the cursor to the end of the line |

## Configuration

`'change-to-eol` chooses what `C` runs. The default, `'smart`, binds `vim-keybind/change-to-eol-or-copy-line`; `'on` binds `vim-keybind/change-to-eol`; `'off` leaves `C` alone:

```scheme
(load-plugin! "core:vim-keybind" #:config (hash 'change-to-eol 'on))
```

Every value needs `core:stdlib`.
