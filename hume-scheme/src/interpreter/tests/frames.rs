//! Frames, tail calls, and the recursion and heap ceilings.

use super::*;

#[test]
fn a_tail_call_of_the_running_closure_starts_no_frame() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define (count-down n) (if (= n 0) 'done (count-down (- n 1))))",
    );
    let none = frames_started(&mut interpreter, "(count-down 0)", "done");
    assert_eq!(
        frames_started(&mut interpreter, "(count-down 1000)", "done"),
        none
    );
}

#[test]
fn a_closure_that_tail_calls_itself_binds_fresh_variables_each_call() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            // Each call's closure assigns its own box of `n`.
            (
                "(define (bumpers n acc) \
                   (if (= n 0) \
                       (map (lambda (bump) (bump)) acc) \
                       (bumpers (- n 1) (cons (lambda () (set! n (+ n 10)) n) acc)))) \
                 (bumpers 3 '())",
                "(11 12 13)",
            ),
            (
                "(define sum (case-lambda \
                   ((n) (sum n 0)) \
                   ((n acc) (if (= n 0) acc (sum (- n 1) (+ acc n)))))) \
                 (sum 10)",
                "55",
            ),
            (
                "(define (rest n . xs) (if (= n 0) (length xs) (rest (- n 1) 1 2 3))) \
                 (rest 3)",
                "3",
            ),
        ],
    );
    // The call that reads `y` early is the third: `y` holds the second
    // call's value unless each call's definitions start unassigned.
    let source = "(define (peek-early n) \
                    (define (peek) y) \
                    (define seen (if (> n 0) 'skip (peek))) \
                    (define y n) \
                    (if (> n 0) (peek-early (- n 1)) seen)) \
                  (peek-early 2)";
    error_about_form(&mut interpreter, source, "unassigned variable", "y");
}

#[test]
fn body_definitions_keep_their_order() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(define (parity n) \
                   (define (ev? k) (if (= k 0) #t (od? (- k 1)))) \
                   (define (od? k) (if (= k 0) #f (ev? (- k 1)))) \
                   (list (ev? n) (od? n))) \
                 (parity 7)",
                "(#f #t)",
            ),
            (
                "(letrec ((ev? (lambda (k) (if (= k 0) #t (od? (- k 1))))) \
                          (od? (lambda (k) (if (= k 0) #f (ev? (- k 1)))))) \
                   (ev? 4))",
                "#t",
            ),
            (
                "(let () (define-values (a b) (values 1 2)) (define (sum) (+ a b)) (sum))",
                "3",
            ),
            (
                "(let () (define-record-type point (make-point x) point? (x point-x)) \
                   (point-x (make-point 5)))",
                "5",
            ),
            (
                "(let () (define (f) (g)) (define (g) 'g) (define h f) (h))",
                "g",
            ),
            (
                "(let () (define (inc!) (set! count (+ count 1)) count) (define count 10) \
                   (inc!) (inc!))",
                "12",
            ),
        ],
    );
    // Each reaches its variable before the definition has run.
    for (source, variable) in [
        ("(let () (define (h) y) (define z (h)) (define y 2) z)", "y"),
        (
            "(let () (define (h) y) (define z (list (h) (h))) (define y 2) z)",
            "y",
        ),
        (
            "(let () (define (s) (set! y 1)) (define z (s)) (define y 2) z)",
            "y",
        ),
        (
            "(let () (define (g) a) (define-values (a b) (values (g) 2)) a)",
            "a",
        ),
        ("(let () (define x (list x)) x)", "x"),
        (
            "(let () (define (loop i) y) (define z (loop 0)) (define y 2) z)",
            "y",
        ),
    ] {
        error_about_form(&mut interpreter, source, "unassigned variable", variable);
    }
}

#[test]
fn a_named_let_or_do_loop_runs_in_constant_frames() {
    for loop_source in LOOP_SOURCES {
        let mut interpreter = Interpreter::new();
        counting_natives(&mut interpreter);
        let source = loop_source(MILLION);
        assert_eq!(eval_written(&mut interpreter, &source), "done", "{source}");
        // The text's frame, and the top-level form's, which the loop runs
        // in.
        assert_eq!(interpreter.vm.stats.frame_peak, 2, "{source}");
    }
}

