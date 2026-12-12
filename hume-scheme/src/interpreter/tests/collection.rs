//! Garbage collection while programs run.

use super::*;

#[test]
fn an_allocating_loop_keeps_the_census_bounded() {
    let mut interpreter = Interpreter::new();
    counting_natives(&mut interpreter);
    eval(
        &mut interpreter,
        "(define (loop n) (if (zero? n) 'done (let ((f (lambda () n))) (loop (sub1 n)))))",
    );
    let (before, collections) = (
        interpreter.heap.census().closures.slots,
        interpreter.heap.stats.collections,
    );
    assert_eq!(
        eval_written(&mut interpreter, &format!("(loop {MILLION})")),
        "done"
    );
    assert!(interpreter.heap.stats.collections >= 1);

    // A closure of one capture. The floor's bytes admit this many closures
    // between two collections, beside `loop` itself, the running form's
    // closure and the closure a collection finds on the stack. A young
    // collection makes that closure old, so it stays until a full
    // collection, as do the slots the heap had before.
    let closure_bytes = Heap::CLOSURE_BYTES + 16;
    let collections = interpreter.heap.stats.collections - collections;
    let bound = before + Heap::FLOOR.div_ceil(closure_bytes) + 3 + collections;
    let slots = interpreter.heap.census().closures.slots;
    assert!(slots <= bound, "{slots} closure slots, bound {bound}");
}

#[test]
fn values_held_only_by_vm_state_survive_a_collection() {
    let mut interpreter = Interpreter::new();
    collecting_natives(&mut interpreter);
    eval(
        &mut interpreter,
        "(define global (pair 7 8)) (define (make x) (lambda () (churn) x))",
    );
    let rooted = eval(&mut interpreter, "(pair 9 10)");
    let rooted = interpreter.root(rooted);
    for (source, expected) in [
        // An operand evaluated before the one that collects.
        ("((lambda (a b) a) (pair 1 2) (churn))", "(1 . 2)"),
        // The capture of a closure that only its own call holds.
        ("((make (pair 3 4)))", "(3 . 4)"),
        // A boxed slot of a frame.
        (
            "((lambda (b) (lambda () b) (set! b (pair 5 6)) (churn) b) 0)",
            "(5 . 6)",
        ),
        ("(begin (churn) global)", "(7 . 8)"),
        // A constant of the running form, which only its frame holds.
        ("(begin (churn) '(1 2))", "(1 2)"),
    ] {
        let value = eval_collecting(&mut interpreter, source);
        assert_eq!(written(&interpreter, value), expected, "{source}");
    }
    eval_collecting(&mut interpreter, "(churn)");
    let value = interpreter.heap().rooted(&rooted);
    assert_eq!(written(&interpreter, value), "(9 . 10)");
}

const GARBAGE_CALLS: usize = 100_000;

const GARBAGE_LENGTH: usize = 1_000;

/// Runs a loop that allocates `GARBAGE_CALLS` bytevectors while the global
/// `big` holds a bytevector of `live` bytes, none when `live` is 0. Returns
/// the collections the loop caused, the live bytes the last collection kept,
/// and the bytes the loop allocated through `garbage`.
fn collections_over_garbage(live: usize) -> (usize, usize, usize) {
    let mut interpreter = Interpreter::new();
    counting_natives(&mut interpreter);
    import_natives(
        &mut interpreter,
        &mut (),
        &[
            Native::new("garbage", Arity::Exactly(0), |_, heap, _| {
                heap.alloc_bytevector(vec![0; GARBAGE_LENGTH]);
                Ok(Value::Unspecified)
            }),
            Native::new("make-big", Arity::Exactly(1), |_, heap, arguments| {
                let length = usize::try_from(as_fixnum(arguments[0])).expect("a length");
                Ok(Value::Bytevector(heap.alloc_bytevector(vec![0; length])))
            }),
        ],
    );
    eval(
        &mut interpreter,
        "(define (loop n) (if (zero? n) 'done (begin (garbage) (loop (sub1 n)))))",
    );
    if live > 0 {
        eval(&mut interpreter, &format!("(define big (make-big {live}))"));
    }
    let before = interpreter.heap.stats.collections;
    eval(&mut interpreter, &format!("(loop {GARBAGE_CALLS})"));
    let per_call = mem::size_of::<Box<[u8]>>() + GARBAGE_LENGTH;
    (
        interpreter.heap.stats.collections - before,
        interpreter.heap.kept_bytes(),
        GARBAGE_CALLS * per_call,
    )
}

#[test]
fn collections_follow_the_floor_whatever_the_live_heap() {
    for live in [0, 4 * Heap::FLOOR] {
        let (collections, kept, allocated) = collections_over_garbage(live);

        assert!(
            kept >= live && kept < live + Heap::FLOOR,
            "{kept} bytes kept"
        );
        assert!(
            collections <= allocated / Heap::FLOOR + 1,
            "{collections} collections for {allocated} bytes over {live} live"
        );
        // One collection at least per floor and one call's bytes past it.
        let per_call = allocated / GARBAGE_CALLS;
        assert!(
            collections + 1 >= allocated / (Heap::FLOOR + per_call),
            "{collections} collections for {allocated} bytes over {live} live"
        );
    }
}

