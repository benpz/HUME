//! Bodies, definitions and the derived expression forms.

use super::*;

#[test]
fn formals_and_bodies_are_checked() {
    let mut interpreter = Interpreter::new();
    // An error inside the lambda a curried `define` builds names the
    // `define` form.
    for (source, lambda) in [
        ("(lambda (x x) x)", "(lambda (x x) x)"),
        ("(define (f x x) 1)", "(define (f x x) 1)"),
    ] {
        let error = eval_error(&mut interpreter, source);
        assert_eq!(error.message(), "duplicate variable", "{source}");
        let [Value::Symbol(variable), form] = *error.irritants() else {
            panic!("{source}: irritants {:?}", error.irritants());
        };
        assert_eq!(interpreter.heap().symbol_name(variable), "x", "{source}");
        assert_eq!(written(&interpreter, form), lambda, "{source}");
        assert_eq!(error.backtrace(), [at(Some(0..source.len()))], "{source}");
    }
    let source = "(define (f . 1) 1)";
    let error = error_about_form(&mut interpreter, source, "malformed define", source);
    assert_eq!(error.backtrace(), [at(Some(0..source.len()))]);

    for (source, message, form) in [
        ("(lambda (x))", "malformed lambda", "(lambda (x))"),
        (
            "(lambda (x . 1) x)",
            "malformed lambda",
            "(lambda (x . 1) x)",
        ),
        ("(lambda (x 1) x)", "malformed lambda", "(lambda (x 1) x)"),
        ("(lambda)", "malformed lambda", "(lambda)"),
        ("(define (f))", "malformed define", "(define (f))"),
        ("(define (1) 2)", "malformed define", "(define (1) 2)"),
        (
            "(case-lambda ((x)))",
            "malformed case-lambda",
            "(case-lambda ((x)))",
        ),
        (
            "(case-lambda x)",
            "malformed case-lambda",
            "(case-lambda x)",
        ),
        (
            "(lambda #0=(a . #0#) a)",
            "malformed lambda",
            "(lambda #0=(a . #0#) a)",
        ),
        (
            "(lambda #0=(a b . #0#) a)",
            "malformed lambda",
            "(lambda #0=(a b . #0#) a)",
        ),
    ] {
        error_about_form(&mut interpreter, source, message, form);
    }
}

#[test]
fn internal_definitions_form_a_letrec_star() {
    let values = values_written(&[
        // `f` calls `g`, which is defined after it.
        "((lambda () (define x 1) (define (f) (g)) (define (g) x) (f)))",
        "((lambda () (begin (define a 1)) a))",
        "((case-lambda (() 0) ((a) (define b (add1 a)) b)) 1)",
        // The definition shadows the parameter in the whole body.
        "((lambda (a) (define a 2) a) 1)",
        "((lambda (x) (define y 1) y) 'any)",
    ]);
    assert_eq!(values, ["1", "1", "2", "2", "1"]);

    // R7RS §5.3.2's example.
    let mut interpreter = Interpreter::new();
    let value = eval(
        &mut interpreter,
        "(let ((x 5)) \
           (define foo (lambda (y) (bar x y))) \
           (define bar (lambda (a b) (+ (* a b) a))) \
           (foo (+ x 3)))",
    );
    assert_eq!(as_fixnum(value), 45);
}

#[test]
fn a_defined_variable_used_before_its_init_is_an_error() {
    let mut interpreter = Interpreter::new();
    for (source, variable) in [
        ("((lambda () (define x y) (define y 1) x))", "y"),
        // `f` is assigned, and reads `b` before `b`'s init has run.
        (
            "((lambda () (define (f) b) (define a (f)) (define b 1) a))",
            "b",
        ),
        ("((lambda () (define a (set! b 1)) (define b 2) a))", "b"),
        ("(letrec ((a (set! b 1)) (b 2)) a)", "b"),
    ] {
        error_about_form(&mut interpreter, source, "unassigned variable", variable);
    }
}

