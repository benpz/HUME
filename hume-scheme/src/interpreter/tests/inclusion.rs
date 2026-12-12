//! `cond-expand` and `include`.

use super::*;
use crate::testing::{assert_raises, serve_libraries};

#[test]
fn cond_expand_selects_by_feature() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    let (endian, other_endian) = if cfg!(target_endian = "little") {
        ("little-endian", "big-endian")
    } else {
        ("big-endian", "little-endian")
    };
    let host = if cfg!(windows) { "windows" } else { "unix" };
    let deep = format!(
        "(cond-expand ({}r7rs{} 1))",
        "(not ".repeat(MILLION / 10),
        ")".repeat(MILLION / 10)
    );
    let sources = [
        ("(cond-expand (r7rs 1) (else 2))", "1"),
        ("(cond-expand ((not r7rs) 1) (else 2))", "2"),
        (
            "(cond-expand ((and r7rs full-unicode ieee-float hume-scheme) 1) (else 2))",
            "1",
        ),
        ("(cond-expand ((or no-such-feature r7rs) 1) (else 2))", "1"),
        ("(cond-expand ((library (scheme base)) 1) (else 2))", "1"),
        ("(cond-expand ((and) 1) (else 2))", "1"),
        ("(cond-expand ((or) 1) (else 2))", "2"),
        ("(cond-expand (no-such-feature 1) (r7rs 2 3))", "3"),
        (&format!("(cond-expand ({endian} 1) (else 2))"), "1"),
        (&format!("(cond-expand ({other_endian} 1) (else 2))"), "2"),
        (&format!("(cond-expand ({host} 1) (else 2))"), "1"),
        (
            "((lambda () (cond-expand (r7rs (define x 1) (define y 2))) (add1 x)))",
            "2",
        ),
        (
            "(let () (cond-expand ((not r7rs) (define x 1)) (else (define x 7))) x)",
            "7",
        ),
        (&deep, "1"),
    ];
    assert_values(&mut interpreter, &sources);

    eval(&mut interpreter, "(cond-expand (r7rs (define top 7)))");
    assert_values(&mut interpreter, &[("top", "7")]);
    assert_eq!(
        eval_error(
            &mut interpreter,
            "(if #t (cond-expand (r7rs (define z 1))))"
        )
        .message(),
        "definition not allowed here"
    );
}

#[test]
fn cond_expand_reads_its_requirement_words_by_name() {
    // R7RS §4.2.1 gives `else`, `and`, `or`, `not` and `library` as words
    // of the requirement grammar, which a local binding does not hide and
    // a program need not import.
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            ("(let ((else #f)) (cond-expand (else 1)))", "1"),
            (
                "(let ((and #f) (not #f)) (cond-expand ((and r7rs (not nope)) 1) (else 2)))",
                "1",
            ),
        ],
    );
    let value = *interpreter
        .run_program(
            &mut (),
            SOURCE_NAME,
            "(import (only (scheme base) cond-expand)) (cond-expand (nope 1) (else 2))",
        )
        .unwrap_or_else(|halt| panic!("{halt:?}"))
        .get();
    assert_eq!(written(&interpreter, value), "2");
}

#[test]
fn cond_expand_without_a_true_clause_raises_before_anything_runs() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define calls 0) (define (side-effect) (set! calls (+ calls 1)))",
    );
    let source = "(begin (side-effect) (cond-expand (no-such-feature 1)))";
    let error = error_about_form(
        &mut interpreter,
        source,
        "no matching cond-expand clause",
        "(cond-expand (no-such-feature 1))",
    );
    assert_eq!(as_fixnum(eval(&mut interpreter, "calls")), 0);
    let start = source
        .find("(cond-expand")
        .expect("the source has the form");
    assert_eq!(error.backtrace(), [at(Some(start..source.len() - 1))]);
    error_about_form(
        &mut interpreter,
        "(cond-expand)",
        "no matching cond-expand clause",
        "(cond-expand)",
    );
}

