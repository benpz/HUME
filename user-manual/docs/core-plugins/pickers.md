# core:pickers

<img src="/core_pickers.png" alt="core:pickers in action with a custom picker" />

Fuzzy file, buffer, and modified-file finders, and a command picker.

```scheme
(load-plugin! "core:stdlib")
(load-plugin! "core:pickers")
```

Requires `core:stdlib` loaded first.

## Commands

| Command | Default key | Effect |
|---------|-------------|--------|
| `pickers/files` | `z f` | Pick a file in the working directory and open it |
| `pickers/buffers` | `z b` | Pick an open buffer and switch to it |
| `pickers/git-modified` | `z m` | Pick a file with staged or unstaged git changes and open it |
| `pickers/commands` | `H` | Pick an editor command, with its keys and description, and run it |

## Configuration

Configure with `#:config`:

```scheme
(load-plugin! "core:pickers" #:config (hash 'untracked #f))
```

| Option | Type | Default | Effect |
|---|---|---|---|
| `'untracked` | boolean | `#t` | Whether the modified-files picker (`z m`) lists untracked files |

See [Fuzzy pickers](../pickers.md) for the file sources, keys, buffer display, modified-files details and the command picker.