#[test]
fn definitions_after_an_expression_and_bodies_without_one_are_errors() {
    let mut interpreter = Interpreter::new();
    for (source, message, form) in [
        (
            "(lambda () (f) (define x 1) x)",
            "definition not allowed here",
            "(define x 1)",
        ),
        (
            "(lambda () (define x 1))",
            "malformed lambda",
            "(lambda () (define x 1))",
        ),
        (
            "(if x (define y 1))",
            "definition not allowed here",
            "(define y 1)",
        ),
        (
            "(f (begin (define y 1)))",
            "definition not allowed here",
            "(define y 1)",
        ),
    ] {
        error_about_form(&mut interpreter, source, message, form);
    }
    for (source, form) in [
        ("((lambda () (define x 1) (define x 2) x))", "(define x 2)"),
        ("(let () (define x 1) (define x 2) x)", "(define x 2)"),
        ("(let ((x 1) (x 2)) x)", "(let ((x 1) (x 2)) x)"),
        ("(letrec ((x 1) (x 2)) x)", "(letrec ((x 1) (x 2)) x)"),
    ] {
        let error = eval_error(&mut interpreter, source);
        assert_eq!(error.message(), "duplicate variable", "{source}");
        let [variable, irritant] = *error.irritants() else {
            panic!("{source}: irritants {:?}", error.irritants());
        };
        assert_eq!(symbol_names(&interpreter, &[variable]), ["x"], "{source}");
        assert_eq!(written(&interpreter, irritant), form, "{source}");
    }
}

#[test]
fn a_body_may_define_a_keyword_its_scan_did_not_consult() {
    assert_eq!(
        values_written(&["((lambda () (define lambda 1) lambda))"]),
        ["1"]
    );
    let mut interpreter = Interpreter::new();
    for (source, keyword, definition) in [
        (
            "((lambda () (define define 3) 1))",
            "define",
            "(define define 3)",
        ),
        (
            "((lambda () (begin (define begin 1)) 2))",
            "begin",
            "(define begin 1)",
        ),
    ] {
        assert_raises_texts(
            &mut interpreter,
            source,
            "keyword defined where it is in use",
            &[keyword, definition],
        );
    }
}

#[test]
fn the_let_family_binds_and_orders_inits() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    counting_natives(&mut interpreter);
    for (source, expected) in [
        ("(let ((x 2) (y 3)) (* x y))", "6"),
        (
            "(let ((x 2) (y 3)) (let ((x 7) (z (+ x y))) (* z x)))",
            "35",
        ),
        (
            "(let ((x 2) (y 3)) (let* ((x 7) (z (+ x y))) (* z x)))",
            "70",
        ),
        (
            "(letrec ((even? (lambda (n) (if (zero? n) #t (odd? (sub1 n))))) \
                      (odd? (lambda (n) (if (zero? n) #f (even? (sub1 n)))))) \
               (even? 88))",
            "#t",
        ),
        // R7RS §4.2.2: "The ⟨variable⟩s need not be distinct."
        ("(let* ((x 1) (x (add1 x))) x)", "2"),
        ("(letrec* ((a 1) (b a)) b)", "1"),
        // The body's definition shadows the binding.
        ("(letrec* ((a 1)) (define a 2) a)", "2"),
        (
            &format!("(let loop ((n {MILLION})) (if (zero? n) 'done (loop (sub1 n))))"),
            "done",
        ),
        // The inits are outside the loop variable's region.
        ("(let loop ((loop 1)) loop)", "1"),
        ("(let () 1)", "1"),
        ("(let* () 2)", "2"),
        ("(letrec () 3)", "3"),
        ("(letrec* () 4)", "4"),
        ("(let five () 5)", "5"),
    ] {
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
    }
    for (source, variable) in [
        ("(letrec ((a b) (b 1)) a)", "b"),
        ("(letrec ((a 1) (b a)) b)", "a"),
    ] {
        error_about_form(&mut interpreter, source, "unassigned variable", variable);
    }

    order_natives(&mut interpreter);
    for source in [
        "(let ((a (log 1)) (b (log 2))) b)",
        "(let* ((a (log 1)) (b (log 2))) b)",
        "(letrec ((a (log 1)) (b (log 2))) b)",
        "(letrec* ((a (log 1)) (b (log 2))) b)",
        "(let loop ((a (log 1)) (b (log 2))) b)",
    ] {
        logged(&mut interpreter);
        assert_eq!(as_fixnum(eval(&mut interpreter, source)), 2, "{source}");
        let logged: Vec<i64> = logged(&mut interpreter)
            .iter()
            .map(|&value| as_fixnum(value))
            .collect();
        assert_eq!(logged, [1, 2], "{source}");
    }
}

