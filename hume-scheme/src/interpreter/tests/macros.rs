//! Macros, hygiene, and keywords shadowed by variables.

use super::*;

#[test]
fn keyword_definition_rules_generalize_to_derived_keywords() {
    // A body definition binds in the body's own scope, which the `let`
    // around it was resolved outside of.
    assert_eq!(values_written(&["(let () (define let 5) let)"]), ["5"]);
    assert_eq!(values_written(&["(define let 5) let"]), ["5"]);

    let mut interpreter = Interpreter::new();
    let source = "(define let (let ((a 1)) a))";
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "keyword defined where it is in use");
    assert_eq!(irritant_texts(&interpreter, &error), ["let", source]);

    let value = eval(&mut interpreter, "((lambda (when) (when 1 2)) +)");
    assert_eq!(as_fixnum(value), 3);
    error_about_form(
        &mut interpreter,
        "when",
        "keyword used as a variable",
        "when",
    );
}

#[test]
fn derived_forms_mean_what_the_report_says_whatever_binds_their_keywords() {
    let mut interpreter = Interpreter::new();
    // Each form inside a clause that binds every keyword its rewrites
    // insert, other than the form's own.
    for (keywords, source, expected) in [
        ("if begin", "(when #t 1)", "1"),
        ("if begin", "(unless #f 1)", "1"),
        ("if", "(and 1 2)", "2"),
        ("lambda if", "(or #f 2)", "2"),
        ("lambda", "(let ((x 3)) x)", "3"),
        ("define lambda", "(let loop ((i 4)) i)", "4"),
        ("let lambda", "(let* ((x 5) (y x)) y)", "5"),
        ("letrec* define lambda", "(letrec ((x 6)) x)", "6"),
        ("define lambda", "(letrec* ((x 7)) x)", "7"),
    ] {
        let arguments = " 0".repeat(keywords.split(' ').count());
        let wrapped = format!("((lambda ({keywords}) {source}){arguments})");
        assert_eq!(
            eval_written(&mut interpreter, &wrapped),
            expected,
            "{wrapped}"
        );
    }
}

#[test]
fn syntax_error_raises_when_expanded() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define calls 0) (define (side-effect) (set! calls (+ calls 1)))",
    );
    let error = eval_error(
        &mut interpreter,
        "(begin (side-effect) (syntax-error \"bad\" 1 x))",
    );
    assert_eq!(error.message(), "bad");
    assert_eq!(irritant_texts(&interpreter, &error), ["1", "x"]);
    let x = interpreter.heap.intern("x");
    assert!(matches!(error.irritants()[1], Value::Symbol(symbol) if symbol == x));
    assert_eq!(as_fixnum(eval(&mut interpreter, "calls")), 0);

    eval(
        &mut interpreter,
        "(define-syntax one (syntax-rules () \
           ((_ a) a) \
           ((_ . rest) (syntax-error \"one operand\" rest))))",
    );
    let source = "(one 1 2)";
    let error = eval_error(&mut interpreter, source);
    assert_eq!(error.message(), "one operand");
    assert_eq!(irritant_texts(&interpreter, &error), ["(1 2)"]);
    assert_eq!(error.backtrace(), [at(Some(0..source.len()))]);

    error_about_form(
        &mut interpreter,
        "(syntax-error 1)",
        "malformed syntax-error",
        "(syntax-error 1)",
    );
}

/// R7RS tests/r7rs/4.3.scm:132-139.
const JABBERWOCKY: &str = "(define-syntax jabberwocky \
     (syntax-rules () \
       ((_ hatter) \
        (begin \
          (define march-hare 42) \
          (define-syntax hatter (syntax-rules () ((_) march-hare)))))))";