/// A named `let` loop and a `do` loop that count down from `count` and
/// return `done`.
const LOOP_SOURCES: [fn(usize) -> String; 2] = [
    |count| format!("(let loop ((n {count})) (if (zero? n) 'done (loop (sub1 n))))"),
    |count| format!("(do ((n {count} (sub1 n))) ((zero? n) 'done))"),
];

#[test]
fn a_named_let_or_do_loop_reads_no_procedure_and_allocates_nothing() {
    for loop_source in LOOP_SOURCES {
        let mut interpreter = Interpreter::new();
        counting_natives(&mut interpreter);
        let form = compile_form(&loop_source(1), &mut interpreter.heap, &mut interpreter.top);
        let unit = unit_of(&interpreter.heap, form);
        // The loop runs in the top-level form's code, which makes no closure
        // and reads no cell or capture.
        let [code] = &unit.codes[..] else {
            panic!("the loop has a code of its own");
        };
        let reads: Vec<Instr> = code
            .instructions
            .iter()
            .copied()
            .filter(|instr| {
                matches!(
                    instr,
                    Instr::MakeClosure { .. }
                        | Instr::Cell { .. }
                        | Instr::CheckedCell { .. }
                        | Instr::Capture { .. }
                        | Instr::CheckedCapture { .. }
                )
            })
            .collect();
        assert_eq!(reads.len(), 0, "{reads:?}");

        let growth = |interpreter: &mut Interpreter, count: usize| {
            let before = interpreter.heap.census();
            eval(interpreter, &loop_source(count));
            let after = interpreter.heap.census();
            (before, after)
        };
        let (few_before, few_after) = growth(&mut interpreter, 10);
        let (many_before, many_after) = growth(&mut interpreter, MILLION);
        assert_eq!(
            many_after.closures.live - many_before.closures.live,
            few_after.closures.live - few_before.closures.live
        );
        assert_eq!(
            many_after.boxes.live - many_before.boxes.live,
            few_after.boxes.live - few_before.boxes.live
        );
        assert_eq!(
            many_after.pairs.live - many_before.pairs.live,
            few_after.pairs.live - few_before.pairs.live
        );
    }
}

#[test]
fn an_internal_define_names_its_procedure() {
    let values = values_written(&["((lambda () (define (helper) 1) helper))"]);
    insta::assert_snapshot!(values.join("\n"), @"#<procedure helper>");
}

#[test]
fn call_enters_a_closure() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    let f = eval(&mut interpreter, "(define (f x) (add1 x)) f");
    let value =
        call_outcome(&mut interpreter, f, &[Value::Fixnum(1)]).expect("f takes one argument");
    assert_eq!(as_fixnum(value), 2);
}

const COUNTDOWN: &str = "(define (loop n) (if (zero? n) 'done (loop (sub1 n))))";

#[test]
fn tail_calls_run_in_constant_frames() {
    let mut interpreter = Interpreter::new();
    counting_natives(&mut interpreter);
    eval(&mut interpreter, COUNTDOWN);
    eval(
        &mut interpreter,
        "(define (evens? n) (if (zero? n) #t (odds? (sub1 n)))) \
         (define (odds? n) (if (zero? n) #f (evens? (sub1 n))))",
    );
    assert_eq!(
        eval_written(&mut interpreter, &format!("(loop {MILLION})")),
        "done"
    );
    let value = eval(&mut interpreter, &format!("(evens? {MILLION})"));
    assert!(matches!(value, Value::Bool(true)));
    let value = eval(&mut interpreter, &format!("(odds? {MILLION})"));
    assert!(matches!(value, Value::Bool(false)));
    // The text's frame, the top-level form's, and the one frame each loop
    // runs in.
    assert_eq!(interpreter.vm.stats.frame_peak, 3);
}

