;;; core:lsp/inlay.scm — textDocument/inlayHint. See docs/decorations.md.

(define lsp/inlay-default
  (call! "stdlib/config-boolean" "core:lsp" (plugin-config) 'inlay-hints #f))

(define lsp/inlay-source "lsp-inlay-hints")

;;; Buffers toggled away from `lsp/inlay-default`, keyed by `(pane-buffer pane)`.
(define lsp/*inlay-overrides* (hash))

;;; Each buffer's round of hint requests is one batch under this key.
(define lsp/inlay-batch (call! "stdlib/lsp-batch-key"))

(define (lsp/inlay-on? pane)
  (hashmap-ref/default lsp/*inlay-overrides* (pane-buffer pane) lsp/inlay-default))

(define (lsp/inlay-hint-text hint)
  (let ((label (json-ref hint "label")))
    (if (string? label)
        label
        (string-join (map (lambda (part) (json-ref part "value")) (json-list label)) ""))))

(define (lsp/hint->store-entry pane hint)
  (let* ((text (lsp/inlay-hint-text hint))
         ;; See docs/decorations.md, "Inlay hints", on padding.
         (pad-left (and (equal? (json-ref-or hint #f "paddingLeft") #t)
                        (not (string-prefix? ":" text))))
         (pad-right (equal? (json-ref-or hint #f "paddingRight") #t))
         (text (if pad-left (string-append " " text) text))
         (text (if pad-right (string-append text " ") text))
         (offset (lsp-position->char-offset pane (json-ref hint "position"))))
    (and offset (hash 'char-offset offset 'text text 'side 'before))))

(define (lsp/inlay-hint-params pane range)
  (hashmap-set (lsp-document-params pane) "range"
    (hash "start" (hash "line" (hashmap-ref range 'start-line) "character" 0)
          "end" (hash "line" (hashmap-ref range 'end-line) "character" 0))))

;; A pane showing `buffer`, or #f when none does or the buffer has closed.
(define (lsp/resolve-pane buffer)
  (and (buffer-live? buffer)
       (let ((panes (buffer-panes buffer)))
         (if (null? panes) #f (car panes)))))

;; `answers` pairs each range of a round with its results. See docs/decorations.md, "Inlay hints".
(define (lsp/set-round-hints! pane answers)
  (unless (or (not (lsp/inlay-on? pane))
              (find (lambda (a) (lsp/none-answered? (cdr a))) answers))
    (set-inlay-hints! pane lsp/inlay-source
      (append-map (lambda (a)
                    (let ((first (hashmap-ref (car a) 'start-line))
                          (end (hashmap-ref (car a) 'end-line)))
                      (filter-map (lambda (h)
                                    (let ((line (json-ref h "position" "line")))
                                      (and (<= first line) (< line end)
                                           (lsp/hint->store-entry pane h))))
                                  (lsp/answer-items (cdr a)))))
                  answers))))

(define (lsp/request-round! pane ranges)
  (call! "stdlib/lsp-batch" pane
    (map (lambda (range)
           (lambda (key done)
             (lsp-request-all! pane "textDocument/inlayHint"
               (lsp/inlay-hint-params pane range)
               done
               #:unavailable 'empty
               #:supersede key)))
         ranges)
    (lambda (answers)
      (let ((results (map cadr answers)))
        (for-each (lambda (r) (lsp/report-answer-errors! "inlay hints" r)) results)
        (lsp/set-round-hints! pane (map cons ranges results))))
    (hash 'supersede lsp/inlay-batch)))

;; `pane` is any pane of the buffer, or its buffer value. See docs/decorations.md, "Inlay hints".
(define lsp/request-hints
  (debounce-by 200
    (lambda (pane)
      (let ((pane (lsp/resolve-pane pane)))
        (when (and pane (lsp/inlay-on? pane))
          (lsp/request-round! pane (hashmap-ref (buffer-viewport-ranges pane) 'ranges)))))
    #:key (lambda (p . _) (pane-buffer p))))

(define (lsp/refresh-hints pane)
  (when (and (lsp/inlay-on? pane) (lsp/resolve-pane pane))
    (lsp/request-hints pane)))

(register-hook! 'on-viewport-change
  (lambda (pane range headers) (lsp/refresh-hints pane)))

(register-hook! 'on-lsp-attach
  (lambda (buffer server) (lsp/refresh-hints buffer)))

(register-hook! 'on-inlay-hints-refresh
  (lambda (buffer server) (lsp/refresh-hints buffer)))

(register-hook! 'on-text-changed
  (lambda (buffer changes) (lsp/refresh-hints buffer)))

(register-hook! 'on-lsp-detach
  (lambda (buffer server)
    (if (lsp/resolve-pane buffer)
        (lsp/refresh-hints buffer)
        (set-inlay-hints! buffer lsp/inlay-source '()))))

(register-hook! 'on-buffer-close
  (lambda (buffer)
    (set! lsp/*inlay-overrides* (hashmap-delete lsp/*inlay-overrides* buffer))
    (when (buffer-live? buffer)
      (set-inlay-hints! buffer lsp/inlay-source '()))))

(define-typed-command! "toggle-inlay-hints"
  "Toggle LSP inlay hints for the current buffer."
  (lambda (pane)
    (let ((on? (not (lsp/inlay-on? pane))))
      (set! lsp/*inlay-overrides* (hashmap-set lsp/*inlay-overrides* (pane-buffer pane) on?))
      (if on?
          (lsp/request-hints pane)
          (set-inlay-hints! pane lsp/inlay-source '()))
      (log! 'info (if on? "inlay hints on" "inlay hints off")))))
