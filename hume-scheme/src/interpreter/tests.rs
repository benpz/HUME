use std::cell::RefCell;
use std::collections::HashMap;
use std::mem;
use std::ops::Range;
use std::rc::Rc;

use super::*;
use crate::ErrorKind;
use crate::code::{
    Arithmetic, Arity, BinaryOp, CharClass, InlineOp, Instr, NumericOp, Relation, TernaryOp,
    UnaryOp,
};
use crate::embedding::Native;
use crate::error::{Error, Location, Source};
use crate::heap::{Census, ClosureHandle, Collection, EnvironmentHandle};
use crate::lists;
use crate::printer::PrintMode;
use crate::reader::{Bracket, Construct, ReadErrorKind, Reader};
use crate::testing::{
    MILLION, Owned, SOURCE_NAME, TempFile, add1, as_fixnum, as_pair, assert_error,
    assert_foreign_native_panics, assert_raises_texts, assert_values, assert_values_of, at,
    call_outcome, compile_form, compile_source_in, computed_op, datum_text, detached, eval,
    eval_error, eval_in, eval_rooted, eval_written, fill_to_the_floor, halt_error, import_natives,
    irritant_texts, panic_message, printed, serve_loads, span_of, unit_of, written,
};

impl<E: Embedding> Interpreter<E> {
    /// How many natives the libraries of natives define.
    pub(crate) fn natives_defined(&self) -> usize {
        self.natives.len()
    }

    /// As [`Interpreter::collect`], a young collection.
    pub(crate) fn collect_young(&mut self) {
        self.vm
            .collect(&mut self.heap, &self.top, Collection::Young);
    }
}

impl<T> Fresh<'_, T> {
    /// The item, apart from the borrow that keeps its objects live.
    pub(crate) fn into_inner(self) -> T {
        self.item
    }
}

/// Runs one collection in `interpreter`, sweeping what nothing holds.
fn collect_once(interpreter: &mut Interpreter) {
    fill_to_the_floor(&mut interpreter.heap);
    eval_collecting(interpreter, "0");
}

/// Imports `pair`, a native that makes a fresh pair, and `churn`,
/// one that allocates the floor's bytes and drops them, so the next safe
/// point collects.
fn collecting_natives(interpreter: &mut Interpreter) {
    import_natives(
        interpreter,
        &mut (),
        &[
            Native::new("pair", Arity::Exactly(2), |_, heap, arguments| {
                Ok(Value::Pair(heap.alloc_pair(arguments[0], arguments[1])))
            }),
            Native::new("churn", Arity::Exactly(0), |_, heap, _| {
                fill_to_the_floor(heap);
                Ok(Value::Unspecified)
            }),
        ],
    );
}

/// Imports `zero?` and `sub1` as natives on a fixnum.
fn counting_natives(interpreter: &mut Interpreter) {
    import_natives(
        interpreter,
        &mut (),
        &[
            Native::new("zero?", Arity::Exactly(1), |_, _, arguments| {
                Ok(Value::Bool(as_fixnum(arguments[0]) == 0))
            }),
            Native::new("sub1", Arity::Exactly(1), |_, _, arguments| {
                Ok(Value::Fixnum(as_fixnum(arguments[0]) - 1))
            }),
        ],
    );
}

/// How many instructions closure frames dispatched, then how many times
/// their dispatch loop gave control back, while `interpreter` evaluated
/// `source`, whose value is written as `expected`.
fn dispatch(interpreter: &mut Interpreter, source: &str, expected: &str) -> (usize, usize) {
    let (dispatched, exits) = (
        interpreter.vm.stats.dispatched,
        interpreter.vm.stats.loop_exits,
    );
    assert_eq!(eval_written(interpreter, source), expected, "{source}");
    (
        interpreter.vm.stats.dispatched - dispatched,
        interpreter.vm.stats.loop_exits - exits,
    )
}

