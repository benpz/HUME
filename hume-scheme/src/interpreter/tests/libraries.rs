use std::collections::BTreeSet;

use super::*;
use crate::embedding::Native;
use crate::features;
use crate::library::LibraryNamePart;
use crate::testing::{
    TestHost, assert_error, assert_raises, import_natives, recursion_at_depth, serve_libraries,
    span_of,
};

const LIST: &str = "'(1 2 3 4)";

/// A list of nested lists, on which each of `caaar`, `caadr`, `cadar` and
/// `caddr` gives another value.
const NESTED: &str = "'(((1 2) 3) (4 5) 6 7)";

/// An import declaration, the list the names it binds are called on, each
/// name it binds with the value of that call, and names it leaves unbound.
type ImportCase = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

/// Asserts that evaluating `source` raises `message` about the values whose
/// `write` texts the data of `irritants` have, with one backtrace entry, at
/// the one occurrence of `located` in `source`.
fn assert_raises_at(
    interpreter: &mut Interpreter,
    source: &str,
    message: &str,
    irritants: &[&str],
    located: &str,
) {
    let error = eval_error(interpreter, source);
    assert_error(interpreter, &error, source, message, irritants);
    assert_eq!(
        error.backtrace(),
        [at(Some(span_of(source, located)))],
        "{source}"
    );
}

#[test]
fn import_sets_yield_the_names_the_report_says() {
    let cases: [ImportCase; 9] = [
        (
            "(import (prefix (only (scheme cxr) caddr cdddr) o:))",
            LIST,
            &[("o:caddr", "3"), ("o:cdddr", "(4)")],
            &["o:cadddr", "o:cddddr"],
        ),
        (
            "(import (prefix (except (scheme cxr) caddr) e:))",
            LIST,
            &[("e:cdddr", "(4)"), ("e:cadddr", "4")],
            &["e:caddr"],
        ),
        (
            "(import (prefix (rename (only (scheme cxr) caddr cdddr) (caddr third)) r:))",
            LIST,
            &[("r:third", "3"), ("r:cdddr", "(4)")],
            &["r:caddr"],
        ),
        (
            "(import (prefix (scheme cxr) p:))",
            LIST,
            &[("p:caddr", "3"), ("p:cadddr", "4")],
            &["p:car", "p:cdr"],
        ),
        (
            "(import (rename (prefix (only (scheme cxr) caddr cdddr) p-) (p-caddr z)))",
            LIST,
            &[("z", "3"), ("p-cdddr", "(4)")],
            &["p-caddr", "p-cadddr"],
        ),
        (
            "(import (prefix (rename (scheme cxr) \
               (caaar cdaar) (caadr cdadr) (cadar cddar) (caddr cdddr)) x:))",
            NESTED,
            &[
                ("x:cdaar", "1"),
                ("x:cdadr", "4"),
                ("x:cddar", "3"),
                ("x:cdddr", "6"),
            ],
            &["x:caaar", "x:caadr", "x:cadar", "x:caddr"],
        ),
        (
            "(import (prefix (only (rename (scheme cxr) (caddr cdddr)) cdddr) o:))",
            LIST,
            &[("o:cdddr", "3")],
            &["o:caddr"],
        ),
        (
            "(import (prefix (except (rename (scheme cxr) (caddr cdddr)) cdddr) e:))",
            LIST,
            &[("e:cadddr", "4")],
            &["e:cdddr", "e:caddr"],
        ),
        (
            "(import (prefix (rename (scheme cxr) (caddr cdddr) (cdddr caddr)) s:))",
            LIST,
            &[("s:caddr", "(4)"), ("s:cdddr", "3")],
            &[],
        ),
    ];
    for (import, list, kept, dropped) in cases {
        let mut interpreter = Interpreter::new();
        let value = eval(&mut interpreter, import);
        assert!(matches!(value, Value::Unspecified), "{import}: {value:?}");
        for &(name, expected) in kept {
            let call = format!("({name} {list})");
            assert_values(&mut interpreter, &[(&call, expected)]);
        }
        for &name in dropped {
            assert_raises(&mut interpreter, name, "unbound variable", &[name]);
        }
    }

    let mut interpreter = Interpreter::new();
    for (import, identifier, set, located) in [
        (
            "(import (only (scheme cxr) car))",
            "car",
            "(scheme cxr)",
            "(only (scheme cxr) car)",
        ),
        (
            "(import (except (scheme cxr) caddr car))",
            "car",
            "(scheme cxr)",
            "(except (scheme cxr) caddr car)",
        ),
        (
            "(import (rename (scheme cxr) (car first)))",
            "car",
            "(scheme cxr)",
            "(rename (scheme cxr) (car first))",
        ),
        (
            "(import (scheme base) (only (prefix (scheme cxr) p:) caddr))",
            "caddr",
            "(prefix (scheme cxr) p:)",
            "(only (prefix (scheme cxr) p:) caddr)",
        ),
    ] {
        assert_raises_at(
            &mut interpreter,
            import,
            "identifier not in import set",
            &[identifier, set],
            located,
        );
    }

    let mut interpreter = Interpreter::new();
    let value = eval(&mut interpreter, "(import (only (scheme cxr)))");
    assert!(matches!(value, Value::Unspecified), "{value:?}");
}