#[test]
fn a_macro_expanding_to_definitions_defines_where_it_is_used() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define-syntax def (syntax-rules () ((_ n v) (define n v))))",
    );
    assert_values(
        &mut interpreter,
        &[
            ("((lambda () (def v 2) v))", "2"),
            ("(def plain 5) plain", "5"),
        ],
    );
    error_about_form(&mut interpreter, "v", "unbound variable", "v");

    eval(&mut interpreter, JABBERWOCKY);
    assert_values(
        &mut interpreter,
        &[
            ("(jabberwocky mad-hatter) (mad-hatter)", "42"),
            // R7RS tests/r7rs/4.3.scm:162-172.
            (
                "(begin \
                   (define-syntax ffoo \
                     (syntax-rules () \
                       ((ffoo ff) \
                        (begin (define (ff x) (gg x)) (define (gg x) (* x x)))))) \
                   (ffoo ff) \
                   (ff 10))",
                "100",
            ),
        ],
    );
    error_about_form(
        &mut interpreter,
        "march-hare",
        "unbound variable",
        "march-hare",
    );
    // `getter` reads the inserted `march-hare` through the macro `hatter`
    // inserts, before the definition of it.
    eval(
        &mut interpreter,
        "(define-syntax jabberwocky-reversed \
           (syntax-rules () \
             ((_ hatter getter) \
              (begin \
                (define-syntax hatter (syntax-rules () ((_) march-hare))) \
                (define (getter) (hatter)) \
                (define march-hare 42)))))",
    );
    assert_values(
        &mut interpreter,
        &[(
            "(jabberwocky-reversed mad-hatter-2 get-hare) (get-hare)",
            "42",
        )],
    );
    // `get-in` reads the `march-hare` the expansion of `inner` defines,
    // though the expansion of `outer` defines its own after it.
    eval(
        &mut interpreter,
        "(define-syntax outer \
           (syntax-rules () \
             ((_ inner get-in get-out) \
              (begin \
                (define-syntax inner \
                  (syntax-rules () \
                    ((_ g) (begin (define (g) march-hare) (define march-hare 'from-inner))))) \
                (inner get-in) \
                (define (get-out) march-hare) \
                (define march-hare 'from-outer)))))",
    );
    assert_values(
        &mut interpreter,
        &[
            ("(outer in get-in get-out) (get-in)", "from-inner"),
            ("(get-out)", "from-outer"),
        ],
    );
    error_about_form(
        &mut interpreter,
        "march-hare",
        "unbound variable",
        "march-hare",
    );

    // A global the inserted variable names is assigned, whether its
    // definition ran before the use or comes earlier in the same form.
    for source in [
        "(define march-hare 1) (jabberwocky mad-hatter)",
        "(begin (define march-hare 1) (jabberwocky mad-hatter))",
    ] {
        let mut interpreter = Interpreter::new();
        eval(&mut interpreter, JABBERWOCKY);
        eval(&mut interpreter, source);
        assert_values(&mut interpreter, &[("march-hare", "42")]);
    }

    eval(
        &mut interpreter,
        "(define-syntax keep \
           (syntax-rules () ((_ get v) (begin (define tmp v) (define (get) tmp)))))",
    );
    assert_values(
        &mut interpreter,
        &[
            ("(keep get-one 1) (keep get-two 2) (get-one)", "1"),
            ("(get-two)", "2"),
        ],
    );
    error_about_form(&mut interpreter, "tmp", "unbound variable", "tmp");
    // `get` was compiled before the second definition of the same `tmp`.
    eval(
        &mut interpreter,
        "(define-syntax twice \
           (syntax-rules () \
             ((_ get) (begin (define tmp 1) (define (get) tmp) (define tmp 2)))))",
    );
    assert_values(&mut interpreter, &[("(twice get) (get)", "2")]);
    eval(
        &mut interpreter,
        "(define-syntax tmp (syntax-rules () ((_) 'keyword))) \
         (define-syntax define-tmp (syntax-rules () ((_) (define tmp 1))))",
    );
    assert_values(&mut interpreter, &[("(define-tmp) (tmp)", "keyword")]);
}

#[test]
fn the_latest_top_level_definition_wins() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    assert_values(
        &mut interpreter,
        &[
            (
                "(define-syntax m (syntax-rules () ((_) 'mac))) (define m 1) m",
                "1",
            ),
            (
                "(define n 1) (define-syntax n (syntax-rules () ((_) 'mac))) (n)",
                "mac",
            ),
            ("(define let 5) let", "5"),
            // A procedure compiled before a keyword is redefined keeps its
            // expansion.
            (
                "(define-syntax k (syntax-rules () ((_) 'old))) \
                 (define (old-k) (k)) \
                 (define-syntax k (syntax-rules () ((_) 'new))) \
                 (old-k)",
                "old",
            ),
            ("(k)", "new"),
            (
                "(define (old-if) (if #t 1 2)) \
                 (define-syntax if (syntax-rules () ((_ a b c) 'mac))) \
                 (old-if)",
                "1",
            ),
            ("(if #t 1 2)", "mac"),
        ],
    );
    // A native bound under a keyword's name makes the name a variable.
    import_natives(
        &mut interpreter,
        &mut (),
        &[
            Native::new(
                "when",
                Arity::Exactly(1),
                |_, _, arguments| Ok(arguments[0]),
            ),
            Native::new("k", Arity::Exactly(1), |_, _, arguments| Ok(arguments[0])),
        ],
    );
    assert_values(&mut interpreter, &[("(when 1)", "1"), ("(k 2)", "2")]);
}