/// The value of `source`, which must run at least one collection.
fn eval_collecting(interpreter: &mut Interpreter, source: &str) -> Value {
    let before = interpreter.heap.stats.collections;
    let value = eval(interpreter, source);
    assert!(
        interpreter.heap.stats.collections > before,
        "{source} collects"
    );
    value
}

/// [`FIXED_ARITY_OPS`] without their operands.
fn fixed_arity_ops() -> impl Iterator<Item = (&'static str, InlineOp)> {
    FIXED_ARITY_OPS.into_iter().map(|(name, op, _)| (name, op))
}

/// How many frames `interpreter` started while it evaluated `source`,
/// whose value is written as `expected`.
fn frames_started(interpreter: &mut Interpreter, source: &str, expected: &str) -> usize {
    let started = interpreter.vm.stats.frames_started;
    assert_eq!(eval_written(interpreter, source), expected, "{source}");
    interpreter.vm.stats.frames_started - started
}

/// The instructions of every code `source`'s one datum compiles to in
/// `environment`.
fn instructions(
    interpreter: &mut Interpreter,
    environment: EnvironmentHandle,
    source: &str,
) -> Vec<Instr> {
    let form = compile_source_in(
        source,
        &mut interpreter.heap,
        &mut interpreter.top,
        environment,
    )
    .result
    .unwrap_or_else(|error| panic!("{source:?} does not compile: {error:?}"));
    unit_of(&interpreter.heap, form)
        .codes
        .iter()
        .flat_map(|code| code.instructions.iter().copied())
        .collect()
}

/// What `log` recorded since [`order_natives`] or the last call, which it
/// clears.
fn logged(interpreter: &mut Interpreter) -> Vec<Value> {
    let logged = eval(
        interpreter,
        "(let ((l (reverse logged))) (set! logged '()) l)",
    );
    lists::elements(interpreter.heap(), logged).expect("logged is a list")
}

/// The operands `a`, `b`, ... of a call of `op`, space-separated.
fn operands(op: InlineOp) -> String {
    ["a", "b", "c"][..operand_count(op)].join(" ")
}

/// Defines `f` and `g`, which return 1 and 2 whatever their arguments, and
/// `log`, which records its argument and returns it.
fn order_natives(interpreter: &mut Interpreter) {
    eval(
        interpreter,
        "(define logged '()) \
         (define (log x) (set! logged (cons x logged)) x) \
         (define (f . _) 1) \
         (define (g . _) 2)",
    );
}

/// The name of each symbol of `values`.
fn symbol_names<'a>(interpreter: &'a Interpreter, values: &[Value]) -> Vec<&'a str> {
    values
        .iter()
        .map(|&value| {
            let Value::Symbol(name) = value else {
                panic!("expected a symbol, got {value:?}");
            };
            interpreter.heap().symbol_name(name)
        })
        .collect()
}

/// The `write` text of the value of each of `sources`, evaluated in order
/// by one interpreter that has `add1`.
fn values_written(sources: &[&str]) -> Vec<String> {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    sources
        .iter()
        .map(|source| eval_written(&mut interpreter, source))
        .collect()
}

/// Each variadic builtin a two-operand call of which runs inline, with its
/// op.
fn variadic_ops() -> impl Iterator<Item = (&'static str, InlineOp)> {
    let numeric = NUMERIC_OPS.map(|(name, op)| (name, InlineOp::Binary(BinaryOp::Numeric(op))));
    let chars = CHAR_COMPARE_OPS
        .map(|(name, relation)| (name, InlineOp::Binary(BinaryOp::CompareChars(relation))));
    numeric.into_iter().chain(chars)
}

/// Each char comparison a two-operand call of which runs inline, with its
/// relation.
const CHAR_COMPARE_OPS: [(&str, Relation); 5] = [
    ("char=?", Relation::Equal),
    ("char<?", Relation::Less),
    ("char>?", Relation::Greater),
    ("char<=?", Relation::LessOrEqual),
    ("char>=?", Relation::GreaterOrEqual),
];