#[test]
fn and_or_when_unless_follow_section_4_2_1() {
    let mut interpreter = Interpreter::new();
    order_natives(&mut interpreter);
    for (source, expected, recorded) in [
        ("(and)", "#t", &[][..]),
        ("(or)", "#f", &[]),
        ("(and (log 1) (log 2) (log 'c))", "c", &["1", "2", "c"]),
        ("(and (log 1) (log #f) (log 3))", "#f", &["1", "#f"]),
        ("(or (log #f) (log 2) (log 3))", "2", &["#f", "2"]),
        ("(or (log #f) (log #f))", "#f", &["#f", "#f"]),
        ("(when (log #t) (log 1) (log 2))", "2", &["#t", "1", "2"]),
        ("(unless (log #f) (log 1) (log 2))", "2", &["#f", "1", "2"]),
    ] {
        logged(&mut interpreter);
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
        let values: Vec<String> = logged(&mut interpreter)
            .iter()
            .map(|&value| written(&interpreter, value))
            .collect();
        assert_eq!(values, recorded, "{source}");
    }
    for source in ["(when (log #f) (log 1))", "(unless (log #t) (log 1))"] {
        logged(&mut interpreter);
        let value = eval(&mut interpreter, source);
        assert!(matches!(value, Value::Unspecified), "{source}");
        assert_eq!(logged(&mut interpreter).len(), 1, "{source}");
    }
}

#[test]
fn a_reused_slot_leaves_an_earlier_closures_box_intact() {
    let mut interpreter = Interpreter::new();
    // `x` is captured and assigned, so its slot holds a box `get` shares.
    // The second `let` takes that slot for its parameter `y`, and its
    // definitions the slots after it; the last `let` takes it for its
    // definition `z`.
    assert_values(
        &mut interpreter,
        &[
            (
                "((lambda () \
                   (define get (let ((x 1)) (set! x 2) (lambda () x))) \
                   (let ((y 10)) \
                     (define z 20) \
                     (define get-y (lambda () y)) \
                     (set! y 11) \
                     (list (get) (get-y) y z))))",
                "(2 11 11 20)",
            ),
            (
                "((lambda () \
                   (define get (let ((x 1)) (set! x 2) (lambda () x))) \
                   (let () (define z 20) (list (get) z))))",
                "(2 20)",
            ),
        ],
    );
    // A definition starts unassigned on a slot an earlier scope left a
    // value in.
    let error = eval_error(
        &mut interpreter,
        "((lambda () (let ((x 1)) x) (let () (define y y) y)))",
    );
    assert_eq!(error.message(), "unassigned variable");
    assert_eq!(irritant_texts(&interpreter, &error), ["y"]);
}