#[test]
fn malformed_cond_expand_names_its_form() {
    let mut interpreter = Interpreter::new();
    for form in [
        "(cond-expand 1)",
        "(cond-expand ())",
        "(cond-expand (r7rs . 1))",
        "(cond-expand ((not) 1))",
        "(cond-expand ((not r7rs r7rs) 1))",
        "(cond-expand ((library) 1))",
        "(cond-expand ((library a b) 1))",
        "(cond-expand ((no-such-operator r7rs) 1))",
        "(cond-expand ((and (not)) 1))",
        "(cond-expand ((and . r7rs) 1))",
        "(cond-expand (#0=(and #0#) 1))",
    ] {
        error_about_form(&mut interpreter, form, "malformed cond-expand", form);
    }
    error_about_form(
        &mut interpreter,
        "(if #t (cond-expand (r7rs)))",
        "malformed cond-expand",
        "(cond-expand (r7rs))",
    );
}

/// A file an include resolver serves: the name an include writes and the
/// name of the source the include is in, then the name the resolver
/// resolves the file to and its text.
type Served<'a> = ((&'a str, &'a str), (&'a str, &'a str));

/// The `(name, including)` pairs an include resolver receives.
type Calls = Rc<RefCell<Vec<(String, String)>>>;

/// Installs an include resolver as [`serve_resolved`] does, each file
/// resolved to the name it is written with.
fn serve(interpreter: &mut Interpreter, files: &[((&str, &str), &str)]) -> Calls {
    let files: Vec<Served<'_>> = files
        .iter()
        .map(|&((name, including), text)| ((name, including), (name, text)))
        .collect();
    serve_resolved(interpreter, &files)
}

/// Installs an include resolver over `files`, each keyed by its name and the
/// name of the source that includes it and resolved to the name the file
/// is identified by, and returns the calls it receives.
fn serve_resolved(interpreter: &mut Interpreter, files: &[Served<'_>]) -> Calls {
    let files: HashMap<(String, String), (String, String)> = files
        .iter()
        .map(|&((name, including), (resolved, text))| {
            (
                (name.to_owned(), including.to_owned()),
                (resolved.to_owned(), text.to_owned()),
            )
        })
        .collect();
    let calls = Calls::default();
    let recorded = Rc::clone(&calls);
    interpreter.set_include_resolver(move |name, including| {
        let including = including.expect("an include has an including source");
        let key = (name.to_owned(), including.to_owned());
        recorded.borrow_mut().push(key.clone());
        files
            .get(&key)
            .cloned()
            .ok_or_else(|| format!("no {name} for {including}"))
    });
    calls
}

#[test]
fn include_reads_files_through_the_resolver() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    let broken = "(define ok 1)\n(";
    let bad = "(define ok 1)\n(1 2)";
    let calls = serve(
        &mut interpreter,
        &[
            (("a.scm", SOURCE_NAME), "(define a 10)"),
            (("b.scm", SOURCE_NAME), "(define b (add1 a))"),
            (
                ("defs.scm", SOURCE_NAME),
                "(define x 5) (define y (add1 x))",
            ),
            (("ci.scm", SOURCE_NAME), "(define ABC 1)"),
            (("outer.scm", SOURCE_NAME), "(include \"inner.scm\")"),
            (("inner.scm", "outer.scm"), "(define nested 3)"),
            (("bad.scm", SOURCE_NAME), bad),
            (("broken.scm", SOURCE_NAME), broken),
        ],
    );

    eval(&mut interpreter, "(include \"a.scm\" \"b.scm\")");
    assert_values(&mut interpreter, &[("b", "11")]);
    assert_values(
        &mut interpreter,
        &[("(let () (include \"defs.scm\") y)", "6")],
    );
    eval(&mut interpreter, "(include-ci \"ci.scm\")");
    assert_values(&mut interpreter, &[("abc", "1")]);
    assert_eq!(
        eval_error(&mut interpreter, "ABC").message(),
        "unbound variable"
    );
    eval(&mut interpreter, "(include \"outer.scm\")");
    assert_values(&mut interpreter, &[("nested", "3")]);
    assert_eq!(
        *calls.borrow(),
        [
            ("a.scm", SOURCE_NAME),
            ("b.scm", SOURCE_NAME),
            ("defs.scm", SOURCE_NAME),
            ("ci.scm", SOURCE_NAME),
            ("outer.scm", SOURCE_NAME),
            ("inner.scm", "outer.scm"),
        ]
        .map(|(name, including)| (name.to_owned(), including.to_owned()))
    );

    let error = eval_error(&mut interpreter, "(include \"bad.scm\")");
    assert_eq!(error.message(), "not a procedure");
    let start = bad.find("(1 2)").expect("the file has the call");
    assert_eq!(
        error.backtrace(),
        [Location::new(
            Source::new("bad.scm", ""),
            Some(start..start + "(1 2)".len())
        )]
    );
    assert_eq!(
        eval_error(&mut interpreter, "(begin (include \"bad.scm\") 1)").backtrace(),
        [Location::new(
            Source::new("bad.scm", ""),
            Some(start..start + "(1 2)".len())
        )]
    );

    let mut heap = Heap::default();
    let mut reader = Reader::new(broken);
    let read_error = loop {
        match reader.read(&mut heap) {
            Ok(Some(_)) => {}
            Ok(None) => panic!("the file reads"),
            Err(error) => break error,
        }
    };
    // The error is located in the file, then at the form that includes it.
    let include = "(include \"broken.scm\")";
    let error = eval_error(&mut interpreter, include);
    assert_eq!(error.message(), read_error.kind.to_string());
    assert_eq!(
        error.backtrace(),
        [
            Location::new(
                Source::new("broken.scm", ""),
                Some(read_error.offset..read_error.offset)
            ),
            at(Some(0..include.len())),
        ]
    );
}