/// Each builtin that accepts its op's operand count alone, a call of which
/// with that count runs inline, with its op and the operands of a call that
/// raises nothing where [`FIXED_ARITY_OPERANDS`] is defined.
const FIXED_ARITY_OPS: [(&str, InlineOp, &str); 15] = [
    ("car", InlineOp::Unary(UnaryOp::Car), "p"),
    ("cdr", InlineOp::Unary(UnaryOp::Cdr), "p"),
    ("null?", InlineOp::Unary(UnaryOp::IsNull), "p"),
    ("pair?", InlineOp::Unary(UnaryOp::IsPair), "p"),
    ("not", InlineOp::Unary(UnaryOp::Not), "p"),
    ("vector-length", InlineOp::Unary(UnaryOp::VectorLength), "v"),
    ("string-length", InlineOp::Unary(UnaryOp::StringLength), "s"),
    (
        "char-alphabetic?",
        InlineOp::Unary(UnaryOp::CharIs(CharClass::Alphabetic)),
        "c",
    ),
    (
        "char-numeric?",
        InlineOp::Unary(UnaryOp::CharIs(CharClass::Numeric)),
        "c",
    ),
    (
        "char-whitespace?",
        InlineOp::Unary(UnaryOp::CharIs(CharClass::Whitespace)),
        "c",
    ),
    ("cons", InlineOp::Binary(BinaryOp::Cons), "p p"),
    ("eq?", InlineOp::Binary(BinaryOp::Eq), "p p"),
    ("vector-ref", InlineOp::Binary(BinaryOp::VectorRef), "v 1"),
    ("string-ref", InlineOp::Binary(BinaryOp::StringRef), "s 1"),
    (
        "vector-set!",
        InlineOp::Ternary(TernaryOp::VectorSet),
        "v 1 p",
    ),
];

/// The definitions the operands of [`FIXED_ARITY_OPS`] name.
const FIXED_ARITY_OPERANDS: &str =
    "(define p (cons 1 2)) (define v (vector 1 2)) (define s (string #\\a #\\b)) (define c #\\a)";

/// How many operands `op` takes.
fn operand_count(op: InlineOp) -> usize {
    match op {
        InlineOp::Unary(_) => 1,
        InlineOp::Binary(_) => 2,
        InlineOp::Ternary(_) => 3,
    }
}

/// Each numeric builtin a two-operand call of which runs inline, with its
/// op.
const NUMERIC_OPS: [(&str, NumericOp); 8] = [
    ("+", NumericOp::Arithmetic(Arithmetic::Add)),
    ("-", NumericOp::Arithmetic(Arithmetic::Subtract)),
    ("*", NumericOp::Arithmetic(Arithmetic::Multiply)),
    ("=", NumericOp::Compare(Relation::Equal)),
    ("<", NumericOp::Compare(Relation::Less)),
    (">", NumericOp::Compare(Relation::Greater)),
    ("<=", NumericOp::Compare(Relation::LessOrEqual)),
    (">=", NumericOp::Compare(Relation::GreaterOrEqual)),
];

