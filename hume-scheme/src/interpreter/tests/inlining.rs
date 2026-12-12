//! Inlined operations, direct calls and dispatch shapes.

use super::environments::environment_of;
use super::*;
use crate::testing::serve_libraries;

/// The `write` text of what evaluating `source` returns, or the message
/// and the irritants' `write` texts of the error it raises.
fn outcome(interpreter: &mut Interpreter, source: &str) -> Result<String, (String, Vec<String>)> {
    match detached(interpreter.eval(&mut (), SOURCE_NAME, source)) {
        Ok(value) => Ok(written(interpreter, value)),
        Err(Halt::Error(error)) => Err((
            error.message().to_owned(),
            irritant_texts(interpreter, &error),
        )),
        Err(halt @ (Halt::Exit(_) | Halt::Interrupted)) => panic!("{source}: {halt:?}"),
    }
}

#[test]
fn inlined_char_tests_agree_with_the_native_in_every_position() {
    const OPERANDS: [&str; 6] = [
        "#\\a #\\b",
        "#\\b #\\a",
        "#\\a #\\a",
        "'a #\\b",
        "#\\a 'b",
        "#\\x3bb #\\a",
    ];
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define (g p a b) (p a b)) (define (g-if p a b) (if (p a b) 'yes 'no))",
    );
    for (name, _) in CHAR_COMPARE_OPS {
        eval(
            &mut interpreter,
            &format!(
                "(define (f a b) ({name} a b)) (define (f-if a b) (if ({name} a b) 'yes 'no)) \
                 (define (f-a a) (if ({name} a #\\a) 'yes 'no))"
            ),
        );
        for operands in OPERANDS {
            for (inline, native) in [("f", "g"), ("f-if", "g-if")] {
                assert_eq!(
                    outcome(&mut interpreter, &format!("({inline} {operands})")),
                    outcome(&mut interpreter, &format!("({native} {name} {operands})")),
                    "({inline} {name} {operands})"
                );
            }
            let first = operands.split(' ').next().expect("two operands");
            assert_eq!(
                outcome(&mut interpreter, &format!("(f-a {first})")),
                outcome(&mut interpreter, &format!("(g-if {name} {first} #\\a)")),
                "({name} {first} #\\a)"
            );
        }
    }
    for name in ["char-alphabetic?", "char-numeric?", "char-whitespace?"] {
        eval(
            &mut interpreter,
            &format!("(define (f a) ({name} a)) (define (f-if a) (if ({name} a) 'yes 'no))"),
        );
        for operand in [
            "#\\a", "#\\x3bb", "#\\7", "#\\x664", "#\\space", "#\\x3000", "'a",
        ] {
            assert_eq!(
                outcome(&mut interpreter, &format!("(f {operand})")),
                outcome(
                    &mut interpreter,
                    &format!("((lambda (p) (p {operand})) {name})")
                ),
                "({name} {operand})"
            );
            assert_eq!(
                outcome(&mut interpreter, &format!("(f-if {operand})")),
                outcome(
                    &mut interpreter,
                    &format!("((lambda (p) (if (p {operand}) 'yes 'no)) {name})")
                ),
                "(if ({name} {operand}) ...)"
            );
        }
    }
}

#[test]
fn inlined_calls_agree_with_the_native() {
    const OPERANDS: [&str; 11] = [
        "7 2",
        "2.5 4",
        "4 2.5",
        "1.5 0.25",
        "-0.0 -0.0",
        "-0.0 0",
        "+nan.0 1",
        "9223372036854775807 1",
        "-9223372036854775808 -1",
        "-9223372036854775808 1",
        "4294967296 4294967296",
    ];
    for (name, _) in NUMERIC_OPS {
        let mut interpreter = Interpreter::new();
        eval(
            &mut interpreter,
            &format!("(define (f a b) ({name} a b)) (define (g p a b) (p a b))"),
        );
        for operands in OPERANDS {
            assert_eq!(
                outcome(&mut interpreter, &format!("(f {operands})")),
                outcome(&mut interpreter, &format!("(g {name} {operands})")),
                "({name} {operands})"
            );
        }
    }
    let overflow = |a: &str, b: &str| {
        Err((
            "exact integer overflow".to_owned(),
            vec![a.to_owned(), b.to_owned()],
        ))
    };
    for (name, operands, expected) in [
        ("-", "7 2", Ok("5".to_owned())),
        ("*", "2.5 4", Ok("10.0".to_owned())),
        ("=", "-0.0 0", Ok("#t".to_owned())),
        ("<", "-0.0 0", Ok("#f".to_owned())),
        (">", "+nan.0 1", Ok("#f".to_owned())),
        ("+", "-0.0 -0.0", Ok("-0.0".to_owned())),
        (
            "+",
            "9223372036854775807 1",
            overflow("9223372036854775807", "1"),
        ),
        (
            "-",
            "-9223372036854775808 1",
            overflow("-9223372036854775808", "1"),
        ),
    ] {
        let mut interpreter = Interpreter::new();
        eval(&mut interpreter, &format!("(define (f a b) ({name} a b))"));
        assert_eq!(
            outcome(&mut interpreter, &format!("(f {operands})")),
            expected,
            "({name} {operands})"
        );
    }
}

#[test]
fn calls_compiled_after_an_op_is_rebound_follow_the_rebinding() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(define + -) (define (f) (+ 1 2)) (list (f) (+ 1 2))",
                "(-1 -1)",
            ),
            ("(let ((+ -)) (+ 1 2))", "-1"),
        ],
    );

    let mut interpreter = Interpreter::new();
    eval(&mut interpreter, "(define + -) (define (f) (+ 1 2))");
    collect_once(&mut interpreter);
    import_natives(
        &mut interpreter,
        &mut (),
        &[Native::new("anything", Arity::Exactly(0), |_, _, _| {
            Ok(Value::Unspecified)
        })],
    );
    assert_values(&mut interpreter, &[("(f)", "-1"), ("(+ 1 2)", "-1")]);

    let mut interpreter = Interpreter::new();
    eval(&mut interpreter, "(define + -) (define (f) (+ 1 2))");
    collect_once(&mut interpreter);
    eval(&mut interpreter, "(define (+ a b) 'double)");
    assert_values(&mut interpreter, &[("(f)", "double")]);

    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[(
            "(define (+ a b) (- a b)) (define (h) (* 10 (+ 1 2))) (h)",
            "-10",
        )],
    );

    let mut interpreter = Interpreter::new();
    interpreter.set_recursion_limit(100);
    eval(
        &mut interpreter,
        "(define (+ a b) (r a)) (define (r n) (* 1 (+ n 1)))",
    );
    let error = eval_error(&mut interpreter, "(r 0)");
    assert_eq!(error.message(), "recursion limit exceeded");
}