#[test]
fn cond_and_case_follow_section_4_2_1() {
    let mut interpreter = Interpreter::new();
    order_natives(&mut interpreter);
    assert_values(
        &mut interpreter,
        &[
            ("(cond ((log #f) 'a) ((log 2) 'b) ((log 3) 'c))", "b"),
            ("(cond ((log #f) 'a) (else (log 1) 'c))", "c"),
            (
                "(cond ((log 2) => (lambda (x) (cons 'got x))))",
                "(got . 2)",
            ),
            ("(cond ((log #f)) ((log 3)) (else 'c))", "3"),
            // R7RS 4.3.scm:143: a local `=>` is not the auxiliary syntax.
            ("(let ((=> #f)) (cond (#t => 'ok)))", "ok"),
            // A user's `=>` or `case` in the scope of the variable the
            // expansion binds is still the keyword.
            (
                "(cond ((log #f) => car) ((log 2) => (lambda (x) (cons 'got x))))",
                "(got . 2)",
            ),
            ("(case 1 ((1) (case 2 ((2) 'inner))))", "inner"),
            (
                "(case 1 ((2) 'a) (else (case 3 ((3) => (lambda (x) x)))))",
                "3",
            ),
            // R7RS 4.2.scm:16-34.
            (
                "(case (* 2 3) ((2 3 5 7) 'prime) ((1 4 6 8 9) 'composite))",
                "composite",
            ),
            (
                "(case (car '(c d)) \
                   ((a e i o u) 'vowel) \
                   ((w y) 'semivowel) \
                   (else => (lambda (x) x)))",
                "c",
            ),
            (
                "(case (log 2) ((1) 'one) ((2) => (lambda (x) (cons 'two x))))",
                "(two . 2)",
            ),
            // Local procedures of the names the expansion calls change
            // nothing.
            (
                "(let ((memv (lambda (x l) #f)) (eqv? (lambda (a b) #f))) \
                   (case 2 ((1 2) 'yes) (else 'no)))",
                "yes",
            ),
        ],
    );
    eval(
        &mut interpreter,
        "(define (classify x) \
           (case x \
             ((a e i o u) => (lambda (w) (cons 'vowel w))) \
             ((w y) (cons 'semivowel x)) \
             (else => (lambda (w) (cons 'other w)))))",
    );
    assert_values(
        &mut interpreter,
        &[
            ("(classify 'z)", "(other . z)"),
            ("(classify 'y)", "(semivowel . y)"),
            ("(classify 'x)", "(other . x)"),
            ("(classify 'w)", "(semivowel . w)"),
            ("(classify 'u)", "(vowel . u)"),
        ],
    );

    // The key is evaluated once, and no clause's test or body after the
    // chosen one runs.
    logged(&mut interpreter);
    assert_values(
        &mut interpreter,
        &[(
            "(case (log 3) ((1) (log 'a)) ((3) (log 'b)) ((4) (log 'c)))",
            "b",
        )],
    );
    let logged: Vec<String> = logged(&mut interpreter)
        .iter()
        .map(|&value| written(&interpreter, value))
        .collect();
    assert_eq!(logged, ["3", "b"]);

    // R7RS §4.2.1: with no true test and no `else`, "the result of the
    // conditional expression is unspecified".
    for source in ["(cond (#f 1) ((log #f) 2))", "(case 3 ((1) 'a) ((2) 'b))"] {
        let value = eval(&mut interpreter, source);
        assert!(matches!(value, Value::Unspecified), "{source}");
    }

    let source = "(case 1 ((1) 'a) ((1) 'b))";
    error_about_form(
        &mut interpreter,
        source,
        "malformed case",
        &datum_text(source),
    );
    for source in ["cond", "(set! cond 1)"] {
        error_about_form(
            &mut interpreter,
            source,
            "keyword used as a variable",
            "cond",
        );
    }
}