/// Programs that allocate in every way the VM can, while their frames are
/// active.
const ALLOCATING_PROGRAMS: &[&str] = &[
    "(define (fib n) (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2))))) (fib 12)",
    "(let loop ((i 0) (acc '())) \
       (if (= i 50) (map (lambda (f) (f)) acc) (loop (+ i 1) (cons (lambda () i) acc))))",
    "(let ((n 0)) (do ((i 0 (+ i 1))) ((= i 50) n) (set! n (+ n (vector-ref (vector i) 0)))))",
    "(define (rest . xs) xs) (list (rest) (apply rest 1 2 '(3 4)))",
    "(define (p a (b (list a)) #:c (c (list b)) . r) (list a b c r)) \
     (define (k #:d d #:c (c (list d)) a (b (list a)) . r) (list a b c d r)) \
     (list (p 1) (p 1 (list 2) #:c (list 3) 4 5) (k #:d 2 1) (k #:c 3 #:d (list 4) 1 2 6 7))",
    "(map (lambda (x y) (cons x y)) '(1 2 3) '(4 5 6))",
    "(vector-map (lambda (x) (list x x)) #(1 2 3))",
    "(string-map char-upcase \"abc\")",
    "(string-map (lambda (c) (car (list (char-upcase c)))) \"abcdefghijklmnop\")",
    "(call/cc (lambda (k) \
       (dynamic-wind (lambda () (list 1)) (lambda () (k (list 1 2))) (lambda () (list 3)))))",
    "(guard (e (#t (list 'caught e))) (raise (vector 1 2)))",
    "(define p (make-parameter (list 1))) (parameterize ((p (list 2))) (cons (p) (p)))",
    "(call-with-values (lambda () (values (list 1) (list 2))) append)",
    "(define-values (a b . c) (values (list 1) 2 3 4)) (list a b c)",
    "(define pr (delay (list 1 2))) (cons (force pr) (force pr))",
    "(define-record-type point (make-point x y) point? (x point-x) (y point-y)) \
     (point-x (make-point (list 1) 2))",
    "(eval '(let ((x (list 1 2))) (cons 0 x)) (interaction-environment))",
    "(let ((port (open-output-string))) (write (list 1 \"a\") port) (get-output-string port))",
    "(let loop ((i 0) (s \"\")) \
       (if (= i 20) s (loop (+ i 1) (string-append s (number->string i)))))",
    "(let ((v (make-vector 20 '()))) \
       (do ((i 0 (+ i 1))) ((= i 20) (vector->list v)) \
         (vector-set! v i (list i (make-string 2 #\\a)))))",
    "(let outer ((i 0) (acc '())) \
       (if (= i 5) acc \
           (let inner ((j 0) (acc acc)) \
             (if (= j 5) (outer (+ i 1) acc) (inner (+ j 1) (cons (list i j) acc))))))",
    "(let () \
       (define (a n) (if (= n 0) (list 'end) (b (- n 1)))) \
       (define (b n) (cons (list n) (a n))) \
       (b 5))",
    "(import (srfi 128)) \
     (let ((c (make-comparator (lambda (x) (pair? x)) (lambda (a b) (list a b)) #f #f))) \
       (list ((comparator-type-test-predicate c) (list 1)) \
             ((comparator-equality-predicate c) (list 2) (list 3)) \
             (comparator-ordered? c)))",
];

/// The value of the program `source`. Panics with the error when it fails.
fn run(interpreter: &mut Interpreter, source: &str) -> Value {
    *interpreter
        .run_program(&mut (), SOURCE_NAME, source)
        .unwrap_or_else(|error| panic!("{source:?} does not run: {error:?}"))
        .get()
}

/// Asserts that the program `source` raises `message` about the values whose
/// `write` texts the data of `irritants` have.
fn assert_program_raises(
    interpreter: &mut Interpreter,
    source: &str,
    message: &str,
    irritants: &[&str],
) {
    let error = program_error(interpreter, source);
    assert_error(interpreter, &error, source, message, irritants);
}

/// Asserts that each program of `cases` has the `write` text of its value.
pub(super) fn assert_programs(interpreter: &mut Interpreter, cases: &[(&str, &str)]) {
    assert_values_of(interpreter, cases, run);
}

/// The backtrace entry at `range` of the source named `source`.
fn located(source: &str, range: Range<usize>) -> Location {
    Location::new(Source::new(source, ""), Some(range))
}

/// The error the program `source` raises.
fn program_error(interpreter: &mut Interpreter, source: &str) -> Error {
    halt_error(
        detached(interpreter.run_program(&mut (), SOURCE_NAME, source)),
        source,
    )
}