#[test]
fn malformed_import_sets_are_refused() {
    let mut interpreter = Interpreter::new();
    for (import, irritant) in [
        ("(import)", "(import)"),
        ("(import . 5)", "(import . 5)"),
        ("(import 5)", "5"),
        ("(import (prefix (scheme base)))", "(prefix (scheme base))"),
        (
            "(import (rename (scheme base) car))",
            "(rename (scheme base) car)",
        ),
        ("(import (only (scheme base) 5))", "(only (scheme base) 5)"),
        ("(import (scheme -1))", "(scheme -1)"),
        (
            "(import (rename (scheme base) (car x) (cdr x)))",
            "(rename (scheme base) (car x) (cdr x))",
        ),
        (
            "(import (rename (scheme base) (car x) (car y)))",
            "(rename (scheme base) (car x) (car y))",
        ),
    ] {
        let located = match irritant {
            "5" => import,
            set => set,
        };
        assert_raises_at(
            &mut interpreter,
            import,
            "malformed import",
            &[irritant],
            located,
        );
    }
    for import in ["(import #0=(scheme . #0#))", "(import #0=(only #0# car))"] {
        let error = eval_error(&mut interpreter, import);
        assert_eq!(error.message(), "malformed import", "{import}");
    }
}

#[test]
fn unknown_libraries_are_refused() {
    let mut interpreter = Interpreter::new();
    for name in ["(scheme complex)", "(no such)"] {
        assert_raises_at(
            &mut interpreter,
            &format!("(import (scheme base) {name})"),
            "unknown library",
            &[name],
            name,
        );
    }
}

#[test]
fn the_repl_rebinds_what_it_imports() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define car cdr) (define (f) (car '(1 2)))",
    );
    eval(&mut interpreter, "(import (only (scheme base) car))");
    assert_values(&mut interpreter, &[("(car '(1 2))", "1"), ("(f)", "(2)")]);
    assert_raises(
        &mut interpreter,
        "(set! car cdr)",
        "immutable binding",
        &["car"],
    );
    assert_values(
        &mut interpreter,
        &[("(define car 5) car", "5"), ("(f)", "(2)")],
    );
}

#[test]
fn every_definition_rebinds_an_imported_name() {
    for (definition, form, expected) in [
        ("(define-values (car) (values 5))", "car", "5"),
        (
            "(define-record-type point (car x) point? (x point-x))",
            "(point-x (car 7))",
            "7",
        ),
        (
            "(define-syntax car (syntax-rules () ((_ x) 'macro)))",
            "(car 1)",
            "macro",
        ),
    ] {
        let mut interpreter = Interpreter::new();
        eval(&mut interpreter, "(import (only (scheme base) car))");
        eval(&mut interpreter, definition);
        assert_values(&mut interpreter, &[(form, expected)]);
    }
}

#[test]
fn a_procedure_keeps_the_import_a_syntax_definition_rebinds() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(import (only (scheme base) car)) (define (g) (car '(1 2))) \
         (define-syntax car (syntax-rules () ((_ x) 'macro)))",
    );
    assert_values(&mut interpreter, &[("(car 1)", "macro"), ("(g)", "1")]);
}