#[test]
fn keywords_generalise_to_macros() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    eval(
        &mut interpreter,
        "(define-syntax m (syntax-rules () ((_) 'm)))",
    );
    error_about_form(&mut interpreter, "m", "keyword used as a variable", "m");
    error_about_form(
        &mut interpreter,
        "(set! m 1)",
        "keyword used as a variable",
        "m",
    );
    assert_values(&mut interpreter, &[("((lambda (m) (m 1)) add1)", "2")]);

    eval(
        &mut interpreter,
        "(define-syntax def (syntax-rules () ((_ n v) (define n v))))",
    );
    for source in ["(def def 1)", "((lambda () (def def 1) 2))"] {
        assert_raises_texts(
            &mut interpreter,
            source,
            "keyword defined where it is in use",
            &["def", "(define def 1)"],
        );
    }

    // The `self-def` a use inserts is not the keyword of the use.
    eval(
        &mut interpreter,
        "(define-syntax self-def (syntax-rules () ((_) (define self-def 1))))",
    );
    assert_values(
        &mut interpreter,
        &[(
            "(self-def) (self-def) ((lambda () (self-def) (self-def) 3))",
            "3",
        )],
    );

    // R7RS §5.4's body example: the use of `foo` decides where the
    // definitions end, so the body may not define `foo`.
    let error = eval_error(
        &mut interpreter,
        "(let-syntax \
             ((foo (syntax-rules () \
                     ((foo (proc args ...) body ...) \
                      (define proc (lambda (args ...) body ...)))))) \
           (let ((x 3)) \
             (foo (plus x y) (+ x y)) \
             (define foo x) \
             (plus foo x)))",
    );
    assert_eq!(error.message(), "keyword defined where it is in use");
    assert_eq!(
        irritant_texts(&interpreter, &error),
        ["foo", "(define foo x)"]
    );

    // §5.4: "Any use of a syntax keyword before its corresponding
    // definition is an error."
    let later = "(define-syntax later (syntax-rules () ((_) 1)))";
    for init in ["(later)", "(lambda () (later))"] {
        let source = format!("(let () (define x {init}) {later} x)");
        assert_raises_texts(
            &mut interpreter,
            &source,
            "keyword defined where it is in use",
            &["later", later],
        );
    }
    assert_values(
        &mut interpreter,
        &[(&format!("(let () {later} (define x (later)) x)"), "1")],
    );
}

#[test]
fn expansion_is_hygienic() {
    let mut interpreter = Interpreter::new();
    import_natives(
        &mut interpreter,
        &mut (),
        &[
            Native::new("odd?", Arity::Exactly(1), |_, _, arguments| {
                Ok(Value::Bool(as_fixnum(arguments[0]).rem_euclid(2) == 1))
            }),
            Native::new("even?", Arity::Exactly(1), |_, _, arguments| {
                Ok(Value::Bool(as_fixnum(arguments[0]).rem_euclid(2) == 0))
            }),
        ],
    );
    assert_values(
        &mut interpreter,
        &[
            // tests/r7rs/4.3.scm:3-11: the `if` the template inserts is the
            // core form, not the body's variable.
            (
                "(let-syntax \
                     ((when (syntax-rules () \
                              ((when test stmt1 stmt2 ...) \
                               (if test (begin stmt1 stmt2 ...)))))) \
                   (let ((if #t)) \
                     (when if (set! if 'now)) \
                     if))",
                "now",
            ),
            // tests/r7rs/4.3.scm:13-16: the `x` the template inserts is the
            // one where the macro was specified.
            (
                "(let ((x 'outer)) \
                   (let-syntax ((m (syntax-rules () ((m) x)))) \
                     (let ((x 'inner)) \
                       (m))))",
                "outer",
            ),
            // tests/r7rs/4.3.scm:18-35: the `temp`, `let` and `if` the
            // template inserts are not the body's variables.
            (
                "(letrec-syntax \
                     ((my-or (syntax-rules () \
                               ((my-or) #f) \
                               ((my-or e) e) \
                               ((my-or e1 e2 ...) \
                                (let ((temp e1)) (if temp temp (my-or e2 ...))))))) \
                   (let ((x #f) (y 7) (temp 8) (let odd?) (if even?)) \
                     (my-or x (let temp) (if y) y)))",
                "7",
            ),
            // tests/r7rs/4.3.scm:190-197: a literal matches an identifier
            // only when the two are the same identifier.
            (
                "(let-syntax \
                     ((m (syntax-rules () \
                           ((m x) (let-syntax \
                                      ((n (syntax-rules (k) \
                                            ((n x) 'bound-identifier=?) \
                                            ((n y) 'free-identifier=?)))) \
                                    (n z)))))) \
                   (m k))",
                "bound-identifier=?",
            ),
        ],
    );
}