mod arities;
mod boxes;
mod closures;
mod collection;
mod compat_matrix;
mod continuations;
mod coverage;
mod environments;
mod exceptions;
mod exit;
mod extended_formals;
mod frames;
mod host;
mod inclusion;
mod inlining;
mod interrupt;
mod libraries;
mod locations;
mod macros;
mod made_environments;
mod maps;
mod native_data;
mod native_errors;
mod native_parameters;
mod natives;
mod opaque;
mod operations;
mod parameters;
mod ports;
mod programs;
mod promises;
mod protocols;
mod provided_libraries;
mod ranges;
mod srfi_1;
mod srfi_132;
mod srfi_152;
mod syntax;
mod values;

/// An interpreter whose native `fill` makes the next safe point collect.
fn filling_interpreter() -> Interpreter {
    let mut interpreter = Interpreter::new();
    import_natives(
        &mut interpreter,
        &mut (),
        &[Native::new("fill", Arity::Exactly(0), |_, heap, _| {
            fill_to_the_floor(heap);
            Ok(Value::Unspecified)
        })],
    );
    interpreter
}

/// The most frames active at once while a fresh interpreter evaluates
/// `source`, with the value of its last form.
fn frame_peak(source: &str) -> (usize, String) {
    let mut interpreter = Interpreter::new();
    let value = eval_written(&mut interpreter, source);
    (interpreter.vm.stats.frame_peak, value)
}

/// The error evaluating `source` raises, after asserting it is `message`
/// about one irritant whose `write` text is `form`.
fn error_about_form(
    interpreter: &mut Interpreter,
    source: &str,
    message: &str,
    form: &str,
) -> Error {
    let error = eval_error(interpreter, source);
    assert_eq!(error.message(), message, "{source}");
    let [irritant] = *error.irritants() else {
        panic!("{source}: irritants {:?}", error.irritants());
    };
    assert_eq!(written(interpreter, irritant), form, "{source}");
    error
}

#[test]
fn self_evaluating_and_quoted_data_evaluate_to_themselves() {
    let cases = [
        ("145932", "145932"),
        ("\"abc\"", "\"abc\""),
        ("#u8(64 65)", "#u8(64 65)"),
        ("#(a b c)", "#(a b c)"),
        ("#\\a", "#\\a"),
        ("#t", "#t"),
        ("(quote a)", "a"),
        ("'#(a b c)", "#(a b c)"),
        ("'()", "()"),
        ("''a", "(quote a)"),
    ];
    let mut interpreter = Interpreter::new();
    for (source, expected) in cases {
        assert_eq!(
            eval_written(&mut interpreter, source),
            datum_text(expected),
            "{source}"
        );
    }
}

#[test]
fn bracketed_lists_evaluate_and_read_as_parenthesized_ones() {
    let mut interpreter = Interpreter::new();
    assert_eq!(
        eval_written(&mut interpreter, "(let ([x 1] [y 2]) (+ x y))"),
        "3"
    );
    assert_eq!(
        eval_written(
            &mut interpreter,
            "(read (open-input-string \"[a [b] . c]\"))"
        ),
        "(a (b) . c)"
    );
}

#[test]
fn if_takes_both_arms() {
    let mut interpreter = Interpreter::new();
    for (source, expected) in [
        ("(if #t 'yes 'no)", "yes"),
        ("(if #f 'yes 'no)", "no"),
        ("(if '() 'yes 'no)", "yes"),
        ("(if 0 'yes 'no)", "yes"),
        ("(if #t (begin 1 2) 3)", "2"),
    ] {
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
    }
    assert!(matches!(
        eval(&mut interpreter, "(if #f 'yes)"),
        Value::Unspecified
    ));
}