#[test]
fn inlined_errors_match_native_errors() {
    for (name, operands) in [
        ("+", "'a 1"),
        ("<", "'a 1"),
        ("*", "4294967296 4294967296"),
        ("car", "5"),
        ("cdr", "5"),
        ("vector-length", "\"v\""),
        ("string-length", "#(1)"),
        ("vector-ref", "\"v\" 0"),
        ("vector-ref", "#(1) 1"),
        ("vector-ref", "#(1) -1"),
        ("vector-ref", "#(1) 1.0"),
        ("string-ref", "#(1) 0"),
        ("string-ref", "\"a\" 1"),
        ("string-ref", "\"a\" 'x"),
        ("vector-set!", "'v 0 1"),
        ("vector-set!", "(vector 1) 1 2"),
        ("vector-set!", "#(1) 0 2"),
        ("char=?", "'a #\\b"),
        ("char<?", "#\\a 1"),
        ("char-alphabetic?", "1"),
        ("char-numeric?", "\"1\""),
        ("char-whitespace?", "'x"),
    ] {
        let mut interpreter = Interpreter::new();
        let inline = format!("({name} {operands})");
        let call = format!("(p {operands})");
        let native = format!("((lambda (p) {call}) {name})");
        let inline_error = eval_error(&mut interpreter, &inline);
        let native_error = eval_error(&mut interpreter, &native);
        assert_eq!(inline_error.message(), native_error.message(), "{inline}");
        assert_eq!(
            irritant_texts(&interpreter, &inline_error),
            irritant_texts(&interpreter, &native_error),
            "{inline}"
        );
        assert_eq!(
            inline_error.backtrace().first(),
            Some(&at(Some(span_of(&inline, &inline)))),
            "{inline}"
        );
        assert_eq!(
            native_error.backtrace().first(),
            Some(&at(Some(span_of(&native, &call)))),
            "{native}"
        );
    }
}

#[test]
fn a_call_of_a_redefined_op_in_tail_position_is_a_tail_call() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define (+ a b) (if (= a 0) 'done (f (- a 1)))) \
         (define (f n) (+ n 1))",
    );
    assert_eq!(
        eval_written(&mut interpreter, &format!("(f {MILLION})")),
        "done"
    );
    // The text's frame, the top-level form's, and the one frame the loop
    // runs in.
    assert_eq!(interpreter.vm.stats.frame_peak, 3);
}

const FIB: &str = "(define (fib n) (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2)))))";

const SUM_LOOP: &str = "(define (sum-loop n) \
     (let loop ((i 0) (acc 0)) (if (= i n) acc (loop (+ i 1) (+ acc i)))))";

/// How many calls `(fib n)` makes that return `n`, then how many that add.
fn fib_calls(n: i64) -> (usize, usize) {
    if n < 2 {
        return (1, 0);
    }
    let (first_base, first_adding) = fib_calls(n - 1);
    let (second_base, second_adding) = fib_calls(n - 2);
    (first_base + second_base, first_adding + second_adding + 1)
}

/// An interpreter that evaluated `prelude`, then defined `fib` and
/// `sum-loop`.
fn counting_interpreter(prelude: &str) -> Interpreter {
    let mut interpreter = Interpreter::new();
    if !prelude.is_empty() {
        eval(&mut interpreter, prelude);
    }
    eval(&mut interpreter, FIB);
    eval(&mut interpreter, SUM_LOOP);
    interpreter
}

/// The form `(f k)` runs `Global`, `Constant`, `Call` and `Return`.
const CALL_FORM: usize = 4;

#[test]
fn fib_dispatches_what_its_code_lists() {
    let (base, adding) = fib_calls(10);
    // A call that returns `n` runs its test, one jump that compares `n`
    // with 2, and `Return`. One that adds runs the test, then two calls,
    // each a `Global`, a subtraction of 1 or 2 from `n` and `Call`, then
    // the addition and `Return`. The interaction environment imports the
    // builtins, so its code is a program's.
    for prelude in ["", "(import (scheme base))"] {
        let mut interpreter = counting_interpreter(prelude);
        assert_eq!(
            dispatch(&mut interpreter, "(fib 10)", "55"),
            (CALL_FORM + base * 2 + adding * 9, 1),
            "{prelude}"
        );
    }
}

#[test]
fn a_named_let_loop_dispatches_what_its_code_lists() {
    // `sum-loop` puts the two inits in the loop's registers and jumps on
    // comparing `i` with `n`. Each iteration makes the sum in `acc`'s
    // register first, since it reads `i`, then `(+ i 1)` in `i`'s, and
    // compares `i` with `n` where it jumps back; the last one then jumps to
    // the return of `acc`. The interaction environment imports the
    // builtins, so its code is a program's.
    for prelude in ["", "(import (scheme base))"] {
        let mut interpreter = counting_interpreter(prelude);
        assert_eq!(
            dispatch(&mut interpreter, "(sum-loop 100)", "4950"),
            (CALL_FORM + 2 + 1 + 100 * 3 + 2, 1),
            "{prelude}"
        );
    }
}

#[test]
fn a_jump_gives_each_parameter_what_its_operand_read_before_the_jump() {
    // Each operand reads the parameters as the iteration bound them,
    // whatever order the jump evaluates them in: two that read each other,
    // three in a ring, one that is its own parameter, and one a later
    // operand assigns.
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(let loop ((a 1) (b 2) (n 0)) (if (= n 3) (list a b) (loop b a (+ n 1))))",
                "(2 1)",
            ),
            (
                "(let loop ((a 1) (b 2) (c 3) (n 0)) \
                   (if (= n 2) (list a b c) (loop b c a (+ n 1))))",
                "(3 1 2)",
            ),
            (
                "(let loop ((a 1) (b 10) (n 0)) \
                   (if (= n 3) (list a b) (loop (+ a b) (- b a) (+ n 1))))",
                "(18 -22)",
            ),
            (
                "(let loop ((i 0) (k 7) (acc 0)) \
                   (if (= i 3) (list k acc) (loop (+ i 1) k (+ acc k))))",
                "(7 21)",
            ),
            (
                "(let loop ((i 0) (n 0)) \
                   (if (< n 2) (loop i (begin (set! i (+ i 100)) (+ n 1))) (list i n)))",
                "(0 2)",
            ),
            (
                "(let loop ((l '(1 2 3)) (acc 0) (seen '())) \
                   (if (null? l) (list acc seen) \
                       (loop (cdr l) (+ acc (car l)) (cons (car l) seen))))",
                "(6 (3 2 1))",
            ),
        ],
    );
}

