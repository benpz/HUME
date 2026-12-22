# Commands

## Defining commands

Two verbs, matching the two kinds of command described in [Command mode](../reference/command-mode.md):

```scheme
(define-command! "command-name"
  "One-line description of what the command does."
  (lambda ()
    ...))

(define-typed-command! "typed-command-name"
  "One-line description of what the command does."
  (lambda ()
    ...))
```

`define-command!` registers an editor command: bind it to a key or run it with `call!`. The `:` prompt never reaches it. `define-typed-command!` registers a typed command, reachable only as `:typed-command-name`, never from a key or `call!`.

Start an editor command's name with your plugin's prefix and `/`, as the examples on this page do with `my-plugin/`; [Names](#names) has the rules. Both verbs take keywords after the lambda: [`#:inline-output`](#terminal-output) for a command that writes to the terminal and, for an editor command, [`#:repeatable`](#dot-repeat) for one that `.` should repeat.

### Arguments

A command's lambda declares the leading arguments it wants, `pane` always first:

- An editor command takes `()`, `(pane)`, `(pane count)` or `(pane count extend)`. `pane` is the pane the command was invoked through, as a [pane value](../writing-plugins.md#buffer-and-pane-values), `count` the key press's count prefix (`0` means no count was typed), and `extend` whether Extend mode is active.
- A typed command takes `()`, `(pane)`, `(pane arg)` or `(pane arg force)`. `arg` is the text typed after the command name (a string, or `#f` if none), and `force` whether `!` was appended. Without `arg`, the command rejects an argument; without `force`, it rejects `!`. A lambda with a rest parameter receives both.

Declare only as many leading arguments as the command uses: one that only touches selections takes `(pane)`, not `(pane count extend)`.

`define-command!` and `define-typed-command!` raise for a lambda that needs more than three arguments. An editor command can take more as optional ones, which only a script passes: see [Arguments only a script passes](#arguments-only-a-script-passes).

### Description and usage

The doc is one line: the `:` prompt shows it beside the command's name as you type. A typed command that takes `arg` says how to write it with `#:usage`, shown after its name once the name is typed, with square brackets around an optional argument. This one takes both an argument and `!`:

```scheme
(define-typed-command! "greet"
  "Print a greeting, in capitals with !."
  (lambda (pane arg force)
    (let ((text (string-append "Hello, " (or arg "world"))))
      (log! 'info (if force (string-upcase text) text))))
  #:usage "[<name>]")
```

`:greet` prints `Hello, world`, `:greet Ada` prints `Hello, Ada` and `:greet! Ada` prints `HELLO, ADA`. The prompt shows its usage as `:greet[!] [<name>]`: `[!]` because the lambda takes `force`, then the `#:usage` text. With `(lambda (pane arg) ...)` it would read `:greet [<name>]`. `#:usage` on a lambda without `arg` raises, and so does `#:complete`, which names a [completion source](completion.md#completion-sources) for the argument.

### Aliases

`#:aliases` gives a typed command other names, usually shorter ones, as `:w` is for `:write`:

```scheme
(define-typed-command! "word-count"
  "Show how many words the buffer has."
  (lambda (pane) ...)
  #:aliases '("wc"))
```

`:wc` now runs `:word-count`. The `:` prompt shows both names in one row. A plugin that loads lazily also lists the alias in its [manifest](packaging.md#aliases-in-the-manifest), so that it works before the plugin has loaded.

### Names

Command names follow these rules:

- Start every `define-command!` name of a plugin with one shared prefix and `/`, such as `git-diff/toggle-inline-diff`, so plugins never collide. The prefix is usually the plugin's name, but only has to be unique. Typed command names take no prefix. The examples on this page use `my-plugin/`.
- Names ignore case: `:Hello`, `:HELLO` and `:hello` run the same command. `define-command!`, `define-typed-command!` and `declare-plugin!` raise for a name already taken, and two names that differ only in case collide.
- An editor command name must be lowercase: `define-command!` and `#:commands` raise for any other. A typed command name may use any case, and `:` Tab completion fills in the spelling it was defined with.
- A typed command name starts with a letter, `-` or `_` and continues with letters, digits, `-` or `_`. `b` followed only by digits is taken, since `:b2` switches to buffer 2. `define-typed-command!` and `#:typed-commands` raise for any other name.
- An alias follows the same rules as a typed command name, and is taken once defined.

### Terminal output

A command that writes to the terminal (an installer, a git operation) takes `#:inline-output #t`, with either verb:

- The first time the command prints something, the editor's screen gives way to its output. A run that prints nothing (an up-to-date check, a validation error) never shows an empty screen.
- Once something is printed, HUME waits for a key press before returning to the editor.
- While the output is on screen, `Ctrl-c` interrupts the running program and never quits HUME.
- This holds however the command is reached: a key binding, `:`, or, for an editor command, `call!` from another command's body, a hook or a timer. A command `call!`'d from inside another `#:inline-output` command shares its output screen and key press prompt.

Inside such a command, what the command writes to the current output port, with `display`, `write` or `newline`, reaches the terminal, and so does the output of a program `run-inline-output!` runs. `run-inline-output!` raises outside such a command, `init.scm` included, and text written outside one becomes messages (see [Output](../scripting.md#output)).

```scheme
(define-command! "my-plugin/fetch-config"
  "Clone the team config repo into the data directory."
  (lambda ()
    (run-inline-output! "git" (list "clone" "--"
                                     "https://github.com/team/hume-config.git"
                                     (path-join (data-dir) "config"))))
  #:inline-output #t)
```

[Filesystem and processes](files-and-processes.md) covers the other ways to run a program.

## Sharing functions

A plugin can't load another plugin's Scheme files. A procedure it offers to other plugins and to `init.scm` is a script function, defined with `define-function!`:

```scheme
(define-function! "my-plugin/greeting"
  "Build a greeting for a name."
  (lambda (name)
    (string-append "Hello, " name)))
```

Other code runs it with `call!`, which passes it the arguments as given and returns what it returns: `(call! "my-plugin/greeting" "Ada")`.

- Its procedure takes any arguments: a function has no pane, count or extend flag unless it asks for them.
- No key runs it: a key bound to one reports an error, and the command picker doesn't list it.
- Its name follows the editor command rules above: lowercase, with the plugin's prefix.
- `#:inline-output #t` works as it does for `define-command!`.
- List it in the plugin's `manifest.scm` under `#:functions`, so the first `call!` of it loads the plugin. See [Packaging](packaging.md).

Define a function rather than a command when it takes arguments a key press can't supply, or returns a value for its caller.

## Calling other commands

Use `(call! ...)` to run other commands from a plugin:

```scheme
(define-command! "my-plugin/delete-and-deselect"
  "Delete the selection, then collapse the cursor."
  (lambda (pane)
    (call! "delete-char-forward" pane)
    (call! "collapse-selection" pane)))
```

`call!` runs any editor command, built in or defined by a script, and any [script function](#sharing-functions). The exceptions are `repeat-last-action` and `pipe`, which run only from a key. It activates the target's plugin on demand.

To run a command the way pressing its key does, use [`run-command-as-key!`](../reference/plugin-api/commands.md#commands) instead. It runs `repeat-last-action` and `pipe` too, and a command that takes a character or a pattern asks the user for it. The command runs once your code has returned, not during the call.

A built-in command needs a pane to run on, so `call!` of one raises while `init.scm` and the plugins loaded at startup run. Call it from a key binding, a hook or a command.

Every editor command and script function, built in or defined by a plugin, is reached through `call!`: none is also a Scheme procedure. [Editor Commands](../reference/editor-commands.md) lists the built-in ones.

::: warning `call!` can't run typed commands
Typed commands like `write`, `quit`, or `edit` are not reachable through `call!`. Calling one raises, naming the `:` command to type instead, so `(call! "write")` will not save.
:::

### The pane argument

The first argument after the name is the pane the command acts through: `(call! "delete-char-forward" pane)`, `(call! "move-right" pane #:count 5)`.

- Most built-in commands act through whatever pane the value names, focused or not, as long as that pane still exists and still shows the buffer the value names. A few need the focused pane; [Editor Commands](../reference/editor-commands.md) lists them.
- A command defined by a script receives that pane as its `pane` argument, so pass on the one your command was given. A command whose procedure takes no arguments needs none.

### Return value

What `call!` returns:

- For a built-in command, `#f` when the command refused (a too-small split, the last pane, a find or text object that found nothing, …) and `#t` otherwise. `#t` means nothing was refused, not that anything changed.
- For a command or function defined by a script, whatever its body returns.

`call!` raises for a name it can't reach, and for a `pane` that doesn't resolve for that command.

### Counts

A count and the extend flag are written as keywords, after every other argument: `(call! "move-right" pane #:count 5)`, `(call! "goto-line-end" pane #:extend #t)`.

- Leaving `#:count` out means no count was typed, and so does `#:count 0`. `move-down` and `move-up` use this to choose between visual-line and buffer-line movement: `(call! "move-down" pane)` moves like a bare `j`, while `(call! "move-down" pane #:count 1)` moves one buffer line.
- A key-bound command that forwards its own `count`, as in `(call! "paste-after" pane #:count count)`, behaves like a built-in key binding.
- A negative count raises.
- A built-in command raises for a count written without `#:count`.
- A command defined by a script receives the count and the extend flag in the `count` and `extend` arguments it declares, as from a key. A number written without `#:count` reaches it as an argument of its own, after those.

### Characters and patterns

A few built-in commands take one more argument after the pane: what the command acts with. A key press asks for it; a script passes it.

- `find-forward`, `find-backward`, `till-forward`, `till-backward`, `replace`, `surround-add`, and `surround-select` take a Scheme character: `(call! "find-forward" pane #\x)`, `(call! "find-forward" pane #\x #:count 2)`. The character is required: to use one the user types, read it with [`on-next-char!`](input.md#reading-characters) and pass it on. Convert a one-character string with `(string-ref s 0)`.
- `search-forward`, `search-backward`, and `sift-within` take a pattern, and work as if you had typed it at their prompt and pressed `Enter`, without opening the prompt. The pattern is required: to use one the user types, read it with [`prompt-show!`](input.md#reading-a-line-of-text) and pass it on. `call!` returns `#f` when:
  - a search finds no match. The pattern still becomes the current search, as after `Enter`.
  - the pattern is invalid or empty. This is also reported in `:messages`, and the current search stays as it was.
  - `sift-within` would leave no selection: nothing matches, or with `!/` or `k!/` everything does.

`call!` raises an error for a string passed to a character command, a character passed to a pattern command, or an argument passed to a command that takes none.

### Example: trailing whitespace

Together, these make a command that removes trailing spaces and tabs from the selected lines, or from every line when no selection covers whole lines:

```scheme
(define-typed-command! "trim-trailing"
  "Remove trailing spaces and tabs."
  (lambda (pane)
    (when (pane-selections-charwise? pane)
      (call! "select-all" pane))
    (when (call! "sift-within" pane "(?m)[ \t]+$")
      (call! "delete-char-forward" pane)
      (call! "keep-primary-selection" pane))))
```

When nothing matches, `sift-within` leaves the selections as they were and returns `#f`, so the `when` keeps the command from deleting them.

### Arguments only a script passes

An editor command may take more arguments after `(pane count extend)` as optional ones, through a rest parameter or a `case-lambda` clause (see [Optional and rest arguments](../scripting/scheme-crash-course.md#optional-and-rest-arguments)). A key passes none of them, and a script can pass them with `call!`. A command that asks the user for a value from a key can take that value this way from a script:

```scheme
(define-command! "my-plugin/insert-snippet"
  "Pick a snippet and insert it."
  (lambda (pane count extend . snippet)
    (if (null? snippet)
        (pick-snippet pane)
        (paste-text! pane (car snippet)))))
```

From a key it opens the picker; `(call! "my-plugin/insert-snippet" pane "Hello")` inserts `Hello` without it. The extra arguments go after the pane, before `#:count` and `#:extend`. `pick-snippet` stands for your own picker code, and `paste-text!` pastes text at every selection (see [Editing text](text.md#editing-text)).

## Register prefix

To make the following `(call! …)`s in a command body target a register, call `set-register-prefix!` with a one-character register name (`0`–`9`, `q`, `k`, `c`, `b`; see [Register prefix](../copy-and-paste.md#register-prefix) for what each one holds):

```scheme
(define-command! "my-plugin/paste-kill-ring-after"
  "Paste the kill-ring head after the selection."
  (lambda (pane count)
    (set-register-prefix! "k")
    (call! "paste-after" pane #:count count)))
```

The prefix persists for the rest of the command body. The command passes its `count` on, so a count typed before its key repeats the paste.

A register the user types before the command's key, as in `"5` and then the key, goes to the first `call!` that yanks, deletes, changes or pastes, whether the command body makes it or a callback of a question the command asks (see [Asking the User](input.md)): that of an `on-next-char!`, a `prompt-show!` or a [`menu-show!`](../reference/plugin-api/ui.md#other-ui-widgets) selection menu, or a picker's `#:on-close`.

The black hole register (`"b"`) discards a selection without touching the kill ring or clipboard, for a command that throws text away as a side effect:

```scheme
(define-command! "my-plugin/delete-without-clobbering"
  "Delete the selection without overwriting the kill ring (same as \"bd)."
  (lambda (pane)
    (set-register-prefix! "b")
    (call! "delete" pane)))
```

## Dot-repeat

An editor command that `.` should repeat takes `#:repeatable #t`. `define-typed-command!` has no such keyword, since dot-repeat has no meaning for a `:` command, and `#:repeatable` and `#:inline-output` exclude each other:

```scheme
(define-command! "my-plugin/delete-and-repeat"
  "Delete the current selection; dot-repeatable."
  (lambda (pane)
    (call! "delete-char-forward" pane))
  #:repeatable #t)
```

`.` repeats a `#:repeatable` command with its first run's `count`, `0` included, unless you type a count before `.`.

When the command asks the user for something, `.` hands it the same answer instead of asking, and the command decides again what to do with it. The questions are those of [Asking the User](input.md) (`on-next-char!`, `prompt-show!`, `picker-show!`, `picker-show-live!`) and the selection menu of [`menu-show!`](../reference/plugin-api/ui.md#other-ui-widgets). This covers questions its callbacks ask, and a `#:repeatable` command bound to an Insert-mode key.

- Anything else that asks the user while a change is recorded (a non-repeatable command bound in Insert mode, a hook, a timer) ends the change there: `.` repeats only what came before.
- `.` raises an error when the re-run asks for something different or more than the first run did.

[Pickers and dot-repeat](input.md#pickers-and-dot-repeat) has the rules for a pick in a picker, a menu or a drawer.
