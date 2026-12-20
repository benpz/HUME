# Plugin API

Reference for the editor functions a plugin or `init.scm` can call, the procedures of HUME's libraries. The editor commands keys run are on [Editor Commands](editor-commands.md); [Commands and functions](#commands-and-functions) explains the difference. This surface has three layers:

- **Editor functions**: always available, called by name as plain Scheme: `(buffer-text pane)`, `(get-option "indent-width")`.
- **[Language Server API](lsp-api.md)**: the editor functions for registering, configuring, and sending requests to language servers.
- **[Standard Library](standard-library.md)**: `core:stdlib`, an optional core plugin. Reach its script functions through `call!`, like any plugin's: `(call! "stdlib/git-toplevel")`.

The language they are called from, R7RS-small with its SRFIs, is described on [Scripting Language](../scripting.md).

For walkthroughs and worked examples, see [Writing Plugins](../writing-plugins.md), [Language Servers](../lsp.md), [Configuration](../configuration.md), and the pages linked throughout.

## Commands and functions

A script can run four kinds of things:

| Kind | Examples | Run from | Bound to a key | `call!` | Listed in |
|------|----------|----------|----------------|---------|-----------|
| **Editor command** | `move-left`, `completion-trigger`, one a plugin defines with `define-command!` | A key, or a script | Yes | Yes | [Editor Commands](editor-commands.md) for the built-in ones, a plugin's own docs for its commands |
| **Typed command** | `:write`, one defined with `define-typed-command!` | The `:` prompt | No | No | [Command mode](command-mode.md), a plugin's own docs |
| **Script function** | `stdlib/git-toplevel`, one a plugin defines with `define-function!` | A script | No | Yes | [Standard Library](standard-library.md), a plugin's own docs |
| **Editor function** | `buffer-text`, `edit-text!`, `bind-key!` | A script | No | No | This page and the [Language Server API](lsp-api.md) |

An editor command takes what a key press supplies: the pane, then an optional count and extend flag. A script runs one, built in or defined by a plugin, with `call!`: `(call! "move-left" pane)`.

