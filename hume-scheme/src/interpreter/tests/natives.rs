use super::*;
use crate::library::LibraryNamePart;
use crate::testing::{assert_raises, serve_libraries};

/// An embedding whose natives append to a log the embedder lends each run.
struct Logging;

impl Embedding for Logging {
    type Context<'c> = Log<'c>;
}

struct Log<'c> {
    entries: &'c mut Vec<i64>,
}

/// `(record n)`: appends `n` to the run's log and returns it.
fn record(log: &mut Log<'_>, _: &mut Heap, arguments: &[Value]) -> Result<Value, Error> {
    log.entries.push(as_fixnum(arguments[0]));
    Ok(arguments[0])
}

/// `(seven)`: 7.
fn seven(_: &mut (), _: &mut Heap, _: &[Value]) -> Result<Value, Error> {
    Ok(Value::Fixnum(7))
}

fn name(parts: &[&str]) -> Vec<LibraryNamePart> {
    parts
        .iter()
        .map(|part| LibraryNamePart::Identifier((*part).into()))
        .collect()
}

fn logging_interpreter() -> Interpreter<Logging> {
    let mut interpreter = Interpreter::<Logging>::default();
    interpreter.define_library(
        &name(&["test", "log"]),
        &[Native::<Logging>::new("record", Arity::Exactly(1), record)],
    );
    interpreter
}

/// An interpreter whose library `(test seven)` exports `seven`.
fn seven_interpreter() -> Interpreter {
    let mut interpreter = Interpreter::new();
    interpreter.define_library(
        &name(&["test", "seven"]),
        &[Native::<()>::new("seven", Arity::Exactly(0), seven)],
    );
    interpreter
}

/// The value of evaluating `source` in `interpreter` with the log
/// `entries`.
fn eval_logging(
    interpreter: &mut Interpreter<Logging>,
    entries: &mut Vec<i64>,
    source: &str,
) -> i64 {
    let mut log = Log { entries };
    let value = *interpreter
        .eval(&mut log, SOURCE_NAME, source)
        .unwrap_or_else(|halt| panic!("{source:?} does not evaluate: {halt:?}"))
        .get();
    as_fixnum(value)
}

#[test]
fn a_native_writes_through_the_context_of_its_run_on_every_call_path() {
    let mut interpreter = logging_interpreter();
    let mut entries = Vec::new();
    let source = "(import (scheme base) (test log)) \
                  (define (tail x) (record x)) \
                  (record 1) \
                  (tail 2) \
                  (map record '(3 4)) \
                  (apply record '(5)) \
                  (call-with-values (lambda () 6) record)";
    assert_eq!(eval_logging(&mut interpreter, &mut entries, source), 6);
    assert_eq!(entries, [1, 2, 3, 4, 5, 6]);

    let mut later = Vec::new();
    assert_eq!(eval_logging(&mut interpreter, &mut later, "(record 8)"), 8);
    assert_eq!((entries.len(), later), (6, vec![8]));
}

#[test]
fn a_program_and_a_library_import_a_library_of_natives() {
    let mut interpreter = seven_interpreter();
    let program = "(import (scheme base) (test seven)) (+ (seven) 1)";
    let value = detached(interpreter.run_program(&mut (), SOURCE_NAME, program));
    assert_eq!(as_fixnum(value.expect("the program runs")), 8);

    serve_libraries(
        &mut interpreter,
        &[(
            "(test twice)",
            "(define-library (test twice) \
               (import (scheme base) (test seven)) \
               (export twice) \
               (begin (define (twice) (* 2 (seven)))))",
        )],
    );
    assert_eq!(
        as_fixnum(eval(&mut interpreter, "(import (test twice)) (twice)")),
        14
    );
}

#[test]
fn a_library_of_natives_binds_its_names_through_imports_alone() {
    let mut interpreter = seven_interpreter();
    assert_raises(&mut interpreter, "(seven)", "unbound variable", &["seven"]);
    assert_eq!(
        as_fixnum(eval(
            &mut interpreter,
            "(import (prefix (test seven) s:)) (s:seven)"
        )),
        7
    );
}

#[test]
fn a_library_of_natives_needs_no_resolver_and_meets_its_library_requirement() {
    let mut interpreter = seven_interpreter();
    let asked = serve_libraries(&mut interpreter, &[]);
    let source = "(cond-expand ((library (test seven)) 'seven) (else 'none))";
    assert_eq!(eval_written(&mut interpreter, source), "seven");
    assert_eq!(
        as_fixnum(eval(&mut interpreter, "(import (test seven)) (seven)")),
        7
    );
    assert!(asked.borrow().is_empty(), "{:?}", asked.borrow());
}

