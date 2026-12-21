;;; core:git-diff — state.scm. See docs/architecture.md.

;;; Keyed by `(pane-buffer buffer)`, not `buffer` itself — see docs/architecture.md's "State (`state.scm`)".
(define git-diff/*buffers* (box (hash)))

(define-record-type <git-diff/entry>
  (git-diff/entry signs? inline? ref-text ref-path signs-painted inline-painted jobs ref covered-by)
  git-diff/entry?
  (signs? git-diff/entry-signs? set-git-diff/entry-signs!)
  (inline? git-diff/entry-inline? set-git-diff/entry-inline!)
  (ref-text git-diff/entry-ref-text set-git-diff/entry-ref-text!)
  (ref-path git-diff/entry-ref-path set-git-diff/entry-ref-path!)
  (signs-painted git-diff/entry-signs-painted set-git-diff/entry-signs-painted!)
  (inline-painted git-diff/entry-inline-painted set-git-diff/entry-inline-painted!)
  (jobs git-diff/entry-jobs set-git-diff/entry-jobs!)
  (ref git-diff/entry-ref set-git-diff/entry-ref!)
  (covered-by git-diff/entry-covered-by set-git-diff/entry-covered-by!))

;;; SSOT for a buffer's starting shape.
(define (git-diff/fresh-entry signs? inline?)
  (git-diff/entry signs? inline? #f #f '() '() (hash) #f '()))

(define (git-diff/buffer-entry buffer)
  (hashmap-ref/default (unbox git-diff/*buffers*) (pane-buffer buffer) #f))

;;; What `field` reads in `buffer`'s entry, or #f when the buffer has no tracked entry.
(define (git-diff/entry-get buffer field)
  (let ([entry (git-diff/buffer-entry buffer)])
    (and entry (field entry))))

(define (git-diff/put-entry! buffer entry)
  (set-box! git-diff/*buffers*
            (hashmap-set (unbox git-diff/*buffers*) (pane-buffer buffer) entry)))

;;; Cancels the entry's in-flight jobs without firing their callbacks, then drops it.
(define (git-diff/remove-buffer! buffer)
  (let ([jobs (git-diff/entry-get buffer git-diff/entry-jobs)])
    (when jobs (for-each cancel-async! (hashmap-values jobs))))
  (set-box! git-diff/*buffers* (hashmap-delete (unbox git-diff/*buffers*) (pane-buffer buffer))))

;;; Raises when `buffer` has no entry — see docs/architecture.md.
(define (git-diff/entry-set! buffer set-field! value)
  (let ([entry (git-diff/buffer-entry buffer)])
    (unless entry
      (error "core:git-diff: no state for the buffer to set a field of" set-field!))
    (set-field! entry value)))

;;; Creates `buffer`'s entry with these flags when it has none; #t when it did.
(define (git-diff/ensure-entry! buffer signs? inline?)
  (and (not (git-diff/buffer-entry buffer))
       (begin (git-diff/put-entry! buffer (git-diff/fresh-entry signs? inline?)) #t)))

;;; The buffer's own ref, else `default`.
(define (git-diff/buffer-ref buffer default)
  (or (git-diff/entry-get buffer git-diff/entry-ref) default))

;;; Flips the flag `flag` reads and `set-flag!` writes, and returns the new value.
(define (git-diff/toggle-flag! pane flag set-flag!)
  (let ([new? (not (git-diff/entry-get pane flag))])
    (git-diff/entry-set! pane set-flag! new?)
    new?))

;;; See docs/rendering.md's "Rendering another plugin's hunks".
(define (git-diff/add-cover! pane source)
  (let ([covers (git-diff/entry-get pane git-diff/entry-covered-by)])
    (unless (member source covers)
      (git-diff/entry-set! pane set-git-diff/entry-covered-by! (cons source covers)))))

(define (git-diff/remove-cover! pane source)
  (git-diff/entry-set! pane set-git-diff/entry-covered-by!
                       (delete source (git-diff/entry-get pane git-diff/entry-covered-by))))

;;; The job in slot `key`, or #f.
(define (git-diff/slot-job buffer key)
  (let ([jobs (git-diff/entry-get buffer git-diff/entry-jobs)])
    (and jobs (hashmap-ref/default jobs key #f))))

;;; Puts `job` in slot `key`, or empties the slot when `job` is #f.
(define (git-diff/set-slot! buffer key job)
  (let ([jobs (git-diff/entry-get buffer git-diff/entry-jobs)])
    (git-diff/entry-set! buffer set-git-diff/entry-jobs!
                         (if job (hashmap-set jobs key job) (hashmap-delete jobs key)))))

;;; Cancels the job in slot `key` without firing its callback — see docs/architecture.md.
(define (git-diff/cancel-job! buffer key)
  (let ([job (git-diff/slot-job buffer key)])
    (when job
      (cancel-async! job)
      (git-diff/set-slot! buffer key #f))))

;;; Starts `program` as slot `key`'s job — see docs/architecture.md's "Job slots".
(define (git-diff/spawn-job! buffer key program args cwd on-result)
  (git-diff/cancel-job! buffer key)
  (let* ([id (box #f)]
         [job (spawn-async! program args
                (lambda (result)
                  (when (equal? (git-diff/slot-job buffer key) (unbox id))
                    (git-diff/set-slot! buffer key #f)
                    (on-result result)))
                #:cwd cwd)])
    (set-box! id job)
    (git-diff/set-slot! buffer key job)))