#[test]
fn a_test_of_and_or_and_not_jumps_to_the_branch_it_selects() {
    let mut interpreter = Interpreter::new();
    for definition in [
        "(define (both a b) (if (and (< a 1) (< b 1)) 'yes 'no))",
        "(define (either a b) (if (or (< a 1) (< b 1)) 'yes 'no))",
        "(define (neither a b) (if (not (or (< a 1) (< b 1))) 'yes 'no))",
        "(define (first-only a b) (if (and (< a 1) (not (< b 1))) 'yes 'no))",
        "(define (note x) (when (pair? x) (car x)) 'done)",
        "(define (skip x) (unless (null? x) (car x)) 'done)",
        "(define (other x) (when (not (null? x)) (car x)) 'done)",
    ] {
        eval(&mut interpreter, definition);
    }
    // A form runs `Global`, a `Constant` per argument, `Call` and `Return`.
    // Each procedure then runs one jump per comparison it makes, a `Jump`
    // where a test that holds must pass over code, what its branch runs,
    // and its `Constant` and `Return`: no instruction makes a boolean.
    for (source, value, ran) in [
        ("(both 0 0)", "yes", 2 + 2),
        ("(both 9 0)", "no", 1 + 2),
        ("(both 0 9)", "no", 2 + 2),
        ("(either 0 9)", "yes", 1 + 1 + 2),
        ("(either 9 0)", "yes", 2 + 2),
        ("(either 9 9)", "no", 2 + 2),
        ("(neither 9 9)", "yes", 2 + 2),
        ("(neither 0 9)", "no", 1 + 1 + 2),
        ("(first-only 0 9)", "yes", 2 + 2),
        ("(first-only 0 0)", "no", 2 + 1 + 2),
        ("(note '(1))", "done", 1 + 1 + 2),
        ("(note 5)", "done", 1 + 2),
        ("(skip '())", "done", 1 + 1 + 2),
        ("(skip '(1))", "done", 1 + 1 + 2),
        ("(other '(1))", "done", 1 + 1 + 2),
        ("(other '())", "done", 1 + 1 + 2),
    ] {
        let arguments = source.split(' ').count() - 1;
        let (dispatched, _) = dispatch(&mut interpreter, source, value);
        assert_eq!(dispatched, 3 + arguments + ran, "{source}");
    }
}

#[test]
fn a_sign_test_and_eqv_run_as_instructions() {
    let mut interpreter = Interpreter::new();
    for definition in [
        "(define (sign n) (if (zero? n) 'zero (if (positive? n) 'more (if (negative? n) 'less 'nan))))",
        "(define (same a b) (if (eqv? a b) 'same 'other))",
        "(define (zeros n) (list (zero? n) (positive? n) (negative? n) (eqv? n 0)))",
    ] {
        eval(&mut interpreter, definition);
    }
    // A form runs `Global`, a `Constant` per argument, `Call` and `Return`,
    // and each procedure one jump per test it makes, then its `Constant`
    // and `Return`.
    for (source, value, ran) in [
        ("(sign 0)", "zero", 1 + 2),
        ("(sign 5)", "more", 2 + 2),
        ("(sign -5)", "less", 3 + 2),
        ("(sign +nan.0)", "nan", 3 + 2),
        ("(same 1.5 1.5)", "same", 1 + 2),
        ("(same 2 2.0)", "other", 1 + 2),
    ] {
        let arguments = source.split(' ').count() - 1;
        let (dispatched, _) = dispatch(&mut interpreter, source, value);
        assert_eq!(dispatched, 3 + arguments + ran, "{source}");
    }
    assert_values(
        &mut interpreter,
        &[
            ("(zeros 0)", "(#t #f #f #t)"),
            ("(zeros -0.0)", "(#t #f #f #f)"),
            ("(zeros 3)", "(#f #t #f #f)"),
            ("(map zero? '(0 1 0.0))", "(#t #f #t)"),
            ("(apply eqv? '(a a))", "#t"),
        ],
    );
    let error = eval_error(&mut interpreter, "(sign 'x)");
    assert_eq!(
        error.message(),
        eval_error(&mut interpreter, "(= 'x 0)").message()
    );
}

#[test]
fn a_direct_call_reads_a_variable_in_place_and_tests_without_a_boolean() {
    let mut interpreter = Interpreter::new();
    for definition in [
        "(define (second l) (cadr l))",
        "(define (inc n) (+ 1 n))",
        "(define (above n) (if (< 0 n) 'yes 'no))",
        "(define (kind x) (if (string? x) 'text (if (even? x) 'even 'odd)))",
        "(define (pick x) (case x ((a b) 'early) ((c) 'late) (else 'none)))",
    ] {
        eval(&mut interpreter, definition);
    }
    // A form runs `Global`, a `Constant` per argument, `Call` and `Return`.
    // `second` runs the call on its argument's register, `inc` and `above`
    // an instruction that holds the constant, and `kind` and `pick` one
    // instruction per test, then each its `Constant` and `Return`.
    for (source, value, ran) in [
        ("(second '(1 2))", "2", 1 + 1),
        ("(inc 4)", "5", 1 + 1),
        ("(above 3)", "yes", 1 + 2),
        ("(above -3)", "no", 1 + 2),
        ("(kind \"s\")", "text", 1 + 2),
        ("(kind 4)", "even", 2 + 2),
        ("(kind 5)", "odd", 2 + 2),
    ] {
        let arguments = 1;
        let (dispatched, _) = dispatch(&mut interpreter, source, value);
        assert_eq!(dispatched, 3 + arguments + ran, "{source}");
    }
    assert_values(
        &mut interpreter,
        &[
            (
                "(list (pick 'a) (pick 'b) (pick 'c) (pick 'd))",
                "(early early late none)",
            ),
            (
                "(list (inc 1.5) (- 1 4) (< 1 2) (> 1 2) (<= 2 2) (>= 1 2))",
                "(2.5 -3 #t #f #t #f)",
            ),
            (
                "(let ((x 3)) (list (< 4 x) (> 4 x) (= 3 x) (<= 3 x) (>= 2 x)))",
                "(#f #t #t #t #f)",
            ),
        ],
    );
}