#[test]
fn fold_case_keeps_the_case_of_an_identifier_in_vertical_lines() {
    let mut interpreter = Interpreter::new();
    serve_loads(
        &mut interpreter,
        &[("ci.scm", "(define |Kept| 1) (define FOLDED 2)")],
    );
    eval(&mut interpreter, "(include-ci \"ci.scm\")");
    assert_values(
        &mut interpreter,
        &[
            ("(list Kept folded)", "(1 2)"),
            ("#!fold-case (list '|ABC| 'ABC)", "(ABC abc)"),
            ("#!fold-case (symbol->string '|Ab C|)", "\"Ab C\""),
            (
                "#!fold-case (list (eq? (string->symbol \"ABC\") '|ABC|) \
                                   (eq? (string->symbol \"ABC\") 'ABC) \
                                   (symbol->string (string->symbol \"ABC\")))",
                "(#t #f \"ABC\")",
            ),
        ],
    );
}

#[test]
fn include_failures_name_the_form_and_the_file() {
    let source = "(include \"a.scm\")";
    let mut interpreter = Interpreter::new();
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "cannot include");
    assert_eq!(
        irritant_texts(&interpreter, &error),
        ["\"a.scm\"", "\"no include resolver\""]
    );
    assert_eq!(error.backtrace(), [at(Some(0..source.len()))]);
    assert_eq!(error.kind(), ErrorKind::File);

    serve(&mut interpreter, &[]);
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "cannot include");
    assert_eq!(
        irritant_texts(&interpreter, &error),
        ["\"a.scm\"", "\"no a.scm for test\""]
    );
    assert_eq!(error.backtrace(), [at(Some(0..source.len()))]);
    assert_eq!(error.kind(), ErrorKind::File);

    for (form, keyword) in [
        ("(include)", "include"),
        ("(include 1)", "include"),
        ("(include-ci \"a.scm\" b)", "include-ci"),
        ("(include . 1)", "include"),
    ] {
        let message = format!("malformed {keyword}");
        error_about_form(&mut interpreter, form, &message, form);
    }
}