#[test]
fn top_level_macros_survive_collection_and_release_old_definitions() {
    let mut interpreter = Interpreter::new();
    collecting_natives(&mut interpreter);
    let definition =
        "(define-syntax literals (syntax-rules () ((_) '(#(1 \"in a vector\") \"text\"))))";
    eval(&mut interpreter, definition);
    eval_collecting(&mut interpreter, "(churn)");
    assert_values(
        &mut interpreter,
        &[("(literals)", "(#(1 \"in a vector\") \"text\")")],
    );

    // A full collection frees the old definitions' literals.
    interpreter.collect();
    let once = interpreter.heap.census();
    for _ in 0..1000 {
        eval(&mut interpreter, definition);
    }
    interpreter.collect();
    let after = interpreter.heap.census();
    assert_eq!(after.pairs.live, once.pairs.live);
    assert_eq!(after.vectors.live, once.vectors.live);
    assert_eq!(after.strings.live, once.strings.live);
}

#[test]
fn expansion_leaves_the_symbol_table_alone() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define-syntax bind (syntax-rules () ((_ v) (let ((tmp v)) tmp))))",
    );
    eval(&mut interpreter, "(bind 1)");
    let size = interpreter.heap.symbol_count();
    for _ in 0..1000 {
        eval(&mut interpreter, "(bind 1)");
    }
    assert_eq!(interpreter.heap.symbol_count(), size);
}

#[test]
fn no_expander_identifier_reaches_a_value() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define-syntax ellipsis (syntax-rules () ((_) '(... ...)))) \
         (define-syntax quoted (syntax-rules () ((_) 'name)))",
    );
    let ellipsis = interpreter.heap.intern("...");
    let name = interpreter.heap.intern("name");
    let value = eval(&mut interpreter, "(ellipsis)");
    assert!(matches!(value, Value::Symbol(symbol) if symbol == ellipsis));
    let value = eval(&mut interpreter, "(quoted)");
    assert!(matches!(value, Value::Symbol(symbol) if symbol == name));

    eval(
        &mut interpreter,
        "(define-syntax bad-let (syntax-rules () ((_ v) (let ((v)) v))))",
    );
    error_about_form(
        &mut interpreter,
        "(bad-let x)",
        "malformed let",
        "(let ((x)) x)",
    );

    eval(
        &mut interpreter,
        "(define-syntax define-helper \
           (syntax-rules () ((_ get) (begin (define (helper) 1) (define (get) helper)))))",
    );
    let procedure = eval_written(&mut interpreter, "(define-helper get-helper) (get-helper)");
    insta::assert_snapshot!(procedure, @"#<procedure helper>");
}

#[test]
fn circular_macro_input_is_bounded() {
    let mut interpreter = Interpreter::new();
    eval(
        &mut interpreter,
        "(define-syntax m (syntax-rules () ((_ e ...) 'many))) \
         (define-syntax q (syntax-rules () ((_ e) 'e)))",
    );
    let error = eval_error(&mut interpreter, "(m . #0=(a . #0#))");
    assert_eq!(error.message(), "malformed m");
    let error = eval_error(&mut interpreter, "(let #0=((x 1) . #0#) x)");
    assert_eq!(error.message(), "malformed let");
    let pair = as_pair(eval(&mut interpreter, "(q #0=(1 . #0#))"));
    assert_eq!(as_pair(interpreter.heap.cdr(pair)), pair);
}

