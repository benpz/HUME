;;; core:lsp/format.scm — document and range formatting. See docs/features.md.

(define lsp/format-max-ranges
  (call! "stdlib/config-integer" "core:lsp" (plugin-config) 'format-max-ranges 16 1))

(define (lsp/format-options buffer)
  (hash "tabSize" (get-buffer-option buffer "indent-width")
        "insertSpaces" (equal? (get-buffer-option buffer "indent-style") "soft")))

(define (lsp/format-edits res)
  (if (eq? res 'null) (list) (json-list res)))

;; One `rangeFormatting` per range; `apply!` gets all edits, or `fail!` the first error.
(define (lsp/format-fan-out! buffer server td ranges fail! apply!)
  (let ((opts (lsp/format-options buffer)))
    (call! "stdlib/lsp-batch" buffer
      (map (lambda (range)
             (lambda (key done)
               (lsp-request! buffer "textDocument/rangeFormatting"
                 (hash "textDocument" td "range" range "options" opts)
                 done
                 #:to server
                 #:allow-stale #t)))
           ranges)
      (lambda (answers)
        (let ((failed (find car answers)))
          (if failed
              (fail! (car failed))
              (apply! (append-map (lambda (answer) (lsp/format-edits (cadr answer))) answers)))))
      #f)))

;; `get-ranges` and `done` are thunks or #f; `quiet` drops the no-op notices.
(define (lsp/format-document! buffer get-ranges done quiet)
  (define gen (buffer-generation buffer))
  (define (finish!) (when done (done)))
  (define (fail! err)
    (lsp/report-error! "format" err)
    (finish!))
  (define (apply! edits)
    (if (null? edits)
        (unless quiet (log! 'info "Already formatted"))
        (guard (e (#t (log! 'error (string-append "lsp format: " (error-text e)))))
          (apply-text-edits! buffer edits #:expect-generation gen)))
    (finish!))
  (define (on-answer err res)
    (if err (fail! err) (apply! (lsp/format-edits res))))
  (define route
    (lsp-route buffer #:method (if get-ranges "textDocument/rangeFormatting" "textDocument/formatting")))
  (define (document) (hashmap-ref (lsp-document-params buffer) "textDocument"))
  (cond
    ((hashmap-ref route 'err)
     (unless quiet
       (lsp/report-error! (if get-ranges "range formatting" "format") (hashmap-ref route 'err)))
     (finish!))
    ((not get-ranges)
     (lsp-request! buffer "textDocument/formatting"
       (hash "textDocument" (document) "options" (lsp/format-options buffer))
       on-answer
       #:allow-stale #t))
    (else
     (let* ((server (car (hashmap-ref route 'servers)))
            (td (document))
            (ranges (get-ranges))
            (n (length ranges)))
       (cond
         ((= n 0) (finish!))
         ((and (> n 1)
               (lsp/cap-flag? (lsp-capability server #:method "textDocument/rangeFormatting")
                              "rangesSupport"))
          (lsp-request! buffer "textDocument/rangesFormatting"
            (hash "textDocument" td "ranges" ranges "options" (lsp/format-options buffer))
            on-answer
            #:to server
            #:allow-stale #t))
         ((> n lsp/format-max-ranges)
          (log! 'info
                (string-append (number->string n)
                               " ranges exceeds format-max-ranges ("
                               (number->string lsp/format-max-ranges)
                               ") — nothing formatted"))
          (finish!))
         (else (lsp/format-fan-out! buffer server td ranges fail! apply!)))))))

(define (lsp/format-source! pane)
  (cond
    ((pane-selections-linewise? pane)
     (lsp/format-document! pane
                           (lambda () (hashmap-ref (lsp-linewise-ranges-params pane) "ranges"))
                           #f
                           #f))
    ((pane-selections-charwise? pane) (lsp/format-document! pane #f #f #f))
    (else (log! 'info "mixed whole-line and partial selections — nothing formatted"))))

(define-command! "lsp/format-source"
  "Format the buffer or its whole-line selections."
  (lambda (pane) (lsp/format-source! pane)))

(define-function! "lsp/format-document"
  "Format a buffer via LSP, then call `done`."
  (lambda (buffer done . ranges)
    (when (> (length ranges) 1)
      (error "lsp/format-document: takes buffer, done and at most one ranges list"))
    (lsp/format-document! buffer (if (null? ranges) #f (lambda () (car ranges))) done #t)))

(define-typed-command! "format-source"
  "Format the buffer through its language server."
  (lambda (pane) (lsp/format-source! pane)))
