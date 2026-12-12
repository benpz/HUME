//! Closures: lambda forms, captures, and how procedures print.

use super::*;

#[test]
fn lambda_takes_the_report_examples() {
    let mut interpreter = Interpreter::new();
    for (source, expected) in [
        ("((lambda x x) 3 4 5 6)", "(3 4 5 6)"),
        ("((lambda (x y . z) z) 3 4 5 6)", "(5 6)"),
    ] {
        assert_eq!(
            eval_written(&mut interpreter, source),
            datum_text(expected),
            "{source}"
        );
    }
    eval(
        &mut interpreter,
        "(define (f x) x) (define (g . r) r) (define h (lambda (x) x))",
    );
    assert_eq!(as_fixnum(eval(&mut interpreter, "(f 1)")), 1);
    assert_eq!(eval_written(&mut interpreter, "(g 1 2)"), "(1 2)");
    assert_eq!(as_fixnum(eval(&mut interpreter, "(h 3)")), 3);
}

/// The closure `value` names. Panics when `value` is not a closure.
fn as_closure(value: Value) -> ClosureHandle {
    let Value::Closure(closure) = value else {
        panic!("expected a closure, got {value:?}");
    };
    closure
}

/// Asserts that `error` reports `procedure` called with `count` arguments
/// under `message`.
fn assert_arity_error(error: &Error, message: &str, procedure: ClosureHandle, count: i64) {
    assert_eq!(error.message(), message);
    let [Value::Closure(reported), Value::Fixnum(reported_count)] = *error.irritants() else {
        panic!("irritants {:?}", error.irritants());
    };
    assert_eq!(reported, procedure);
    assert_eq!(reported_count, count);
}

#[test]
fn case_lambda_dispatches_on_the_first_agreeing_clause() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define f (case-lambda ((e) 'one) ((b e) 'two) ((a . rest) 'many)))",
    );
    let results: Vec<Value> = ["(f 1)", "(f 1 2)", "(f 1 2 3)", "(f 1 2 3 4)"]
        .into_iter()
        .map(|source| eval(&mut interpreter, source))
        .collect();
    assert_eq!(
        symbol_names(&interpreter, &results),
        ["one", "two", "many", "many"]
    );

    let g = as_closure(eval(
        &mut interpreter,
        "(define g (case-lambda ((a b) 'two))) g",
    ));
    let error = eval_error(&mut interpreter, "(g 1)");
    assert_arity_error(&error, "no matching case-lambda clause", g, 1);
}

#[test]
fn a_lambda_called_with_the_wrong_count_is_an_error() {
    let mut interpreter = Interpreter::new();
    for (procedure, call, count) in [
        ("(lambda (x) x)", "(p)", 0),
        ("(lambda (x y . r) x)", "(p 1)", 1),
    ] {
        let p = as_closure(eval(&mut interpreter, &format!("(define p {procedure}) p")));
        let error = eval_error(&mut interpreter, call);
        assert_arity_error(&error, "wrong number of arguments", p, count);
    }
    let error = eval_error(&mut interpreter, "((lambda (x) x))");
    assert_eq!(error.message(), "wrong number of arguments");
}

#[test]
fn a_reference_compiled_before_its_define_reads_the_defined_value() {
    let mut interpreter = Interpreter::new();
    let value = eval(&mut interpreter, "(define (f) h) (define h 7) (f)");
    assert_eq!(as_fixnum(value), 7);
}

#[test]
fn an_earlier_procedure_sees_a_later_definition_of_a_global() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            ("(define k 1) (define (f) k) (define k 2) (f)", "2"),
            ("(define k 3) (f)", "3"),
            ("(define (g) (if flag 'yes 'no)) (define flag #f) (g)", "no"),
            (
                "(define (h) ((lambda () later))) (define later 'defined) (h)",
                "defined",
            ),
            (
                "(define n 0) \
                 (define (unused) (let ((ignored (set! n (+ n 1)))) 'body)) \
                 (let* ((first (unused)) (second (unused))) (list first second n))",
                "(body body 2)",
            ),
        ],
    );
}