#[test]
fn a_native_called_with_a_count_its_arity_refuses_raises_the_wrong_number_error() {
    let mut interpreter = seven_interpreter();
    eval(&mut interpreter, "(import (test seven))");
    for source in ["(seven 1)", "(apply seven '(1 2))", "(map seven '(1))"] {
        let error = eval_error(&mut interpreter, source);
        assert_eq!(error.message(), "wrong number of arguments", "{source}");
        assert_eq!(
            irritant_texts(&interpreter, &error)[0],
            "#<procedure seven>",
            "{source}"
        );
    }
}

#[test]
fn a_library_of_natives_under_a_reserved_taken_or_empty_name_panics() {
    let message = panic_message(|| {
        seven_interpreter().define_library(&[], &[]);
    });
    assert_eq!(message, "a library of natives has an empty name");
    for parts in [["scheme", "editor"], ["srfi", "editor"]] {
        let message = panic_message(|| {
            seven_interpreter().define_library(&name(&parts), &[]);
        });
        assert_eq!(
            message, "a library of natives is named under scheme or srfi",
            "{parts:?}"
        );
    }
    let message = panic_message(|| {
        seven_interpreter().define_library(&name(&["test", "seven"]), &[]);
    });
    assert_eq!(
        message,
        "a library of natives is named as a library already defined"
    );
    let message = panic_message(|| {
        Interpreter::new().define_library(
            &name(&["test", "twice"]),
            &[
                Native::<()>::new("seven", Arity::Exactly(0), seven),
                Native::<()>::new("seven", Arity::Exactly(0), seven),
            ],
        );
    });
    assert_eq!(message, "a library of natives exports seven twice");
}

#[test]
fn accepts_tells_the_counts_of_plain_arguments_a_closure_or_a_native_takes() {
    let mut interpreter = seven_interpreter();
    let cases: [(&str, &[(usize, bool)]); 7] = [
        ("(lambda (x) x)", &[(0, false), (1, true), (2, false)]),
        ("(lambda (x . rest) x)", &[(0, false), (1, true), (5, true)]),
        (
            "(case-lambda ((x) x) ((x y z) x))",
            &[(1, true), (2, false), (3, true)],
        ),
        ("(import (test seven)) seven", &[(0, true), (1, false)]),
        (
            "(lambda (a (b 2)) a)",
            &[(0, false), (1, true), (2, true), (3, false)],
        ),
        (
            "(lambda (a #:key (k 1) . rest) a)",
            &[(0, false), (1, true), (4, true)],
        ),
        ("(lambda (a #:key k) a)", &[(1, false), (3, false)]),
    ];
    for (source, counts) in cases {
        let procedure = eval(&mut interpreter, source);
        for &(count, taken) in counts {
            assert_eq!(
                interpreter.heap().accepts(procedure, count),
                Some(taken),
                "{source} with {count}"
            );
        }
    }
    for source in ["1", "'(lambda (x) x)"] {
        let value = eval(&mut interpreter, source);
        assert_eq!(interpreter.heap().accepts(value, 1), None, "{source}");
    }
}

/// Whether a call of `procedure` with `count` arguments of `#f` raises
/// the error of a count it takes no call of.
fn refuses(interpreter: &mut Interpreter, procedure: &str, count: usize) -> bool {
    let call = format!("(apply {procedure} (list{}))", " #f".repeat(count));
    let outcome = detached(interpreter.eval(&mut (), SOURCE_NAME, &call));
    matches!(
        outcome,
        Err(Halt::Error(error)) if matches!(
            error.message(),
            "wrong number of arguments" | "no matching case-lambda clause"
        )
    )
}

