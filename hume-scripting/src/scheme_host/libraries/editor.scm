;;; (hume editor) declarations; see libraries/editor.rs.
(import (scheme base) (scheme case-lambda) (scheme eval) (scheme load) (srfi 1) (srfi 128) (srfi 146 hash) (hume fs))
(export hash debounce debounce-by call! load-plugin! paste-text! picker-show-live!
        picker-command-source)
(begin
  (define hash
    (case-lambda
      (() (hashmap (make-default-comparator)))
      ((k1 v1) (hashmap (make-default-comparator) k1 v1))
      ((k1 v1 k2 v2) (hashmap (make-default-comparator) k1 v1 k2 v2))
      ((k1 v1 k2 v2 k3 v3) (hashmap (make-default-comparator) k1 v1 k2 v2 k3 v3))
      ((k1 v1 k2 v2 k3 v3 k4 v4)
       (hashmap (make-default-comparator) k1 v1 k2 v2 k3 v3 k4 v4))
      ((k1 v1 k2 v2 k3 v3 k4 v4 k5 v5)
       (hashmap (make-default-comparator) k1 v1 k2 v2 k3 v3 k4 v4 k5 v5))
      ((k1 v1 k2 v2 k3 v3 k4 v4 k5 v5 k6 v6)
       (hashmap (make-default-comparator) k1 v1 k2 v2 k3 v3 k4 v4 k5 v5 k6 v6))
      (keys-and-values (apply hashmap (make-default-comparator) keys-and-values))))

  (define (debounce-by ms proc #:key (key (lambda (first . rest) first)))
    (let ((pending '()))
      (lambda args
        (let* ((k (apply key args))
               (previous (assoc k pending)))
          (when previous (cancel-timer! (cdr previous)))
          (letrec ((id (after! ms (lambda ()
                                    (let ((current (assoc k pending)))
                                      (when (and current (equal? (cdr current) id))
                                        (set! pending (alist-delete k pending equal?))))
                                    (apply proc args)))))
            (set! pending (cons (cons k id) (alist-delete k pending equal?))))))))

  (define (debounce ms proc)
    (debounce-by ms proc #:key (lambda args #f)))

  (define (%activate-plugin-inline! plugin entry)
    (let ((path (%begin-lazy-activation! plugin entry)))
      (when path
        (guard (e (#t (%finish-lazy-activation! (%error-report e))))
          (%load-into-environment path plugin)
          (%finish-lazy-activation! #f)))))

  (define (%make-environment)
    (let ((made (%new-environment)))
      (eval (cdr made) (car made))
      (car made)))

  (define (%load-into-environment path owner)
    (load path (or (%kept-environment owner)
                   (let ((environment (%make-environment)))
                     (%keep-environment! owner environment)
                     environment))))

  (define (%load-runtime-script path)
    (%load-into-environment path #f))

  (define (%load-language-script path)
    (load path (%make-environment)))

  (define (load-plugin! name #:entry (entry #f)
                            #:config (config (hashmap (make-default-comparator)))
                            #:ref (ref #f))
    (when entry
      (error "load-plugin!: takes no #:entry; a plugin's manifest.scm declares its entries"))
    (let ((next (%load-plugin! name config ref)))
      (cond
        ((string? next)
         (guard (e (#t (%finish-manifest-load! name (%error-report e))))
           (%load-into-environment next name)
           (%finish-manifest-load! name #f)))
        (next (%activate-plugin-inline! name #f)))))

  (define (%apply-command! entered name make-args)
    (let ((depth #f))
      (dynamic-wind
        (lambda () #t)
        (lambda ()
          (set! depth (%arm-inline-output! name))
          (apply (car entered) (make-args)))
        (lambda ()
          (dynamic-wind
            (lambda () #t)
            (lambda () (when depth (%restore-inline-output! depth)))
            (lambda () (%leave-command! (cdr entered))))))))

  (define (%run-entered target name args)
    (if (eq? (car target) 'function)
        (%apply-command! (cdr target) name (lambda () args))
        (%apply-command! (cddr target) name
                         (lambda () (%command-args name (cadr target) args)))))

  (define (call! name . args)
    (let ((target (%enter-call-target! name)))
      (case (car target)
        ((command function) (%run-entered target name args))
        ((lazy)
         (let* ((owner (cdr target))
                (plugin (car owner)) (entry (cadr owner)) (label (caddr owner)))
           (%activate-plugin-inline! plugin entry)
           (let ((entered (%enter-command! name)))
             (cond
               (entered (%run-entered entered name args))
               ((%entry-loaded? plugin entry)
                (error (string-append "'" name "': plugin '" label
                                      "' loaded but did not define it")))
               (else
                (error (string-append "'" name "' unavailable: plugin '" label
                                      "' failed to load")))))))
        (else
         (let ((ran (%call-native! name args)))
           (%finish-paste!)
           ran)))))

  (define (%call-held-handler handler hold args)
    (apply handler (append args (list (lambda () (%held-done hold))))))

  (define (paste-text! pane text)
    (%paste-text! pane text)
    (%finish-paste!))

  (define (%finish-paste!)
    (when (%start-paste-finish!)
      (for-each (lambda (entry) (%activate-plugin-inline! (car entry) (cadr entry)))
                (%paste-event-plugins))
      (let ((plan (%paste-plan)))
        (%apply-paste! (%paste-answers (car plan) (cadr plan) (caddr plan))))))

  (define (%paste-answers pane requests handlers)
    (map (lambda (request)
           (let loop ((i 0) (text (car request)) (answer #f))
             (if (= i handlers)
                 answer
                 (let ((out (%run-paste-handler i pane text (cadr request))))
                   (if out
                       (loop (+ i 1) out out)
                       (loop (+ i 1) text answer))))))
         requests))

  (define (%run-paste-handler i pane text replaced)
    (let ((entered (%enter-paste-handler! i)))
      (dynamic-wind
        (lambda () #t)
        (lambda ()
          (guard (e (#t (%paste-handler-failed! (%error-report e)) #f))
            (%paste-result ((car entered) pane text replaced))))
        (lambda () (%leave-command! (cdr entered))))))

  (define (picker-command-source argv-for #:cwd (cwd #f) #:nul (nul #f)
                                 #:ok-exit-codes (ok-exit-codes '(0)))
    (unless (%callable? argv-for 1)
      (error "picker-command-source: argv-for must be a procedure of one argument (the query)"))
    (lambda (token q)
      (let ((argv (argv-for q)))
        (if argv
            (begin
              (unless (and (list? argv) (not (null? argv)) (string? (car argv)))
                (error "picker-command-source: argv-for must return #f or a non-empty list of strings (argv)"))
              (picker-source-spawn! token (car argv) (cdr argv)
                                    #:cwd cwd #:nul nul #:ok-exit-codes ok-exit-codes))
            (picker-replace! token '())))))

  (define (picker-show-live! pane keymap #:source source
                             #:prompt (prompt "") #:query (query "")
                             #:debounce-ms (debounce-ms 150)
                             #:truncate (truncate 'head)
                             #:render (render #f)
                             #:on-close (on-close #f))
    (unless (%callable? source 2)
      (error "picker-show-live!: #:source must be a procedure of two arguments (the picker token and the query)"))
    (unless (and (integer? debounce-ms) (>= debounce-ms 0))
      (error "picker-show-live!: #:debounce-ms must be a non-negative integer"))
    (let* ((requery (debounce debounce-ms
                              (lambda (token q)
                                (guard (e (#t (picker-replace! token '()) (raise e)))
                                  (source token q)))))
           (token (%picker-show-live! pane keymap prompt query
                                      (lambda (token q)
                                        (picker-source-stop! token)
                                        (requery token q))
                                      truncate render on-close)))
      (unless (equal? query "")
        (source token query))
      token))

  (define (%bundled-language-config name)
    (let* ((languages (%languages-dir))
           (path (and languages (data-file languages name))))
      (and path (cons path (read-data-file path)))))

  (%host-procedures! #:activate-plugin %activate-plugin-inline!
                     #:finish-paste %finish-paste!
                     #:call-held-handler %call-held-handler
                     #:bundled-language-config %bundled-language-config
                     #:load-runtime-script %load-runtime-script
                     #:load-language-script %load-language-script))