#[test]
fn a_file_that_includes_itself_is_an_error() {
    let mut interpreter = Interpreter::new();
    let calls = serve_resolved(
        &mut interpreter,
        &[
            (
                ("self.scm", SOURCE_NAME),
                ("/self.scm", "(include \"./self.scm\")"),
            ),
            (
                ("./self.scm", "/self.scm"),
                ("/self.scm", "(include \"./self.scm\")"),
            ),
            (
                ("a.scm", SOURCE_NAME),
                ("/a.scm", "(define a 1) (include \"b.scm\")"),
            ),
            (
                ("b.scm", "/a.scm"),
                ("/b.scm", "(let () (include \"a.scm\") 1)"),
            ),
            (
                ("a.scm", "/b.scm"),
                ("/a.scm", "(define a 1) (include \"b.scm\")"),
            ),
            (("again.scm", SOURCE_NAME), (SOURCE_NAME, "1")),
            (("leaf.scm", SOURCE_NAME), ("/leaf.scm", "(define leaf 1)")),
            (
                ("twice.scm", SOURCE_NAME),
                ("/twice.scm", "(include \"leaf.scm\")"),
            ),
            (("leaf.scm", "/twice.scm"), ("/leaf.scm", "(define leaf 2)")),
        ],
    );
    // Each case: the file as the include that reopens it writes it, the
    // source that include is in, and the files the resolver is asked for.
    for (source, file, including, asked) in [
        (
            "(include \"self.scm\")",
            "./self.scm",
            "/self.scm",
            vec![("self.scm", SOURCE_NAME), ("./self.scm", "/self.scm")],
        ),
        (
            "(include \"a.scm\")",
            "a.scm",
            "/b.scm",
            vec![
                ("a.scm", SOURCE_NAME),
                ("b.scm", "/a.scm"),
                ("a.scm", "/b.scm"),
            ],
        ),
        (
            "(include \"again.scm\")",
            "again.scm",
            SOURCE_NAME,
            vec![("again.scm", SOURCE_NAME)],
        ),
    ] {
        calls.borrow_mut().clear();
        let error = eval_error(&mut interpreter, source);
        let asked: Vec<(String, String)> = asked
            .into_iter()
            .map(|(name, including)| (name.to_owned(), including.to_owned()))
            .collect();
        assert_eq!(*calls.borrow(), asked, "{source}");
        assert_eq!(error.message(), "cannot include", "{source}");
        assert_eq!(
            irritant_texts(&interpreter, &error),
            [
                format!("{file:?}"),
                "\"the file includes itself\"".to_owned()
            ],
            "{source}"
        );
        assert_eq!(error.backtrace()[0].source_name(), including, "{source}");
        assert_eq!(error.kind(), ErrorKind::Other, "{source}");
    }
    assert_values(
        &mut interpreter,
        &[(
            "(begin (include \"leaf.scm\") (include \"twice.scm\" \"leaf.scm\") leaf)",
            "1",
        )],
    );
}

/// An included file whose resolver finds it as `/lib/util.scm`.
const LIB_UTIL: &str = "(define lib 1)\n(1 2)";

/// Another included file written `util.scm`, which the resolver finds as
/// `/other/util.scm`.
const OTHER_UTIL: &str = "(define other 2) (3 4)";

#[test]
fn an_included_file_is_named_as_the_resolver_resolved_it() {
    let mut interpreter = Interpreter::new();
    let calls = serve_resolved(
        &mut interpreter,
        &[
            (
                ("a.scm", SOURCE_NAME),
                ("/lib/a.scm", "(include \"util.scm\")"),
            ),
            (("util.scm", "/lib/a.scm"), ("/lib/util.scm", LIB_UTIL)),
            (
                ("c.scm", SOURCE_NAME),
                ("/other/c.scm", "(include \"util.scm\")"),
            ),
            (
                ("util.scm", "/other/c.scm"),
                ("/other/util.scm", OTHER_UTIL),
            ),
        ],
    );
    for (source, including, resolved, text, call) in [
        (
            "(include \"a.scm\")",
            "/lib/a.scm",
            "/lib/util.scm",
            LIB_UTIL,
            "(1 2)",
        ),
        (
            "(include \"c.scm\")",
            "/other/c.scm",
            "/other/util.scm",
            OTHER_UTIL,
            "(3 4)",
        ),
    ] {
        calls.borrow_mut().clear();
        let error = eval_error(&mut interpreter, source);
        assert_eq!(
            calls.borrow().last(),
            Some(&("util.scm".to_owned(), including.to_owned())),
            "{source}"
        );
        assert_eq!(error.message(), "not a procedure", "{source}");
        assert_eq!(
            error.backtrace(),
            [Location::new(
                Source::new(resolved, ""),
                Some(span_of(text, call))
            )],
            "{source}"
        );
    }
}