#[test]
fn accepts_answers_for_every_procedure_as_its_call_does() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(import (srfi 128)) \
         (define-record-type point (make-point x y) point? (x point-x set-point-x!) (y point-y)) \
         (define p (make-parameter 1)) \
         (define equal-to (comparator-equality-predicate (make-default-comparator))) \
         (define ordered (comparator-ordering-predicate (make-default-comparator))) \
         (define hashed (comparator-hash-function (make-default-comparator)))",
    );
    for procedure in [
        "car",
        "map",
        "member",
        "apply",
        "values",
        "make-parameter",
        "exact-integer-sqrt",
        "write-char",
        "read-char",
        "write-string",
        "display",
        "interaction-environment",
        "scheme-report-environment",
        "make-point",
        "point?",
        "point-x",
        "set-point-x!",
        "p",
        "equal-to",
        "ordered",
        "hashed",
        "(lambda (x) x)",
        "(case-lambda ((x) x) ((x y z) x))",
        "(lambda (a (b 2)) a)",
    ] {
        let value = eval(&mut interpreter, procedure);
        for count in 0..=5 {
            let refused = refuses(&mut interpreter, procedure, count);
            assert_eq!(
                interpreter.heap().accepts(value, count),
                Some(!refused),
                "{procedure} with {count}"
            );
        }
    }
    let escape = eval(&mut interpreter, "(call/cc (lambda (k) k))");
    for count in 0..=3 {
        assert_eq!(
            interpreter.heap().accepts(escape, count),
            Some(true),
            "{count}"
        );
    }
}

/// An interpreter that imports SRFI 1, 132 and 152 and the natives `zero`
/// (a thunk of 0), `ident`, `less`, `plus` and `fail`, which raises
/// `failed` with its arguments.
fn callback_interpreter() -> Interpreter {
    let mut interpreter = Interpreter::new();
    import_natives(
        &mut interpreter,
        &mut (),
        &[
            Native::new("zero", Arity::Exactly(0), |_, _, _| Ok(Value::Fixnum(0))),
            Native::new("ident", Arity::Exactly(1), |_, _, arguments| {
                Ok(arguments[0])
            }),
            Native::new("less", Arity::Exactly(2), |_, _, arguments| {
                Ok(Value::Bool(
                    as_fixnum(arguments[0]) < as_fixnum(arguments[1]),
                ))
            }),
            Native::new("plus", Arity::Exactly(2), |_, _, arguments| {
                Ok(Value::Fixnum(
                    as_fixnum(arguments[0]) + as_fixnum(arguments[1]),
                ))
            }),
            Native::new("fail", Arity::AtLeast(0), |_, _, arguments| {
                Err(Error::new("failed", arguments))
            }),
        ],
    );
    eval(&mut interpreter, "(import (srfi 1) (srfi 132) (srfi 152))");
    interpreter
}

#[test]
fn a_native_an_operation_calls_back_runs_without_a_frame() {
    let mut interpreter = callback_interpreter();
    for (native, builtin, expected) in [
        (
            "(list-sort less '(3 1 2))",
            "(list-sort < '(3 1 2))",
            "(1 2 3)",
        ),
        ("(fold plus 0 '(1 2 3))", "(fold + 0 '(1 2 3))", "6"),
    ] {
        let without_vm = frames_started(&mut interpreter, builtin, expected);
        assert_eq!(
            frames_started(&mut interpreter, native, expected),
            without_vm,
            "{native}"
        );
    }
}

#[test]
fn a_native_runs_where_any_round_calls_it() {
    let mut interpreter = callback_interpreter();
    eval(
        &mut interpreter,
        "(define (consume) (call-with-values (lambda () (values 1 2)) less))",
    );
    let cases = [
        ("(dynamic-wind zero (lambda () 'body) zero)", "body", 2),
        (
            "(call/cc (lambda (k) (dynamic-wind zero (lambda () (k 'out)) zero)))",
            "out",
            2,
        ),
        (
            "(with-exception-handler ident (lambda () (raise-continuable 5)))",
            "5",
            1,
        ),
        (
            "(with-exception-handler ident \
               (lambda () (guard (e (#f 'no)) (raise-continuable 9))))",
            "9",
            1,
        ),
        ("((make-parameter 4 ident))", "4", 1),
        ("(procedure? (call/cc ident))", "#t", 1),
        ("(consume)", "#t", 1),
        ("(apply plus '(1 2))", "3", 1),
        ("(map ident '(1 2))", "(1 2)", 2),
        ("(fold plus 0 '(1 2 3))", "6", 3),
        ("(list-sort less '(2 1))", "(1 2)", 1),
        ("(string-index \"ab\" ident)", "0", 1),
    ];
    for (source, expected, calls) in cases {
        let library = interpreter.vm.stats.library_calls;
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
        assert_eq!(
            interpreter.vm.stats.library_calls - library,
            calls,
            "{source}"
        );
    }
    for source in [
        "(dynamic-wind fail (lambda () 1) zero)",
        "(dynamic-wind zero (lambda () 1) fail)",
        "(with-exception-handler fail (lambda () (raise-continuable 1)))",
        "((make-parameter 1 fail))",
        "(call-with-values (lambda () 1) fail)",
        "(map fail '(1))",
        "(fold fail 0 '(1))",
        "(list-sort fail '(2 1))",
        "(string-index \"ab\" fail)",
    ] {
        assert_eq!(
            eval_error(&mut interpreter, source).message(),
            "failed",
            "{source}"
        );
    }
}

