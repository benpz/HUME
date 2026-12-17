;;; core:help — lib/index.scm: the names the manual defines. See README.md's "Lookup".

(define help/folders '("reference" "core-plugins"))
(define help/defining-headers '("Command" "Call" "Option" "Element"))

(define-record-type <help/place>
  (help/make-place page title line)
  help/place?
  (page help/place-page)
  (title help/place-title)
  (line help/place-line))

(define (help/manual-dir)
  (let* ([runtime (runtime-dir)]
         [dir (and runtime (path-join runtime "manual"))])
    (unless (and dir (dir? dir))
      (error (string-append "help: the manual is missing from "
                            (or dir "HUME's runtime directory, which was not found"))))
    dir))

;;; `page`, a path such as "reference/settings.md", on disk.
(define (help/page-path page)
  (apply path-join (help/manual-dir) (string-split page "/")))

(define help/*lines* (box (hashmap (make-default-comparator))))

;;; `page`'s lines, read once a session.
(define (help/page-lines page)
  (or (hashmap-ref/default (unbox help/*lines*) page #f)
      (let ([lines (string-split (read-file (help/page-path page)) "\n")])
        (set-box! help/*lines* (hashmap-set (unbox help/*lines*) page lines))
        lines)))

(define (help/index-from s ch start)
  (let loop ([i start])
    (cond [(>= i (string-length s)) #f]
          [(char=? (string-ref s i) ch) i]
          [else (loop (+ i 1))])))

;;; The text of a table row's first cell, a `\|` escape kept inside it.
(define (help/first-cell line)
  (let ([n (string-length line)])
    (let loop ([i 1])
      (cond [(>= i n) (substring line 1 n)]
            [(char=? (string-ref line i) #\\) (loop (+ i 2))]
            [(char=? (string-ref line i) #\|) (substring line 1 i)]
            [else (loop (+ i 1))]))))

(define (help/code-spans cell)
  (let loop ([i 0] [spans '()])
    (let* ([open (help/index-from cell #\` i)]
           [close (and open (help/index-from cell #\` (+ open 1)))])
      (if close
          (loop (+ close 1) (cons (substring cell (+ open 1) close) spans))
          (reverse spans)))))

(define (help/drop-prefix prefix s)
  (if (string-prefix? prefix s) (substring s (string-length prefix) (string-length s)) s))

;;; The name a code span defines, or a query names: see README.md's "Lookup".
(define (help/name text)
  (let* ([trimmed (string-trim-both text)]
         [typed? (string-prefix? ":" trimmed)]
         [word (let ([s (help/drop-prefix ":" trimmed)])
                 (substring s 0 (or (help/index-from s #\space 0) (string-length s))))]
         [word (if (and typed? (> (string-length word) 1) (string-suffix? "!" word))
                   (substring word 0 (- (string-length word) 1))
                   word)]
         [word (help/drop-prefix "'" word)])
    (if (and (>= (string-length word) 2) (string-prefix? "\"" word) (string-suffix? "\"" word))
        (substring word 1 (- (string-length word) 1))
        word)))

(define (help/row? line) (string-prefix? "|" line))

(define (help/separator? line)
  (and (help/row? line)
       (let ([rest (string-trim-both (substring line 1 (string-length line)))])
         (or (string-prefix? "-" rest) (string-prefix? ":-" rest)))))

(define (help/fence? line) (string-prefix? "```" (string-trim-both line)))

(define (help/page-title lines page)
  (let ([heading (find (lambda (line) (string-prefix? "# " line)) lines)])
    (if heading (substring heading 2 (string-length heading)) page)))

;;; The `(name . line)` definitions of `lines`, a name defined twice in one
;;; row or by a run of rows counted once, at its first row.
(define (help/definitions lines)
  (let loop ([rest lines] [at 0] [fence? #f] [table #f] [last-row (hashmap (make-default-comparator))] [found '()])
    (if (null? rest)
        (reverse found)
        (let ([line (car rest)])
          (cond
            [(help/fence? line) (loop (cdr rest) (+ at 1) (not fence?) #f last-row found)]
            [fence? (loop (cdr rest) (+ at 1) #t #f last-row found)]
            [(and (not table) (help/row? line) (pair? (cdr rest)) (help/separator? (cadr rest)))
             (loop (cddr rest) (+ at 2) #f
                   (if (member (string-trim-both (help/first-cell line)) help/defining-headers) 'defining 'other)
                   last-row found)]
            [(and table (help/row? line))
             (if (eq? table 'defining)
                 (let row ([names (map help/name (help/code-spans (help/first-cell line)))]
                           [last-row last-row] [found found])
                   (cond
                     [(null? names) (loop (cdr rest) (+ at 1) #f table last-row found)]
                     [(string-null? (car names)) (row (cdr names) last-row found)]
                     [else
                      (let* ([name (car names)]
                             [before (hashmap-ref/default last-row name #f)]
                             [continues? (and before (<= (- at 1) before))])
                        (row (cdr names)
                             (hashmap-set last-row name at)
                             (if continues? found (cons (cons name at) found))))]))
                 (loop (cdr rest) (+ at 1) #f table last-row found))]
            [else (loop (cdr rest) (+ at 1) #f #f last-row found)])))))

(define help/*index* (box #f))

(define (help/pages)
  (let ([dir (help/manual-dir)])
    (append-map
      (lambda (folder)
        (let ([path (path-join dir folder)])
          (if (dir? path)
              (map (lambda (file) (string-append folder "/" file))
                   (filter (lambda (file) (string-suffix? ".md" file)) (dir-entries path)))
              '())))
      help/folders)))

;;; Every name the manual defines, each with its places in page order.
(define (help/index)
  (or (unbox help/*index*)
      (let ([index
             (fold (lambda (page index)
                     (let* ([lines (help/page-lines page)]
                            [title (help/page-title lines page)])
                       (fold (lambda (definition index)
                               (hashmap-update!/default
                                 index (car definition)
                                 (lambda (places)
                                   (append places (list (help/make-place page title (cdr definition)))))
                                 '()))
                             index
                             (help/definitions lines))))
                   (hashmap (make-default-comparator))
                   (help/pages))])
        (set-box! help/*index* index)
        index)))

(define (help/places name)
  (hashmap-ref/default (help/index) name '()))

(define (help/names)
  (list-sort string<? (hashmap-keys (help/index))))

;;; Every `(name . place)` pair, by name.
(define (help/entries)
  (append-map (lambda (name) (map (lambda (place) (cons name place)) (help/places name)))
              (help/names)))