#[test]
fn an_import_of_a_library_of_natives_rebinds_an_imported_name() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(import (only (scheme base) car)) (define (g) (car '(1 2)))",
    );
    import_natives(
        &mut interpreter,
        &mut (),
        &[Native::new("car", Arity::Exactly(1), |_, heap, _| {
            Ok(Value::Symbol(heap.intern("native")))
        })],
    );
    assert_values(
        &mut interpreter,
        &[("(car '(1 2))", "native"), ("(g)", "1")],
    );
}

#[test]
fn a_macro_neither_assigns_nor_redefines_an_import() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(import (only (scheme base) car)) \
         (define-syntax define-car \
           (syntax-rules () ((_) (begin (define car (lambda (x) 'mine)) car)))) \
         (define-syntax clobber (syntax-rules () ((_ v) (set! car v))))",
    );
    eval(&mut interpreter, "(define-car)");
    assert_values(&mut interpreter, &[("(car '(1 2))", "1")]);
    assert_raises(
        &mut interpreter,
        "(clobber cdr)",
        "immutable binding",
        &["car"],
    );
    assert_values(&mut interpreter, &[("(car '(1 2))", "1")]);
}

#[test]
fn prefixed_syntax_keeps_its_meaning() {
    let mut interpreter = Interpreter::new();
    eval(&mut interpreter, "(import (prefix (scheme base) b:))");
    eval(
        &mut interpreter,
        "(b:define-syntax collect \
           (b:syntax-rules () ((b:_ x b:...) (b:quote (x b:...)))))",
    );
    assert_values(
        &mut interpreter,
        &[("(b:cond (b:else 7))", "7"), ("(collect 1 2 3)", "(1 2 3)")],
    );
    assert_raises(
        &mut interpreter,
        "b:_",
        "keyword used as a variable",
        &["b:_"],
    );
}

#[test]
fn features_lists_the_feature_identifiers() {
    let mut interpreter = Interpreter::new();
    let list = eval(&mut interpreter, "(features)");
    let heap = interpreter.heap();
    let mut pairs = crate::lists::pairs(list);
    let mut names = BTreeSet::new();
    while let Some(pair) = pairs.next(heap) {
        let Value::Symbol(name) = heap.car(pair.expect("a proper list")) else {
            panic!("a feature is a symbol");
        };
        names.insert(interpreter.heap().symbol_name(name).to_owned());
    }
    let expected: BTreeSet<String> = features::all().into_iter().map(str::to_owned).collect();
    assert_eq!(names, expected);
    assert!(names.contains("r7rs"));
    assert!(names.contains("srfi-128"));
    assert!(names.contains("srfi-146"));
    assert!(names.contains("srfi-113"));
    assert!(names.contains("srfi-111"));
    assert!(names.contains("srfi-1"));
    assert!(names.contains("srfi-132"));
    assert!(names.contains("srfi-152"));
    assert_values(
        &mut interpreter,
        &[
            ("(cond-expand (srfi-1 'y) (else 'n))", "y"),
            ("(cond-expand (srfi-111 'y) (else 'n))", "y"),
            ("(cond-expand (srfi-128 'y) (else 'n))", "y"),
            ("(cond-expand (srfi-132 'y) (else 'n))", "y"),
            ("(cond-expand (srfi-152 'y) (else 'n))", "y"),
            ("(cond-expand (srfi-146 'y) (else 'n))", "y"),
            ("(cond-expand (srfi-113 'y) (else 'n))", "y"),
            ("(cond-expand (srfi-129 'y) (else 'n))", "n"),
            ("(cond-expand (srfi-2 'y) (else 'n))", "n"),
            ("(exact->inexact 1)", "1.0"),
            ("(inexact->exact 2.0)", "2"),
            ("(eq? exact->inexact inexact)", "#t"),
            ("(eq? inexact->exact exact)", "#t"),
        ],
    );
}

#[test]
fn cond_expand_sees_the_standard_libraries() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            ("(cond-expand ((library (scheme base)) 1) (else 2))", "1"),
            ("(cond-expand ((library (scheme write)) 1) (else 2))", "1"),
            ("(cond-expand ((library (scheme complex)) 1) (else 2))", "2"),
            ("(cond-expand ((library (no such)) 1) (else 2))", "2"),
        ],
    );
}

#[test]
fn display_is_bound_by_scheme_write_only() {
    let host = TestHost::default();
    let mut interpreter = Interpreter::with_host(host.clone());
    run(&mut interpreter, "(import (scheme write)) (display \"x\")");
    assert_eq!(host.output.text(), "x");
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base)) (display \"x\")",
        "unbound variable",
        &["display"],
    );
    assert_eq!(host.output.text(), "x");
}