#[test]
fn accepts_answers_for_extended_formals_as_binding_keyword_free_arguments_does() {
    let mut interpreter = Interpreter::new();
    for formals in [
        "(a (b 2))",
        "((a 1))",
        "(a #:k (k 1))",
        "(a #:k (k 1) . rest)",
        "(a #:k k)",
        "(#:k (k 1) a)",
        "(a (b 2) #:k (k 1) . rest)",
    ] {
        let procedure = format!("(lambda {formals} 'bound)");
        let value = eval(&mut interpreter, &procedure);
        for count in 0..=4 {
            let call = format!("({procedure}{})", " #f".repeat(count));
            let bound = detached(interpreter.eval(&mut (), SOURCE_NAME, &call)).is_ok();
            assert_eq!(
                interpreter.heap().accepts(value, count),
                Some(bound),
                "{formals} with {count}"
            );
        }
    }
}

#[test]
fn a_native_is_callable_from_scheme_and_from_call() {
    let mut interpreter = Interpreter::new();
    let add1 = add1(&mut interpreter);
    assert_eq!(as_fixnum(eval(&mut interpreter, "(add1 41)")), 42);
    let value =
        call_outcome(&mut interpreter, add1, &[Value::Fixnum(41)]).expect("add1 accepts a fixnum");
    assert_eq!(as_fixnum(value), 42);

    let source = "(define x 1) (add1 'a)";
    let error = error_about_form(&mut interpreter, source, "not a fixnum", "a");
    assert_eq!(error.backtrace(), [at(Some(span_of(source, "(add1 'a)")))]);
}

#[test]
fn a_call_with_a_holder_of_another_interpreter_panics_and_leaves_the_vm_usable() {
    let mut other = Interpreter::new();
    let (_, foreign) = eval_rooted(&mut other, "(lambda (x) x)");
    let mut interpreter = Interpreter::new();
    let (_, own) = eval_rooted(&mut interpreter, "(lambda (x) x)");
    let argument = interpreter.root(Value::Fixnum(1));
    for (procedure, argument) in [(&foreign, &argument), (&own, &foreign)] {
        let message = panic_message(|| {
            let _ = interpreter.call(&mut (), procedure, &[argument]);
        });
        assert_eq!(
            message,
            "root read on another heap than the one that made it"
        );
        assert!(interpreter.vm.is_idle());
        assert_values(&mut interpreter, &[("(+ 1 2)", "3")]);
    }
}

#[test]
fn a_native_that_returns_a_symbol_of_another_interpreter_panics() {
    let foreign = eval(&mut Interpreter::new(), "'s");
    assert_foreign_native_panics(
        foreign,
        "symbol given to a heap whose symbol table did not intern it",
    );
}

#[test]
fn a_native_that_returns_a_keyword_object_of_another_interpreter_panics() {
    let foreign = eval(&mut Interpreter::new(), "#:s");
    assert_foreign_native_panics(
        foreign,
        "symbol given to a heap whose symbol table did not intern it",
    );
}

#[test]
fn a_native_that_returns_an_object_of_another_interpreter_panics() {
    let mut other = Interpreter::new();
    let (foreign, _kept) = eval_rooted(&mut other, "(list 1)");
    assert_foreign_native_panics(foreign, "access through a handle from another heap");
}

#[test]
fn a_native_that_returns_a_comparator_of_another_interpreter_panics() {
    let mut other = Interpreter::new();
    let (foreign, _kept) = eval_rooted(
        &mut other,
        "(import (srfi 128)) (make-comparator string? string=? #f #f)",
    );
    assert_foreign_native_panics(foreign, "access through a handle from another heap");
}

#[test]
fn operator_then_operands_left_to_right() {
    let mut interpreter = Interpreter::new();
    order_natives(&mut interpreter);
    eval(&mut interpreter, "((begin (log 'op) f) (log 'a) (log 'b))");
    let recorded = logged(&mut interpreter);
    let names = symbol_names(&interpreter, &recorded);
    assert_eq!(names, ["op", "a", "b"]);

    let value = eval(&mut interpreter, "(f (set! f g))");
    assert_eq!(as_fixnum(value), 1, "the operator was evaluated first");
    assert_eq!(as_fixnum(eval(&mut interpreter, "(f)")), 2);
}

