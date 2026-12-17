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

;;; The trimmed cells of the table row `line`, split at each `|` not
;;; escaped as `\|`.
(define (help/cells line)
  (let ([n (string-length line)])
    (let loop ([i 1] [start 1] [cells '()])
      (cond [(>= i n)
             (reverse (map string-trim-both (if (< start n) (cons (substring line start n) cells) cells)))]
            [(char=? (string-ref line i) #\\) (loop (+ i 2) start cells)]
            [(char=? (string-ref line i) #\|) (loop (+ i 1) (+ i 1) (cons (substring line start i) cells))]
            [else (loop (+ i 1) start cells)]))))

(define (help/backticks s i)
  (let loop ([j i])
    (if (and (< j (string-length s)) (char=? (string-ref s j) #\`)) (loop (+ j 1)) (- j i))))

;;; The start of the first run of `n` backticks, no more and no fewer, in `s` from `i`, or `#f`.
(define (help/backtick-run s i n)
  (let ([at (help/index-from s #\` i)])
    (and at
         (let ([run (help/backticks s at)])
           (if (= run n) at (help/backtick-run s (+ at run) n))))))

;;; `s` with each `\|` read as `|`, as a table cell's code span reads.
(define (help/unescape-pipes s)
  (let loop ([chars (string->list s)] [out '()])
    (cond [(null? chars) (list->string (reverse out))]
          [(and (char=? (car chars) #\\) (pair? (cdr chars)) (char=? (cadr chars) #\|))
           (loop (cddr chars) (cons #\| out))]
          [else (loop (cdr chars) (cons (car chars) out))])))

;;; The text of each code span in `cell`. A span opens with a run of
;;; backticks and closes at the next run as long; a space at both of its ends
;;; is stripped, as in `` `` m a ` `` ``.
(define (help/code-spans cell)
  (let loop ([i 0] [spans '()])
    (let* ([open (help/index-from cell #\` i)]
           [run (and open (help/backticks cell open))]
           [close (and open (help/backtick-run cell (+ open run) run))])
      (cond
        [close
         (let* ([text (substring cell (+ open run) close)]
                [n (string-length text)]
                [text (if (and (> n 2) (char=? (string-ref text 0) #\space)
                               (char=? (string-ref text (- n 1)) #\space))
                          (substring text 1 (- n 1))
                          text)])
           (loop (+ close run) (cons (help/unescape-pipes text) spans)))]
        [open (loop (+ open run) spans)]
        [else (reverse spans)]))))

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

(define (help/table-line? line) (string-prefix? "|" line))

(define (help/separator? line)
  (and (help/table-line? line)
       (let ([rest (string-trim-both (substring line 1 (string-length line)))])
         (or (string-prefix? "-" rest) (string-prefix? ":-" rest)))))

(define (help/fence? line) (string-prefix? "```" (string-trim-both line)))

(define (help/page-title lines page)
  (let ([heading (find (lambda (line) (string-prefix? "# " line)) lines)])
    (if heading (substring heading 2 (string-length heading)) page)))

;;; A table row: its 0-based line, its table's header cells, its own cells
;;; and the text of the heading above it, or `#f`.
(define-record-type <help/row>
  (help/make-row line header cells heading)
  help/row?
  (line help/row-line)
  (header help/row-header)
  (cells help/row-cells)
  (heading help/row-heading))

;;; The table rows of `lines`, those in a code block left out.
(define (help/rows lines)
  (let loop ([rest lines] [at 0] [fence? #f] [header #f] [heading #f] [rows '()])
    (if (null? rest)
        (reverse rows)
        (let ([line (car rest)])
          (cond
            [(help/fence? line) (loop (cdr rest) (+ at 1) (not fence?) #f heading rows)]
            [fence? (loop (cdr rest) (+ at 1) #t #f heading rows)]
            [(and (not header) (help/table-line? line) (pair? (cdr rest)) (help/separator? (cadr rest)))
             (loop (cddr rest) (+ at 2) #f (help/cells line) heading rows)]
            [(and header (help/table-line? line))
             (loop (cdr rest) (+ at 1) #f header heading
                   (cons (help/make-row at header (help/cells line) heading) rows))]
            [else (loop (cdr rest) (+ at 1) #f #f (or (help/heading-text line) heading) rows)])))))

;;; The cell of `row` under the header `name`, or `#f`.
(define (help/row-cell row name)
  (let ([at (list-index (lambda (header) (equal? header name)) (help/row-header row))])
    (and at (< at (length (help/row-cells row))) (list-ref (help/row-cells row) at))))

;;; `definitions` in line order, with each run of them on one line or
;;; consecutive lines naming one key, its `key` of a definition, kept at its
;;; first.
(define (help/first-of-runs definitions key line)
  (let loop ([rest definitions] [last (hashmap (make-default-comparator))] [kept '()])
    (if (null? rest)
        (reverse kept)
        (let* ([definition (car rest)]
               [before (hashmap-ref/default last (key definition) #f)]
               [continues? (and before (<= (- (line definition) 1) before))])
          (loop (cdr rest)
                (hashmap-set last (key definition) (line definition))
                (if continues? kept (cons definition kept)))))))

;;; The `(name . line)` definitions of `lines`.
(define (help/definitions lines)
  (help/first-of-runs
    (append-map (lambda (row)
                  (if (member (car (help/row-header row)) help/defining-headers)
                      (filter-map (lambda (span)
                                    (let ([name (help/name span)])
                                      (and (not (string-null? name)) (cons name (help/row-line row)))))
                                  (help/code-spans (car (help/row-cells row))))
                      '()))
                (help/rows lines))
    car cdr))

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

;;; A hashmap from each key the `definitions` of a page name to the `entry`
;;; each makes, in page order. `entry` takes the page, its title and a
;;; definition; `key` reads a definition's key.
(define (help/build-index definitions key entry)
  (fold (lambda (page index)
          (let* ([lines (help/page-lines page)]
                 [title (help/page-title lines page)])
            (fold (lambda (definition index)
                    (hashmap-update!/default index (key definition)
                                             (lambda (entries) (append entries (list (entry page title definition))))
                                             '()))
                  index
                  (definitions lines))))
        (hashmap (make-default-comparator))
        (help/pages)))

;;; Every name the manual defines, each with its places in page order.
(define (help/index)
  (or (unbox help/*index*)
      (let ([index (help/build-index help/definitions car
                                     (lambda (page title definition)
                                       (help/make-place page title (cdr definition))))])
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
