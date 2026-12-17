# core:help

`:help` shows this manual inside HUME: the entry for a command, an editor function, a setting or a statusline element, in a read-only `[help]` buffer with the cursor on its row.

```scheme
(load-plugin! "core:stdlib")
(load-plugin! "core:help")
```

Requires `core:stdlib` loaded first.

The manual `:help` shows is the one of the HUME you run. It covers HUME and its core plugins; a third-party plugin's commands are documented by the plugin itself.

## Looking up a name

- `:help write` shows the entry for `:write`. Tab completes the names.
- With text selected, a bare `:help` looks up the selected text, so you can select a name in any buffer, a help page included, and run `:help`.
- With nothing selected, `:help` opens a picker of every name.

A name in more than one place, such as `theme`, which is both a typed command and a setting, opens a picker of its places. A command's short and long names find the same entry, and so do its forms with arguments or `!`: `:help w` shows `:w`, with `:w <path>` and `:w!` below it.

## Where it opens

The help buffer opens in a new pane below the one you are in, so the pages' tables keep the full width, and `:q` closes that pane. A pane of the current tab already showing help is reused instead.

## Inside a help page

| Key | Effect |
|-----|--------|
| `Enter` | Follow the link under the cursor. A web address opens in your browser |
| `Ctrl-o` | Go back to the page shown before |
| `Ctrl-i` | Go forward again. In a terminal without the kitty keyboard protocol, `Ctrl-i` is `Tab` and keeps its own binding |
| `z c`, `z o`, `z t`, `z C`, `z O` | Nothing: a help page doesn't fold |

Going back and forward also covers pages you opened with `:help`. The history starts afresh once you close the help buffer.

The page is Markdown: install the `markdown` grammar for its highlighting. With [`core:markdown`](markdown.md) loaded, it is drawn without its syntax.

## Commands

| Command | Default key | Effect |
|---------|-------------|--------|
| `:help [name]`, `:h` | | Show `name`'s entry; with no name, the selected text's, or a picker of every name |
| `help/follow-link` | `Enter` in a help page | Follow the link under the cursor |
| `help/back` | `Ctrl-o` in a help page | Show the help page shown before this one |
| `help/forward` | `Ctrl-i` in a help page | Show again the page `help/back` left |
| `help/keep-folds-open` | `z c`, `z o`, `z t`, `z C`, `z O` in a help page | Leave the page's folds open: a help page doesn't fold |