#[test]
fn a_wrong_argument_count_to_a_native_is_an_error() {
    let mut interpreter = Interpreter::new();
    let add1 = add1(&mut interpreter);
    let error = eval_error(&mut interpreter, "(add1)");
    assert_eq!(error.message(), "wrong number of arguments");
    let [Value::Native(procedure), Value::Fixnum(0)] = *error.irritants() else {
        panic!("irritants {:?}", error.irritants());
    };
    let Value::Native(expected) = add1 else {
        panic!("add1 is {add1:?}");
    };
    assert_eq!(procedure, expected);
    assert_eq!(error.backtrace(), [at(Some(0..6))]);
}

#[test]
fn a_native_with_a_bounded_arity_rejects_counts_outside_it() {
    let mut interpreter = Interpreter::new();
    import_natives(
        &mut interpreter,
        &mut (),
        &[Native::new(
            "count",
            Arity::Between { min: 2, max: 3 },
            |_, _, arguments| {
                Ok(Value::Fixnum(
                    arguments.len().try_into().expect("a small count"),
                ))
            },
        )],
    );
    assert_eq!(as_fixnum(eval(&mut interpreter, "(count 1 2)")), 2);
    assert_eq!(as_fixnum(eval(&mut interpreter, "(count 1 2 3)")), 3);
    let Value::Native(count) = eval(&mut interpreter, "count") else {
        panic!("count is a native");
    };
    for (source, argc) in [("(count 1)", 1), ("(count 1 2 3 4)", 4)] {
        let error = eval_error(&mut interpreter, source);
        assert_eq!(error.message(), "wrong number of arguments", "{source}");
        let [Value::Native(procedure), Value::Fixnum(reported)] = *error.irritants() else {
            panic!("{source}: irritants {:?}", error.irritants());
        };
        assert_eq!(procedure, count, "{source}");
        assert_eq!(reported, argc, "{source}");
    }
}

#[test]
fn a_native_call_allocates_nothing() {
    let mut interpreter = Interpreter::new();
    let add1 = add1(&mut interpreter);
    let before = interpreter.heap().census();
    call_outcome(&mut interpreter, add1, &[Value::Fixnum(1)]).expect("add1 accepts a fixnum");
    assert_eq!(interpreter.heap().census(), before);
}

#[test]
fn a_native_prints_as_a_named_procedure() {
    let mut interpreter = Interpreter::new();
    let add1 = add1(&mut interpreter);
    let mut text = Vec::new();
    for mode in [PrintMode::Write, PrintMode::Display] {
        text.push(printed(interpreter.heap(), add1, mode));
    }
    insta::assert_snapshot!(text.join("\n"), @r"
    #<procedure add1>
    #<procedure add1>
    ");
}

#[test]
fn a_native_called_with_the_wrong_count_names_itself() {
    for (definitions, call, procedure, count) in [
        ("(define (f v) (vector-ref v))", "(f 1)", "vector-ref", 1),
        ("", "(vector->list (vector 1 2 3) 0 1 2)", "vector->list", 4),
        ("", "(newline 1 2)", "newline", 2),
        ("", "(error)", "error", 0),
        ("", "(floor/ 1)", "floor/", 1),
        ("", "(exact-integer-sqrt)", "exact-integer-sqrt", 0),
        ("", "(max)", "max", 0),
        ("", "(apply - '())", "-", 0),
        (
            "(define-record-type point (make-point x) point? (x point-x))",
            "(point-x)",
            "point-x",
            0,
        ),
    ] {
        let mut interpreter = Interpreter::new();
        eval(&mut interpreter, definitions);
        let Value::Native(native) = eval(&mut interpreter, procedure) else {
            panic!("{procedure} is a native");
        };
        let error = eval_error(&mut interpreter, call);
        assert_eq!(error.message(), "wrong number of arguments", "{call}");
        let [Value::Native(reported), Value::Fixnum(reported_count)] = *error.irritants() else {
            panic!("{call}: irritants {:?}", error.irritants());
        };
        assert_eq!((reported, reported_count), (native, count), "{call}");
    }
}

#[test]
fn a_compiled_direct_call_with_the_wrong_count_raises_at_the_call() {
    let mut interpreter = Interpreter::new();
    eval(&mut interpreter, "(define (f v) (vector-ref v))");
    let before = interpreter.vm.stats.direct_calls;
    let error = eval_error(&mut interpreter, "(f 1)");
    assert_eq!(error.message(), "wrong number of arguments");
    assert_eq!(interpreter.vm.stats.direct_calls, before + 1);
}