/// A library's exports are known once its import loads it, each under the
/// name an import binds it by.
#[test]
fn a_loaded_library_names_its_exports() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[(
            "(put)",
            "(define-library (put) (export (rename put! set!) get) (import (scheme base)) \
             (begin (define box (list 0)) \
                    (define (put! v) (set-car! box v)) \
                    (define (get) (car box))))",
        )],
    );
    let name = [LibraryNamePart::Identifier("put".into())];
    assert!(
        interpreter.library_exports(&name).is_none(),
        "no import has loaded the library"
    );
    assert_programs(&mut interpreter, &[("(import (put)) (get)", "0")]);
    let exports: BTreeSet<&str> = interpreter
        .library_exports(&name)
        .expect("the import loaded the library")
        .collect();
    assert_eq!(exports, BTreeSet::from(["get", "set!"]));
}

#[test]
fn exports_can_be_renamed_and_reexported() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(put)",
                "(define-library (put) (export (rename put! set!) get) (import (scheme base)) \
                 (begin (define box (list 0)) \
                        (define (put! v) (set-car! box v)) \
                        (define (get) (car box))))",
            ),
            (
                "(undefined)",
                "(define-library (undefined) (export nowhere) (import (scheme base)))",
            ),
            (
                "(referenced)",
                "(define-library (referenced) (export later) (import (scheme base)) \
                 (begin (define (f) later)))",
            ),
            (
                "(recar)",
                "(define-library (recar) (export car) (import (scheme base)))",
            ),
            (
                "(owncar)",
                "(define-library (owncar) (export car) (import (only (scheme base) define)) \
                 (begin (define (car pair) pair)))",
            ),
            (
                "(twice)",
                "(define-library (twice) (export a (rename b a)) (import (scheme base)) \
                 (begin (define a 1) (define b 2)))",
            ),
            (
                "(aliased)",
                "(define-library (aliased) (export a (rename a b)) (import (scheme base)) \
                 (begin (define a 1)))",
            ),
        ],
    );
    assert_programs(
        &mut interpreter,
        &[
            ("(import (put)) (set! 5) (get)", "5"),
            ("(import (scheme base) (recar)) (car '(1 2))", "1"),
            ("(import (rename (aliased) (a b))) b", "1"),
        ],
    );
    for (library, identifier) in [("(undefined)", "nowhere"), ("(referenced)", "later")] {
        assert_program_raises(
            &mut interpreter,
            &format!("(import {library})"),
            "exported identifier not defined",
            &[identifier, library],
        );
    }
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base) (owncar))",
        "identifier imported twice",
        &["car"],
    );
    assert_program_raises(
        &mut interpreter,
        "(import (twice))",
        "identifier exported twice",
        &["a"],
    );
}

#[test]
fn an_exported_variable_is_one_location() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[(
            "(counter)",
            "(define-library (counter) (export count inc!) (import (scheme base)) \
             (begin (define count 0) (define (inc!) (set! count (+ count 1)))))",
        )],
    );
    assert_programs(
        &mut interpreter,
        &[(
            "(import (scheme base) (counter)) (define before count) (inc!) (inc!) \
             (list before count)",
            "(0 2)",
        )],
    );
}

#[test]
fn the_repl_redefines_an_import() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[(
            "(L)",
            "(define-library (L) (export x get-x) (import (scheme base)) \
             (begin (define x 3) (define (get-x) x)))",
        )],
    );
    assert_values(&mut interpreter, &[("(import (only (L) x)) x", "3")]);
    assert_raises(&mut interpreter, "(set! x 1)", "immutable binding", &["x"]);
    assert_values(
        &mut interpreter,
        &[
            ("(define x 5) x", "5"),
            ("(import (only (L) get-x)) (get-x)", "3"),
        ],
    );
}