#[test]
fn a_test_shaped_as_an_or_binds_its_variable_for_a_second_test_that_names_it() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            ("(if ((lambda (x) (if x x (not x))) #f) 'yes 'no)", "yes"),
            ("(if ((lambda (x) (if x x (eq? x 1))) #f) 'yes 'no)", "no"),
            (
                "(if ((lambda (x) (if x x ((lambda () (not x))))) #f) 'yes 'no)",
                "yes",
            ),
            (
                "(let ((seen '())) \
                   (if (or (begin (set! seen (cons 1 seen)) #f) (begin (set! seen (cons 2 seen)) #t) \
                           (begin (set! seen (cons 3 seen)) #t)) \
                       seen 'none))",
                "(2 1)",
            ),
            (
                "(let ((x 5)) (if (and (or #f x) (not (and x #f))) x 'no))",
                "5",
            ),
        ],
    );
}

#[test]
fn a_loop_runs_where_its_entry_is() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(let outer ((i 0) (acc '())) \
                   (if (= i 3) (reverse acc) \
                       (let inner ((j 0) (acc acc)) \
                         (if (= j 2) (outer (+ i 1) acc) (inner (+ j 1) (cons (list i j) acc))))))",
                "((0 0) (0 1) (1 0) (1 1) (2 0) (2 1))",
            ),
            (
                "(+ 1 (let loop ((i 0)) (if (= i 5) i (loop (+ i 1)))))",
                "6",
            ),
            (
                "(define steps 0) \
                 (begin (do ((i 0 (+ i 1))) ((= i 4)) (set! steps (+ steps 1))) (list 'after steps))",
                "(after 4)",
            ),
            (
                "(define-values (a b) (let loop ((i 0)) (if (= i 3) (values i (* i 2)) (loop (+ i 1))))) \
                 (list a b)",
                "(3 6)",
            ),
            (
                "(define (count-up n) (define (loop i acc) (if (= i n) acc (loop (+ i 1) (cons i acc)))) \
                   (loop 0 '())) \
                 (count-up 3)",
                "(2 1 0)",
            ),
            (
                "(let loop ((i 0) (acc '())) \
                   (if (= i 3) (map (lambda (f) (f)) acc) (loop (+ i 1) (cons (lambda () i) acc))))",
                "(2 1 0)",
            ),
            (
                "(do ((i 0 (+ i 1)) (fs '() (cons (lambda () (set! i (+ i 10)) i) fs))) \
                     ((= i 3) (map (lambda (f) (f)) fs)))",
                "(12 11 10)",
            ),
            (
                "(let loop ((i 0) (j 10)) (if (= i 3) (list i j) (loop (+ i 1) (- j i))))",
                "(3 7)",
            ),
        ],
    );
    // The second iteration reads `y` before its definition: each iteration's
    // definitions start unassigned, in the loop's own body and in a scope
    // inside it.
    for source in [
        "(let loop ((i 0)) \
           (define (peek) y) \
           (define seen (if (= i 1) (peek) 'skip)) \
           (define y i) \
           (if (< i 1) (loop (+ i 1)) seen))",
        "(let loop ((i 0)) \
           (let () \
             (define (peek) y) \
             (define seen (if (= i 1) (peek) 'skip)) \
             (define y i) \
             (if (< i 1) (loop (+ i 1)) seen)))",
    ] {
        error_about_form(&mut interpreter, source, "unassigned variable", "y");
    }
}

#[test]
fn a_helper_reaches_a_definition_where_it_is_entered() {
    // A procedure called once runs at its call, so it reads or assigns a
    // later definition early when an init before that definition calls it,
    // directly, through another such procedure or through a closure it
    // returns, and in time when the call comes after.
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(let () (define (h) y) (define y 2) (define z (h)) (list y z))",
                "(2 2)",
            ),
            (
                "(let ((f (lambda () 0))) (define (h) y) (define w (f)) (define y 2) (h))",
                "2",
            ),
            (
                "(let () (define (mk) (lambda () y)) (define f (mk)) (define y 2) (f))",
                "2",
            ),
            (
                "(let () (define (mk) (lambda () (set! y (+ y 1)) y)) (define f (mk)) \
                   (define y 2) (list (f) (f) y))",
                "(3 4 4)",
            ),
            (
                "(let () (define (s) (set! y 5) y) (define y 2) (define z (s)) (list y z))",
                "(5 5)",
            ),
            (
                "(let () (define n 10) (define (bump) (set! n (+ n 1)) (lambda () n)) \
                   (define f (bump)) (set! n 50) (list (f) n))",
                "(50 50)",
            ),
        ],
    );
    for (source, name) in [
        ("(let () (define (h) y) (define z (h)) (define y 2) z)", "y"),
        (
            "(let () (define z (let () (define (h) y) (h))) (define y 2) z)",
            "y",
        ),
        (
            "(let () (define (h) (g)) (define (g) y) (define z (h)) (define y 2) z)",
            "y",
        ),
        (
            "(let () (define (mk) (lambda () y)) (define f (mk)) (define g (f)) \
               (define y 2) g)",
            "y",
        ),
        (
            "(let () (define (s) (set! y 1)) (define z (s)) (define y 2) y)",
            "y",
        ),
        (
            "(let outer ((i 0) (acc '())) (define (peek) y) \
               (define seen (if (= i 1) (let inner ((k 0)) (if (< k 2) (inner (+ k 1)) (peek))) 'skip)) \
               (define y i) \
               (if (< i 1) (outer (+ i 1) (cons seen acc)) (cons seen acc)))",
            "y",
        ),
        (
            "(let outer ((i 0)) (let inner ((j 0)) (define (get) v) \
               (define u (if (= j 1) (get) 0)) (define v j) \
               (cond ((< j 1) (inner (+ j 1))) ((< i 1) (outer (+ i 1))) (else (list i j u v)))))",
            "v",
        ),
    ] {
        error_about_form(&mut interpreter, source, "unassigned variable", name);
    }
}