#[test]
fn cond_expand_asks_for_libraries() {
    let mut interpreter = Interpreter::new();
    let calls = serve_libraries(
        &mut interpreter,
        &[("(L)", "(define-library (L) (export))")],
    );
    let requirements = [
        ("(cond-expand ((library (L)) 1) (else 2))", "1"),
        (
            "(cond-expand ((and (library (L)) (library (L))) 1) (else 2))",
            "1",
        ),
        ("(cond-expand ((library (no such)) 1) (else 2))", "2"),
    ];
    assert_values(&mut interpreter, &requirements);
    assert_eq!(*calls.borrow(), ["(L)", "(no such)"]);
    assert_eq!(interpreter.top.libraries.stats.loads, 0);

    eval(&mut interpreter, "(import (L))");
    assert_eq!(*calls.borrow(), ["(L)", "(no such)"]);
    calls.borrow_mut().clear();
    assert_values(
        &mut interpreter,
        &[
            ("(cond-expand ((library (L)) 1) (else 2))", "1"),
            ("(cond-expand ((library (scheme base)) 1) (else 2))", "1"),
        ],
    );
    assert!(calls.borrow().is_empty(), "{:?}", calls.borrow());
}

#[test]
fn a_library_splices_conditional_declarations() {
    let mut interpreter = Interpreter::new();
    let none_chosen = "(cond-expand ((library (no such)) (export)))";
    let bad_clause = "(cond-expand (r7rs . 1))";
    let none = format!("(define-library (None) {none_chosen})");
    let bad = format!("(define-library (Bad) {bad_clause})");
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(L)",
                "(define-library (L) \
                 (cond-expand ((library (no such)) (export bad)) \
                   ((and r7rs (not (library (no such)))) \
                    (export answer) (import (scheme base)) \
                    (cond-expand (else (begin (define answer 42))))) \
                   (else (export worse))) \
                 (cond-expand ((library (scheme base)) (export (rename answer reply)))))",
            ),
            (
                "(Else)",
                "(define-library (Else) \
                 (cond-expand ((library (no such)) (export bad)) \
                   (else (export value) (import (scheme base)) (begin (define value 1)))))",
            ),
            ("(None)", &none),
            ("(Bad)", &bad),
        ],
    );
    assert_values(
        &mut interpreter,
        &[
            ("(import (L)) (list answer reply)", "(42 42)"),
            ("(import (Else)) value", "1"),
        ],
    );
    assert_raises(
        &mut interpreter,
        "(import (None))",
        "no matching cond-expand clause",
        &[none_chosen],
    );
    assert_raises(
        &mut interpreter,
        "(import (Bad))",
        "malformed define-library",
        &[bad_clause],
    );
}