#[test]
fn a_library_macro_means_what_its_library_means() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(helped)",
                "(define-library (helped) (export double) (import (scheme base)) \
                 (begin (define (helper x) (* 2 x)) \
                        (define-syntax double (syntax-rules () ((_ e) (helper e))))))",
            ),
            (
                "(prefixed)",
                "(define-library (prefixed) (export choose) (import (prefix (scheme base) b:)) \
                 (begin (b:define-syntax choose \
                          (b:syntax-rules () ((_ c x y) (b:if c x y))))))",
            ),
            (
                "(tmp)",
                "(define-library (tmp) (export define-tmp tmp-value) (import (scheme base)) \
                 (begin (define tmp 0) \
                        (define-syntax define-tmp (syntax-rules () ((_) (define tmp 1)))) \
                        (define (tmp-value) tmp)))",
            ),
            (
                "(counted)",
                "(define-library (counted) (export bump! count-of) (import (scheme base)) \
                 (begin (define count 0) \
                        (define-syntax bump! \
                          (syntax-rules () ((_) (set! count (+ count 1))))) \
                        (define (count-of) count)))",
            ),
            (
                "(literal)",
                "(define-library (literal) (export foo?) (import (scheme base)) \
                 (begin (define-syntax foo? \
                          (syntax-rules (foo) ((_ foo) #t) ((_ x) #f)))))",
            ),
        ],
    );
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (scheme base) (only (helped) double)) \
                 (define (helper x) 0) (double 21)",
                "42",
            ),
            ("(import (prefixed)) (choose #f 1 2)", "2"),
            ("(import (scheme base) (tmp)) (define-tmp) (tmp-value)", "0"),
            (
                "(import (scheme base) (counted)) (bump!) (bump!) (count-of)",
                "2",
            ),
            (
                "(import (scheme base) (literal)) (define (f) foo) (foo? foo)",
                "#t",
            ),
            (
                "(import (scheme base) (literal)) (define foo 1) (foo? foo)",
                "#f",
            ),
        ],
    );
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base) (tmp)) (define-tmp) tmp",
        "unbound variable",
        &["tmp"],
    );
}

#[test]
fn inserted_definitions_keep_their_targets_across_environments() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(hare)",
                "(define-library (hare) (export outer inner) (import (scheme base)) \
                 (begin \
                   (define-syntax inner \
                     (syntax-rules () \
                       ((_ g) (begin (define (g) march-hare) (define march-hare 'from-inner))))) \
                   (define-syntax outer \
                     (syntax-rules () \
                       ((_ get-in get-out) \
                        (begin \
                          (inner get-in) \
                          (define (get-out) march-hare) \
                          (define march-hare 'from-outer)))))))",
            ),
            (
                "(secret)",
                "(define-library (secret) (export read-secret) (import (scheme base)) \
                 (begin \
                   (define-syntax make-secret \
                     (syntax-rules () \
                       ((_ getter) \
                        (begin (define secret 'from-library) \
                               (define-syntax getter (syntax-rules () ((_) secret))))))) \
                   (make-secret read-secret)))",
            ),
        ],
    );
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (scheme base) (hare)) (outer get-in get-out) \
                 (list (get-in) (get-out))",
                "(from-inner from-outer)",
            ),
            (
                "(import (scheme base) (secret)) \
                 (define-syntax shadow \
                   (syntax-rules () \
                     ((_ get) (begin (define (get) (read-secret)) (define secret 'from-program))))) \
                 (shadow get) \
                 (get)",
                "from-library",
            ),
        ],
    );
}