#[test]
fn do_binds_fresh_locations_each_iteration() {
    let mut interpreter = Interpreter::new();
    counting_natives(&mut interpreter);
    assert_values(
        &mut interpreter,
        &[
            // Each iteration's closure sees the `i` of its own iteration.
            (
                "(let ((ps (do ((i 2 (sub1 i)) (ps '() (cons (lambda () i) ps))) \
                               ((zero? i) ps)))) \
                   (cons ((car ps)) ((car (cdr ps)))))",
                "(1 . 2)",
            ),
            // A variable with no step keeps its value.
            ("(do ((i 2 (sub1 i)) (k 7)) ((zero? i) k))", "7"),
            // A user's `do` inside the loop the expansion binds is still
            // the keyword, in a result, a step and a command.
            (
                "(do ((i 1 (sub1 i))) ((zero? i) (do ((j 2 (sub1 j))) ((zero? j) 'inner))))",
                "inner",
            ),
            (
                "(do ((i 1 (sub1 i)) (r #f (do ((j 2 (sub1 j))) ((zero? j) 'step)))) ((zero? i) r))",
                "step",
            ),
            (
                "(let ((ps '())) \
                   (do ((i 2 (sub1 i))) ((zero? i) ps) \
                     (do ((j 1 (sub1 j))) ((zero? j)) (set! ps (cons i ps)))))",
                "(1 2)",
            ),
            // R7RS §4.2.4's second example.
            (
                "(let ((x '(1 3 5 7 9))) \
                   (do ((x x (cdr x)) (sum 0 (+ sum (car x)))) ((null? x) sum)))",
                "25",
            ),
        ],
    );

    order_natives(&mut interpreter);
    let source = "(do ((i 2 (sub1 i))) ((log (zero? i))) (log i))";
    let value = eval(&mut interpreter, source);
    // R7RS §4.2.4: "If no ⟨expression⟩s are present, then the value of the
    // do expression is unspecified."
    assert!(matches!(value, Value::Unspecified));
    let logged: Vec<String> = logged(&mut interpreter)
        .iter()
        .map(|&value| written(&interpreter, value))
        .collect();
    assert_eq!(logged, ["#f", "2", "#f", "1", "#t"]);

    let source = "(do ((i 0) (i 1)) (#t 1))";
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "duplicate variable");
    let [variable, form] = *error.irritants() else {
        panic!("irritants {:?}", error.irritants());
    };
    assert_eq!(symbol_names(&interpreter, &[variable]), ["i"]);
    assert_eq!(written(&interpreter, form), datum_text(source));
}

#[test]
fn a_quasiquote_template_may_share_structure() {
    // §2.4 makes only a circular reference an error: a list whose spine
    // pair is also one of its elements is no cycle.
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            ("`(#0=(a) . #0#)", "((a) a)"),
            ("`(#0=(a ,(+ 1 2)) . #0#)", "((a 3) a 3)"),
            ("`(#0=(a) #0#)", "((a) (a))"),
            ("`#(#0=(a) #0#)", "#((a) (a))"),
        ],
    );
}

#[test]
fn quasiquote_follows_section_4_2_8() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            // R7RS 4.2.scm:251-262.
            ("`(list ,(+ 1 2) 4)", "(list 3 4)"),
            (
                "(let ((name 'a)) `(list ,name ',name))",
                "(list a (quote a))",
            ),
            ("`(a ,(+ 1 2) ,@(map abs '(4 -5 6)) b)", "(a 3 4 5 6 b)"),
            (
                "`#(10 5 ,(square 2) ,@(map square '(4 3)) 8)",
                "#(10 5 4 16 9 8)",
            ),
            (
                "`(a `(b ,(+ 1 2) ,(foo ,(+ 1 3) d) e) f)",
                "(a `(b ,(+ 1 2) ,(foo 4 d) e) f)",
            ),
            (
                "(let ((name1 'x) (name2 'y)) `(a `(b ,,name1 ,',name2 d) e))",
                "(a `(b ,x ,'y d) e)",
            ),
            ("(quasiquote (list (unquote (+ 1 2)) 4))", "(list 3 4)"),
            // R7RS §4.2.8.
            (
                "`((foo ,(- 10 3)) ,@(cdr '(c)) . ,(car '(cons)))",
                "((foo 7) . cons)",
            ),
            ("(let ((b 1)) `(a . ,b))", "(a . 1)"),
            ("`(1 `,(+ 1 ,(+ 2 3)))", "(1 `,(+ 1 5))"),
            // Local procedures of the names the expansion calls change
            // nothing.
            (
                "(let ((cons #f) (append #f) (list->vector #f)) \
                   (let ((x 1)) `(#(,x) ,@'(2) 3)))",
                "(#(1) 2 3)",
            ),
        ],
    );

    // R7RS §4.2.8: "Portions that do not need to be rebuilt are always
    // literal."
    eval(&mut interpreter, "(define (f a) `((1 2) ,a))");
    let (first, _first) = eval_rooted(&mut interpreter, "(f 1)");
    let (second, _second) = eval_rooted(&mut interpreter, "(f 2)");
    collect_once(&mut interpreter);
    let heap = interpreter.heap();
    assert_eq!(
        as_pair(heap.car(as_pair(first))),
        as_pair(heap.car(as_pair(second)))
    );
}
