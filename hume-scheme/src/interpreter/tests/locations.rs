use super::*;
use crate::error::Position;
use crate::testing::assert_raises;
use crate::testing::{serve_libraries, serve_loads};

/// The source name and the position of the innermost backtrace entry of
/// the error evaluating `source` stops with.
fn innermost(
    interpreter: &mut Interpreter,
    source: &str,
) -> (String, Option<(usize, usize, String)>) {
    let error = eval_error(interpreter, source);
    let location = &error.backtrace()[0];
    let position = location.position().map(
        |Position {
             line,
             column,
             line_text,
         }| (line, column, line_text.to_owned()),
    );
    (location.source_name().to_owned(), position)
}

#[test]
fn an_error_in_evaluated_text_is_at_its_line_and_column() {
    let mut interpreter = Interpreter::new();
    let source = "(define x 1)\n  (car x)";
    assert_eq!(
        innermost(&mut interpreter, source),
        (SOURCE_NAME.to_owned(), Some((2, 3, "  (car x)".to_owned())))
    );
}

#[test]
fn a_lone_return_ends_a_line() {
    let mut interpreter = Interpreter::new();
    let source = "(define x 1)\r(car x)\r(define y 2)";
    assert_eq!(
        innermost(&mut interpreter, source),
        (SOURCE_NAME.to_owned(), Some((2, 1, "(car x)".to_owned())))
    );
}

#[test]
fn a_column_counts_characters_not_bytes() {
    let mut interpreter = Interpreter::new();
    let source = "\"λé\" (car 1)\n";
    assert_eq!(
        innermost(&mut interpreter, source),
        (
            SOURCE_NAME.to_owned(),
            Some((1, 6, "\"λé\" (car 1)".to_owned()))
        )
    );
}

#[test]
fn an_error_in_an_included_file_is_at_that_files_line_and_column() {
    let mut interpreter = Interpreter::new();
    serve_loads(
        &mut interpreter,
        &[("part.scm", "(define (f) 1)\r\n(define (g)\n    (car 2))\n")],
    );
    eval(&mut interpreter, "(include \"part.scm\")");
    let (source, position) = innermost(&mut interpreter, "(g)");
    assert_eq!(source, "part.scm");
    assert_eq!(position, Some((3, 5, "    (car 2))".to_owned())));
}

#[test]
fn an_error_in_a_library_is_at_its_sources_line_and_column() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[(
            "(lib)",
            "(define-library (lib)\n  (export h)\n  (import (scheme base))\n  (begin (define (h) (vector-ref (vector) 0))))",
        )],
    );
    let (source, position) = innermost(&mut interpreter, "(import (lib)) (h)");
    assert_eq!(source, "(lib).sld");
    assert_eq!(
        position,
        Some((
            4,
            22,
            "  (begin (define (h) (vector-ref (vector) 0))))".to_owned()
        ))
    );
}

#[test]
fn a_location_without_a_span_has_no_position() {
    let mut interpreter = Interpreter::new();
    let (_, position) = innermost(&mut interpreter, "undefined-variable");
    assert_eq!(position, None);
}

#[test]
fn backtrace_entries_carry_the_evaluations_source_name() {
    let mut interpreter = Interpreter::new();
    let error = halt_error(
        detached(interpreter.eval(&mut (), "b", "h")),
        "h is unbound",
    );
    assert_eq!(
        error.backtrace(),
        [Location::new(Source::new("b", ""), None)]
    );
    let error = halt_error(
        detached(interpreter.eval(&mut (), "c", "(if #t h 1)")),
        "h is unbound",
    );
    assert_eq!(
        error.backtrace(),
        [Location::new(Source::new("c", ""), Some(0..11))]
    );
}

#[test]
fn a_closure_from_one_evaluation_called_from_another_has_both_source_names() {
    let mut interpreter = Interpreter::new();
    interpreter
        .eval(&mut (), "a", "(define (f) (undefined))")
        .expect("the define runs");
    let error = halt_error(
        detached(interpreter.eval(&mut (), "b", "(f)")),
        "undefined is unbound",
    );
    assert_eq!(
        error.backtrace(),
        [
            Location::new(Source::new("a", ""), Some(12..23)),
            Location::new(Source::new("b", ""), Some(0..3)),
        ]
    );
}

#[test]
fn an_error_three_calls_deep_has_four_entries() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    let source = "(define c (lambda () (undefined))) (define b (lambda () (add1 (c)))) \
                  (define a (lambda () (add1 (b)))) (add1 (a))";
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "unbound variable");
    let expected: Vec<Location> = ["(undefined)", "(c)", "(b)", "(a)"]
        .into_iter()
        .map(|part| at(Some(span_of(source, part))))
        .collect();
    assert_eq!(error.backtrace(), expected);
}

#[test]
fn raised_errors_keep_their_own_locations() {
    let mut interpreter = Interpreter::new();
    let bad_body = "(define-library (bad-body) (export) (import (scheme base)) \
                    (begin (define x (if))))";
    serve_libraries(
        &mut interpreter,
        &[
            ("(empty)", ""),
            ("(unreadable)", "(define-library (unreadable)"),
            ("(bad-body)", bad_body),
        ],
    );
    assert_raises(
        &mut interpreter,
        "(import (empty))",
        "library source does not define it",
        &["(empty)"],
    );

    let source = "(import (unreadable))";
    let error = eval_error(&mut interpreter, source);
    assert_eq!(
        error.message(),
        ReadErrorKind::Unterminated(Construct::List).to_string()
    );
    // The unterminated construct is the library form, which opens at 0.
    assert_eq!(
        error.backtrace(),
        [
            located("(unreadable).sld", 0..0),
            at(Some(span_of(source, "(unreadable)"))),
        ]
    );

    let source = "(import (bad-body))";
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "malformed if");
    assert_eq!(
        error.backtrace(),
        [
            located("(bad-body).sld", span_of(bad_body, "(if)")),
            located("(bad-body).sld", span_of(bad_body, "(define x (if))")),
            at(Some(span_of(source, "(bad-body)"))),
        ]
    );
}

#[test]
fn an_import_set_with_no_span_is_placed_at_its_declaration() {
    let mut interpreter = Interpreter::new();
    let text = "(define-library (Bare) (import foo))";
    serve_libraries(&mut interpreter, &[("(Bare)", text)]);
    let error = eval_error(&mut interpreter, "(import (Bare))");
    assert_eq!(error.message(), "malformed import");
    assert_eq!(
        error.backtrace()[0],
        located("(Bare).sld", span_of(text, "(import foo)"))
    );
}

#[test]
fn an_error_about_a_library_item_places_it_once() {
    let mut interpreter = Interpreter::new();
    let missing = "(define-library (Missing) (include \"none.scm\"))";
    let unmatched = "(define-library (Unmatched) (cond-expand (nope 1)))";
    serve_libraries(
        &mut interpreter,
        &[("(Missing)", missing), ("(Unmatched)", unmatched)],
    );
    for (library, text, message, item) in [
        ("(Missing)", missing, "cannot include", "\"none.scm\""),
        (
            "(Unmatched)",
            unmatched,
            "no matching cond-expand clause",
            "(cond-expand (nope 1))",
        ),
    ] {
        let source = format!("(import {library})");
        let error = eval_error(&mut interpreter, &source);
        assert_eq!(error.message(), message, "{library}");
        assert_eq!(
            error.backtrace(),
            [
                located(&format!("{library}.sld"), span_of(text, item)),
                at(Some(span_of(&source, library))),
            ],
            "{library}"
        );
    }
}