#[test]
fn an_idle_collection_with_nothing_allocated_runs_none() {
    let mut interpreter = Interpreter::new();
    interpreter.collect();
    let collections = interpreter.heap.stats.collections;
    interpreter.collect_idle();
    assert_eq!(interpreter.heap.stats.collections, collections);
}

#[test]
fn an_idle_collection_is_young_until_young_collections_kept_the_floor() {
    const DROPPED: usize = 1 << 20;
    let mut interpreter = Interpreter::new();
    import_natives(
        &mut interpreter,
        &mut (),
        &[Native::new(
            "bytes",
            Arity::Exactly(1),
            |_, heap, arguments| {
                let length = usize::try_from(as_fixnum(arguments[0])).expect("a length");
                Ok(Value::Bytevector(heap.alloc_bytevector(vec![0; length])))
            },
        )],
    );
    eval(&mut interpreter, &format!("(define old (bytes {DROPPED}))"));
    interpreter.collect();
    let full_kept = interpreter.heap.kept_bytes();
    eval(
        &mut interpreter,
        &format!("(set! old #f) (bytes {DROPPED})"),
    );

    // The dropped old bytevector waits for a full collection.
    let collections = interpreter.heap.stats.collections;
    interpreter.collect_idle();
    assert_eq!(interpreter.heap.stats.collections, collections + 1);
    let kept = interpreter.heap.kept_bytes();
    assert!(kept >= full_kept, "{kept} bytes kept, {full_kept} before");

    eval(
        &mut interpreter,
        &format!("(define promoted (bytes {}))", Heap::FLOOR),
    );
    interpreter.collect_young();
    eval(&mut interpreter, "(set! promoted #f)");
    let pair = eval(&mut interpreter, "(cons 1 2)");
    let pair = interpreter.root(pair);
    interpreter.collect_idle();
    let kept = interpreter.heap.kept_bytes();
    assert!(
        kept < full_kept - DROPPED / 2,
        "{kept} bytes kept, {full_kept} before"
    );
    let value = interpreter.heap().rooted(&pair);
    assert_eq!(written(&interpreter, value), "(1 . 2)");
}

#[test]
fn a_form_allocating_only_through_the_reader_still_collects() {
    const LENGTH: usize = 10_000;
    const FORMS: usize = 40;
    let source = format!("(define x '({}))", "0 ".repeat(LENGTH));
    // The list, and the five pairs of (define x (quote …)).
    let form_pairs = LENGTH + 5;
    assert!(FORMS * form_pairs * Heap::PAIR_BYTES > 2 * Heap::FLOOR);

    let mut interpreter = Interpreter::new();
    for _ in 0..FORMS {
        eval(&mut interpreter, &source);
    }
    assert!(interpreter.heap.stats.collections >= 1);
    // Each list `x` let go is old, and waits for a full collection, which
    // runs once a young one has kept the floor's bytes past the two lists
    // the last full one kept: the one `x` holds and the one the running
    // form binds it to. Before that, the young collections keep under the
    // floor's bytes past them, the last young one adds at most the floor's
    // bytes it swept, and the floor's bytes more come before the full one
    // runs, one form's past them: under four floors' bytes of pairs and
    // three forms' pairs.
    let bound = 4 * Heap::FLOOR / Heap::PAIR_BYTES + 3 * form_pairs;
    let slots = interpreter.heap.census().pairs.slots;
    assert!(slots <= bound, "{slots} pair slots, bound {bound}");
}

/// What `keep` records: how many collections had run when it was last
/// called.
type Seen = Option<usize>;

/// An interpreter that imports `keep`, a native that returns its argument
/// and records in the context how many collections had run when it was
/// called.
fn keeping_interpreter() -> Interpreter<Owned<Seen>> {
    let mut interpreter = Interpreter::<Owned<Seen>>::default();
    import_natives(
        &mut interpreter,
        &mut None,
        &[Native::<Owned<Seen>>::new(
            "keep",
            Arity::Exactly(1),
            |seen, heap, arguments| {
                *seen = Some(heap.stats.collections);
                Ok(arguments[0])
            },
        )],
    );
    interpreter
}

#[test]
fn a_made_closure_is_on_the_stack_before_its_safe_point() {
    let mut interpreter = keeping_interpreter();
    let mut seen = None;
    fill_to_the_floor(&mut interpreter.heap);

    let identity = eval_in(&mut interpreter, &mut seen, "(keep (lambda (x) x))");
    assert_eq!(seen, Some(1));
    let identity = interpreter.root(identity);
    let argument = interpreter.root(Value::Fixnum(3));
    let value = *interpreter
        .call(&mut seen, &identity, &[&argument])
        .expect("the closure takes one argument")
        .get();
    assert_eq!(as_fixnum(value), 3);
}