#[test]
fn global_references_cost_nothing_at_run_time() {
    let mut interpreter = Interpreter::new();
    let at_construction = interpreter.top.stats.resolutions;
    counting_natives(&mut interpreter);
    eval(&mut interpreter, COUNTDOWN);
    let source = format!("(loop {MILLION})");
    let form = compile_form(&source, &mut interpreter.heap, &mut interpreter.top);
    // loop, zero?, loop and sub1 in the define; loop in the call.
    assert_eq!(interpreter.top.stats.resolutions - at_construction, 5);
    let form = interpreter.root(Value::Closure(form));
    let value = *interpreter
        .call(&mut (), &form, &[])
        .expect("the loop runs")
        .get();
    assert_eq!(written(&interpreter, value), "done");
    assert_eq!(interpreter.top.stats.resolutions - at_construction, 5);
}

#[test]
fn the_recursion_limit_bounds_non_tail_depth() {
    // (down k) runs in k + 3 frames: the text's, the top-level form's, and
    // those of (down k) to (down 0).
    for (limit, deepest) in [(Some(50), 47), (None, 99_997)] {
        let mut interpreter = Interpreter::new();
        counting_natives(&mut interpreter);
        add1(&mut interpreter);
        eval(
            &mut interpreter,
            "(define (down n) (if (zero? n) 0 (add1 (down (sub1 n)))))",
        );
        if let Some(limit) = limit {
            interpreter.set_recursion_limit(limit);
        }
        let value = eval(&mut interpreter, &format!("(down {deepest})"));
        assert_eq!(as_fixnum(value), deepest);
        let error = eval_error(&mut interpreter, &format!("(down {})", deepest + 1));
        assert_eq!(error.message(), "recursion limit exceeded");
        assert!(
            matches!(error.irritants(), [Value::Fixnum(limit)] if *limit == deepest + 3),
            "{:?}",
            error.irritants()
        );
    }
}

#[test]
fn a_print_the_ceiling_refuses_writes_nothing() {
    // (down k v) runs in k + 3 frames, as in the test above, and its print
    // takes one more.
    let mut interpreter = Interpreter::new();
    interpreter.set_recursion_limit(50);
    eval(
        &mut interpreter,
        "(define port #f) \
         (define long (let build ((i 0) (l '())) (if (= i 5000) l (build (+ i 1) (cons i l))))) \
         (define (down n v) (if (zero? n) (begin (write v port) 0) (+ 1 (down (- n 1) v))))",
    );
    for value in ["\"abc\"", "long"] {
        eval(&mut interpreter, "(set! port (open-output-string))");
        let error = eval_error(&mut interpreter, &format!("(down 47 {value})"));
        assert_eq!(error.message(), "recursion limit exceeded", "{value}");
        assert_eq!(
            eval_written(&mut interpreter, "(get-output-string port)"),
            "\"\"",
            "{value}"
        );
    }
    eval(&mut interpreter, "(set! port (open-output-string))");
    eval(&mut interpreter, "(down 46 long)");
    let numbers = (0..5000)
        .rev()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        eval_written(&mut interpreter, "(get-output-string port)"),
        format!("\"({numbers})\"")
    );
}

#[test]
fn an_escape_a_guard_match_and_a_failed_run_leave_the_frames_consistent() {
    let mut interpreter = Interpreter::new();
    for (source, expected) in [
        // The escape cuts the loop frame above the wind frame, whose after
        // thunk then runs.
        (
            "(let ((log '())) \
               (list (dynamic-wind (lambda () (set! log (cons 'in log))) \
                                   (lambda () (call/cc (lambda (k) \
                                     (map (lambda (x) (k (* x 10))) '(1 2))))) \
                                   (lambda () (set! log (cons 'out log)))) \
                     log))",
            "(10 (out in))",
        ),
        (
            "(guard (e (#t (vector-map (lambda (x) (+ x e)) #(1 2)))) \
               (for-each (lambda (x) (raise x)) '(5)))",
            "#(6 7)",
        ),
    ] {
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
        assert!(interpreter.vm.is_idle(), "{source}");
    }
    let error = eval_error(
        &mut interpreter,
        "(map (lambda (x) (vector-map (lambda (y) (vector-ref (vector) y)) #(0))) '(0))",
    );
    assert_eq!(error.message(), "index out of range");
    assert!(interpreter.vm.is_idle());
    assert_eq!(
        eval_written(&mut interpreter, "(map (lambda (x) (* x x)) '(1 2 3))"),
        "(1 4 9)"
    );
}