#[test]
fn a_jump_keeps_a_parameter_a_later_operand_reads_in_a_helper() {
    // Each helper is called once, so it runs at its call in the loop's
    // frame and reads the loop's parameters there. Its call is the second
    // operand of the jump, which reads `i` as the iteration bound it.
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(let loop ((i 0) (j 10)) (define (step) (+ i j)) \
                   (if (< i 2) (loop (+ i 1) (step)) (list i j)))",
                "(2 11)",
            ),
            (
                "(let loop ((i 0) (j 10)) (define (step) (set! i (+ i 100)) j) \
                   (if (< i 2) (loop (+ i 1) (step)) (list i j)))",
                "(2 10)",
            ),
            (
                "(let loop ((i 0) (acc '())) (define (peek) (lambda () i)) \
                   (if (< i 3) (loop (+ i 1) (cons (peek) acc)) (map (lambda (f) (f)) acc)))",
                "(2 1 0)",
            ),
            (
                "(let loop ((i 0) (j 10)) \
                   (define (inner) (define (deep) (* i 2)) (+ (deep) j)) \
                   (if (< i 2) (loop (+ i 1) (inner)) (list i j)))",
                "(2 12)",
            ),
            (
                "(let loop ((i 0) (j 10)) \
                   (define (walk k) (if (= k 0) (+ i j) (walk (- k 1)))) \
                   (if (< i 2) (loop (+ i 1) (walk 3)) (list i j)))",
                "(2 11)",
            ),
            (
                "(let loop ((i 0) (j 10) (k 2)) (define (a) i) (define (b) (+ (a) j)) \
                   (if (< i 2) (loop (+ i 1) (b) k) (list i j k)))",
                "(2 11 2)",
            ),
            (
                "(let outer ((i 0) (j 10)) (define (step) (+ i j)) \
                   (let inner ((n 0)) \
                     (if (< n 1) (inner (+ n 1)) \
                         (if (< i 2) (outer (+ i 1) (step)) (list i j)))))",
                "(2 11)",
            ),
        ],
    );
}