#[test]
fn assigned_captured_variables_are_shared_through_one_box() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    eval(&mut interpreter, "(define get #f) (define inc #f)");
    let before = interpreter.heap().census().boxes.live;
    eval(
        &mut interpreter,
        "((lambda (n) (set! get (lambda () n)) (set! inc (lambda () (set! n (add1 n))))) 0)",
    );
    assert_eq!(interpreter.heap().census().boxes.live, before + 1);
    assert_eq!(as_fixnum(eval(&mut interpreter, "(inc) (inc) (get)")), 2);

    let value = eval(
        &mut interpreter,
        "((lambda (n) (set! get (lambda () n)) (set! n 5) (get)) 0)",
    );
    assert_eq!(as_fixnum(value), 5, "the closure sees its creator's set!");
    let value = eval(
        &mut interpreter,
        "((lambda (n) (set! inc (lambda () (set! n 9))) (inc) n) 0)",
    );
    assert_eq!(as_fixnum(value), 9, "the creator sees the closure's set!");

    let before = interpreter.heap().census().boxes.live;
    eval(&mut interpreter, "((lambda (x) (lambda () x)) 1)");
    assert_eq!(interpreter.heap().census().boxes.live, before);
}

#[test]
fn a_closure_copies_a_capture_of_the_closure_that_makes_it() {
    let mut interpreter = Interpreter::new();
    let value = eval(
        &mut interpreter,
        "((((lambda (a) (lambda () (lambda () a))) 5)))",
    );
    assert_eq!(as_fixnum(value), 5);

    eval(&mut interpreter, "(define get #f)");
    let value = eval(
        &mut interpreter,
        "((lambda (n) ((lambda () (set! get (lambda () n)))) (set! n 3)) 0) (get)",
    );
    assert_eq!(
        as_fixnum(value),
        3,
        "a closure made inside another sees its creator's later set!"
    );
}

#[test]
fn set_of_an_uncaptured_local_assigns_its_slot() {
    let mut interpreter = Interpreter::new();
    let before = interpreter.heap().census().boxes.live;
    let value = eval(&mut interpreter, "((lambda (x) (set! x 2) x) 1)");
    assert_eq!(as_fixnum(value), 2);
    assert_eq!(interpreter.heap().census().boxes.live, before);
}

#[test]
fn variadic_calls_allocate_one_pair_per_extra_argument() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define (va a . rest) rest) (define (v) (va 1 2 3 4)) \
         (define (g a b) a) (define (fx) (g 1 2)) (define (make) (lambda () 1))",
    );
    let [v, fx, make] = ["v", "fx", "make"].map(|name| eval(&mut interpreter, name));

    let before = interpreter.heap().census();
    call_outcome(&mut interpreter, v, &[]).expect("v takes no arguments");
    let mut expected = before;
    expected.pairs.live += 3;
    expected.pairs.slots += 3;
    assert_eq!(interpreter.heap().census(), expected);

    let before = interpreter.heap().census();
    call_outcome(&mut interpreter, fx, &[]).expect("fx takes no arguments");
    assert_eq!(interpreter.heap().census(), before);

    let before = interpreter.heap().census();
    call_outcome(&mut interpreter, make, &[]).expect("make takes no arguments");
    let mut expected = before;
    expected.closures.live += 1;
    expected.closures.slots += 1;
    assert_eq!(interpreter.heap().census(), expected);
}

#[test]
fn a_million_deep_nested_lambda_compiles() {
    // Each level reads a global, which no open clause binds.
    let source = "(lambda () (g) ".repeat(MILLION) + "1" + &")".repeat(MILLION);
    let mut interpreter = Interpreter::new();
    as_closure(eval(&mut interpreter, &source));
}

#[test]
fn procedures_print_by_name() {
    let mut interpreter = Interpreter::new();
    eval(&mut interpreter, "(define (f) 1) (define g (lambda () 1))");
    let mut text = Vec::new();
    for source in ["f", "g", "(lambda () 1)"] {
        let procedure = eval(&mut interpreter, source);
        for mode in [PrintMode::Write, PrintMode::Display] {
            text.push(printed(interpreter.heap(), procedure, mode));
        }
    }
    insta::assert_snapshot!(text.join("\n"), @r"
    #<procedure f>
    #<procedure f>
    #<procedure g>
    #<procedure g>
    #<procedure>
    #<procedure>
    ");
}
