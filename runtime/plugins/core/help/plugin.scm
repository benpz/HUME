;;; core:help — plugin.scm. See README.md.

(include "lib/index.scm")
(include "lib/links.scm")

;; ── The help buffer ───────────────────────────────────────────────────────────

(define help/keymap "help")
(define help/*buffer* (box #f))
(define help/*page* (box #f))
(define help/*back* (box '()))
(define help/*forward* (box '()))

(define (help/open?)
  (let ([buffer (unbox help/*buffer*)])
    (and buffer (buffer-live? buffer))))

(define (help/check-pane pane)
  (unless (and (help/open?) (equal? (buffer-key pane) (buffer-key (unbox help/*buffer*))))
    (error "help: this pane shows no help page")))

;;; The pane that shows `buffer`: see README.md's "Where help opens".
(define (help/present! pane buffer)
  (let ([shown (buffer-panes buffer #:active-tab #t)])
    (cond
      [(pair? shown) (focus-pane! (car shown)) (car shown)]
      [(split-pane! pane buffer)]
      [else (switch-to-buffer! pane buffer)])))

;;; Show the `(page . line)` place `place`, the cursor on its line.
(define (help/show! pane place)
  (let* ([text (string-join (help/page-lines (car place)) "\n")]
         [shown (help/present! pane (read-only-buffer! "help" text))])
    (set-box! help/*buffer* shown)
    (set-box! help/*page* (car place))
    (set-buffer-option! shown "language" "markdown")
    (attach-keymap! shown help/keymap)
    (goto-location! shown (hash 'target shown 'char-offset (line->char-offset shown (cdr place))))))

(define (help/here pane)
  (cons (unbox help/*page*) (buffer-cursor-line pane)))

;;; Show `place`, the page a pane shows now going on the back list.
(define (help/visit! pane place)
  (if (help/open?)
      (let ([shown (buffer-panes (unbox help/*buffer*))])
        (when (pair? shown)
          (set-box! help/*back* (cons (help/here (car shown)) (unbox help/*back*)))))
      (set-box! help/*back* '()))
  (set-box! help/*forward* '())
  (help/show! pane place))

(define (help/step! pane from to)
  (help/check-pane pane)
  (let ([places (unbox from)])
    (if (null? places)
        (log! 'info "help: no page to go to")
        (begin
          (set-box! to (cons (help/here pane) (unbox to)))
          (set-box! from (cdr places))
          (help/show! pane (car places))))))

;; ── :help ─────────────────────────────────────────────────────────────────────

;;; The name to look up: the argument, else the selected text, else `#f`.
(define (help/query pane arg)
  (if (and (string? arg) (not (string-null? (string-trim-both arg))))
      (help/name arg)
      (let ([sel (call! "stdlib/primary-selection" (buffer-selections pane))])
        (and sel
             (not (= (selection-anchor sel) (selection-head sel)))
             (help/name (buffer-text pane #:range (hash 'start-char (selection-start-char sel)
                                                         'end-char (selection-end-char sel))))))))

(define (help/open-place! pane place)
  (help/visit! pane (cons (help/place-page place) (help/place-line place))))

;;; A picker row: its text with the page title in parentheses, in italics.
(define (help/render-rows rows budget query)
  (map (lambda (row)
         (let* ([text (car row)]
                [end (string-length text)])
           (hash 'text text
                 'spans (list (hash 'start-char (- end (string-length (help/place-title (cdr row))) 2)
                                    'end-char end
                                    'scope "markup.italic")))))
       rows))

(define (help/pick! pane entries)
  (picker! pane
           (map (lambda (entry)
                  (cons (string-append (car entry) "  (" (help/place-title (cdr entry)) ")") (cdr entry)))
                entries)
           (hashmap-delete (call! "stdlib/picker-keymap"
                                  (lambda (place show) (when place (help/open-place! pane place))))
                           "ctrl-t" "ctrl-v" "ctrl-s")
           #:prompt "help: " #:render help/render-rows))

(define (help/run pane arg)
  (let ([name (help/query pane arg)])
    (if name
        (let ([places (help/places name)])
          (cond
            [(null? places) (error (string-append "help: no manual entry for " name))]
            [(null? (cdr places)) (help/open-place! pane (car places))]
            [else (help/pick! pane (map (lambda (place) (cons name place)) places))]))
        (help/pick! pane (help/entries)))))

(define-typed-command! "help"
  "Show the manual's entry for a name, or pick one."
  help/run
  #:complete "help:names" #:usage "[<name>]")

(define-typed-command! "h"
  "Show the manual's entry for a name, or pick one."
  help/run
  #:complete "help:names" #:usage "[<name>]")

(register-completion-source! "help:names"
  (lambda (id input cursor) (completion-emit! id (help/names)))
  #:target 'minibuf #:match 'fuzzy)

;; ── Inside a help page ────────────────────────────────────────────────────────

(define-command! "help/follow-link"
  "Follow the link under the cursor in a help page."
  (lambda (pane)
    (help/check-pane pane)
    (let* ([line (buffer-cursor-line pane)]
           [col (- (call! "stdlib/cursor-char-offset" (buffer-selections pane))
                   (line->char-offset pane line))]
           [target (help/link-at (list-ref (buffer-lines pane) line) col)])
      (cond
        [(not target) (log! 'info "help: no link under the cursor")]
        [(help/external? target) (call! "stdlib/open-externally!" target)]
        [else (help/visit! pane (help/link-place (unbox help/*page*) target))]))))

(define-command! "help/back"
  "Go back to the help page shown before this one."
  (lambda (pane) (help/step! pane help/*back* help/*forward*)))

(define-command! "help/forward"
  "Show again the help page left by going back."
  (lambda (pane) (help/step! pane help/*forward* help/*back*)))

(define-command! "help/keep-folds-open"
  "Leave a help page's folds open."
  (lambda (pane)
    (help/check-pane pane)
    (log! 'info "help: folds stay open in a help page")))

(bind-key! 'normal "enter" "help/follow-link" #:keymap help/keymap)
(bind-key! 'normal "ctrl-o" "help/back" #:keymap help/keymap)
(bind-key! 'normal "ctrl-i" "help/forward" #:keymap help/keymap)
(for-each (lambda (key) (bind-key! 'normal key "help/keep-folds-open" #:keymap help/keymap))
          '("z c" "z o" "z t" "z C" "z O"))