#[test]
fn a_predicate_test_branches_in_one_instruction() {
    // Each step runs the test's jump, then `Global`, `cdr`, the sum and
    // the tail call; the `eq?` test reads `(car l)` and the constant first.
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define (walk-null l n) (if (null? l) n (walk-null (cdr l) (+ n 1)))) \
         (define (walk-pair l n) (if (pair? l) (walk-pair (cdr l) (+ n 1)) n)) \
         (define (walk-not l n) (if (not (null? l)) (walk-not (cdr l) (+ n 1)) n)) \
         (define (walk-eq l n) (if (eq? (car l) 'end) n (walk-eq (cdr l) (+ n 1))))",
    );
    let ten = "'(a a a a a a a a a a)";
    let ten_then_end = "'(a a a a a a a a a a end)";
    for (walk, empty, ten, per_step) in [
        ("walk-null", "'()", ten, 5),
        ("walk-pair", "'()", ten, 5),
        ("walk-not", "'()", ten, 5),
        ("walk-eq", "'(end)", ten_then_end, 7),
    ] {
        let none = dispatch(&mut interpreter, &format!("({walk} {empty} 0)"), "0");
        let some = dispatch(&mut interpreter, &format!("({walk} {ten} 0)"), "10");
        assert_eq!(some.0 - none.0, 10 * per_step, "{walk}");
    }
}

#[test]
fn a_fused_test_branches_as_its_value_does() {
    let mut interpreter = Interpreter::new();
    for test in ["null?", "pair?", "not"] {
        for value in ["'()", "'(1)", "#f", "#t", "0", "\"\"", "#()"] {
            let fused = format!("(if ({test} {value}) 'yes 'no)");
            let valued = format!("(let ((t ({test} {value}))) (if t 'yes 'no))");
            let expected = eval_written(&mut interpreter, &valued);
            assert_values(&mut interpreter, &[(&fused, &expected)]);
        }
    }
    for (a, b) in [
        ("'a", "'a"),
        ("'a", "'b"),
        ("#\\x", "#\\x"),
        ("2.0", "2.0"),
        ("0.0", "-0.0"),
        ("12", "12"),
        ("'()", "'()"),
        ("(list 1)", "(list 1)"),
    ] {
        let fused = format!("(if (eq? {a} {b}) 'yes 'no)");
        let valued = format!("(let ((t (eq? {a} {b}))) (if t 'yes 'no))");
        let expected = eval_written(&mut interpreter, &valued);
        assert_values(&mut interpreter, &[(&fused, &expected)]);
    }
}

#[test]
fn a_native_gives_its_value_or_raises_alike_on_every_call_path() {
    let mut interpreter = Interpreter::new();
    import_natives(
        &mut interpreter,
        &mut (),
        &[Native::new(
            "twice",
            Arity::Exactly(1),
            |_, _, arguments| match arguments {
                [Value::Fixnum(n)] => Ok(Value::Fixnum(2 * n)),
                _ => Err(Error::new("not a fixnum", arguments)),
            },
        )],
    );
    eval(
        &mut interpreter,
        "(define-record-type cell (make-cell v) cell? (v cell-v set-cell-v!)) \
         (define (tail x) (twice x)) \
         (define (effect x) (twice x) 'done) \
         (define (record x) (let ((c (make-cell x))) (set-cell-v! c (twice (cell-v c))) (cell-v c)))",
    );
    let (native, library) = (
        interpreter.vm.stats.native_calls,
        interpreter.vm.stats.library_calls,
    );
    assert_values(
        &mut interpreter,
        &[
            ("(twice 2)", "4"),
            ("(tail 3)", "6"),
            ("(effect 3)", "done"),
            ("(record 5)", "10"),
            ("(call-with-values (lambda () (twice 4)) list)", "(8)"),
            ("(let-values (((a) (twice 6))) a)", "12"),
            (
                "(call-with-values (lambda () (cell-v (make-cell 7))) list)",
                "(7)",
            ),
        ],
    );
    // `twice` six times, the record procedures `make-cell` twice, `cell-v`
    // three times and `set-cell-v!` once, and `list` twice as a consumer.
    assert_eq!(interpreter.vm.stats.native_calls - native, 14);
    assert_eq!(interpreter.vm.stats.library_calls - library, 6);

    // A tail call of a native raises with the calling frame whole.
    let tail = "(define (tail-again x) (twice x))";
    let outer = "(define (outer x) (+ 1 (twice x)))";
    eval(&mut interpreter, tail);
    eval(&mut interpreter, outer);
    for (call, inner) in [
        ("(twice 'a)", None),
        ("(tail-again 'a)", Some(tail)),
        ("(outer 'a)", Some(outer)),
    ] {
        let error = eval_error(&mut interpreter, call);
        assert_eq!(error.message(), "not a fixnum", "{call}");
        assert_eq!(irritant_texts(&interpreter, &error), ["a"], "{call}");
        let expected: Vec<Location> = inner
            .map(|define| at(Some(span_of(define, "(twice x)"))))
            .into_iter()
            .chain([at(Some(span_of(call, call)))])
            .collect();
        assert_eq!(error.backtrace(), expected, "{call}");
    }
}

#[test]
fn a_call_of_a_builtin_runs_no_library_native() {
    let mut interpreter = Interpreter::new();
    let (native, library) = (
        interpreter.vm.stats.native_calls,
        interpreter.vm.stats.library_calls,
    );
    assert_values(
        &mut interpreter,
        &[
            ("(+ 1 2 3)", "6"),
            ("(map + '(1 2) '(3 4))", "(4 6)"),
            ("(apply + '(1 2 3))", "6"),
            ("(map cadr '((1 2) (3 4)))", "(2 4)"),
            ("(apply cadr '((1 2)))", "2"),
        ],
    );
    // `+` twice and once, then `cadr` twice and once: `(+ 1 2 3)` names
    // the standard `+`, which it calls without a native call.
    assert_eq!(interpreter.vm.stats.native_calls - native, 6);
    assert_eq!(interpreter.vm.stats.library_calls, library);
}

#[test]
fn a_call_of_a_standard_function_builtin_makes_no_native_call() {
    let mut interpreter = Interpreter::new();
    for (source, expected) in [
        ("(vector-ref (vector 1 2) 1)", "2"),
        (
            "(let ((v (make-vector 3 0))) (vector-set! v 0 7) (vector-ref v 0))",
            "7",
        ),
        ("(quotient 7 2)", "3"),
        ("(cadr '(1 2))", "2"),
        ("(+ 1 2 3)", "6"),
        ("(assq 'b '((a 1) (b 2)))", "(b 2)"),
        ("(member 2 '(1 2 3))", "(2 3)"),
        (
            "(let ((port (open-output-string))) (write-char #\\a port) (get-output-string port))",
            "\"a\"",
        ),
    ] {
        let before = interpreter.vm.stats.native_calls;
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
        assert_eq!(interpreter.vm.stats.native_calls, before, "{source}");
    }
}

#[test]
fn a_direct_call_raises_as_a_call_of_its_builtin_does() {
    for (name, operands) in [
        ("vector-ref", "(vector 1) 5"),
        ("quotient", "7 0"),
        ("cadr", "'(1)"),
        ("+", "1 2 'a"),
        ("vector-ref", "(vector 1)"),
    ] {
        let mut interpreter = Interpreter::new();
        let direct = format!("({name} {operands})");
        let call = format!("(p {operands})");
        let native = format!("((lambda (p) {call}) {name})");
        let direct_error = eval_error(&mut interpreter, &direct);
        let native_error = eval_error(&mut interpreter, &native);
        assert_eq!(direct_error.message(), native_error.message(), "{direct}");
        assert_eq!(
            irritant_texts(&interpreter, &direct_error),
            irritant_texts(&interpreter, &native_error),
            "{direct}"
        );
        assert_eq!(
            direct_error.backtrace().first(),
            Some(&at(Some(span_of(&direct, &direct)))),
            "{direct}"
        );
    }
}

#[test]
fn a_direct_call_follows_the_binding_its_operator_names() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(let ((vector-ref (lambda (v k) 'local))) (vector-ref (vector 1) 0))",
                "local",
            ),
            (
                "(define (vector-ref v k) 'mine) \
                 (define (again v) (vector-ref v 0)) \
                 (again (vector 1))",
                "mine",
            ),
        ],
    );
}

#[test]
fn inlined_calls_make_no_native_call() {
    let mut interpreter = Interpreter::new();
    for (source, expected) in [
        ("(do ((i 0 (+ i 1))) ((= i 1000) i))", "1000"),
        ("(do ((i 0.0 (+ i 1.0))) ((= i 1000.0) i))", "1000.0"),
        ("(do ((i 0 (+ i 1.0))) ((= i 1000) i))", "1000.0"),
    ] {
        let before = interpreter.vm.stats.native_calls;
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
        assert_eq!(interpreter.vm.stats.native_calls, before, "{source}");
    }
}

#[test]
fn code_compiled_after_an_op_is_rebound_calls_the_new_binding() {
    let mut interpreter = Interpreter::<Owned<usize>>::default();
    let count_up = "(do ((i 0 (+ i 1))) ((= i 1000) i))";
    let mut calls = 0;
    eval_in(
        &mut interpreter,
        &mut calls,
        &format!("(define (before) {count_up})"),
    );
    import_natives(
        &mut interpreter,
        &mut calls,
        &[Native::<Owned<usize>>::new(
            "+",
            Arity::Exactly(2),
            |calls, _, arguments| {
                *calls += 1;
                Ok(Value::Fixnum(
                    as_fixnum(arguments[0]) + as_fixnum(arguments[1]),
                ))
            },
        )],
    );
    eval_in(
        &mut interpreter,
        &mut calls,
        &format!("(define (after) {count_up})"),
    );
    assert_eq!(
        as_fixnum(eval_in(&mut interpreter, &mut calls, "(before)")),
        1000
    );
    assert_eq!(calls, 0);
    assert_eq!(
        as_fixnum(eval_in(&mut interpreter, &mut calls, "(after)")),
        1000
    );
    assert_eq!(calls, 1000);
}

#[test]
fn an_inlined_vector_set_gives_the_builtin_value_in_every_position() {
    let mut interpreter = Interpreter::new();
    let positions = |f: &str| {
        format!(
            "(let ((v (vector 1 2))) \
               (define (tail) ({f} v 0 'a)) \
               (list ({f} v 1 'b) (tail) (begin ({f} v 0 'c) v)))"
        )
    };
    let inline = eval_written(&mut interpreter, &positions("vector-set!"));
    let native = eval_written(
        &mut interpreter,
        &format!("((lambda (f) {}) vector-set!)", positions("f")),
    );
    assert_eq!(inline, native);
}

#[test]
fn inlined_fixed_arity_calls_make_no_native_call() {
    for (name, _, operands) in FIXED_ARITY_OPS {
        let mut interpreter = Interpreter::new();
        eval(&mut interpreter, FIXED_ARITY_OPERANDS);
        let call = format!("({name} {operands})");
        let source = format!("(do ((i 0 (+ i 1))) ((= i 1000) i) {call})");
        let before = interpreter.vm.stats.native_calls;
        let value = eval(&mut interpreter, &source);
        assert_eq!(as_fixnum(value), 1000, "{source}");
        assert_eq!(interpreter.vm.stats.native_calls, before, "{source}");
    }
}

#[test]
fn code_compiled_after_a_fixed_arity_op_is_rebound_calls_the_new_binding() {
    for (name, op, operands) in FIXED_ARITY_OPS {
        let mut interpreter = Interpreter::<Owned<usize>>::default();
        let mut calls = 0;
        let run = format!("(do ((i 0 (+ i 1))) ((= i 1000) i) ({name} {operands}))");
        eval_in(
            &mut interpreter,
            &mut calls,
            &format!("{FIXED_ARITY_OPERANDS} (define (before) {run})"),
        );
        let arity = Arity::Exactly(operand_count(op));
        import_natives(
            &mut interpreter,
            &mut calls,
            &[Native::<Owned<usize>>::new(
                name,
                arity,
                |calls, _, arguments| {
                    *calls += 1;
                    Ok(arguments[0])
                },
            )],
        );
        eval_in(
            &mut interpreter,
            &mut calls,
            &format!("(define (after) {run})"),
        );
        assert_eq!(
            as_fixnum(eval_in(&mut interpreter, &mut calls, "(before)")),
            1000,
            "{name}"
        );
        assert_eq!(calls, 0, "{name}");
        let after = eval_in(&mut interpreter, &mut calls, "(after)");
        assert_eq!(as_fixnum(after), 1000, "{name}");
        assert_eq!(calls, 1000, "{name}");
    }
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[("(let ((car cdr)) (car '(1 2)))", "(2)")],
    );
}