#[test]
fn a_library_includes_files() {
    let mut interpreter = Interpreter::new();
    collecting_natives(&mut interpreter);
    let bad = "(define ok 1)\n(if)";
    let missing =
        "(define-library (Missing) (import (scheme base)) (include \"a.scm\" \"none.scm\"))";
    let calls = serve_loads(
        &mut interpreter,
        &[
            ("a.scm", "(define a 1)"),
            ("b.scm", "(define b (+ a 1))"),
            ("C.SCM", "(DEFINE Folded (+ b 1))"),
            ("bad.scm", bad),
            (
                "churn.scm",
                "(eval '(churn) (interaction-environment)) (define xs (list 1 2 3))",
            ),
            ("total.scm", "(define total (apply + xs))"),
            ("(Self).sld", "(define-library (Self))"),
        ],
    );
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(Files)",
                "(define-library (Files) (export a b folded) (import (scheme base)) \
                 (include \"a.scm\" \"b.scm\") (include-ci \"C.SCM\"))",
            ),
            (
                "(Bad)",
                "(define-library (Bad) (export ok) (import (scheme base)) (include \"bad.scm\"))",
            ),
            (
                "(Churn)",
                "(define-library (Churn) (export total) \
                 (import (scheme base) (scheme eval) (scheme repl)) \
                 (include \"churn.scm\" \"total.scm\"))",
            ),
            ("(Missing)", missing),
            ("(Self)", "(define-library (Self) (include \"(Self).sld\"))"),
            ("(Empty)", "(define-library (Empty) (include))"),
            ("(Name)", "(define-library (Name) (include 1))"),
        ],
    );
    assert_values(
        &mut interpreter,
        &[("(import (Files)) (list a b folded)", "(1 2 3)")],
    );
    assert_eq!(*calls.borrow(), vec![Some("(Files).sld".to_owned()); 3]);

    let source = "(import (Bad))";
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "malformed if");
    assert_eq!(
        error.backtrace()[0],
        located("bad.scm", span_of(bad, "(if)"))
    );

    let value = eval_collecting(&mut interpreter, "(import (Churn)) total");
    assert_eq!(written(&interpreter, value), "6");

    let error = eval_error(&mut interpreter, "(import (Missing))");
    assert_eq!(error.message(), "cannot include");
    assert_eq!(
        irritant_texts(&interpreter, &error),
        ["\"none.scm\"", "\"no none.scm\""]
    );
    assert_eq!(
        error.backtrace()[0],
        located("(Missing).sld", span_of(missing, "\"none.scm\""))
    );
    assert_eq!(error.kind(), ErrorKind::File);
    assert_raises(
        &mut interpreter,
        "(import (Self))",
        "cannot include",
        &["\"(Self).sld\"", "\"the file includes itself\""],
    );
    for library in ["(Empty)", "(Name)"] {
        let error = eval_error(&mut interpreter, &format!("(import {library})"));
        assert_eq!(error.message(), "malformed define-library", "{library}");
    }
}

#[test]
fn a_library_includes_declarations() {
    let mut interpreter = Interpreter::new();
    collecting_natives(&mut interpreter);
    let later = "(define-library (Later) (include-library-declarations \"more.sld\" \"none.sld\"))";
    serve_loads(
        &mut interpreter,
        &[
            (
                "exports.sld",
                "(import (scheme base)) (export x) (export (rename y why))",
            ),
            ("more.sld", "(export z)"),
            (
                "churn.sld",
                "(import (scheme base) (scheme eval) (scheme repl)) \
                 (begin (eval '(churn) (interaction-environment)) (define xs (list 1 2 3))) \
                 (export total) (begin (define total (apply + xs)))",
            ),
            ("loop.sld", "(include-library-declarations \"loop.sld\")"),
            ("body.sld", "(include \"body.sld\")"),
            (
                "twice.sld",
                "(include-library-declarations \"more.sld\" \"more.sld\")",
            ),
        ],
    );
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(D)",
                "(define-library (D) \
                 (include-library-declarations \"exports.sld\" \"more.sld\") \
                 (begin (define x 1) (define y 2) (define z 3)))",
            ),
            (
                "(Loop)",
                "(define-library (Loop) (include-library-declarations \"loop.sld\"))",
            ),
            (
                "(Body)",
                "(define-library (Body) (include-library-declarations \"body.sld\"))",
            ),
            (
                "(Twice)",
                "(define-library (Twice) (export z) (import (scheme base)) \
                 (include-library-declarations \"twice.sld\") (begin (define z 1)))",
            ),
            ("(Later)", later),
            (
                "(Churn)",
                "(define-library (Churn) (include-library-declarations \"churn.sld\"))",
            ),
        ],
    );
    assert_values(
        &mut interpreter,
        &[("(import (D)) (list x why z)", "(1 2 3)")],
    );
    for (library, file) in [("(Loop)", "loop.sld"), ("(Body)", "body.sld")] {
        assert_raises(
            &mut interpreter,
            &format!("(import {library})"),
            "cannot include",
            &[&format!("{file:?}"), "\"the file includes itself\""],
        );
    }
    assert_values(&mut interpreter, &[("(import (Twice)) z", "1")]);

    let error = eval_error(&mut interpreter, "(import (Later))");
    assert_eq!(error.message(), "cannot include");
    assert_eq!(
        error.backtrace()[0],
        located("(Later).sld", span_of(later, "\"none.sld\""))
    );

    let value = eval_collecting(&mut interpreter, "(import (Churn)) total");
    assert_eq!(written(&interpreter, value), "6");
}
