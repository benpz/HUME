;;; core:help — lib/keys.scm: the keys the manual names, and the commands a key runs. See README.md's "Keys".

;;; Each modifier's name, then the prefixes that spell it, in the order a key is spelled.
(define help/modifiers
  '(("ctrl" "ctrl-" "c-") ("alt" "alt-" "a-") ("shift" "shift-" "s-")
    ("super" "super-") ("hyper" "hyper-") ("meta" "meta-")))

;;; Each named key's name, then its spellings; the arrows are the manual's.
(define help/named-keys
  '(("space" "space") ("tab" "tab") ("enter" "enter" "ret" "return" "cr")
    ("esc" "esc" "escape") ("<" "lt") ("backspace" "backspace" "bs")
    ("delete" "delete" "del") ("insert" "insert" "ins") ("home" "home") ("end" "end")
    ("pageup" "pageup") ("pagedown" "pagedown")
    ("up" "up" "↑") ("down" "down" "↓") ("left" "left" "←") ("right" "right" "→")))

;;; The name of the key `name` spells, a modifier's prefixes removed, or `#f`.
(define (help/key-name name)
  (let* ([lower (string-downcase name)]
         [named (find (lambda (key) (member lower (cdr key))) help/named-keys)]
         [number (and (> (string-length lower) 1) (string-prefix? "f" lower)
                      (string->number (substring lower 1 (string-length lower))))])
    (cond [named (car named)]
          [(and (exact-integer? number) (<= 0 number 255)) (string-append "f" (number->string number))]
          [(= (string-length name) 1) name]
          [else #f])))

;;; The key `token` names, as `bind-key!` reads one, spelled one way: its
;;; modifiers in `help/modifiers`' order, and no shift on an uppercase letter.
;;; `#f` when it names none.
(define (help/parse-key token)
  (let loop ([rest token] [mods '()])
    (let* ([lower (string-downcase rest)]
           [prefix (find (lambda (prefix) (string-prefix? prefix lower)) (append-map cdr help/modifiers))])
      (if prefix
          (loop (substring rest (string-length prefix) (string-length rest))
                (cons (car (find (lambda (modifier) (member prefix (cdr modifier))) help/modifiers)) mods))
          (let ([name (help/key-name rest)])
            (and name
                 (let ([mods (if (and (= (string-length name) 1) (char<=? #\A (string-ref name 0) #\Z))
                                 (delete "shift" mods)
                                 mods)])
                   (apply string-append
                          (append (filter-map (lambda (modifier)
                                                (and (member (car modifier) mods)
                                                     (string-append (car modifier) "-")))
                                              help/modifiers)
                                  (list name))))))))))

;;; The key sequence `text` names in `bind-key!`'s syntax, keys separated
;;; by spaces, spelled one way, or `#f`.
(define (help/parse-keys text)
  (let ([tokens (filter (lambda (token) (not (string-null? token)))
                        (string-split (string-trim-both text) " "))])
    (and (pair? tokens)
         (let ([keys (map help/parse-key tokens)])
           (and (every values keys) (string-join keys " "))))))

;;; The key sequence a query names: `bind-key!`'s syntax, else, for a text
;;; with no space, each character one key, so `gd` is `g d`.
(define (help/query-keys text)
  (or (help/parse-keys text)
      (and (not (string-index text char-whitespace?))
           (help/parse-keys (string-join (map string (string->list text)) " ")))))

;;; The keys a cell's code spans name, a span naming none skipped.
(define (help/cell-keys cell)
  (filter-map help/parse-keys (help/code-spans cell)))

;;; The `(keys line command heading)` key definitions of `lines`, `command`
;;; `#f` for a row naming none.
(define (help/key-definitions lines)
  (help/first-of-runs
    (append-map
      (lambda (row)
        (let ([first-header (car (help/row-header row))]
              [definitions-of (lambda (cell command)
                        (map (lambda (keys) (list keys (help/row-line row) command (help/row-heading row)))
                             (help/cell-keys cell)))])
          (cond
            [(and (equal? first-header "Command") (help/row-cell row "Default key"))
             => (lambda (cell)
                  (let ([names (map help/name (help/code-spans (car (help/row-cells row))))])
                    (if (pair? names) (definitions-of cell (car names)) '())))]
            [(member first-header '("Key" "Sequence"))
             (let ([command (help/row-cell row "Command")])
               (if (and command (pair? (help/code-spans command)))
                   '()
                   (definitions-of (car (help/row-cells row)) #f)))]
            [else '()])))
      (help/rows lines))
    car cadr))

(define help/*key-index* (box #f))

;;; Every key the manual names, each with its `(command . place)` entries in
;;; page order. A row naming no command is titled by its page and heading.
(define (help/key-index)
  (or (unbox help/*key-index*)
      (let ([index (help/build-index
                     help/key-definitions car
                     (lambda (page title definition)
                       (let ([heading (list-ref definition 3)])
                         (cons (list-ref definition 2)
                               (help/make-place page
                                                (if (and heading (not (list-ref definition 2)))
                                                    (string-append title " › " heading)
                                                    title)
                                                (list-ref definition 1))))))])
        (set-box! help/*key-index* index)
        index)))

;;; The editor commands `keys` runs now in `pane`'s buffer.
(define (help/current-commands pane keys)
  (filter-map (lambda (command)
                (and (any (lambda (spelling) (equal? (help/parse-keys spelling) keys))
                          (hashmap-ref command 'keys))
                     (hashmap-ref command 'name)))
              (key-commands pane)))

;;; The `(label . place)` entries of the key sequence `keys`, and the
;;; commands it runs now that the manual has no entry for. When it runs a
;;; command now that the manual does not give it by default, its default
;;; commands and that one are labelled as such.
(define (help/key-entries pane keys)
  (let* ([defaults (hashmap-ref/default (help/key-index) keys '())]
         [default-commands (filter-map car defaults)]
         [current (help/current-commands pane keys)]
         [added (remove (lambda (command) (member command default-commands)) current)]
         [rebound? (and (pair? default-commands) (pair? added))]
         [label (lambda (command tag)
                  (string-append keys " → " command (if rebound? tag "")))])
    (values
      (append
        (map (lambda (entry)
               (cons (if (car entry) (label (car entry) " (default)") keys) (cdr entry)))
             defaults)
        (append-map (lambda (command)
                      (map (lambda (place) (cons (label command " (current)") place))
                           (help/places command)))
                    added))
      (remove (lambda (command) (pair? (help/places command))) added))))