#[test]
fn heap_changes_and_native_calls_stay_in_the_dispatch_loop() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define (churn n) \
           (let ((count 0)) \
             (let loop ((i 0) (acc '())) \
               (if (= i n) \
                   (length acc) \
                   (begin \
                     (set! count (+ count (vector-ref (vector i) 0))) \
                     (loop (+ i 1) (cons (lambda () i) acc)))))))",
    );
    let mut exits = |n: usize| {
        let before = interpreter.vm.stats.loop_exits;
        let value = eval(&mut interpreter, &format!("(churn {n})"));
        assert_eq!(as_fixnum(value), n as i64);
        interpreter.vm.stats.loop_exits - before
    };
    assert_eq!(exits(1000), exits(10));
}

#[test]
fn builtin_calls_compile_inline_by_operand_count() {
    let mut interpreter = Interpreter::new();
    let interaction = interpreter.top.interaction();
    for (name, op) in variadic_ops().chain(fixed_arity_ops()) {
        let operands = operands(op);
        let source = format!("(lambda ({operands}) ({name} {operands}))");
        let code = instructions(&mut interpreter, interaction, &source);
        assert!(
            code.iter().any(|&instr| computed_op(instr) == Some(op)),
            "{source}: {code:?}"
        );
        assert!(
            !code
                .iter()
                .any(|instr| matches!(instr, Instr::Call { .. } | Instr::TailCall { .. })),
            "{source}: {code:?}"
        );
    }
    // Another operand count calls the builtin directly, whose function
    // raises on a count it takes none of, and an operator a local binds is
    // no builtin.
    for (source, direct) in [
        ("(lambda (a) (+ a 1 2))", true),
        ("(lambda (a) (- a))", true),
        ("(lambda (a) (even? a))", true),
        ("(lambda (+ a b) (+ a b))", false),
        ("(lambda () (car))", true),
        ("(lambda (a) (cons a))", true),
        ("(lambda (a b) (car a b))", true),
        ("(lambda (a) (eq? a))", true),
        ("(lambda (a b) (not a b))", true),
        ("(lambda (car p) (car p))", false),
        ("(lambda (v) (vector-ref v))", true),
        ("(lambda (s) (string-length s s))", true),
        ("(lambda (vector-ref v) (vector-ref v 0))", false),
    ] {
        let code = instructions(&mut interpreter, interaction, source);
        let called = |instr: &Instr| match instr {
            Instr::CallDirect { .. } => Some(true),
            Instr::Call { .. } | Instr::TailCall { .. } => Some(false),
            _ => None,
        };
        assert_eq!(
            code.iter().filter_map(called).collect::<Vec<_>>(),
            [direct],
            "{source}: {code:?}"
        );
        assert!(
            !code.iter().any(|&instr| computed_op(instr).is_some()),
            "{source}: {code:?}"
        );
    }
}

/// A loop of `MILLION` iterations, each of which calls `<`, `car` and `+`.
fn inline_loop() -> String {
    format!(
        "(let ((p '(1 2))) \
           (let loop ((i 0)) \
             (if (< i {MILLION}) (begin (car p) (loop (+ i 1))) i)))"
    )
}

#[test]
fn only_a_call_through_a_standard_location_runs_inline() {
    let mut interpreter = Interpreter::new();
    let looped = inline_loop();
    let calls = |interpreter: &Interpreter| interpreter.vm.stats.native_calls;

    let before = calls(&interpreter);
    let value = run(
        &mut interpreter,
        &format!("(import (scheme base)) {looped}"),
    );
    assert_eq!(written(&interpreter, value), MILLION.to_string());
    assert_eq!(eval_written(&mut interpreter, &looped), MILLION.to_string());
    assert_eq!(calls(&interpreter), before);

    serve_libraries(
        &mut interpreter,
        &[(
            "(plus)",
            "(define-library (plus) (export plus flip!) (import (scheme base)) \
               (begin (define plus +) (define (flip!) (set! plus -))))",
        )],
    );
    let before = calls(&interpreter);
    let value = run(
        &mut interpreter,
        "(import (scheme base) (plus)) \
         (define a (plus 5 3)) (flip!) (list a (plus 5 3))",
    );
    assert_eq!(written(&interpreter, value), "(8 2)");
    // `plus` twice: the program's `list` is the standard one, which it
    // calls directly.
    assert_eq!(calls(&interpreter) - before, 2);
}

#[test]
fn global_references_cost_nothing_at_run_time_in_programs_and_libraries() {
    let countdown = |n: usize| {
        format!(
            "(define (loop n) (if (= n 0) 'done (loop (- n 1)))) \
             (define result (loop {n}))"
        )
    };
    let mut interpreter = Interpreter::new();
    let library = |name: &str, n: usize| {
        format!(
            "(define-library ({name}) (export result) (import (scheme base)) \
               (begin {}))",
            countdown(n)
        )
    };
    serve_libraries(
        &mut interpreter,
        &[
            ("(short)", &library("short", 1)),
            ("(long)", &library("long", MILLION)),
        ],
    );
    let resolved = |interpreter: &mut Interpreter, source: &str| {
        let before = interpreter.top.stats.resolutions;
        let value = run(interpreter, source);
        assert_eq!(written(interpreter, value), "done");
        interpreter.top.stats.resolutions - before
    };
    let program = |n: usize| format!("(import (scheme base)) {} result", countdown(n));
    assert_eq!(
        resolved(&mut interpreter, &program(1)),
        resolved(&mut interpreter, &program(MILLION)),
    );
    let import = |name: &str| format!("(import (scheme base) ({name})) 'done");
    assert_eq!(
        resolved(&mut interpreter, &import("short")),
        resolved(&mut interpreter, &import("long")),
    );
}

/// What compiling `source` in `environment` cost: the map searches of the
/// environments in `touched`, the resolutions, and the insertions in
/// `environment`.
fn compile_cost(
    interpreter: &mut Interpreter,
    source: &str,
    environment: EnvironmentHandle,
    touched: &[EnvironmentHandle],
) -> (usize, usize, usize) {
    let probes = |interpreter: &Interpreter| -> usize {
        touched
            .iter()
            .map(|&handle| interpreter.heap.environment(handle).stats.probes.get())
            .sum()
    };
    let (probes_before, resolutions_before) =
        (probes(interpreter), interpreter.top.stats.resolutions);
    let insertions_before = interpreter.heap.environment(environment).stats.insertions;
    let compilation = compile_source_in(
        source,
        &mut interpreter.heap,
        &mut interpreter.top,
        environment,
    );
    assert!(compilation.result.is_ok(), "{source}");
    (
        probes(interpreter) - probes_before,
        interpreter.top.stats.resolutions - resolutions_before,
        interpreter.heap.environment(environment).stats.insertions - insertions_before,
    )
}

#[test]
fn name_lookups_cost_the_same_in_every_environment() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(a)",
                "(define-library (a) (export a) (import (scheme base)) (begin (define a 1)))",
            ),
            (
                "(b)",
                "(define-library (b) (export b) (import (scheme base)) (begin (define b 2)))",
            ),
            (
                "(c)",
                "(define-library (c) (export c) (import (scheme base)) (begin (define c 3)))",
            ),
            (
                "(m)",
                "(define-library (m) (export inc) (import (scheme base)) \
                   (begin (define-syntax inc (syntax-rules () ((_ x) (+ x 1))))))",
            ),
        ],
    );
    let standard = interpreter.heap.standard();
    let interaction = interpreter.top.interaction();
    let base = environment_of(&mut interpreter, "(environment '(scheme base))");
    let _base = interpreter.root(Value::Environment(base));
    let one = environment_of(&mut interpreter, "(environment '(scheme base) '(m))");
    let _one = interpreter.root(Value::Environment(one));
    let six = environment_of(
        &mut interpreter,
        "(environment '(scheme base) '(scheme char) '(scheme cxr) '(a) '(b) '(m))",
    );
    let _six = interpreter.root(Value::Environment(six));
    collect_once(&mut interpreter);
    let parts = [LibraryNamePart::Identifier("m".into())];
    let library = interpreter
        .top
        .libraries
        .loaded(&parts)
        .expect("(m) is loaded");
    let macros = library.environment();

    let cost = |interpreter: &mut Interpreter, source: &str, environment: EnvironmentHandle| {
        compile_cost(
            interpreter,
            source,
            environment,
            &[environment, macros, standard],
        )
    };
    let (at_repl, repl_resolutions, _) = cost(&mut interpreter, "(loop n)", interaction);
    assert_eq!(repl_resolutions, 2);
    // The combination's head is denoted once to see whether it is syntax,
    // and each reference once to be resolved, one map search each.
    assert_eq!(at_repl, repl_resolutions + 1);
    for environment in [base, six] {
        let (probes, resolutions, insertions) = cost(&mut interpreter, "(loop n)", environment);
        assert_eq!(probes, at_repl);
        assert_eq!(resolutions, 2);
        assert_eq!(insertions, 0);
    }

    let (probes_one, resolutions_one, _) = cost(&mut interpreter, "(inc n)", one);
    let (probes_six, resolutions_six, _) = cost(&mut interpreter, "(inc n)", six);
    // The inserted `+` also searches the hidden bindings of each link.
    assert!(probes_one > resolutions_one + 1);
    assert_eq!(probes_six, probes_one);
    assert_eq!(resolutions_six, resolutions_one);
}

#[test]
fn standard_calls_compile_inline_and_run_in_every_position() {
    let mut interpreter = Interpreter::new();
    let standard = environment_of(
        &mut interpreter,
        "(environment '(scheme base) '(scheme char))",
    );
    for (name, op) in variadic_ops().chain(fixed_arity_ops()) {
        let operands = operands(op);
        for source in [
            format!("(lambda ({operands}) ({name} {operands}))"),
            format!("(lambda ({operands}) (let ((v ({name} {operands}))) v))"),
        ] {
            let code = instructions(&mut interpreter, standard, &source);
            assert!(
                code.iter().any(|&instr| computed_op(instr) == Some(op)),
                "{source}: {code:?}"
            );
            assert!(
                !code
                    .iter()
                    .any(|instr| matches!(instr, Instr::Call { .. } | Instr::TailCall { .. })),
                "{source}: {code:?}"
            );
        }
    }
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (scheme base)) (define (second p) (car (cdr p))) (second '(1 2 3))",
                "2",
            ),
            (
                "(import (scheme base)) (define (f a b) (if (< a b) (+ a b) (- a b))) \
                 (list (f 1 2) (f 5 3))",
                "(3 2)",
            ),
        ],
    );
}