A few built-in commands also act with a character or pattern that the key press asks for. A script passes it as an argument: `(call! "search-forward" pane "foo")` searches as if you had typed `foo` at the `/` prompt. [Calling other commands](../writing-plugins/commands.md#calling-other-commands) lists them. To search without moving anything, use [`buffer-search`](#buffers-panes-selections).

A script function is how a plugin, or `init.scm`, shares a procedure with other code: it takes the arguments its definition gives it, and other code reaches it by name with `call!`: `(call! "stdlib/git-toplevel")`. No key runs it.

An editor function takes the arguments its entry lists. Something is an editor function rather than a command when it needs arguments a key press can't supply, or only makes sense as a step inside your own command.

The standard procedures, the SRFIs' and your own `define`s are plain Scheme procedures, not editor functions.

## Conventions

### Names and signatures

- A function whose call changes something (editor state, a registration, a process, a file) ends in `!`. Reads, and functions that only build a value like `debounce`, don't.
- A call on a pane takes the pane first; one on a whole language takes the language first, then what it names there: `(set-signs! pane source signs)`, `(set-hook-triggers! language source chars)`.
- In a signature, `[#:kw value]` is an optional keyword argument, and its entry, or the section the entry links to, gives the default. A keyword that takes `#t` or `#f` defaults to `#f`. A keyword shown without brackets is required. Optional values are keywords, never a positional `#f` placeholder. The exception is `define-language!`, whose extensions, globs, and shebangs are positional lists you can drop from the end. The brackets belong to the notation: in code, `[` and `]` read as parentheses.
- A keyword shown with a literal value, such as `[#:in-scope #t]`, takes that value or its default, which leaving the keyword out gives.
- An entry that names no result returns nothing to rely on.

### Pane values

Almost every call on this page takes a **pane** value: an opaque handle naming a buffer and, where relevant, the pane it's associated with. You get one as a command's or hook's leading argument, from `(focused-pane)`, or from `(buffers)`/`(panes)`/`(buffer-panes pane)`; see [Buffers, panes & selections](#buffers-panes-selections). Compare two pane values with `equal?`.

A pane value that carries no pane (most hook arguments, and every entry `(buffers)` returns) still works for anything that only needs the buffer (`buffer-text`, `buffer-path`, the decoration setters, and so on).

The **Pane** column of the tables on this page and the [Language Server API](lsp-api.md) page marks the calls that need the pane itself:

- *shown*: raises if the value carries no pane, if that pane has closed, or if it has moved to another buffer.
- *focused*: also raises when that pane isn't the focused one.

A malformed argument is reported before either refusal. A call with no mark works with any pane value, including one that carries no pane.

### Positions

- Lines, columns, and char offsets are 0-based everywhere. Add 1 only to show a line number to the user.
- `'start-char`/`'end-char` are char offsets into a whole text: the buffer, or a text you passed in, such as the new side of a `diff-lines` word span. `'start-char-col`/`'end-char-col` are char columns within one line, such as a virtual line's `'segments`.
- A char offset runs from 0 to the length of the text. The length is where a range ends, and a jump to it lands on the last character. Something attached to a character, like an inlay hint, needs an offset below it.
- One character can span several char offsets: a letter with its combining marks, an emoji sequence. An offset inside one moves to the whole character:
  - a jump or a `'before` inlay hint lands on its start;
  - an `'after` inlay hint lands after it;
  - a range widens to cover it.
- A position your plugin computes for a buffer raises when out of range. A position from outside, such as a language server's answer or a file on disk, may be out of date:
  - a column past the end of its line moves to the line's end;
  - a line past the end of the text gives `#f` (`lsp-position->char-offset`, `lsp-range->char-range`, `goto-location!`) or makes the whole call raise (`apply-text-edits!`, `apply-workspace-edit!`).

### Values

A structured value you pass in or get back (a decoration entry, a diagnostic, a request error, a plugin's `#:config`) is a [SRFI 146](https://srfi.schemers.org/srfi-146/srfi-146.html) hashmap with symbol keys. `hash` builds one from keys and values in turn, with the default comparator: `(hash 'line 0 'text "!" 'scope "error")`. Read one with `(hashmap-ref d 'message)`.

| Call | Effect |
|------|--------|
| `hash` | `(hash key value ...)`{.sig} A hashmap of the keys and values given in turn, with the default comparator |

The exceptions:

- Values decoded from a language server's JSON are JSON handles (see [JSON handles](lsp-api.md#json-handles)).
- The `lsp-*-params` results (`(hashmap-ref (lsp-position-params pane) "position")`) and the items `completion-top` returns (source: `(hashmap-ref item "source")`) have string keys, as in the server's JSON.
- Picker items `(display . payload)` and `register-lsp-server!`'s `#:env` `("KEY" . "VALUE")` are pairs, not records. A picker's keymap is a hashmap with key-spec string keys.
- A selection from `buffer-selections` is not a record either: read it with the `selection-*` calls.

A value from a fixed set of names (a mode, a hook name, a log level) is a symbol, like `'insert`. A symbol the editor hands you is `eq?` to the same one you wrote.

An option's value is the exception: one from a fixed set of names, such as `indent-style`'s, is a string both ways. `get-option` returns `"soft"`, and `set-option!` and `set-buffer-option!` refuse `'soft`.

### Widget tokens

Every UI opener (`show-popup!`, `show-menu!`, `show-drawer-list!`, `picker!`, `live-picker!`) returns a token, which every call that closes or changes that widget takes.

- A stale token (the widget already closed or was replaced) makes the call a no-op, or makes it return `#f` where its entry says so. A late callback can never touch someone else's widget.
- An opener returns `#f` when the open was dropped before it could happen, and `#f` is a stale token too.

### Where a call may run

It depends on what the call touches:

- Calls that read or change a live buffer, pane, selection, or widget raise at the top level of `init.scm` and in a plugin body loaded at startup, since nothing is on screen yet. So do calls that start background work that calls you back later (`after!`, `spawn-async!`, `path-programs`) and the calls that stop it (`cancel-timer!`, `cancel-async!`). Call them from a command, hook, timer, or callback.
- Registrations raise inside a command, hook, timer, or callback. Call them at the top level of `init.scm` or in a plugin body. They are `bind-key!` and its variants without `#:keymap`, `define-command!`, `define-function!`, `define-typed-command!`, `register-hook!`, `register-lsp-notification-hook!`, `register-completion-source!`, `define-language!` and `configure-language!`.
- `load-plugin!` works only at the top level of `init.scm`. `declare-plugin!` works there and in a plugin's own `manifest.scm`.

### Callbacks

A procedure you hand over to be called later (a hook handler, a callback, a `#:render`) must take the arguments its call's entry lists, and the call that takes it raises at once when it can't.

- A lambda with a fitting rest or optional parameter is accepted, as is an editor function.
- An `on-before-buffer-save` handler is the exception: it must take one argument or two, not both.
- `define-function!` checks only that its `proc` is a procedure. `define-command!` and `define-typed-command!` also raise for one that needs more than the three arguments a command is given.

### Ranking

Settings, key bindings, language definitions and grammars rank by whose behalf they are made: the user's beat a plugin's, and a plugin's beat HUME's own. The entries below say which of two values from the same rank wins.

- Code acts for the user in `init.scm`, at `:set`, and in any command run from a key or the `:` prompt, including one a plugin defined, along with the hooks, timers and callbacks that code sets up.
- A plugin's body acts for the plugin, as do the hooks, timers and callbacks the body sets up.

### Script time budget

A script that runs past `script-init-budget-ms`/`script-command-budget-ms` (see [Global options](settings.md#global-options)) stops where it is, and none of its error handlers run.

- HUME's own waits don't count: running a program and waiting for it, deleting or replacing a directory tree (`remove-dir!`, `replace-dir!`), resolving paths with `first-path-outside`, and opening a grammar.
- Everything else the script does counts.

## Settings & statusline

| Call | Effect |
|------|--------|
| `set-option!` | `(set-option! key value)`{.sig} Set a global option, in the type `get-option` returns for it. Of two values from the same rank, the later wins. Raises for the per-buffer `language`, `line-ending` and `read-only` |
| `set-buffer-option!` | `(set-buffer-option! pane key value)`{.sig} Set an option on `pane`'s buffer only. The overrides of one buffer rank among themselves as global values do, and an override beats the global value, whoever set either. Raises for a global-only option |
| `get-option` | `(get-option key)`{.sig} Read an option's global value, ignoring any buffer override. Raises for the per-buffer `language`, `line-ending` and `read-only` |
| `get-buffer-option` | `(get-buffer-option pane key)`{.sig} Read `pane`'s buffer's effective value: its own override if set, else the global default (`language`, `line-ending` and `read-only` have no global default). Raises for a global-only option |
| `set-scope-styles!` | `(set-scope-styles! styles)`{.sig} Style scopes on top of every theme. `styles`: a list of hashmaps with the keys `'scope`, `'fg`, `'bg`, `'underline` (a hashmap of `'style` and `'color`) and `'modifiers` (a list of symbols), every key but `'scope` optional. See [Scope styles](#scope-styles) |
| `configure-statusline!` | `(configure-statusline! left center right)`{.sig} Set the three statusline sections, each a list of element name strings; `(get-option "statusline")` reads them back as a hashmap of `'left`, `'center` and `'right` |
| `set-statusline-text!` | `(set-statusline-text! pane source text)`{.sig} Push `text` for a `"custom:<source>"` statusline element, scoped to `pane`'s buffer; an empty string clears it |

See [Reading options from Scheme](../writing-plugins/options.md#reading-options-from-scheme) for the two option readers' fallback rules, [Styling scopes from your config](../themes.md#styling-scopes-from-your-config) for scope styles and their colors, [Statusline](settings.md#statusline) for the built-in element names, and [Custom elements](settings.md#custom-elements) for the two statusline calls together.

### Scope styles

How `set-scope-styles!` ranks and fails:

- From `init.scm`, a style wins over the theme's entry for its scope.
- From a plugin, a style applies only where the theme has no entry of that name.
- Of two styles from the same rank, the later wins.
- The call raises for a malformed entry, a scope named twice, a malformed hex color, or an unknown modifier or underline name, and applies none of the entries.

## Key bindings

| Call | Effect |
|------|--------|
| `bind-key!` | `(bind-key! mode key cmd [#:keymap name])`{.sig} Bind `key` to editor command `cmd` in `'normal`, `'insert`, `'extend`, or `'command` mode; an `'insert` or `'command` binding is a single key. With `#:keymap`, the binding goes in keymap `name`, created by its first binding. Of two bindings from the same rank, the later wins |
| `bind-key-extend!` | `(bind-key-extend! mode key cmd [#:keymap name])`{.sig} Same, but the binding always extends the selection; `'normal` only |
| `unbind-key!` | `(unbind-key! mode key [#:keymap name])`{.sig} Unbind `key` for the calling code and everything ranked below it: a plugin's unbind removes HUME's binding but leaves the user's, and the user's keeps any plugin from binding it again |
| `bind-keys!`<br>`bind-keys-extend!`<br>`unbind-keys!` | `(bind-keys! mode [#:keymap name] (key cmd) ...)`{.sig} `(bind-keys-extend! mode [#:keymap name] (key cmd) ...)`{.sig} `(unbind-keys! mode [#:keymap name] key ...)`{.sig} Batched forms of the three above |
| `attach-keymap!` | `(attach-keymap! pane name)`{.sig} Turn on keymap `name` in `pane`'s buffer, ahead of the keymaps attached before it (an already attached one keeps its place). A name with nothing bound into it logs a warning and does nothing |
| `detach-keymap!` | `(detach-keymap! pane name)`{.sig} Turn off keymap `name` in `pane`'s buffer; a name with nothing bound into it logs a warning |

See [Key bindings](../configuration.md#key-bindings) for the key-string grammar and full examples, and [Keys for one buffer](../configuration.md#keys-for-one-buffer) for keymaps.

## Commands

| Call | Pane | Effect |
|------|------|--------|
| `define-command!` |  | `(define-command! name doc proc [#:repeatable bool] [#:inline-output bool])`{.sig} Register `name` as an editor command that runs `proc`. `#:repeatable #t` lets `.` repeat it, and `#:inline-output #t` lets it write to the terminal. See [Command definitions](#command-definitions) |
| `define-function!` |  | `(define-function! name doc proc [#:inline-output bool])`{.sig} Register `name` as a script function, which `call!` runs with the arguments it is given. `#:inline-output` works as `define-command!`'s. See [Command definitions](#command-definitions) |
| `define-typed-command!` |  | `(define-typed-command! name doc proc [#:inline-output bool] [#:complete source] [#:usage text])`{.sig} Register `name` as a typed command, reachable as `:name`, that runs `proc`. `#:complete` names a completion source for its argument, and `#:usage` says how its argument is written. See [Command definitions](#command-definitions) |
| `call!` |  | `(call! name args ...)`{.sig} Run an editor command (built-in or Scheme-defined) or a script function, activating its plugin on demand, and return its result. See [Calling a command](#calling-a-command) |
| `run-command-as-key!` | focused | `(run-command-as-key! pane name)`{.sig} Run editor command `name` on `pane` as pressing a key bound to it would, once your code has returned. See [Running a command as a key](#running-a-command-as-a-key) |
| `on-next-char!` |  | `(on-next-char! callback)`{.sig} Call `callback` with the next key typed as a character, or with `#f` when that key isn't one |
| `command-plugin` |  | `(command-plugin name)`{.sig} The id string of the plugin that registered editor command or script function `name`, loaded or not. `"user"` when the top level of `init.scm` defined it. `"hume"` for a built-in command, for one HUME's runtime files define, and for a name that is neither a command nor a script function |
| `command-exists?` |  | `(command-exists? name)`{.sig} `#t` if your code can use `name`, `#f` otherwise. See [Checking a name](#checking-a-name) |
| `key-commands` |  | `(key-commands pane)`{.sig} The editor commands a key can run in `pane`'s buffer, in the current mode, as a list of hashmaps of `'name`, `'keys` and `'doc`. See [Listing commands](#listing-commands) |

[Defining commands](../writing-plugins/commands.md#defining-commands), [Sharing functions](../writing-plugins/commands.md#sharing-functions), [Calling other commands](../writing-plugins/commands.md#calling-other-commands), and [Reading characters](../writing-plugins/input.md#reading-characters) show `define-command!`, `define-typed-command!`, `define-function!`, `call!`, and `on-next-char!` with examples.

### Command definitions

`proc` declares the leading arguments it wants:

- For `define-command!`: `()`, `(pane)`, `(pane count)` or `(pane count extend)`. `pane` is the pane the command was invoked through, `count` the count typed before the key (`0` when none was typed), and `extend` whether Extend mode is active.
- For `define-typed-command!`: `()`, `(pane)`, `(pane arg)` or `(pane arg force)`. `arg` is the text typed after the command's name, a string, or `#f` when there is none, and `force` whether `!` was appended. A `proc` without `arg` refuses an argument, and one without `force` refuses `!`.
- For `define-function!`: the arguments `call!` is given.

`doc` is one line. The key-hint box shows its first 50 columns beside a key bound to the command, and the `:` prompt shows a typed command's beside its name, so start it with a short summary.

The keywords:

- `#:repeatable #t` (`define-command!` only): `.` repeats the command. It can't be combined with `#:inline-output`. See [Dot-repeat](../writing-plugins/commands.md#dot-repeat).
- `#:inline-output #t`: the command writes to the terminal. The first time it prints, the editor's screen gives way to its output, and HUME waits for a key press before returning to the editor. `run-inline-output!` works only inside such a command.
- `#:complete source`: the name of the completion source for the command's argument: a `'minibuf` source from `register-completion-source!`, or a built-in one such as `"path"`.
- `#:usage text`: how the argument is written, shown after the command's name on the `:` prompt.

`#:complete` and `#:usage` raise for a `proc` that takes no `arg`. An editor command or script function name must be lowercase. `define-command!` and `define-typed-command!` raise for a name already taken.

### Calling a command

What `call!` passes on depends on what it runs:

- A script function takes `args` as they are.
- A built-in command takes `pane`, an optional count and extend flag, then the character or pattern for the few that need one; see [Calling other commands](../writing-plugins/commands.md#calling-other-commands).
- A command that runs only from a key, such as `pipe`, raises.

What it returns:

- For a built-in command, `#f` when the command refused, such as a find that found nothing, and `#t` otherwise.
- For a command or function a script defined, what its body returns.

### Running a command as a key

`run-command-as-key!` runs the command as a key press does:

- a command that takes a character or a pattern asks for it;
- a command that runs only from a key, such as `pipe`, runs;
- it extends the selection in Extend mode, and `.` repeats it;
- it runs with no count or register.

It raises for a name that is no editor command. When `pane` has closed or lost focus by the time your code returns, the command does not run and an error says why.

### Checking a name

`command-exists?` is `#t` for:

- a command or script function `call!` reaches: built-in, Scheme-defined, or a not-yet-loaded plugin's, but not a key-only command such as `pipe`;
- a name one of HUME's libraries exports: an editor function, `call!` included, or a form such as `bind-keys!`.

It is `#f` otherwise, including for a standard or SRFI procedure and for your own `define`s. Nothing is evaluated to answer.

### Listing commands

In each `key-commands` entry:

- `'name` is the command;
- `'keys` is a list of the key sequences that run it, each written as `bind-key!` takes it;
- `'doc` is the first line of its doc.

The commands keys run come first, ordered by their first key; then each editor command no key runs, built in or a plugin's, with no keys, by name. Script functions are never listed. Insert-mode keys are left out, and so is a built-in command that works only in Insert mode, unless a key runs it.

## Supporting several HUME versions

| Call | Effect |
|------|--------|
| `hume-version` | `(hume-version)`{.sig} The running editor's version as a hashmap of `'major`, `'minor`, `'patch` and `'commit`. `'commit` is the short git hash on a development build and `#f` on a release |
| `hume-version>=?` | `(hume-version>=? major minor patch)`{.sig} `#t` if the running editor is at least that version |

A development build reports the release it is heading toward: `(hume-version>=? 0 15 0)` is `#t` on a nightly of the 0.15.0 cycle. Use it to gate on a release.

To use something added after the latest release, check for it directly instead of comparing versions:

```scheme
(if (command-exists? "set-inlay-hints!")
    (set-inlay-hints! pane source hints)
    (log! 'warning "inlay hints need a newer HUME"))
```

Don't compare `'commit` values: hashes have no order.

## Platform

| Call | Effect |
|------|--------|
| `platform-os` | `(platform-os)`{.sig} The operating system HUME runs on, as a symbol: `macos`, `linux` or `windows` |
| `platform-arch` | `(platform-arch)`{.sig} The processor architecture HUME was built for, as a symbol, such as `aarch64` or `x86_64` |

```scheme
(when (eq? (platform-os) 'windows)
  (set-option! "shell" '("pwsh" "-NoProfile" "-Command")))
```

`cond-expand`'s feature identifiers can't stand in for `platform-os`: on Linux they include `gnu-linux` only for a build against the GNU C library.

## Plugin lifecycle

| Call | Effect |
|------|--------|
| `declare-plugin!` | `(declare-plugin! name [#:entry file] [#:commands names] [#:typed-commands names] [#:functions names] [#:events events] [#:languages languages])`{.sig} Declare the triggers that load a plugin lazily: in its own `manifest.scm`, or in `init.scm` for a local `./file.scm` or to give an installed plugin custom triggers. See [Declaring a plugin](#declaring-a-plugin) |
| `load-plugin!` | `(load-plugin! name [#:config hashmap] [#:ref ref])`{.sig} Bring in an installed or core plugin: lazily when it ships a `manifest.scm`, at startup otherwise. `#:config`, a hashmap with symbol keys, is the only way to pass configuration. `#:ref` pins an installed plugin to a tag, branch or commit (see [Pinning a version](../plugins.md#pinning-a-version)). See [Loading a plugin](#loading-a-plugin) |
| `loaded-plugins` | `(loaded-plugins)`{.sig} A list of the names of the plugins whose `plugin.scm` has finished loading, local files included; a plugin with only another `#:entry` file loaded is not listed |
| `declared-plugins` | `(declared-plugins)`{.sig} A list of the names of the plugins `load-plugin!` or `declare-plugin!` named, `core:*` included, installed or not; local `./file.scm` entries are not listed |
| `declared-plugin-ref` | `(declared-plugin-ref name)`{.sig} The `#:ref` the last `load-plugin!` of `name` passed, or `#f` |
| `plugin-config` | `(plugin-config)`{.sig} The `#:config` hashmap the user passed to `load-plugin!`, or an empty one. Works in the plugin's body and in every command, hook and callback it defines; raises anywhere else |
| `plugin-dir` | `(plugin-dir)`{.sig} The directory holding the calling plugin's own files, or `#f` when HUME has no directory for that kind of plugin (a user plugin with no home directory set). Works where `(plugin-config)` does; raises anywhere else |

### Declaring a plugin

`name` is a plugin's id, such as `"core:lsp"` or `"user/repo"`, or the `./file.scm` path of a local file. Each keyword of `declare-plugin!` but `#:entry` is a trigger, and the first use of any of them loads the plugin:

- `#:commands`: a list of the names of the editor commands the plugin defines.
- `#:typed-commands`: a list of the names of its typed commands.
- `#:functions`: a list of the names of its script functions.
- `#:events`: a list of hook names, as symbols, such as `'(on-buffer-open)`.
- `#:languages`: a list of language names. Setting a buffer's language to one of them loads the plugin. It also limits the buffers that file's hooks, `'buffer` completion sources, `(buffers)` and `(panes)` reach to those languages. `"*"` limits nothing.
- `#:entry`: names another file of the plugin to load on its own triggers.

`declare-plugin!` raises and records nothing for:

- a declaration with no trigger at all (no commands, typed commands, functions, events or languages);
- `#:entry` on a local `./file.scm`, or `#:config` (configuration comes only from `load-plugin!`);
- an entry declared twice, or a declaration after the plugin's `load-plugin!`;
- a command or function name already taken, or listed twice;
- an event about a buffer in `#:events` together with a `#:languages` list that does not include `"*"`;
- an installed plugin that has no file for the entry;
- in a `manifest.scm`, a declaration of any plugin but the manifest's own.

### Loading a plugin

`load-plugin!` raises for:

- a local `./file.scm` name (declare it with `declare-plugin!` instead);
- `#:entry` (a plugin's `manifest.scm` declares its entries);
- a `#:config` that is not a hashmap with symbol keys;
- `#:ref` on a `core:` plugin;
- a call from a `manifest.scm`;
- an installed plugin directory holding neither `manifest.scm` nor `plugin.scm`.

For the full picture (load timing, `#:config` semantics, dependency checks), see [Plugins](../plugins.md), especially [How plugins are loaded](../plugins.md#how-plugins-are-loaded), and [Depending on another plugin](../writing-plugins/packaging.md#depending-on-another-plugin).

## Hooks

| Call | Effect |
|------|--------|
| `register-hook!` | `(register-hook! name proc)`{.sig} Register `proc` for lifecycle event `name`; raises for a lambda that can't take the event's arguments |

Each hook calls its handlers with the arguments listed here:

| Hook | Arguments | Fires when |
|------|-----------|------------|
| `on-buffer-open` | `(pane)` | A buffer is opened |
| `on-buffer-close` | `(pane)` | A buffer is about to close |
| `on-before-buffer-save` | `(pane)` or `(pane done)` | A buffer is about to be written to its file. A handler that takes `done` finishes when it calls `(done)`, so it can wait for a later answer. See [Before a save](../writing-plugins/hooks.md#before-a-save) |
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
| `on-completion-accept` | `(pane item)` | A completion entry is accepted. `item` is that entry, as a [JSON handle](lsp-api.md#json-handles) |
| `on-paste` | `(pane pasted previous)` | Text is about to be pasted into a buffer, by `p`, `P`, `[`, `]`, the terminal or `paste-text!`. Called for each selection with `pasted`, the text it is about to get, and `previous`, the text the paste replaces there, or `#f` when it replaces none. Return the text to paste instead, or `#f`. See [Rewriting a paste](../writing-plugins/hooks.md#rewriting-a-paste) |
| `on-option-change` | `(key value)` | A global setting is changed (`:set global`, `set-option!`, `:theme`). `key` is a string, `value` the option's new value as `get-option` returns it |
| `on-text-changed` | `(pane changes)` | A buffer's text changes. `changes` lists what changed since the previous `on-text-changed`, as hunks shaped like those `diff-lines` returns, or is `#f` when HUME can't say. See [Text and undo changes](../writing-plugins/hooks.md#text-and-undo-changes) |
| `on-undo-history-changed` | `(pane)` | A buffer's undo history changes: an edit is recorded, an undo, redo or jump moves to another revision, or a write changes which revision is saved. Pull the tree with `buffer-undo-tree` |
| `on-syntax-changed` | `(pane)` | A buffer's syntax tree is parsed or reparsed, or the buffer loses its tree |

Which pane a `pane` argument names depends on the hook:

- `on-buffer-enter`, `on-viewport-change`, `on-trigger-char` and `on-completion-accept`: the pane the event happened in.
- `on-paste`: the pane the text is pasted into.
- `on-before-buffer-save`: the pane the save was asked from, while it still shows the buffer.
- Every other hook is about a buffer with no pane of its own, and its value carries no particular pane.

More on three of them:

- `on-lsp-notification`: HUME handles `window/logMessage`, `window/showMessage`, `$/progress`, and `publishDiagnostics` itself. To handle only some methods, use [`register-lsp-notification-hook!`](lsp-api.md#requests).
- `on-viewport-change`: `range` is 0-based and end-exclusive. `headers` holds one range of the same shape per header row, top row first, `'()` with none.
- `on-syntax-changed`: after a parse or reparse, `syntax-captures` answers from the new tree. A buffer loses its tree when its language is cleared or it grows past `syntax-highlight-max-bytes`, and `syntax-captures` then returns an empty list.

[Hooks](../writing-plugins/hooks.md) shows handlers at work: before a save, on opening and closing buffers, on text and undo changes, and rewriting a paste.

## Logging

| Call | Effect |
|------|--------|
| `log!` | `(log! severity message irritant ...)`{.sig} Report `message` at `severity`, followed by each `irritant` as `write` prints it, so `(log! 'info "saved" path)` shows `saved "/tmp/a.txt"`: in the statusline, in `:messages`, or both (see below) |
| `error-text` | `(error-text value)`{.sig} The text HUME reports for a raised value: an error object's message, then its irritants as `write` prints them; any other value as `display` prints it |

`severity` is one of `'trace`, `'info`, `'warning`, `'error`; anything else raises. It decides where the message goes:

- `'info` only flashes in the statusline and is never kept in `:messages`.
- `'warning` and `'error` go to both.
- `'trace` goes to `:messages` only.

Until the next key, a message in the statusline gives way only to one at least as severe: an `'info` message logged after a warning or an error isn't shown.

`:messages` shows only the severities [`messages-min-severity`](settings.md) admits: warnings and errors by default.

Report from a plugin with `log!`. What a script writes to the current output port, with `display`, `write` or `newline`, becomes `'trace` messages, and reaches the terminal inside an `#:inline-output` command (see [Output](../scripting.md#output)).

## Buffers, panes & selections

A pane value and the **Pane** column of the tables are explained under [Pane values](#pane-values).

A command body receives the pane it was invoked through as its leading parameter (see [Defining commands](../writing-plugins/commands.md#defining-commands)). To pick a specific pane of a buffer shown in several, list them with `(buffer-panes pane)`.

A debounced or async continuation can fire after focus has moved, so capture the pane it acts on up front. When `pane` was captured before the request went out, check `(equal? pane (focused-pane))` before acting on a response.

A value naming a closed buffer raises for almost every call:

- every call marked in the Pane column;
- every call that writes to a buffer;
- the reads of its bookkeeping: `buffer-path`, `buffer-text`, `buffer-generation`, `buffer-undo-tree`, `get-buffer-option`, the decoration setters, `apply-text-edits!`, `lsp-request!`, and the like.

Only `buffer-key`, `buffer-live?`, `pane-live?`, `diagnostic-counts`, and `diagnostics-for-buffer` answer for one. The last two answer with zero counts and an empty list, as for a buffer with no diagnostics; check `buffer-live?` first to tell the two apart.

[Reading selections](../writing-plugins/text.md#reading-selections) and [Reading buffer text](../writing-plugins/text.md#reading-buffer-text) show these calls with examples.

### Panes and buffers

| Call | Pane | Effect |
|------|------|--------|
| `focused-pane` |  | `(focused-pane [#:in-scope #t])`{.sig} The pane focused right now, paired with its buffer: a live read, for code with no pane of its own, such as a response callback or a timer. With `#:in-scope #t`, `#f` when the calling plugin was declared with `#:languages` and the focused buffer is of another language |
| `buffers` |  | `(buffers)`{.sig} A list of every open buffer the calling plugin works in (all of them unless it was declared with `#:languages`), as pane-less pane values, in the order they were opened |
| `panes` |  | `(panes)`{.sig} A list of every open pane on a buffer the calling plugin works in (all of them unless it was declared with `#:languages`), including panes in other tabs |
| `buffer-panes` |  | `(buffer-panes pane [#:active-tab bool])`{.sig} Every pane showing `pane`'s buffer: the focused pane first if it shows that buffer, then the rest of the active tab, then the other tabs in tab order, each tab's focused pane first. `(car (buffer-panes pane))` is the default pick when you need *some* pane on the buffer. With `#:active-tab #t`, only the active tab's panes |
| `buffer-key` |  | `(buffer-key pane)`{.sig} An opaque, comparable value naming only `pane`'s buffer: pane values for the same buffer give equal keys, whatever pane they carry, if any. Use it, not the pane value, to key a hashmap of per-buffer plugin state |
| `buffer-live?` |  | `(buffer-live? pane)`{.sig} `#t` if `pane`'s buffer is still open, `#f` otherwise; never raises. A timer, debounce, or async callback whose captured value may have closed should check this before calling anything that raises on a closed buffer |
| `pane-live?` |  | `(pane-live? pane)`{.sig} `#t` if `pane` names a pane that still exists and still shows its own buffer, `#f` otherwise (including for a value that carries no pane); never raises. Use it like `buffer-live?`, in a callback that calls a pane-aware editor function such as `lsp-request!` |
| `pane?` |  | `(pane? v)`{.sig} `#t` if `v` is an opaque pane value |

### Buffer name, path and state

| Call | Pane | Effect |
|------|------|--------|
| `buffer-name` |  | `(buffer-name pane)`{.sig} The display name: a view buffer's label (such as `[messages]`), else the filename, else the scratch buffer's name (`"*scratch*"`, `"*scratch-2*"`, …) |
| `buffer-path` |  | `(buffer-path pane)`{.sig} The buffer's absolute path, or `#f` for an unsaved buffer |
| `buffer-display-path` |  | `(buffer-display-path pane [#:relative dir])`{.sig} A path for display (absolute, home directory as `~`), or `#f` for an unsaved buffer. With `#:relative dir`, relative to `dir` when the file is inside it, such as `#:relative (cwd)` for the working directory. For printing only, never for file access |
| `buffer-dirty?` |  | `(buffer-dirty? pane)`{.sig} `#t` if the buffer has unsaved edits |
| `buffer-read-only?` |  | `(buffer-read-only? pane)`{.sig} `#t` for a read-only view (`[messages]`, `[plugin-status]`, `[lsp-status]`, or one `read-only-buffer!` fills) and for a buffer whose `read-only` option is on. A buffer where a `\|` is running is busy, not read-only |

### Buffer text

| Call | Pane | Effect |
|------|------|--------|
| `buffer-text` |  | `(buffer-text pane [#:range range])`{.sig} The buffer's live content as a string, unsaved edits included. It always ends with a line break, and its line endings are always `\n`, whatever the file uses. For `range`, see [Buffer text](#buffer-text) |
| `buffer-lines` |  | `(buffer-lines pane [#:range range])`{.sig} The content as a list of lines, each with its ending stripped. For `range`, see [Buffer text](#buffer-text) |
| `buffer-line-count` |  | `(buffer-line-count pane)`{.sig} The number of lines `buffer-lines` returns, without building the list |
| `buffer-char-count` |  | `(buffer-char-count pane)`{.sig} The length in characters, the final line break included: the largest offset `char-offset->line` accepts |
| `char-offset->line` |  | `(char-offset->line pane idx)`{.sig} The line containing char offset `idx`; the offset at the end of the text is on the last line. Raises when `idx` is past the end of the text |
| `line->char-offset` |  | `(line->char-offset pane line)`{.sig} The char offset where line `line` starts; raises when `line` is at or past the line count |
| `buffer-search` |  | `(buffer-search pane re)`{.sig} A hashmap of `'start-char` and `'end-char` for the first match in the buffer of `re`, a pattern compiled with [`regex`](#text-strings), or `#f` when nothing matches. Moves no selection and leaves the current search as it was, unlike `(call! "search-forward" pane pattern)` |
| `word-search-pattern` |  | `(word-search-pattern pane word)`{.sig} The pattern `*` would search for on `word` in this buffer: `word` taken literally, between word boundaries, ready for `regex` or the `/` prompt. Raises for an empty `word` |

The `range` of `buffer-text` and `buffer-lines` is end-exclusive, and raises instead of being clamped:

- `buffer-text` takes a hashmap of `'start-char` and `'end-char` and returns only those characters, line breaks inside it included. A range missing either end, ending past the buffer, or ending before it starts raises.
- `buffer-lines` takes a hashmap of `'start-line` and `'end-line`, the shape `viewport-range` returns. A range missing either end, ending past the last line, or starting after it ends raises.

### Selections

| Call | Pane | Effect |
|------|------|--------|
| `buffer-selections` | shown | `(buffer-selections pane)`{.sig} A list of opaque selections in `pane`'s own pane, one per selection, sorted by start; read each with the `selection-*` calls below. Anchor and head each sit at the start of a character, and start..end (exclusive) is what the selection covers |
| `selection-anchor`<br>`selection-head` |  | `(selection-anchor sel)`{.sig} `(selection-head sel)`{.sig} The char offset a `buffer-selections` selection is anchored at, and its head's: the cursor |
| `selection-start-char`<br>`selection-end-char` |  | `(selection-start-char sel)`{.sig} `(selection-end-char sel)`{.sig} The first char offset `sel` covers, and the one past the last |
| `selection-primary?` |  | `(selection-primary? sel)`{.sig} `#t` if `sel` is the primary selection |
| `buffer-cursor-line` | shown | `(buffer-cursor-line pane)`{.sig} The line of the primary cursor in `pane`'s own pane; never the empty line after the final line break |
| `symbol-under-cursor` | shown | `(symbol-under-cursor pane)`{.sig} The identifier under the primary cursor in `pane`'s own pane, as a string; `""` when the cursor is not on a word character |
| `selections-linewise?` | shown | `(selections-linewise? pane)`{.sig} `#t` if every selection in `pane`'s own pane covers whole lines, cursors on empty lines aside |
| `selections-charwise?` | shown | `(selections-charwise? pane)`{.sig} `#t` if no selection in `pane`'s own pane covers whole lines, cursors on empty lines aside |

A cursor on an empty line counts for neither `selections-linewise?` nor `selections-charwise?`: the other selections decide the answer. When every selection is such a cursor, `selections-linewise?` is `#f` and `selections-charwise?` is `#t`.

### Viewport and folds

| Call | Pane | Effect |
|------|------|--------|
| `viewport-range` | shown | `(viewport-range pane)`{.sig} A hashmap of `'start-line` and `'end-line`, end-exclusive: the lines `pane`'s own pane shows. It runs from the line on the pane's top row, the lines under its scope headers included, to the last line with a row on screen, a line cut off at the bottom edge included |
| `buffer-viewport-ranges` |  | `(buffer-viewport-ranges pane)`{.sig} The lines every pane showing `pane`'s buffer shows, as a hashmap of `'ranges` and `'headers`. See [Viewport and folds](#viewport-and-folds) |
| `fold-start?` | shown | `(fold-start? pane line)`{.sig} `#t` if a fold starts on line `line` in `pane`'s own pane: a closed fold, or a region its language can fold, where the fold column draws its caret. `#f` in a language with no folds. Raises when `line` is at or past the line count |

`buffer-viewport-ranges` returns two lists, both `'()` when no pane shows the buffer:

- `'ranges` is a list of `viewport-range` values sorted by first line, with the ranges that overlap or touch joined into one. Two panes showing the same lines give one range, two panes far apart give two, and the lines between them are in neither.
- `'headers` lists the lines the panes' scope headers show that no range already holds, as a list of the same shape, sorted and joined the same way. Scope headers draw conceals and highlights but no inlay text, virtual line or line background.

### Opening and showing buffers

| Call | Pane | Effect |
|------|------|--------|
| `open-buffer!` |  | `(open-buffer! path)`{.sig} Open `path`, returning a pane-less pane value for it |
| `read-only-buffer!` |  | `(read-only-buffer! name text)`{.sig} Put `text` in a read-only buffer named `[name]`, and return a pane-less pane value for it. No pane shows it until you pass it to `switch-to-buffer!` or `split-pane!`. A second call with the same `name` replaces its text. Raises for an empty `name` and for a name one of HUME's own views uses |
| `close-buffer!` |  | `(close-buffer! pane [#:discard-unsaved bool])`{.sig} Close a buffer. Raises when it has unsaved changes, unless `#:discard-unsaved` is `#t` (default `#f`). Also raises while a `\|` runs in it: stop that first with `(call! "cancel-pipe" pane)`, which returns whether one was running |
| `switch-to-buffer!` | shown | `(switch-to-buffer! pane target)`{.sig} Redirect `pane`'s own pane to `target`'s buffer, and return the pane value now showing it; `pane` still names the buffer the pane left |
| `split-pane!` | focused | `(split-pane! pane target [#:vertical bool])`{.sig} Split `pane`'s own pane with a new pane on `target`'s buffer, below it, or beside it with `#:vertical #t`, as `:split` and `:vsplit` do. Focuses the new pane and returns the pane value for it, or `#f`, changing nothing, when the pane is too small to split |
| `open-tab!` |  | `(open-tab! target)`{.sig} Open a new tab after the current one, its one pane on `target`'s buffer, switch to it, and return the pane value for that pane |
| `focus-pane!` | shown | `(focus-pane! pane)`{.sig} Focus `pane`'s own pane, switching to its tab when it is in another one |

- `read-only-buffer!` raises for the names `messages`, `plugin-status` and `lsp-status`, which HUME's own commands use. When a second call replaces a buffer's text, every pane that showed it starts again at its first line.
- The pane `split-pane!` or `open-tab!` makes has shown no other buffer, so `:q` on a read-only buffer there closes the pane, or the tab.

### Text versions and undo history

| Call | Pane | Effect |
|------|------|--------|
| `buffer-generation` |  | `(buffer-generation pane)`{.sig} An opaque value naming the buffer's current text. Two compare unequal with `equal?` once the buffer changes. Pass it to `#:expect-generation` or `buffer-changes-since` |
| `buffer-undo-tree` |  | `(buffer-undo-tree pane)`{.sig} The buffer's undo history, as a list with one hashmap of `'id`, `'parent`, `'age-secs`, `'current?` and `'saved?` per revision, in `'id` order, so a parent comes before its children. See [Text versions and undo history](#text-versions-and-undo-history) |

In each `buffer-undo-tree` entry:

- `'parent` is `#f` for the root.
- `'age-secs` is whole seconds since the revision was made.
- `'current?` marks the revision the buffer is on, and `'saved?` the one last saved.

## Editing & navigation

| Call | Pane | Effect |
|------|------|--------|
| `edit-text!` |  | `(edit-text! pane edits [#:expect-generation gen])`{.sig} Replace char ranges of `pane`'s buffer as one edit, each entry a hashmap of `'start-char`, `'end-char` and `'text`: an empty range inserts, empty text deletes. See [Text edits](#text-edits) |
| `apply-text-edits!` |  | `(apply-text-edits! pane edits [#:expect-generation gen])`{.sig} Apply a list of LSP `TextEdit`s, as JSON handles from a server's response (such as a `textDocument/formatting` result), to `pane`'s buffer as one edit. See [Text edits](#text-edits) |
| `goto-location!` | shown | `(goto-location! pane loc)`{.sig} Move `pane`'s own pane to `loc`. Returns the pane value now showing the buffer it jumped into. See [Going to a location](#going-to-a-location) |
| `goto-revision!` | shown | `(goto-revision! pane id)`{.sig} Move `pane`'s buffer to revision `id` of its undo history (a number from `buffer-undo-tree`), across branches, carrying `pane`'s selections with it. Raises when the buffer has no such revision (never made, or dropped by the `undo-levels` limit) and when the buffer is read-only. Redo then follows the branch it entered |
| `insert-key!` | focused | `(insert-key! pane key)`{.sig} Run `key`'s normal Insert-mode behaviour (indent-style-aware Tab, auto-pairs, auto-indented Enter, …) on `pane`, as if it had no Insert-mode binding; `key` is one chord in `bind-key!`'s syntax. Raises for a sequence of more than one key, and for a key with no default Insert-mode behaviour |
| `paste-text!` | focused | `(paste-text! pane text)`{.sig} Paste `text`, a string or a list of strings, where you're typing, as a terminal paste would. See [Pasting](#pasting) |

### Text edits

`edit-text!` makes a change that differs from one selection to the next. Commands and `paste-text!` can't, since they do the same thing at every selection (see [Example: Markdown headings](../writing-plugins/text.md#example-markdown-headings)).

- Every range refers to the text before the call.
- The entries can come in any order, and two insertions at the same offset go in list order.
- One `u` undoes the whole list.

`apply-text-edits!` does the same with edits a language server sent. It decodes their positions with the encoding of the server that sent them, as [`apply-workspace-edit!`](lsp-api.md#workspace-edits) does. A hashmap you build by hand (not pulled from a response through `json-ref`/`json-list`) has no encoding, so it is rejected.

Selections in every pane showing the buffer follow the text. A cursor where text is inserted moves past it. A cursor on replaced or deleted text lands where the new text starts.

A range edge inside a character made of several char offsets widens to cover the character, and an insertion inside one moves to its start. Text inserted at the very end of the buffer gets its own line break, and the buffer's last line break is never deleted.

Both work on `pane`'s buffer whether or not a pane shows it. When `pane` has no pane on the buffer (it carries none, or its pane shows another buffer), the call raises while you are typing in Insert mode in that buffer or a paste is in progress there.

Both raise and change nothing for:

- an edit past the end of the buffer (for `apply-text-edits!`, one whose range ends on a line past the end), a range that ends before it starts, or overlapping ranges;
- edits from servers with different position encodings (`apply-text-edits!`);
- a read-only buffer, or one where a `|` is running;
- a buffer whose generation is not `#:expect-generation`.

`#:expect-generation` guards against a stale edit. Given a `buffer-generation` value, the call fails if the buffer has changed since. It raises if the value belongs to another buffer or is not a generation.

With an empty list of edits, `apply-text-edits!`, `edit-text!` and `apply-workspace-edit!` change nothing and skip the changed-since check. They still raise for a value that is not this buffer's generation.

### Going to a location

`goto-location!` takes `loc` in one of three forms:

- an LSP `Location`/`LocationLink` JSON handle from a server's response;
- a hashmap of `'target`, a file path, and `'line` and `'char-col`, char-indexed. The path is:
  - never a URI such as `file://…`;
  - written as `./part:x` when it is relative and its first part holds a colon, since `part:x` alone reads as a URI;
- a hashmap of `'target`, a pane value, and `'char-offset`.

It returns `#f`, moving nothing, when the line `loc` names is past the end of its file. A `'char-offset` past the end of the buffer raises.

### Insert keys

`insert-key!` works only in Insert mode, from inside a command bound to an Insert-mode key. It lets a binding decide, when the key is pressed, whether to override the key's normal behaviour or fall back to it. For example, binding Tab to complete after a letter and insert a tab everywhere else:

```scheme
(define-command! "tab-or-complete" "Complete after a letter, else insert a tab."
  (lambda (pane)
    (if (letter-before-cursor? pane)
        (call! "completion-trigger" pane)
        (insert-key! pane "tab"))))
(bind-key! 'insert "tab" "tab-or-complete")
```

`letter-before-cursor?` is a helper you write yourself, not an editor function.

### Pasting

`paste-text!` does what pasting `text` would do at that moment:

- In Insert mode it goes in at every cursor, with no auto-pairs or auto-indent.
- In Normal and Extend mode it replaces each selection; at a cursor (a one-character selection) it goes in before the cursor.
- On the `:` prompt, in a prompt, a search or a picker, line breaks become spaces.

A list of strings, such as `read-register`'s, is placed the way `p` places a register: one string per selection when the counts match, all of them joined otherwise. A prompt always gets them joined.

Pasting into a buffer raises when the buffer is read-only or busy with a running `|`. The [`on-paste`](../writing-plugins/hooks.md#rewriting-a-paste) handlers rewrite the text first, and it is in the buffer when `paste-text!` returns.

`paste-text!` ends a pending `on-next-char!` read without a character, as a terminal paste does.

What `.` repeats depends on where `paste-text!` ran:

- From an Insert-mode key's binding, `.` repeats it by running the binding again.
- From a hook or a timer during Insert mode, `.` repeats the paste.

For example, a key that inserts the working directory, in Insert mode and on the `:` prompt:

```scheme
(define-command! "insert-cwd" "Insert the working directory."
  (lambda (pane) (paste-text! pane (cwd))))
(bind-key! 'insert "ctrl-g" "insert-cwd")
(bind-key! 'command "ctrl-g" "insert-cwd")
```

## Registers

| Call | Effect |
|------|--------|
| `write-register!` | `(write-register! name values)`{.sig} Store `values` (a list of strings, one per selection) in register `name`. Values with no text empty the register |
| `read-register` | `(read-register name)`{.sig} The contents of register `name` as a list of strings, or `#f` if it's empty |
| `register-name?` | `(register-name? name)`{.sig} `#t` when `name` is a register `read-register` and `write-register!` accept, `#f` for any other string |
| `set-register-prefix!` | `(set-register-prefix! name)`{.sig} Target register `name` for the rest of the current command body's `call!`s. See [Register prefix](../writing-plugins/commands.md#register-prefix) |

`write-register!` and `read-register` use the same list shape. A string a script writes pastes as whole lines when it ends in a newline, inline otherwise. So `(write-register! "3" (read-register "3"))` keeps the text but loses the shape of an entry that was yanked inline and happens to end in a newline.

The valid names are the set the [`"` register prefix](../copy-and-paste.md#register-prefix) accepts:

- `0`–`9` and `q`, the default macro register: a recorded macro reads as a list of one string, its keys in the notation [Macros](../copy-and-paste.md#macros) describes, and text written to one of them replays as the keys it spells.
- `k`, the kill-ring head: writing it acts like a yank to the kill ring, so values with no text add nothing to it.
- `c`, the system clipboard: reading it while the clipboard holds no text answers `#f`.
- `b`, the black hole: writing it discards the values, with no message, and reading it answers `#f`.

Reading a register nothing was written to answers `#f`.

## Language & syntax

| Call | Effect |
|------|--------|
| `define-language!` | `(define-language! name [exts] [globs] [shebangs])`{.sig} Define a language, or replace how an existing one is detected. `exts`, `globs` and `shebangs` are lists of strings that default to `'()`: file extensions without the leading dot, glob patterns matched against the end of a file's path, and the names of the interpreters a file's first line may run. Of two definitions from the same rank, the first wins and the later is ignored with a warning |
| `configure-language!` | `(configure-language! name [#:roots files] [#:language-id id] [#:comment-tokens tokens] [#:block-comment-tokens pairs])`{.sig} Set a defined language's project root markers, language server identifier and comment tokens. See [Configuring a language](#configuring-a-language) |
| `bundled-languages` | `(bundled-languages)`{.sig} Every language HUME ships language data for, sorted |
| `register-grammar!` | `(register-grammar! name grammar-path symbol highlights-path [#:injections path] [#:textobjects path] [#:indents path] [#:context path] [#:folds path] [#:locals path])`{.sig} Register an already-compiled tree-sitter grammar for language `name`. `grammar-path` is the path of the grammar's library, `symbol` the C symbol that library exposes, as a string, and `highlights-path` the path of its highlight query. Each keyword is the path of one more query file. Of two grammars from the same rank, the later replaces the earlier. See [Registering a grammar](#registering-a-grammar) |
| `language-has-grammar?` | `(language-has-grammar? name)`{.sig} `#t` if `name` has a registered grammar that hasn't failed to load |
| `syntax-captures` | `(syntax-captures pane language query [#:ranges ranges])`{.sig} The matches a tree-sitter `query` finds in the buffer's syntax tree, as a list with one item per match. Each match is a list of `(name start-char end-char)` entries, one per node it captures, `name` being the capture's name without its `@`. See [Syntax captures](#syntax-captures) |
| `parsed-text-captures` | `(parsed-text-captures parsed language query)`{.sig} The matches `query` finds in the text a [text formatter](#formatting-popup-text) is drawing, as `syntax-captures` returns them for a buffer, over every line. `parsed` is the formatter's second argument, and names that text only while the formatter runs. See [Syntax captures](#syntax-captures) |

[Teach HUME a new language](../syntax-highlighting.md#teach-hume-a-new-language) shows `define-language!`, `configure-language!` and `register-grammar!` with examples.

### Configuring a language

`configure-language!` takes:

- `#:roots`: the project root markers, a list of file names;
- `#:language-id`: the identifier language servers know the language by, when that differs from `name`;
- `#:comment-tokens`: its line comment tokens, a list of strings;
- `#:block-comment-tokens`: its block comment pairs, a list of `(start . end)` string pairs.

A keyword left out leaves its setting as it is. Values rank as `define-language!`'s definitions do. A `name` no language defines logs an error and changes nothing.

### Registering a grammar

During startup (`init.scm` and the plugins it loads at startup), a grammar `register-grammar!` registers loads the first time a file or an embedded block needs it. At any other time it loads at once, and the call raises if it can't.

### Syntax captures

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

### Installed grammars

These calls name the folders where HUME keeps installed grammars, and carry out the steps that install one there. [PLUM](../core-plugins/plum.md) installs grammars through them, and so can any plugin that fetches grammars its own way. At startup HUME registers the current install of each installed grammar of a language in `(bundled-languages)`, whichever plugin installed it and whether or not that plugin is loaded. The folders are in HUME's data directory, so each call that names one raises when `(data-dir)` is `#f`.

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

## Diagnostics & decorations

Any plugin can populate these, though LSP diagnostics and inlay hints are the heaviest users. The LSP-only calls are on the [Language Server API](lsp-api.md) page.

Every setter takes a `source`: a string your plugin chooses, such as its own name, naming its decorations of that kind on the buffer. A call replaces everything the source set there before, so pass every entry each time, and `'()` to remove them all. An entry's `'scope` is a theme scope name, a string.

| Call | Effect |
|------|--------|
| `diagnostics-for-buffer` | `(diagnostics-for-buffer pane [#:severity floor] [#:range range])`{.sig} The buffer's first 1000 diagnostics by position, at or above `floor`, a severity symbol (default: the `lsp-diagnostics-min-severity` option). `range`, a hashmap of `'start-char` and `'end-char`, restricts them to that char range. See [Diagnostic entries](#diagnostic-entries) |
| `diagnostic-counts` | `(diagnostic-counts pane [#:severity floor])`{.sig} A hashmap of `'error`, `'warning`, `'info` and `'hint` to the buffer's count of each; a severity below `floor` (default: `lsp-diagnostics-min-severity`) counts 0 |
| `diagnostic-glyph` | `(diagnostic-glyph severity)`{.sig} The mark the status line shows for a severity symbol: `"✘"` for `'error`, `"⚠"` for `'warning`, `"ℹ"` for `'info`, `"·"` for `'hint`. Raises on any other symbol |
| `set-inlay-hints!` | `(set-inlay-hints! pane source hints)`{.sig} Replace `source`'s inlay hints for the buffer. `hints`: a list of hashmaps of `'char-offset`, `'text` and `'side`, which is `'before` or `'after`. An offset inside a character puts a `'before` hint before the whole character and an `'after` hint after it |
| `register-sign-source!` | `(register-sign-source! pane source priority)`{.sig} Reserve a gutter sign slot for `source` on the buffer, ordered among every source registered for it by `priority`, an integer, higher first, ties broken by source name |
| `unregister-sign-source!` | `(unregister-sign-source! pane source)`{.sig} Give back `source`'s gutter sign slot on the buffer and remove its signs there; the sources after it move up a slot. Does nothing for a source not registered on the buffer |
| `set-signs!` | `(set-signs! pane source signs)`{.sig} Replace `source`'s gutter signs for the buffer. `signs`: a list of hashmaps of `'line`, `'text` and `'scope`; add `'end-line` to put the sign on every line from `'line` up to, not including, `'end-line`. `source` must already be registered with `register-sign-source!`. See [Decoration entries](#decoration-entries) |
| `set-virtual-lines!` | `(set-virtual-lines! pane source lines)`{.sig} Replace `source`'s virtual (ghost) lines for the buffer. `lines`: a list of hashmaps with `'line` and `'text` required, and optional `'side` (`'before` or `'after`, default `'after`), `'scope` and `'segments` (see [Decoration entries](#decoration-entries)). A line break in `'text` raises |
| `set-eol-text!` | `(set-eol-text! pane source lines [#:hide-on-insert-line bool])`{.sig} Replace `source`'s end-of-line text for the buffer. `lines`: a list of hashmaps of `'line`, `'text` and `'scope`. When two entries name the same line, the first one in the list wins it. With `#:hide-on-insert-line #t` (default `#f`), the text hides on the cursor's line while you type in Insert mode |
| `set-extra-highlights!` | `(set-extra-highlights! pane source spans)`{.sig} Replace `source`'s extra syntax highlights for the buffer. `spans`: a list of hashmaps of `'start-char`, `'end-char` and `'scope`; an edge inside a character widens the span to the whole character, and the call raises for an empty or reversed span or one past the end of the buffer |
| `set-line-backgrounds!` | `(set-line-backgrounds! pane source entries)`{.sig} Replace `source`'s full-line background tints for the buffer. `entries`: a list of hashmaps of `'line` and `'scope`; add `'end-line` to tint every line from `'line` up to, not including, `'end-line`. When two entries cover the same line, the first one in the list wins it |
| `set-conceals!` | `(set-conceals! pane source entries [#:overlaps 'drop])`{.sig} Replace `source`'s conceals for the buffer. A conceal draws part of a line as something else. `entries`: a list of hashmaps of `'start-char` and `'end-char`, the ranges to hide. See [Conceals](#conceals) |

### Diagnostic entries

A `diagnostics-for-buffer` `range` raises if it ends before it starts or past the end of the buffer. It may also be the `"range"` of `lsp-primary-range-params`, which raises once the buffer has changed since it was taken.

Each `diagnostics-for-buffer` entry is a hashmap with:

- `'start-char` and `'end-char`: a diagnostic past the last character of the buffer starts on that character;
- `'start-line`, and `'end-line`, one past the last line the diagnostic touches;
- `'grapheme-col`: the 0-based column, counted in characters as you see them;
- `'severity` (`'error`, `'warning`, `'info`, or `'hint`) and `'severity-rank`, a number from `0` for an error to `3` for a hint;
- `'message`, a string, and `'code` and `'source`, each a string, or the symbol `null` when the diagnostic has none;
- `'raw`, a JSON handle onto the diagnostic as the server sent it, and `'server`, the server that published it.

[Hooks](../writing-plugins/hooks.md) shows `diagnostics-for-buffer` and the hook that feeds it.

### Decoration entries

A `set-virtual-lines!` `'segments` is a list of hashmaps of `'start-char-col`, `'end-char-col` and `'scope`, char-column ranges in `'text`. An edge inside a character widens the segment to the whole character, and two segments sharing a character raise.

A decoration whose `'scope` names a scope new to the session raises, naming its entry, once the session holds the most distinct scope names it can (65 280).

A sign source's gutter slot is reserved the first time it registers for a buffer, before it places any sign, so the gutter's width stays stable as signs come and go. The slot stays reserved across `:e!` until the buffer closes or `unregister-sign-source!` gives it back, and re-registering the same `source` for the same buffer only replaces its priority.

When two `set-signs!` entries cover the same line, the first one in the list wins it. `set-signs!` raises for a `source` that is not registered, for a line past the buffer's last, and for a control character in `'text`.

Line backgrounds have no priority: same-line entries from different sources break ties by source name.

Signs, virtual lines, end-of-line text and line backgrounds stay on their line while you edit it, and move with it when lines are added or removed above. They go away when their line is deleted, or joined onto the line above or below. On a join, only the decorations of the line whose end survives stay, on the joined line.

### Conceals

Each `set-conceals!` entry is a hashmap of `'start-char` and `'end-char`, a range to hide, with optional keys:

- `'text`, drawn in its place;
- `'scope`, coloring that text (it needs `'text`);
- `'reveal`, a hashmap of `'start-line` and `'end-line`, end-exclusive, naming further lines that show this entry's source too.

A selection touching the entry's own line or any of its `'reveal` lines shows the source instead of the conceal. An empty range needs `'text` and draws it before that char, hiding nothing. An edge inside a character widens the range to the whole character.

The call raises for an entry:

- out of range, ending before it starts, crossing a line break, or covering a line's break;
- with an empty `'text`, or a `'text` with a line break or other control character;
- with an empty range at the very end of the text;
- overlapping an earlier entry of the same `source`.

With `#:overlaps 'drop` (default `'error`), an entry overlapping an earlier one is left out instead, so the earlier entry in `entries` wins. Entries overlap when:

- two hidden ranges share a character;
- an empty range lies strictly inside a hidden one;
- two empty ranges sit at one position.

Conceals from different sources are taken in source-name order, and a conceal overlapping one already taken on its line is left out.

A conceal's hidden range follows the text it covers, and text typed at either edge lands outside it. It goes away when that text is deleted or an edit leaves it across a line break. A conceal that draws text in an empty range stays before the character it was drawn before, and stays even when that character is deleted.

## Completion

A plugin registers a completion *source*; the editor drives it. A request goes to:

- every source registered for the buffer, on `Ctrl-Space` in Insert mode (the `completion-trigger` editor command);
- the source a trigger character was registered for, when you type that character;
- the source a typed command declared, on the first `Tab` on its argument;
- the source for the shell the `shell` option runs, on the first `Tab` on the `|` prompt.

All answers are ranked together in one menu, each against its own source's token, the word being completed; no source renders its own UI.

[Completion sources](../writing-plugins/completion.md#completion-sources) has the full walkthrough (a static source, richer items, trigger characters, an asynchronous typed-command argument source) and every option `register-completion-source!` takes. [Hooks](../writing-plugins/hooks.md) has the `on-trigger-char` and `on-completion-accept` lambda signatures. The per-server variants of the two trigger calls are under [Attachment triggers](lsp-api.md#attachment-triggers).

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
| `completion-top` | `(completion-top n)`{.sig} The top `n` ranked items of the open menu, each carrying its `source` |
| `completion-accept!` | `(completion-accept! idx)`{.sig} Accept item `idx` in `completion-top`'s ranked order, firing the `on-completion-accept` hook. Raises when no Insert-mode completion menu is open |
| `completion-dismiss!` | `(completion-dismiss!)`{.sig} Close the open menu; a no-op if none is open |

### Completion sources

`register-completion-source!` takes:

- `#:target` (required): `'buffer` or `'minibuf`.
  - A `'buffer` source serves Insert mode and is called as `(proc id pane prefix)`, where `prefix` is the word before the cursor.
  - A `'minibuf` source serves the `:` and `|` prompts and is called as `(proc id input cursor)`, where `input` is the whole line and `cursor` the cursor's place in it, counted in characters.
- `#:match`: how items are matched against what is typed: `'fuzzy` (default), `'string`, which keeps only the items that start with it, or `'delegated`, which takes the answer as already filtered and keeps its order.
- `#:priority` (`'buffer` sources only, default `0`): an integer that breaks score ties between sources, higher first.
- `#:token-chars` (`'buffer` sources only, default `""`): a string of characters that count as part of the word being completed, on top of the buffer's `word-chars`.
- `#:resolve #t` (`'buffer` sources only): the items come from the buffer's language server, so highlighting or accepting one may send `completionItem/resolve` for it.
- `#:cancel`: a procedure called as `(cancel id)` when HUME stops waiting for request `id` before its last answer.

`'buffer` and `'minibuf` sources have separate names. Registering `name` again under the same target replaces the earlier source. [Source options](../writing-plugins/completion.md#source-options) covers each option in full.

### Completion answers

A source answers request `id` by calling `completion-emit!` with it, at once or later from a callback. Each of `items` is one of:

- a string, an item with only a label;
- a hashmap with the keys of an LSP `CompletionItem` as symbols: `'label`, which is required, and any of `'detail`, `'insertText`, `'filterText`, `'sortText`, `'kind` and `'documentation`;
- a server's whole `textDocument/completion` response, as `lsp-request!` or `lsp-request-all!` delivered it.

`completion-emit!` takes:

- `#:incomplete #t` (`'buffer` sources only): call the source again as the user keeps typing, instead of filtering the first answer.
- `#:more #t`: more of the answer follows. Each part replaces the one before, so send every item found so far, and send the last part without `#:more`.
- `#:span` (`'minibuf` sources registered with `#:match 'delegated` only): a hashmap of `'start-char` and `'end-char`, the part of the line the answer completes, in place of the argument the cursor is in.
- `#:prefix` (the same sources only): what the first `Tab` inserts when the answer has several items: a string, or `#f` for nothing. Left out, `Tab` inserts what the items' insert texts all start with.

### Shell dialects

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

[Shell dialects](../writing-plugins/completion.md#shell-dialects) explains each in full.

## Pickers

Any plugin can drive a picker with these editor functions, opening one and pushing items into it instead of building its own fuzzy finder. [Custom pickers](../writing-plugins/input.md#custom-pickers) and [Live requery (live grep)](../writing-plugins/input.md#live-requery-live-grep) have full walkthroughs.

| Call | Pane | Effect |
|------|------|--------|
| `picker!` | focused | `(picker! pane items keymap [#:prompt text] [#:pending bool] [#:query text] [#:truncate side] [#:render proc] [#:on-close thunk])`{.sig} Open a fuzzy-finder panel over a fixed `items` list of `(display . payload)` pairs. `keymap` is a hashmap from each key the picker answers, a string, to a `(lambda (payload token) ...)`. Returns a token, or `#f` when a `#:repeatable` command's `.` answers the picker without opening it. See [Picker keys](#picker-keys) and [Picker options](#picker-options) |
| `live-picker!` | focused | `(live-picker! pane keymap #:source proc [#:prompt text] [#:query text] [#:debounce-ms ms] [#:truncate side] [#:render proc] [#:on-close thunk])`{.sig} Open a picker whose query runs `proc`, a function of the picker token and the query, on every keystroke, after `ms` milliseconds without typing (default 150). `keymap`, `#:truncate`, `#:render` and `#:on-close` as for `picker!`. Returns a token, or `#f` under `.` as `picker!` does. See [Picker options](#picker-options) |
| `picker-command-source` |  | `(picker-command-source argv-for [#:cwd dir] [#:nul bool] [#:ok-exit-codes codes])`{.sig} A `#:source` for `live-picker!` that runs the program `argv-for`, a procedure, names for the query. See [Picker options](#picker-options) |
| `picker-push!` |  | `(picker-push! token items)`{.sig} Append a batch of `(display . payload)` items to an open picker. Returns `#t`, or `#f` for a stale token. A `live-picker!` source passes the token it was called with; once the user has typed on, that token stops feeding the picker |
| `picker-replace!` |  | `(picker-replace! token items)`{.sig} Replace an open picker's items. Returns `#t`, or `#f` for a stale token |
| `picker-source-spawn!` |  | `(picker-source-spawn! token cmd args [#:cwd dir] [#:nul bool] [#:ok-exit-codes codes])`{.sig} Stream a subprocess's stdout lines into an open picker as items. Returns `#t`, or `#f` for a stale token, starting nothing; raises when the program can't be started. See [Picker options](#picker-options) |
| `picker-source-stop!` |  | `(picker-source-stop! token)`{.sig} Kill a picker's still-running spawned source. Returns `#f` for a stale token |
| `picker-move!` |  | `(picker-move! token count [#:by step])`{.sig} Move the selection of the picker `token` names by `count` rows, pages or half pages (`step`: `'row`, the default, `'page` or `'half-page`); a negative `count` moves up |
| `picker-close!` |  | `(picker-close! token)`{.sig} Close the picker `token` names, calling its `#:on-close` |

### Picker keys

In an item, `display` is the string shown and matched against, and `payload` any value but `#f`.

`keymap` is a hashmap, not a keymap `attach-keymap!` names. Each key is a string written as `bind-key!` writes one key, and each value a procedure of two arguments: the selected item's payload, or `#f` when nothing matches, and the picker's token.

- A binding closes the picker with `picker-close!` and moves its selection with `picker-move!`. Nothing else does.
- [`stdlib/picker-keymap`](standard-library.md#picker-keymap) returns a keymap with the usual keys to move, close and open the selected item.
- `picker!` raises when two keys of the keymap are the same key, such as `"ctrl-n"` and `"c-n"`.

A key the `keymap` leaves unbound edits the query: a plain character types into it, `Backspace` deletes a character from it, `Ctrl-w` deletes a word and `Left` or `Right` moves the cursor in it.

### Picker options

`picker!`'s keywords:

- `#:prompt` is the label shown before the query (default `""`).
- `#:query` is the query the picker opens with (default `""`).
- `#:pending #t` marks the panel as "results still arriving" until the first `picker-push!` or `picker-replace!`.
- `#:truncate` is `'head` (default) or `'tail`, the end of an over-long row that is cut.
- `#:render` styles or rewrites each row as it is shown; see [Drawing rows](../writing-plugins/input.md#drawing-rows).
- `#:on-close` is a procedure of no arguments, called once when the picker closes.

`live-picker!` takes the same keywords but `#:pending`, and:

- `#:source` (required): a procedure called as `(proc token query)`. It fills the picker with `picker-replace!`, `picker-push!` or `picker-source-spawn!`, through the `token` it was given.
- `#:debounce-ms` (default `150`): how long the user must stop typing before the source is called, in milliseconds.
- A `#:query` that is not empty runs the source as the picker opens.

`picker-command-source` and `picker-source-spawn!` run a program:

- `argv-for` is a procedure of one argument, the query. It returns the program and its arguments as a list of strings, or `#f` to run nothing.
- Each line of the program's output becomes an item whose display and payload are that line.
- `#:cwd` is the directory the program starts in (default: HUME's working directory).
- `#:nul #t` splits the output at NUL bytes, not at line breaks.
- `#:ok-exit-codes` is the list of exit codes that are no error (default `'(0)`). It replaces the default, so include `0`.

## Other UI widgets

| Call | Pane | Effect |
|------|------|--------|
| `prompt!` | focused | `(prompt! pane label callback [#:prefill text])`{.sig} Open a text prompt; `callback` fires once, later, with the confirmed text, or `#f` on cancel. Raises when another `prompt!` prompt is already open. When a `#:repeatable` command opened it, `.` repeats the answer without opening it; see [Dot-repeat](../writing-plugins/commands.md#dot-repeat) |
| `show-popup!` | focused | `(show-popup! pane text [#:anchor anchor] [#:kind kind] [#:lang language])`{.sig} Show a text popup, replacing any popup already showing. `#:lang` sets syntax highlighting, and the language's text formatter, when one is defined, draws the text; see [Formatting popup text](#formatting-popup-text). Returns a token for `close-popup!`, or `#f` if the popup didn't open. See [Popups](#popups) |
| `close-popup!` |  | `(close-popup! token)`{.sig} Close the popup `token` names |
| `show-menu!` | focused | `(show-menu! pane items callback)`{.sig} Show a selection menu over `items`, a non-empty list of `(display . payload)` pairs, each display a [row display](#row-display). `callback` gets the chosen row's payload, or `#f` when the menu is dismissed. Returns a token for `close-menu!`, or `#f` if the menu didn't open. See [Menus](#menus) |
| `close-menu!` |  | `(close-menu! token)`{.sig} Close the menu `token` names without calling its `callback` |
| `show-drawer-list!` | focused | `(show-drawer-list! pane items callback [#:selected row] [#:truncate side] [#:render proc])`{.sig} Show a list in the bottom drawer, replacing any drawer already open. Returns a token, or `#f`. See [The drawer](#the-drawer) |
| `close-drawer!` |  | `(close-drawer! token)`{.sig} Close the drawer `token` names |
| `update-drawer-list!` |  | `(update-drawer-list! token items callback selected [#:render proc])`{.sig} Replace the open drawer's rows in place, selecting row `selected`. Returns `#t` when applied, `#f` for a stale token. See [The drawer](#the-drawer) |
| `drawer-selection` |  | `(drawer-selection token)`{.sig} The open drawer's selected row as `(item . index)`, or `#f` for a stale token |

### Popups

`show-popup!`'s `#:anchor` places the popup:

- `'cursor` (default) floats near the cursor.
- `'bottom` docks above the statusline.
- `'fit` floats near the cursor while all of the text fits there, and docks otherwise, decided again whenever the screen changes.

A popup floating near the cursor never covers the cursor's line: when neither the rows above nor the rows below it have room for one line of text, or the cursor is scrolled out of view, the popup closes.

Its `#:kind` sets how long it lives:

- `'sticky` (default) closes as soon as you leave the mode you opened it in.
- `'scrollable` stays open (`Ctrl-u`/`Ctrl-d` scroll it) until any other key, paste, or mouse input.

### Menus

`show-menu!` raises on an empty list, on a row whose spans don't fit its text, and on a row naming a scope new to the session at the limit. It returns `#f` when the editor is not in Normal or Extend mode, or moved on before the call landed. A menu never covers the cursor's line: when neither the rows above nor the rows below it have room for one row, or the cursor is scrolled out of view, the menu closes as if dismissed and `callback` gets `#f`. When a `#:repeatable` command opened it, `.` repeats the choice without opening it; see [Pickers and dot-repeat](../writing-plugins/input.md#pickers-and-dot-repeat).

### Row display

A menu row, a drawer row and a row a picker's `#:render` returns are each given as a row display, one of:

- a string, or a symbol, read as its name;
- a hashmap with the row's text under `'text`, its `'spans` to style parts of the text, if any, and a `'selected-scope` for the selected row, if any.

Each span is a hashmap of `'start-char` and `'end-char`, char offsets into the text, end-exclusive, and `'scope`, a theme scope name, a string or a symbol.

- Add `'selected-scope name` to style the span with another scope while its row is the selected one; without it, `'scope` styles the span on every row.
- A span edge inside a character widens the span to the whole character.
- A span that is empty, runs past the text, or shares a character with another raises.

The row's own `'selected-scope name` styles the whole row with `name` in place of the list's selected-row style (`ui.menu.selected` in a menu or the drawer, `ui.text.focus` in a picker) while it is selected. A theme that leaves `name` unstyled shows that row in its default style when selected. Its spans still style their text on top.

A row naming a scope new to the session raises, naming the row, once the session holds the most distinct scope names it can (65 280); a row a `#:render` proc returns closes its list instead.

### The drawer

`show-drawer-list!` lists `items`, a non-empty list of `(display . payload)` pairs, each display a [row display](#row-display), in the bottom drawer. It raises on empty `items`: close the drawer, or don't open it, instead.

`#:selected` is the row to open on (default 0, clamped into `items`), scrolled into view. `Enter` calls `callback` with `(payload token)`: the selected row's payload, and the token of the drawer that called it. The drawer stays open. `Esc` closes it and calls `callback` with `#f` and the token, and `close-drawer!` closes it without calling `callback`. [Drawer](default-keys.md#drawer) lists the drawer's keys.

A row too wide for the drawer is cut to fit, with `…` at the dropped end. `#:truncate` picks the end: `'tail` (default) drops the back and keeps the start, and `'head` drops the front and keeps the end.

With `#:render`, `items` can be any values but `#f`, one per row, each its row's payload. Before showing rows it hasn't drawn at its current width, the drawer calls `(render rows budget)`. `rows` are the items of those rows, top to bottom, and `budget` is how many terminal cells one row gets. `render` returns one [row display](#row-display) for each.

Each row is drawn once for a given width, so `render` runs again only:

- for rows scrolled into view;
- for every visible row after the drawer changes width;
- after `update-drawer-list!`.

A row still wider than `budget` is cut at the `#:truncate` end.

`render` can read buffers, selections and settings but not change the editor. Calls that need language servers, diagnostics, completion, timers or background processes raise. An attempt to change the editor, an error, or a result that isn't one row display per item (a row whose spans don't fit its text included) closes the drawer, calls `callback` with `#f`, and shows the error.

A new drawer replaces the one already open. The outgoing drawer's `callback` fires with `#f` and its own token, so its owner knows that drawer is gone and can tell this from its new drawer closing.

`show-drawer-list!` returns the token `close-drawer!`, `update-drawer-list!` and `drawer-selection` take. It returns `#f`, with a warning, when the editor is not in Normal or Extend mode, and `#f` when the editor moved on before the call landed. `.` never records a drawer pick; see [Pickers and dot-repeat](../writing-plugins/input.md#pickers-and-dot-repeat).

`update-drawer-list!` takes `#:render` as `show-drawer-list!` does, and the drawer keeps the `#:truncate` it opened with. `selected` is clamped into `items`. To keep the current row, pass `(cdr (drawer-selection token))`.

`update-drawer-list!` raises, as `show-drawer-list!` does, on:

- empty `items` (close the drawer instead of clearing it);
- a row whose spans don't fit its text;
- a row naming a scope new to the session at the limit.

### Formatting popup text

A popup shown with `#:lang language` is drawn through the script function `format-text/<language>` when one is defined and `language` has a grammar installed: `format-text/markdown` for a Markdown popup. The completion menu's documentation box calls `format-text/markdown` for Markdown documentation, under the same condition. A plugin whose manifest lists the function in `#:functions` is loaded the first time such a popup opens.

The function runs once per text, as `(format-text/<language> text parsed)`. `text` is the popup's text, ending with a line break, and `parsed` names its syntax tree for `parsed-text-captures`.

Like a drawer's `#:render`, it can read the editor but not change it. It returns a hashmap, every key optional:

| Key | Value |
|---|---|
| `'conceals` | A list of entries as `set-conceals!` takes them. A `'reveal` has no effect: nothing in a popup shows its source |
| `'overlaps` | `'error` (default) or `'drop`, as `set-conceals!`'s `#:overlaps` |
| `'line-backgrounds` | A list of entries as `set-line-backgrounds!` takes them |
| `'highlights` | A list of entries as `set-extra-highlights!` takes them |

Char offsets and lines count from the start of `text`. The popup wraps the text as drawn. An error, a change to the editor, or a result that is malformed or doesn't fit the text is logged, and the popup shows its text highlighted, as written.

## Timers

| Call | Effect |
|------|--------|
| `after!` | `(after! ms thunk)`{.sig} Call `thunk` with no args once `ms` milliseconds pass. Returns a timer for `cancel-timer!`, an opaque value: compare two with `equal?` |
| `cancel-timer!` | `(cancel-timer! timer)`{.sig} Cancel a timer `after!` made: its thunk never runs, even when already due. A no-op once the thunk has run or after an earlier cancel. Raises for anything but a timer, a job included |
| `debounce` | `(debounce ms proc)`{.sig} Wrap `proc` so each call reschedules it `ms` out, cancelling any call still pending from an earlier invocation |
| `debounce-by` | `(debounce-by ms proc [#:key proc])`{.sig} Same, but calls are grouped by the value `#:key` returns for their arguments: a call cancels only a pending call of its own group. `#:key` defaults to the first argument itself. To key by buffer when calls may carry different pane values for the same buffer, pass `#:key (lambda (pane . _) (buffer-key pane))` |

## Async & subprocesses

| Call | Effect |
|------|--------|
| `spawn-async!` | `(spawn-async! cmd args callback [#:cwd dir])`{.sig} Run `cmd` in the background; `callback`, `(lambda (result) ...)`, fires once, later, with the hashmap `run-capture!` returns. Returns a job for `cancel-async!`, an opaque value: compare two with `equal?`. A program that fails to start doesn't raise: `callback` gets the failure |
| `cancel-async!` | `(cancel-async! job)`{.sig} Kill a still-running `spawn-async!` job, or stop a `path-programs` listing, and drop its callback, even one already due; a no-op for a finished or cancelled job. Raises for anything but a job, a timer included |
| `run-inline-output!` | `(run-inline-output! cmd args [#:cwd dir] [#:env pairs])`{.sig} Run `cmd`, streaming its output to the terminal inside an `#:inline-output` command; `#:env` is a list of `("KEY" . "VALUE")` pairs added to the environment. Raises outside an `#:inline-output` command and on nonzero exit |
| `run-capture!` | `(run-capture! cmd args [#:cwd dir])`{.sig} Run `cmd`, blocking the editor until it exits. Returns the result hashmap below |

The result of `run-capture!` and `spawn-async!` is a hashmap of `'stdout`, `'stderr` and `'exit`:

- `'stdout`: the program's complete output, as a string.
- `'stderr`: its error output; past 8 KiB, the first and last 4 KiB of it.
- `'exit`: its exit code, or `#f` when it couldn't start (`'stderr` says why) or was killed by a signal. Compare it with `equal?`, not `=`.

A program that writes more than 64 MiB to stdout gets the answer of one that couldn't start.

`spawn-async!`, `run-inline-output!`, `run-capture!` and `picker-source-spawn!` take `cmd`, the program, and `args`, a list of strings, and run the program directly, without a shell. They start it in HUME's working directory, or in `dir` (a relative `dir` is joined onto the working directory), and look it up on the `PATH` HUME started with. They deny git a credential prompt, so a private repository fails instead of waiting for a password.

The time a script spends waiting for a program it runs doesn't count toward its [script time budget](#script-time-budget).

[Filesystem and processes](../writing-plugins/files-and-processes.md) has examples.

## Diffing

| Call | Effect |
|------|--------|
| `diff-lines` | `(diff-lines old-text new-text)`{.sig} A hashmap whose `'hunks` are the line-level hunks where `old-text` and `new-text` differ. See [Line hunks](#line-hunks) |
| `diff-buffer-lines` | `(diff-buffer-lines pane ref-text)`{.sig} Same, with `ref-text` as the old side and the buffer's current unsaved content as the new side, faster than passing `(buffer-text pane)` to `diff-lines` |
| `buffer-revision-diff` | `(buffer-revision-diff pane id)`{.sig} A hashmap whose `'hunks` are those between revision `id` of the buffer's undo history (a number from `buffer-undo-tree`), as the old side, and the buffer's current content. Raises when the buffer has no such revision |
| `buffer-changes-since` | `(buffer-changes-since pane generation)`{.sig} The hunks from the buffer's text when `generation` (a `buffer-generation` value of the same buffer) was read, as the old side, to its current text, as a bare list of hunks; `#f` when HUME can't say what changed. Raises for another buffer's value |
| `diff-words` | `(diff-words old-text new-text)`{.sig} A hashmap whose `'hunks` are the word-level hunks within a single changed line. See [Word hunks](#word-hunks) |

### Line hunks

Both texts are split into lines the way HUME reads a file: every line ending becomes `\n`, and a missing final line break doesn't count as a change. Unchanged lines are left out. Each hunk is a hashmap of `'old-start-line`, `'old-end-line`, `'new-start-line`, `'new-end-line`, `'old-lines`, `'new-lines` and `'words`:

- `'old-start-line`/`'new-start-line` are 0-based line numbers, and `'old-end-line`/`'new-end-line` the line after the hunk's last one on each side, so a side's lines are `[start, end)`.
  - A pure insertion has an empty old range (`'old-start-line` equals `'old-end-line`). A pure deletion has an empty new range.
  - The empty side's line number is where the change happens, so it feeds straight into `set-signs!` or `set-virtual-lines!`.
- `'old-lines`/`'new-lines` are the text of those lines, without line breaks.
- `'words`, a hashmap of `'old` and `'new` spans, marks the words that changed inside the hunk. It is `#f` for a hunk too large to compare word by word.
  - An old-side span is a hashmap of `'line`, `'start-char-col` and `'end-char-col`: a line of the old text and char columns in it.
  - A new-side span is a hashmap of `'start-char` and `'end-char`: char offsets into the new text, counting each line ending as one character, ready for `set-extra-highlights!`.
  - Both are end-exclusive, and a span covering a whole line is left out.

### Word hunks

Each hunk of `diff-words` is a hashmap of `'old-start-char`, `'old-end-char`, `'new-start-char`, `'new-end-char`, `'old-text` and `'new-text`. The offsets are 0-based char offsets into `old-text` and `new-text`, and `'old-text`/`'new-text` hold the changed words.

- A pure insertion has an empty `'old-text`, and `'old-start-char` equal to `'old-end-char`.
- A pure deletion mirrors that on the new side.

It is meant for short texts such as one changed line. For long ones, compare lines with `diff-lines` first.

[Comparing text](../writing-plugins/text.md#comparing-text) has examples.

## Text & strings

Everyday string work (trimming, splitting on a separator, joining, case conversion, prefix and suffix tests) uses the standard string procedures and [SRFI 152](https://srfi.schemers.org/srfi-152/srfi-152.html)'s: `string-trim-both`, `string-split`, `string-join`, `string-upcase`, `string-prefix?`, `string-index`, `string-contains` and the rest. `string-length`, `substring`, and `string-ref` count Unicode characters (code points), not bytes or on-screen columns.

| Call | Effect |
|------|--------|
| `split-words` | `(split-words line word-chars)`{.sig} Every word in `line`, in order, split as the `w`/`b` motions and text objects split words, so a word here is what one of those would select. `word-chars` extends what counts as a word, like the buffer option of the same name (`""` for none), and raises for a value that option would refuse |
| `regex` | `(regex pattern)`{.sig} `pattern` compiled once, for `string-matches` and `buffer-search`. `pattern` is what you'd type at the `/` prompt: a regex, matching either case when it is all lowercase, or a literal after `v/`. `m/` is accepted and changes nothing, so a pattern written for `search-forward` works here too. Raises for an empty or invalid pattern. [Search navigation](../moving-around.md#search-navigation) describes the regex syntax and these prefixes |
| `string-matches` | `(string-matches text re)`{.sig} Every match of `re` in `text`, in order, as a list of `(start . end)` pairs: the character offsets where a match starts and the one after it ends, ready for `substring`. Matches don't overlap, an empty match is left out, and a match never ends partway through a character the editor shows as one, as `/` matches in a buffer |
| `string-common-prefix` | `(string-common-prefix strings)`{.sig} The longest start every string in `strings` shares, never ending partway through a character the editor shows as one (an accented letter written as two code points, an emoji sequence); `""` for an empty list |
| `string-fit` | `(string-fit s cells side)`{.sig} `s` cut to `cells` terminal cells as a picker or drawer cuts a row: `side` is `'head` or `'tail`, the end dropped behind a `…`. `s` itself when it fits. Never cuts through a character the editor shows as one |
| `string-width` | `(string-width s)`{.sig} How many terminal cells `s` takes, as a picker, menu or drawer row shows it |

## Filesystem & directories

The standard procedures of `(scheme file)` open, test and delete files: `open-input-file`, `call-with-output-file`, `file-exists?`, `delete-file` and the rest. These add what they lack. A failure to read, write, create, rename or delete a file raises an error that `file-error?` is true for.

A path given to any of these calls is taken as written, a relative one against HUME's working directory: see [Paths](#paths).

[Filesystem and processes](../writing-plugins/files-and-processes.md) shows how to read a plugin's own files.

### Directories

| Call | Effect |
|------|--------|
| `data-dir` | `(data-dir)`{.sig} HUME's data directory, or `#f` if unavailable. [File locations](../configuration.md#file-locations) says where it is |
| `runtime-dir` | `(runtime-dir)`{.sig} HUME's runtime directory, or `#f` if unavailable. [File locations](../configuration.md#file-locations) says where it is |
| `home-dir` | `(home-dir)`{.sig} The user's home directory, or `#f` when the environment names none |
| `cwd` | `(cwd)`{.sig} HUME's working directory (what `:pwd` prints) |
| `set-cwd!` | `(set-cwd! path)`{.sig} Change HUME's working directory, the one `:cd` moves. `path` is taken as written (see [Paths](#paths)), a relative one joined onto the current directory. Raises if `path` is not a directory. Works from `init.scm` too |
| `make-dir!` | `(make-dir! dir)`{.sig} Create directory `dir` and its missing parents. A directory already there is no error |
| `remove-dir!` | `(remove-dir! dir)`{.sig} Delete directory `dir` and everything in it. A missing `dir` is no error |
| `replace-dir!` | `(replace-dir! src dest)`{.sig} Move directory `src` to `dest`, replacing the directory at `dest` and creating `dest`'s parent if needed. Either `src` ends up at `dest`, or the call raises and leaves `dest` as it was, even if the [script time budget](#script-time-budget) runs out during it |
| `dir-entries` | `(dir-entries dir)`{.sig} The names of every entry of `dir`, files and directories, sorted. Raises when `dir` can't be read, a missing one included |
| `stems-with-suffix` | `(stems-with-suffix dir suffix)`{.sig} The names of `dir`'s entries that end in `suffix`, with `suffix` cut off, sorted; `'()` when `dir` doesn't exist |
| `path-entries` | `(path-entries dir prefix)`{.sig} The names in directory `dir` starting with `prefix` (ignoring letter case on Windows), sorted, as `:e` completes them. A directory's name ends in `/` (a link to a directory included), and hidden entries appear only when `prefix` starts with `.`. `'()` when `dir` can't be read |

### Files

| Call | Effect |
|------|--------|
| `dir?`<br>`file?` | `(dir? path)`{.sig} `(file? path)`{.sig} `#t` if `path`, with symbolic links followed, is a directory, or a regular file |
| `symlink?` | `(symlink? path)`{.sig} `#t` if `path` itself is a symbolic link |
| `read-file` | `(read-file path)`{.sig} The whole text of the file at `path` |
| `write-file!` | `(write-file! path text)`{.sig} Create the file at `path` with `text`, or replace its content |
| `remove-file!` | `(remove-file! path)`{.sig} Delete the file at `path`. A missing one is no error, where `delete-file` raises |
| `rename-file!` | `(rename-file! from to)`{.sig} Rename or move `from` to `to`, as the operating system does |

### Paths

| Call | Effect |
|------|--------|
| `path-join` | `(path-join seg ...)`{.sig} Join path segments with the operating system's separator |
| `path-parent` | `(path-parent path)`{.sig} `path` without its last part, as written: `"a/b"` for `"a/b/c.txt"`, `""` for `"c.txt"`, `#f` for `"/"` |
| `path-file-name` | `(path-file-name path)`{.sig} The last part of `path`, as written, or `#f` when it has none, such as `"/"` or a path ending in `..` |
| `path-absolute?` | `(path-absolute? path)`{.sig} `#t` if `path` names the same place from any working directory. See [Paths](#paths) |
| `path-separator` | `(path-separator)`{.sig} The operating system's directory separator, `"/"` or `"\\"` |
| `safe-path-segment?` | `(safe-path-segment? name)`{.sig} `#t` if `name` is a string safe to use as one path component on every platform: not empty, not `.` or `..`, and free of `/`, `\`, `:`, `"` and NUL; `#f` for anything else. Use it before joining a user-typed or downloaded name onto a path |
| `path->display` | `(path->display path [#:relative dir])`{.sig} `path` as `buffer-display-path` shows a file: absolute with the home directory as `~`, or with `#:relative dir`, relative to `dir` when inside it. See [Paths](#paths) |
| `first-path-outside` | `(first-path-outside dir paths)`{.sig} The first of `paths` that lies outside directory `dir` once every symbolic link in both is resolved, returned as you wrote it, or `#f` when none does. Use it to check that links, such as the ones an archive held, stay inside a directory. See [Paths](#paths) |

HUME has one working directory: `(cwd)` reads it, and `(set-cwd! path)` and `:cd` move it. A path given to a HUME call is taken as written:

- A relative path joins onto that directory.
- `~` and variables like `$HOME` are not expanded.
- `..` resolves the way the operating system resolves it: after a symlink it leaves the link's target, and after a directory that doesn't exist it raises. Other links stay as typed.

The standard file procedures, `load` and the programs HUME starts resolve a relative path against the same directory, since `set-cwd!` and `:cd` move the process's working directory too.

`path-absolute?` is `#t` for a path starting with `/` on macOS and Linux. On Windows it is `#t` for a drive path (`C:\x` or `C:/x`) or a network path (`\\server\share`), and `/x` is not absolute there.

For `path->display`, a relative `path` or `dir` is taken against the working directory. A `..` in either is followed on disk, so it raises when the folder before it doesn't exist (on Windows a `..` just removes the folder before it). The paths are then compared as written, without following symbolic links.

For `first-path-outside`, `dir` itself counts as inside. A link to a missing file counts as the path it names. The call raises when a path can't be resolved, such as a link that points back to itself.

### Listing programs

| Call | Effect |
|------|--------|
| `find-program` | `(find-program name)`{.sig} The path of the program `name` runs as, looked up on the `PATH` HUME started with (the one every program it starts gets); `#f` when there is none |
| `path-programs` | `(path-programs prefix extensions callback)`{.sig} List, in the background, the programs on `PATH` whose names start with `prefix`. Returns a job for `cancel-async!`. See [Listing programs](#listing-programs) |

`path-programs` calls `callback`, `(lambda (names done?) ...)`, as `PATH` is read, at most every 100 ms, with every name found so far, sorted, and a last time with `done?` `#t` as soon as the listing ends. A `callback` that raises stops the listing. On Windows a program is a file ending in one of `extensions` (`'(".exe")`), named without it.

### Data files

| Call | Effect |
|------|--------|
| `read-data-file` | `(read-data-file path)`{.sig} The one Scheme value written in the file at `path`, with `;` comments allowed around it. Raises, naming the file, when its text doesn't parse or holds more or fewer than one value, an empty file included. See [Data files](#data-files) |
| `data-file` | `(data-file dir name)`{.sig} The path of `name.scm` in `dir` when `dir` holds that file, else `#f`. Only a name spelled like one of `dir`'s files, letter case included, matches: `Rust` does not match `rust.scm` on any platform, and `../x` never reaches outside `dir` |
| `data-file-names` | `(data-file-names dir)`{.sig} The names of `dir`'s `.scm` files without the suffix, sorted; `'()` when `dir` doesn't exist |

`read-data-file` reads with `read`, so text that doesn't parse raises. It adds the file's name to the error and checks that the file holds one value and nothing more.

### File locks

| Call | Effect |
|------|--------|
| `try-lock-file!` | `(try-lock-file! path)`{.sig} Take an exclusive lock on file `path`, creating the file if needed: `#t` when taken, `#f` when another HUME or program holds it. Taking a lock the same run already holds raises. [File locks](#file-locks) says how long it lasts |
| `unlock-file!` | `(unlock-file! path)`{.sig} Release a lock `try-lock-file!` took; raises when this run doesn't hold it |

A lock from `try-lock-file!` lasts until `unlock-file!`, or until the run that took it ends, or until HUME exits, so no lock is left behind. A run is everything one event starts:

- the command a key or the `:` prompt runs, along with every command it `call!`s;
- one hook, timer or callback;
- loading `init.scm` and its plugins at startup.