#[test]
fn sibling_scopes_keep_boxes_of_their_own() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(let ((fs (list (let ((a 1)) (set! a (+ a 10)) (lambda () a)) \
                                 (let ((b 2)) (set! b (+ b 20)) (lambda () b))))) \
                   (map (lambda (f) (f)) fs))",
                "(11 22)",
            ),
            (
                "(let ((fs (list (let () (define x 1) (lambda () x)) \
                                 (let () (define y 2) (lambda () (set! y (* y 5)) y))))) \
                   (map (lambda (f) (f)) fs))",
                "(1 10)",
            ),
            (
                "(define (f n) (list (let ((a n)) (lambda () a)) (let () (define b (* n 2)) b))) \
                 (let ((r (f 3))) (list ((car r)) (cadr r)))",
                "(3 6)",
            ),
        ],
    );
    assert!(interpreter.vm.is_idle());
}

#[test]
fn an_assigned_variable_is_read_where_its_operand_is_evaluated() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            ("(let ((x 1)) (+ x (begin (set! x 10) x)))", "11"),
            ("(let ((x 1)) (list x (begin (set! x 2) x) x))", "(1 2 2)"),
            (
                "(let ((x 1)) (if (< x (begin (set! x 5) 3)) 'less 'not))",
                "less",
            ),
            ("(let ((x 5)) (set! x (car (list x))) x)", "5"),
            ("(let ((x 5)) (set! x (+ (car (list x)) x)) x)", "10"),
            (
                "(let ((x 1) (y 2)) (set! x 5) (set! y (+ x y)) (list x y))",
                "(5 7)",
            ),
            (
                "(let ((v (vector 0 0)) (i 0)) (set! i 1) \
                   (vector-set! v i (begin (set! i 0) 9)) (list v i))",
                "(#(0 9) 0)",
            ),
        ],
    );
}

#[test]
fn an_assigned_variable_is_read_in_its_register_when_no_later_operand_runs_code() {
    // Each iteration compares `i` with `n`, adds into `acc`, adds into `i`
    // and jumps back, and copies neither variable.
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define (set-loop n) \
           (let ((i 0) (acc 0)) \
             (let loop () (if (< i n) (begin (set! acc (+ acc i)) (set! i (+ i 1)) (loop)))) \
             acc))",
    );
    let (none, _) = dispatch(&mut interpreter, "(set-loop 0)", "0");
    let (hundred, _) = dispatch(&mut interpreter, "(set-loop 100)", "4950");
    assert_eq!(hundred - none, 100 * 4);
}

#[test]
fn the_top_level_form_takes_a_frame_under_the_recursion_limit() {
    let mut interpreter = Interpreter::new();
    interpreter.set_recursion_limit(0);
    let error = eval_error(&mut interpreter, "1");
    assert_eq!(error.message(), "recursion limit exceeded");
    assert!(
        matches!(error.irritants(), [Value::Fixnum(0)]),
        "{:?}",
        error.irritants()
    );

    interpreter.set_recursion_limit(2);
    assert_eq!(as_fixnum(eval(&mut interpreter, "1")), 1);
    eval(&mut interpreter, "(define (one) 1)");
    let error = eval_error(&mut interpreter, "(one)");
    assert_eq!(error.message(), "recursion limit exceeded");
}

/// The growth of each heap arena while `source` raises `recursion limit
/// exceeded` in `interpreter`, whose limit admits only the text's frame and
/// the top-level form's.
fn growth_refused_by_the_ceiling(interpreter: &mut Interpreter, source: &str) -> Census {
    interpreter.set_recursion_limit(2);
    let before = interpreter.heap().census();
    let error = eval_error(interpreter, source);
    assert_eq!(error.message(), "recursion limit exceeded", "{source}");
    interpreter.heap().census().since(&before)
}