#[test]
fn a_library_loads_once_per_interpreter() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define ticks 0) (define (tick!) (set! ticks (+ ticks 1)))",
    );
    let chain: Vec<(String, String)> = (0..50)
        .map(|index| {
            let import = if index == 49 {
                "(scheme base)".to_owned()
            } else {
                format!("(chain {})", index + 1)
            };
            (
                format!("(chain {index})"),
                format!("(define-library (chain {index}) (export) (import {import}))"),
            )
        })
        .collect();
    let mut libraries = vec![
        (
            "(L)",
            "(define-library (L) (export value) \
             (import (scheme base) (scheme eval) (scheme repl)) \
             (begin (eval '(tick!) (interaction-environment)) (define value 7)))",
        ),
        ("(ping)", "(define-library (ping) (export) (import (pong)))"),
        ("(pong)", "(define-library (pong) (export) (import (ping)))"),
        (
            "(flaky)",
            "(define-library (flaky) (export attempt) \
             (import (scheme base) (scheme eval) (scheme repl)) \
             (begin (define attempt \
                      (eval '(begin (set! attempts (+ attempts 1)) \
                                    (if (= attempts 1) (raise 'first) attempts)) \
                            (interaction-environment)))))",
        ),
        (
            "(broken)",
            "(define-library (broken) (export) (import (scheme base)) (begin (car 1)))",
        ),
    ];
    libraries.extend(
        chain
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str())),
    );
    let calls = serve_libraries(&mut interpreter, &libraries);

    assert_programs(
        &mut interpreter,
        &[("(import (L)) value", "7"), ("(import (L)) value", "7")],
    );
    assert_values(
        &mut interpreter,
        &[
            ("(import (L)) value", "7"),
            ("(eval 'value (environment '(L)))", "7"),
            ("(eval 'value (environment '(L)))", "7"),
        ],
    );
    assert_eq!(*calls.borrow(), ["(L)"]);
    assert_values(&mut interpreter, &[("ticks", "1")]);

    calls.borrow_mut().clear();
    assert_raises(
        &mut interpreter,
        "(import (ping))",
        "library imports itself",
        &["(ping)"],
    );
    assert_eq!(*calls.borrow(), ["(ping)", "(pong)"]);

    calls.borrow_mut().clear();
    eval(&mut interpreter, "(define attempts 0)");
    assert_raises(
        &mut interpreter,
        "(import (flaky))",
        "uncaught exception",
        &["first"],
    );
    assert_values(&mut interpreter, &[("(import (flaky)) attempt", "2")]);
    assert_eq!(*calls.borrow(), ["(flaky)", "(flaky)"]);

    let error = eval_error(&mut interpreter, "(import (broken))");
    assert_eq!(error.message(), "not a pair");
    assert!(
        error
            .backtrace()
            .iter()
            .any(|location| location.source_name() == "(broken).sld"),
        "{:?}",
        error.backtrace()
    );

    calls.borrow_mut().clear();
    eval(&mut interpreter, "(import (chain 0))");
    let expected: Vec<String> = chain.into_iter().map(|(name, _)| name).collect();
    assert_eq!(*calls.borrow(), expected);
}

#[test]
fn unknown_and_mismatched_sources_are_refused() {
    let mut bare = Interpreter::new();
    assert_raises(&mut bare, "(import (L))", "unknown library", &["(L)"]);

    let mut interpreter = Interpreter::new();
    let calls = serve_libraries(
        &mut interpreter,
        &[
            ("(scheme foo)", "(define-library (scheme foo) (export))"),
            (
                "(scheme complex)",
                "(define-library (scheme complex) (export))",
            ),
            ("(two)", "(define-library (two) (export)) (define x 1)"),
            ("(other)", "(define-library (another) (export))"),
        ],
    );
    assert_raises(
        &mut interpreter,
        "(import (L))",
        "unknown library",
        &["(L)", "\"no library (L)\""],
    );
    calls.borrow_mut().clear();
    for name in ["(scheme foo)", "(scheme complex)"] {
        assert_raises(
            &mut interpreter,
            &format!("(import {name})"),
            "unknown library",
            &[name],
        );
    }
    assert!(calls.borrow().is_empty(), "{:?}", calls.borrow());
    for name in ["(two)", "(other)"] {
        assert_raises(
            &mut interpreter,
            &format!("(import {name})"),
            "library source does not define it",
            &[name],
        );
    }
}