#[test]
fn define_binds_and_set_assigns() {
    let mut interpreter = Interpreter::new();
    assert!(matches!(
        eval(&mut interpreter, "(define x 2)"),
        Value::Unspecified
    ));
    assert_eq!(as_fixnum(eval(&mut interpreter, "x")), 2);
    assert!(matches!(
        eval(&mut interpreter, "(set! x 4)"),
        Value::Unspecified
    ));
    assert_eq!(as_fixnum(eval(&mut interpreter, "x")), 4);
    eval(&mut interpreter, "(define x 8)");
    assert_eq!(as_fixnum(eval(&mut interpreter, "x")), 8);
    assert_eq!(
        as_fixnum(eval(&mut interpreter, "(define y 1) (set! y 3) y")),
        3
    );
}

#[test]
fn a_top_level_begin_splices_its_definitions() {
    let mut interpreter = Interpreter::new();
    assert_eq!(
        as_fixnum(eval(
            &mut interpreter,
            "(begin (define a 1) (begin (define b a)) b)"
        )),
        1
    );
    assert!(matches!(
        eval(&mut interpreter, "(begin)"),
        Value::Unspecified
    ));
    assert!(matches!(eval(&mut interpreter, ""), Value::Unspecified));
}

#[test]
fn unbound_reference_and_set_are_errors() {
    let mut interpreter = Interpreter::new();
    for (source, span) in [("(if #t h 1)", 0..11), ("(set! h 1)", 0..10)] {
        let error = eval_error(&mut interpreter, source);
        assert_eq!(error.message(), "unbound variable", "{source}");
        let [Value::Symbol(name)] = *error.irritants() else {
            panic!("{source}: irritants {:?}", error.irritants());
        };
        assert_eq!(interpreter.heap().symbol_name(name), "h");
        assert_eq!(error.backtrace(), [at(Some(span))], "{source}");
    }
    eval(&mut interpreter, "(define h 7)");
    assert_eq!(as_fixnum(eval(&mut interpreter, "h")), 7);
}

#[test]
fn evaluation_stops_at_the_failing_form_and_keeps_earlier_effects() {
    let mut interpreter = Interpreter::new();
    let error = eval_error(&mut interpreter, "(define x 1) (car");
    assert_eq!(
        error.message(),
        ReadErrorKind::Unterminated(Construct::List).to_string()
    );
    assert!(error.irritants().is_empty());
    assert_eq!(error.backtrace(), [at(Some(13..13))]);
    assert_eq!(as_fixnum(eval(&mut interpreter, "x")), 1);

    let mut interpreter = Interpreter::new();
    let error = error_about_form(
        &mut interpreter,
        "(define x 1) (if)",
        "malformed if",
        "(if)",
    );
    assert_eq!(error.backtrace(), [at(Some(13..17))]);
    assert_eq!(as_fixnum(eval(&mut interpreter, "x")), 1);
}

#[test]
fn malformed_forms_and_bad_calls_are_errors_not_panics() {
    let mut interpreter = Interpreter::new();
    let error = eval_error(&mut interpreter, "(1 2)");
    assert_eq!(error.message(), "not a procedure");
    assert!(matches!(error.irritants(), [Value::Fixnum(1)]));
    assert_eq!(error.backtrace(), [at(Some(0..5))]);

    let error = eval_error(&mut interpreter, "()");
    assert_eq!(error.message(), "malformed application");
    assert!(matches!(error.irritants(), [Value::EmptyList]));

    for (source, message, form) in [
        ("(if)", "malformed if", "(if)"),
        ("(if 1 2 3 4)", "malformed if", "(if 1 2 3 4)"),
        ("(quote)", "malformed quote", "(quote)"),
        ("(quote a b)", "malformed quote", "(quote a b)"),
        ("(set! 1 2)", "malformed set!", "(set! 1 2)"),
        ("(set! x)", "malformed set!", "(set! x)"),
        ("(define)", "malformed define", "(define)"),
        ("(define x 1 2)", "malformed define", "(define x 1 2)"),
        ("(f (begin))", "malformed begin", "(begin)"),
        ("(f . x)", "malformed application", "(f . x)"),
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
}
