# `shells.scm`

Tab on the `|` line completes by the rules of the shell the `shell` option runs. Those rules
live here so a config can add a dialect for any shell; the contract `register-shell-dialect!`
takes is documented for users in `user-manual/docs/writing-plugins/completion.md` ("Shell dialects").

A word has two forms. Its *display* is the text on the line (`"my dir/a b"`, `my\ dir/a\ b`);
its *value* is what the shell reads for it (`my dir/a b`). Listing, prefix matching and the
shared prefix of several names work on values. A dialect converts between the two, once each
way: `parse` reads the line into a `shell-word`, `write` puts a value back on the line. Nothing
else reads shell syntax, the editor included.

The file holds, in order:

- **The word record** `shell-word`: `start` and `end` (the span, in characters), `command?`,
  `typed` (display: the word up to its last directory, plus a quote that opens right after it),
  `dir` (the value of `typed`), `open` (the quote open at the end of `typed`, or `#f`) and
  `prefix` (the value from the end of `typed` to the cursor). `typed` goes back on the line as
  the user wrote it, so `~/`, `$HOME/` and an escaped `\~/` survive completion. When the
  directory part ends on a variable that a following name would extend (`$TMPDIR`, whose value
  ends in `/`), `typed` also gets that separator, so a name is written as `$TMPDIR/foo`, never
  `$TMPDIRfoo`.
- **The registry**: `register-shell-dialect!` and the list it fills. A dialect is found by the
  file name of the `shell` program, its directory, case and `.exe` aside. The dialect registered
  last wins, so `init.scm` and plugins, which run after `shells.scm`, replace a shipped one by
  registering the same name or claiming the same program. A script imports `(hume shells)` by
  name before it calls `register-shell-dialect!` or a shipped dialect's procedures.
- **Shared scanning**: `%shell-scan` walks the line once with a dialect's `%shell-rules` (its
  escape character and the quotes it works inside, its quotes, operators, the operators and
  keywords after which a program name follows, its directory separators, whether `~` names the
  home directory) and one hook, `(read open c input i)`, `i` being the index after `c` in
  `input`, which decodes the units only that shell has (`$NAME`, `%NAME%`, PowerShell's
  doubled quotes, fish's `\n`) as a `%shell-unit`: its value, the chars it uses after `c`,
  and whether name characters after it would extend it
  (`$NAME` and `$env:NAME` yes, `${NAME}` and `%NAME%` no); or `#f` for a character that reads
  as itself. Each unit's value is kept only when the unit ends
  at or before the cursor: `my\‸ dir` completes `my`. A unit whose value ends with a separator
  ends the directory part, so an escaped `/` or a variable ending in one counts, and a separator
  inside quotes does too. Offsets are chars, the unit strings are indexed by and the one the
  completion source contract uses.
- **The dialects**: POSIX `sh` (also `bash`, `zsh`, `dash`, `ksh`, `ash`, `mksh`, `yash`, `posh`,
  `busybox`), fish, PowerShell and `cmd`,
  each a `%shell-rules` value, its `read` hook, and its writer. `shell/posix-parse` and
  `shell/posix-write` (and the same for `fish`, `pwsh`, `cmd`) are public so a new dialect can
  reuse them. `PATHEXT` is read once, at load.
- **The `|` completion source** `shell`, registered `'delegated`: it parses the word, checks
  the record and each text the dialect writes (a malformed one raises, naming the dialect),
  lists programs for a word in command position whose `dir` is empty (so `"gr` lists programs
  too) and directory entries otherwise (`path-programs`, `path-entries`, matched on values),
  answers with each `path-programs` report as one part (`#:more`) until the last, stops the
  listing from its `#:cancel` when the request ends without its last part, writes each name
  finished, gives a directory's item the LSP Folder kind, which the line's Enter goes into,
  and with several names writes their shared value prefix unfinished as the last part's
  `#:prefix`, so the first `Tab` inserts it, or `#f` when that prefix adds nothing to what is
  typed, so no escaped text is cut. With no
  dialect for the shell it answers nothing, which closes the menu, and logs a warning the first
  time per `shell` program until the configuration is reloaded: completing by another shell's
  rules could insert text this shell reads differently.

## The dialects' rules

| Dialect | Reads | Writes |
|---|---|---|
| POSIX | `\` escapes outside single quotes; inside double quotes only before `` $ ` " \ `` and a newline. `~/` at the word start, `$NAME`, `${NAME}`. Words end at `\| ; & ( ) < >`; a program follows `\| ; & (` | a backslash before each special character, a newline as `'\n'`; inside an open quote, only what that quote needs (`'\''` in single quotes) |
| fish | `\` escapes outside quotes (`\n`, `\t`, `\r` are control characters, any other character reads as itself); in single quotes only `\'` and `\\`, in double quotes `\"`, `\$`, `\\`. `~/`, `$NAME`. A program also follows `and`, `or`, `not` | a backslash before each special character, braces included; `\n` and `\t` for a newline and a tab |
| PowerShell | the backtick escapes outside single quotes (in double quotes `` `n `` and `` `t `` are control characters); `''` and `""` inside their quotes. `~` before a separator, `$env:NAME`, `${env:NAME}`, `$HOME`. Words also end at `{ } ,`, and a program follows `{`. `\` and `/` separate directories | a path that needs quoting in single quotes from the word start, `'` doubled; inside an open double quote, a backtick before `` ` " $ `` |
| `cmd` | `^` escapes outside quotes, `"` quotes, `%NAME%` anywhere. `\` and `/` separate directories, so `"C:\Program Files\"` ends its quote | a path that needs quoting in double quotes from the word start |

A finished name closes the quote the word is in, a directory's too, so a completed word stands
on its own; the next `Tab` parses it again, and its `typed` part keeps that quote open for the
name after it. An unfinished shared prefix leaves its quote open, since the user keeps typing
into it. PowerShell (on Windows) and `cmd` end a directory with `\`.