#[test]
fn a_malformed_library_is_refused() {
    let mut interpreter = Interpreter::new();
    let bad_name = "(define-library (bad -1) (export))";
    serve_libraries(
        &mut interpreter,
        &[
            ("(bad)", bad_name),
            ("(unknown)", "(define-library (unknown) (frobnicate))"),
            ("(spec)", "(define-library (spec) (export (rename a)))"),
            ("(improper)", "(define-library (improper) . 1)"),
            ("(empty)", "(define-library (empty) (import))"),
        ],
    );
    for (library, irritant) in [
        ("(bad)", bad_name),
        ("(unknown)", "(frobnicate)"),
        ("(spec)", "(export (rename a))"),
        ("(improper)", "(define-library (improper) . 1)"),
    ] {
        assert_raises(
            &mut interpreter,
            &format!("(import {library})"),
            "malformed define-library",
            &[irritant],
        );
    }
    assert_raises(
        &mut interpreter,
        "(import (empty))",
        "malformed import",
        &["(import)"],
    );
}

#[test]
fn loading_runs_as_frames_of_the_running_vm() {
    let peaks = |depth: usize| {
        let mut interpreter = Interpreter::new();
        serve_libraries(
            &mut interpreter,
            &[(
                "(L)",
                "(define-library (L) (export) (import (scheme base)) \
                 (begin (define (f n) (if (= n 0) 0 (+ 1 (f (- n 1))))) (f 5)))",
            )],
        );
        eval(
            &mut interpreter,
            &recursion_at_depth(0, depth, "(begin (environment '(L)) 0)"),
        );
        (
            interpreter.vm.stats.frame_peak,
            interpreter.vm.stats.run_peak,
        )
    };
    let (shallow, deep) = (peaks(10), peaks(30));
    assert_eq!(deep.0 - shallow.0, 20);
    assert_eq!((shallow.1, deep.1), (1, 1));
}

/// The source of a library `name` whose first body form makes the next safe
/// point collect, and which exports `total`, defined by a later `begin` from
/// what the first one defined, and the macro `twice`.
fn churning_library(name: &str) -> String {
    format!(
        "(define-library {name} (export total twice) \
         (import (scheme base) (scheme eval) (scheme repl)) \
         (begin (eval '(churn) (interaction-environment)) (define xs (list 1 2 3))) \
         (begin (define total (apply + xs))) \
         (begin (define-syntax twice (syntax-rules () ((_ e) (list e e))))))"
    )
}

#[test]
fn a_load_survives_collections_between_its_rounds() {
    let mut interpreter = Interpreter::new();
    collecting_natives(&mut interpreter);
    let names = ["(imported)", "(environed)", "(first)"];
    let sources: Vec<String> = names.iter().map(|name| churning_library(name)).collect();
    let libraries: Vec<(&str, &str)> = names
        .iter()
        .zip(&sources)
        .map(|(&name, source)| (name, source.as_str()))
        .collect();
    serve_libraries(&mut interpreter, &libraries);
    for (source, expected) in [
        ("(import (imported)) (twice total)", "(6 6)"),
        ("(eval '(twice total) (environment '(environed)))", "(6 6)"),
        (
            "(import (first) (only (scheme cxr) caddr)) (caddr (cons 0 (twice total)))",
            "6",
        ),
    ] {
        let value = eval_collecting(&mut interpreter, source);
        assert_eq!(
            written(&interpreter, value),
            datum_text(expected),
            "{source}"
        );
    }
}

#[test]
fn a_load_cut_short_can_start_again() {
    let mut interpreter = Interpreter::new();
    let body = |name: &str, call: &str| {
        format!(
            "(define-library ({name}) (export value) \
             (import (scheme base) (scheme eval) (scheme repl)) \
             (begin (eval '({call}) (interaction-environment)) (define value '{name})))"
        )
    };
    let (escaping, failing) = (body("escaping", "escape-now"), body("failing", "fail-now"));
    serve_libraries(
        &mut interpreter,
        &[("(escaping)", &escaping), ("(failing)", &failing)],
    );
    assert_values(
        &mut interpreter,
        &[(
            "(define k #f) \
             (define escape? #t) \
             (define (escape-now) (if escape? (begin (set! escape? #f) (k 'escaped)))) \
             (define fail? #t) \
             (define (fail-now) (if fail? (begin (set! fail? #f) (raise 'failed)))) \
             (list (call/cc (lambda (c) (set! k c) (environment '(escaping)))) \
                   (eval 'value (environment '(escaping))) \
                   (guard (e (#t e)) (environment '(failing))) \
                   (eval 'value (environment '(failing))))",
            "(escaped escaping failed failing)",
        )],
    );
}