#[test]
fn an_inner_parameter_shadows_an_outer_one_while_its_clause_is_open() {
    let mut interpreter = Interpreter::new();
    eval(&mut interpreter, "(define y 'global)");
    for (source, expected) in [
        ("((lambda (x) ((lambda (x) x) 2)) 1)", "2"),
        // The outer `x` once the inner clause has closed.
        ("((lambda (x) ((lambda (x) x) 2) x) 1)", "1"),
        // A closure made under the inner `x` captures it.
        ("(((lambda (x) ((lambda (x) (lambda () x)) 7)) 1))", "7"),
        // A closure that captures the outer `x` and shadows it inside.
        ("(((lambda (x) (lambda () ((lambda (x) x) 5) x)) 1))", "1"),
        // A sibling clause sees the global once the first one closed.
        (
            "((lambda (x) ((lambda (y) y) 3) ((lambda (z) y) 4)) 1)",
            "global",
        ),
        // Three levels, the middle one shadowing the outer one.
        (
            "(((lambda (x y) ((lambda (x) ((lambda (z) (lambda () x)) 0)) y)) 1 2))",
            "2",
        ),
    ] {
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
    }
}

#[test]
fn a_parameter_named_by_a_core_keyword_shadows_the_core_form() {
    let mut interpreter = Interpreter::new();
    for (source, expected) in [
        ("((lambda (if) (if 1 2 3)) (lambda (a b c) c))", "3"),
        // The reader reads `'7` as `(quote 7)`.
        ("((lambda (quote) '7) (lambda (d) 8))", "8"),
        ("((lambda (begin) (begin 1 2)) (lambda (a b) a))", "1"),
        ("((lambda (set!) (set! 4 5)) (lambda (a b) b))", "5"),
        ("((lambda (lambda) (lambda 6 7)) (lambda (a b) b))", "7"),
        // A lambda inside the clause sees the parameter.
        (
            "((lambda (if) ((lambda (x) (if x 2 3)) 1)) (lambda (a b c) c))",
            "3",
        ),
        // `if` is the core form again once the clause has closed.
        (
            "((lambda (if) (if 1 2 3)) (lambda (a b c) c)) (if #f 1 2)",
            "2",
        ),
    ] {
        assert_eq!(
            eval_written(&mut interpreter, &format!("(begin {source})")),
            expected,
            "{source}"
        );
    }
}

#[test]
fn a_top_level_define_rebinds_a_keyword_as_a_variable() {
    for (source, expected) in [
        ("(define if add1) (if 41)", "42"),
        ("(define (if x) (add1 x)) (if 41)", "42"),
        // A form after the definition in the same `begin` sees the variable.
        ("(begin (define if add1) (if 41))", "42"),
        // A procedure compiled before the definition keeps the conditional.
        ("(define (f) (if #f 1 2)) (define if add1) (f)", "2"),
    ] {
        let mut interpreter = Interpreter::new();
        add1(&mut interpreter);
        assert_eq!(eval_written(&mut interpreter, source), expected, "{source}");
    }
}

#[test]
fn a_keyword_is_not_a_variable() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    for (source, keyword) in [
        ("if", "if"),
        ("(set! if 1)", "if"),
        ("(add1 lambda)", "lambda"),
    ] {
        error_about_form(
            &mut interpreter,
            source,
            "keyword used as a variable",
            keyword,
        );
    }
}

#[test]
fn a_definition_cannot_rebind_a_keyword_its_own_meaning_depends_on() {
    let mut interpreter = Interpreter::new();
    for (source, keyword, definition) in [
        ("(define define 3)", "define", "(define define 3)"),
        ("(begin (define begin 1))", "begin", "(define begin 1)"),
        (
            "(define if (lambda (x) (if x 1 2)))",
            "if",
            "(define if (lambda (x) (if x 1 2)))",
        ),
    ] {
        assert_raises_texts(
            &mut interpreter,
            source,
            "keyword defined where it is in use",
            &[keyword, definition],
        );
    }
    let value = eval(&mut interpreter, "(define x (if #t 1 2)) (begin x)");
    assert_eq!(as_fixnum(value), 1);
}

#[test]
fn a_keyword_whose_definition_never_ran_stays_the_core_form() {
    let mut interpreter = Interpreter::new();
    add1(&mut interpreter);
    eval_error(&mut interpreter, "(begin (undefined) (define if add1))");
    assert_eq!(as_fixnum(eval(&mut interpreter, "(if #t 1 2)")), 1);
}
