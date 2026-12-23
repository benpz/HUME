# Files & Processes

Plugins are trusted code: they can read and write any file and run any program, with no sandboxed subset of the filesystem.

## Files

For files, use the standard procedures (`open-input-file`, `file-exists?`, `delete-file`, and so on) and HUME's own (`read-file`, `write-file!`, `make-dir!`, `dir-entries`, `remove-dir!`, …):

- `(read-file path)` returns a file's whole text, and `(write-file! path text)` creates the file or replaces its content.
- `(make-dir! dir)` creates a directory and its missing parents.
- `(data-dir)` is HUME's data directory and `(runtime-dir)` its runtime directory (see [File locations](../configuration.md#file-locations)).
- `(path-join seg ...)` joins path segments with the operating system's separator.

Install or overwrite files only under `(data-dir)`, unless you have a specific reason to go elsewhere: HUME expects a plugin's own data (installed grammars, downloaded servers, plugin state) there. This keeps a plugin's notes in a folder of its own:

```scheme
(define (notes-dir) (path-join (data-dir) "my-plugin"))
(define (notes-file) (path-join (notes-dir) "notes.txt"))

(define (read-notes)
  (if (file-exists? (notes-file))
      (read-file (notes-file))
      ""))

(define (write-notes! text)
  (make-dir! (notes-dir))
  (write-file! (notes-file) text))
```

A file that can't be read or written raises an error (see [Errors](../scripting.md#errors)). [Filesystem & directories](../reference/plugin-api/files-and-processes.md#filesystem-directories) lists every call.

Before writing a helper of your own, check [Standard Library](../reference/standard-library.md): its directory and git commands cover what plugins need most often (sorted subdirectory listing, git work-tree detection and repo-root resolution).

## Running programs

To run a program, pick the call by what you need from it:

| Need | Call |
|------|------|
| Its output right away, from something quick (`git rev-parse`) | `(run-capture! cmd args)` |
| Output the user watches, inside an `#:inline-output` command (an installer, a `git clone`) | `(run-inline-output! cmd args)` |
| Its result later, without making the user wait | `(spawn-async! cmd args callback)` |
| Lines that fill a picker as the program prints them | `picker-source-spawn!`, or `picker-command-source` for a picker that reruns it on every query (see [Streaming items](input.md#streaming-items) and [Live requery](input.md#live-requery-live-grep)) |

All four start the program in HUME's working directory unless given `#:cwd`, and look it up on the `PATH` HUME started with; `find-program` does the same lookup. They deny git a credential prompt, so a private repository fails instead of hanging HUME.

Apart from a language server registered with [`register-lsp-server!`](../reference/lsp-api.md), these four are the only way to run a program, and none of them writes to a program's input. A program `run-inline-output!` runs reads what the user types in the terminal; the others get an empty input.

`run-inline-output!` also takes `#:env`, a list of `("KEY" . "VALUE")` pairs added to the child's environment. It raises an error if the command exits non-zero, so wrap it in a handler if a failure is expected.

`run-capture!` returns a hashmap of the program's result:

- `'exit`: its exit code, or `#f` when it couldn't start or a signal killed it. Compare it with `equal?`.
- `'stdout`: its output, as a string.
- `'stderr`: its error output.

```scheme
(define (current-branch dir)
  (let ((result (run-capture! "git" '("rev-parse" "--abbrev-ref" "HEAD")
                              #:cwd dir)))
    (and (equal? (hashmap-ref result 'exit) 0)
         (string-trim-both (hashmap-ref result 'stdout)))))
```

`run-capture!` blocks the whole editor until the command finishes: fine for something instant, not for anything that might take a moment while the user keeps typing. For that, run it in the background with `spawn-async!`. It returns at once and calls `callback` once the command has finished, with the same result hashmap `run-capture!` returns. Here `use-the-output` and `report-the-failure` stand for procedures of your own:

```scheme
(spawn-async! "git" (list "show" (string-append ref ":" path))
  (lambda (result)
    (if (equal? (hashmap-ref result 'exit) 0)
        (use-the-output (hashmap-ref result 'stdout))
        (report-the-failure (hashmap-ref result 'stderr))))
  #:cwd repo-root)
```

A command that fails to start or exits non-zero still calls `callback` instead of raising, so there's one place to handle the outcome.

`spawn-async!` returns a job: `(cancel-async! job)` kills the command and discards its callback. That helps when a newer run supersedes an older one still running, such as a debounced action from a hook that fires on every keystroke. [Async & subprocesses](../reference/plugin-api/files-and-processes.md#async-subprocesses) has the result's keys and the output limits.