#[test]
fn a_call_the_ceiling_refuses_opens_no_file() {
    let file = TempFile::new("ceiling_refuses_a_file");
    let mut interpreter = Interpreter::new();
    let source = format!(
        "(call-with-output-file {} (lambda (port) 1))",
        file.literal()
    );
    growth_refused_by_the_ceiling(&mut interpreter, &source);
    assert!(!file.path().exists(), "{}", file.text());
}

#[test]
fn a_call_the_ceiling_refuses_allocates_nothing_for_its_frame() {
    // Each call raises as its twin does, which allocates nothing before its
    // frame would start.
    for (definitions, call, twin) in [
        (
            "(define (rest . xs) xs) (define (fixed a b c) a)",
            "(rest 1 2 3)",
            "(fixed 1 2 3)",
        ),
        (
            "(define (id x) x) (define v (vector 1 2 3))",
            "(vector-map id v)",
            "(vector-for-each id v)",
        ),
    ] {
        let mut interpreter = Interpreter::new();
        eval(&mut interpreter, definitions);
        let refused = growth_refused_by_the_ceiling(&mut interpreter, call);
        let twin = growth_refused_by_the_ceiling(&mut interpreter, twin);
        assert_eq!(refused, twin, "{call}");
    }
}

#[test]
fn a_tail_call_moves_arguments_of_any_count_over_its_callers_frame() {
    let mut interpreter = Interpreter::new();
    counting_natives(&mut interpreter);
    add1(&mut interpreter);
    eval(
        &mut interpreter,
        "(define (rest x . r) r) (define (three a b c) (rest c b a)) \
         (define (one a) (three a 2 3)) \
         (define (middle a b c) (one b)) \
         (define (none . r) r) (define (two a b) (none)) \
         (define (bump x) (set! x (add1 x)) ((lambda () x))) \
         (define (boxed a b) (set! b (add1 b)) (call-later (lambda () b) a)) \
         (define (call-later get a) (bump (get)))",
    );
    for (source, expected) in [
        ("(one 7)", "(2 7)"),
        ("(middle 1 7 9)", "(2 7)"),
        ("(two 1 2)", "()"),
        ("(boxed 1 20)", "22"),
    ] {
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
    }
}

#[test]
fn an_error_in_a_tail_call_keeps_the_callers_frame() {
    for (definitions, call, inner, message, irritants) in [
        (
            "(define (f x) (x))",
            "(f 5)",
            "(x)",
            "not a procedure",
            &["5"][..],
        ),
        (
            "(define (g a) a) (define (h) (g))",
            "(h)",
            "(g)",
            "wrong number of arguments",
            &["#<procedure g>", "0"],
        ),
        (
            "(define c (case-lambda ((a) a))) (define (d) (c))",
            "(d)",
            "(c)",
            "no matching case-lambda clause",
            &["#<procedure c>", "0"],
        ),
        (
            "(define (n x) (add1 x))",
            "(n 'a)",
            "(add1 x)",
            "not a fixnum",
            &["a"],
        ),
        (
            "(define (m) (add1))",
            "(m)",
            "(add1)",
            "wrong number of arguments",
            &["#<procedure add1>", "0"],
        ),
    ] {
        let mut interpreter = Interpreter::new();
        add1(&mut interpreter);
        interpreter
            .eval(&mut (), "definitions", definitions)
            .expect("the definitions run");
        let error = eval_error(&mut interpreter, call);
        assert_eq!(error.message(), message, "{call}");
        assert_eq!(irritant_texts(&interpreter, &error), irritants, "{call}");
        assert_eq!(
            error.backtrace(),
            [
                Location::new(
                    Source::new("definitions", ""),
                    Some(span_of(definitions, inner))
                ),
                at(Some(0..call.len())),
            ],
            "{call}"
        );
    }
}