#[test]
fn a_rest_list_is_on_the_stack_before_its_safe_point() {
    let mut interpreter = keeping_interpreter();
    let mut seen = None;
    eval_in(&mut interpreter, &mut seen, "(define (list . items) items)");
    fill_to_the_floor(&mut interpreter.heap);

    let value = eval_in(&mut interpreter, &mut seen, "(keep (list 1 2))");
    assert_eq!(seen, Some(1));
    assert_eq!(written(&interpreter, value), "(1 2)");
}

#[test]
fn a_box_is_in_its_slot_before_its_safe_point() {
    let mut interpreter = keeping_interpreter();
    let mut seen = None;
    // `b` is captured and assigned, so its slot is boxed when the call
    // starts, before `keep` reads it.
    eval_in(
        &mut interpreter,
        &mut seen,
        "(define (boxed b) (keep b) (lambda () b) (set! b b) b)",
    );
    fill_to_the_floor(&mut interpreter.heap);

    let value = eval_in(&mut interpreter, &mut seen, "(boxed '(5 6))");
    assert_eq!(seen, Some(1));
    assert_eq!(written(&interpreter, value), "(5 6)");
}

#[test]
fn a_run_collects_with_its_value_still_on_the_stack() {
    let mut interpreter = Interpreter::new();
    fill_to_the_floor(&mut interpreter.heap);

    let value = eval_written(&mut interpreter, "'(1 2)");
    assert_eq!(interpreter.heap.stats.collections, 1);
    assert_eq!(value, "(1 2)");
}

#[test]
fn programs_give_their_values_with_a_collection_at_every_safe_point() {
    for program in ALLOCATING_PROGRAMS {
        let mut plain = Interpreter::new();
        let expected = eval(&mut plain, program);
        for collection in [Collection::Full, Collection::Young] {
            let mut collecting = Interpreter::new();
            collecting.heap.collect_always = Some(collection);
            assert_eq!(
                eval_written(&mut collecting, program),
                written(&plain, expected),
                "{collection:?}: {program}"
            );
            assert!(
                collecting.heap.stats.collections > 0,
                "{collection:?}: {program}"
            );
        }
    }
}

#[test]
fn a_young_object_only_an_old_one_holds_survives_a_young_collection() {
    let setup = "(define old-pair (cons 1 2)) \
         (define old-vector (vector 1 2)) \
         (define-record-type cell (make-cell v) cell? (v cell-v set-cell-v!)) \
         (define old-cell (make-cell 0)) \
         (define old-box (let ((n 0)) (cons (lambda () n) (lambda (v) (set! n v))))) \
         (define old-promise (delay (list 'fresh))) \
         (define old-global #f)";
    for (write, read) in [
        ("(set-car! old-pair (list 'fresh))", "(car old-pair)"),
        ("(set-cdr! old-pair (list 'fresh))", "(cdr old-pair)"),
        (
            "(vector-set! old-vector 0 (list 'fresh))",
            "(vector-ref old-vector 0)",
        ),
        (
            "(vector-fill! old-vector (list 'fresh))",
            "(vector-ref old-vector 1)",
        ),
        (
            "(vector-copy! old-vector 0 (vector (list 'fresh)))",
            "(vector-ref old-vector 0)",
        ),
        ("(set-cell-v! old-cell (list 'fresh))", "(cell-v old-cell)"),
        ("((cdr old-box) (list 'fresh))", "((car old-box))"),
        ("(force old-promise)", "(force old-promise)"),
        ("(set! old-global (list 'fresh))", "old-global"),
    ] {
        let mut interpreter = Interpreter::new();
        eval(&mut interpreter, setup);
        interpreter.collect();
        eval(&mut interpreter, write);
        interpreter.collect_young();
        // A swept object would panic on its read.
        assert_eq!(eval_written(&mut interpreter, read), "(fresh)", "{write}");
    }
}

#[test]
fn a_young_collection_frees_young_garbage_and_leaves_old_garbage() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define kept (list 1 2 3)) (define dropped (list 4 5 6))",
    );
    interpreter.collect();
    let pairs = |interpreter: &Interpreter| interpreter.heap.census().pairs.live;
    let settled = pairs(&interpreter);
    eval(
        &mut interpreter,
        "(set! dropped #f) (length (list 7 8 9 10))",
    );
    interpreter.collect_young();
    // The young list is freed; the old one `dropped` held waits.
    assert_eq!(pairs(&interpreter), settled);
    interpreter.collect();
    assert_eq!(pairs(&interpreter), settled - 3);
    assert_eq!(eval_written(&mut interpreter, "kept"), "(1 2 3)");
}

#[test]
fn an_inlined_cons_survives_a_collection() {
    let mut interpreter = Interpreter::new();
    collecting_natives(&mut interpreter);
    eval(&mut interpreter, "(define (f) (cons (cons 1 2) (churn)))");
    let value = eval_collecting(&mut interpreter, "(f)");
    let car = interpreter.heap.car(as_pair(value));
    assert_eq!(written(&interpreter, car), "(1 . 2)");
}
