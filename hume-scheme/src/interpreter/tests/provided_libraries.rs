//! The libraries HUME provides, and how loaded libraries live.

use super::environments::environment_of;
use super::*;
use crate::testing::{SRFI_128_NAMES, assert_raises, serve_libraries};

#[test]
fn a_loaded_library_survives_a_collection_when_nothing_else_holds_it() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[(
            "(kept)",
            "(define-library (kept) (export value) (import (scheme base)) \
             (begin (define value (list 1 2))))",
        )],
    );
    eval(&mut interpreter, "(eval 'value (environment '(kept)))");
    assert_eq!(interpreter.top.libraries.stats.loads, 1);
    let loaded: Vec<EnvironmentHandle> = interpreter.top.libraries.environments().collect();

    interpreter.collect();
    assert_values(
        &mut interpreter,
        &[("(eval 'value (environment '(kept)))", "(1 2)")],
    );
    assert_eq!(interpreter.top.libraries.stats.loads, 1);
    let again: Vec<EnvironmentHandle> = interpreter.top.libraries.environments().collect();
    assert_eq!(again, loaded);
}

#[test]
fn a_provided_library_never_reaches_the_resolver() {
    let mut interpreter = Interpreter::new();
    let calls = serve_libraries(&mut interpreter, &[]);
    assert_values(
        &mut interpreter,
        &[
            ("(import (srfi 128)) (comparator? 1)", "#f"),
            ("(cond-expand ((library (srfi 128)) 'y) (else 'n))", "y"),
            ("(cond-expand ((library (srfi 129)) 'y) (else 'n))", "n"),
        ],
    );
    assert_eq!(*calls.borrow(), ["(srfi 129)"]);
    assert_program_raises(
        &mut interpreter,
        "(import (srfi 2))",
        "unknown library",
        &["(srfi 2)", "\"no library (srfi 2)\""],
    );
    assert_eq!(*calls.borrow(), ["(srfi 129)", "(srfi 2)"]);
    run(&mut interpreter, "(import (srfi 128))");
    assert_eq!(calls.borrow().len(), 2);
}

#[test]
fn importing_srfi_1_never_asks_the_resolver() {
    let mut interpreter = Interpreter::new();
    let calls = serve_libraries(&mut interpreter, &[]);
    assert_values(
        &mut interpreter,
        &[("(cond-expand ((library (srfi 1)) 'y) (else 'n))", "y")],
    );
    assert_programs(
        &mut interpreter,
        &[("(import (scheme base) (srfi 1)) (iota 3)", "(0 1 2)")],
    );
    run(&mut interpreter, "(import (srfi 1))");
    assert!(calls.borrow().is_empty());
}

#[test]
fn the_procedures_of_srfi_1_are_bound_only_by_importing_it() {
    let mut interpreter = Interpreter::new();
    for name in ["first", "iota", "xcons", "take", "zip"] {
        assert_raises(&mut interpreter, name, "unbound variable", &[name]);
        assert_program_raises(
            &mut interpreter,
            &format!("(import (scheme base)) {name}"),
            "unbound variable",
            &[name],
        );
        assert_programs(
            &mut interpreter,
            &[(
                &format!("(import (scheme base) (srfi 1)) (procedure? {name})"),
                "#t",
            )],
        );
    }
}

#[test]
fn srfi_1_exports_the_standard_bindings_it_shares() {
    let mut interpreter = Interpreter::new();
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (scheme base) (scheme cxr) (srfi 1)) (list (car '(1 2)) (caddr '(1 2 3)))",
                "(1 3)",
            ),
            (
                "(import (scheme base) (prefix (srfi 1) s:)) (list (eq? s:map map) (eq? s:car car))",
                "(#t #t)",
            ),
            (
                "(import (scheme base) (scheme cxr) (prefix (srfi 1) s:)) (eq? s:cdddar cdddar)",
                "#t",
            ),
        ],
    );
}

#[test]
fn a_shared_name_of_srfi_1_keeps_its_op_through_the_import() {
    let mut interpreter = Interpreter::new();
    let ops = |interpreter: &mut Interpreter, imports: &str, name: &str| {
        let environment = environment_of(interpreter, &format!("(environment {imports})"));
        let code = instructions(
            interpreter,
            environment,
            &format!("(lambda (p) ({name} p))"),
        );
        let ops: Vec<InlineOp> = code
            .iter()
            .filter_map(|&instr| computed_op(instr))
            .collect();
        assert!(
            !code
                .iter()
                .any(|instr| matches!(instr, Instr::Call { .. } | Instr::TailCall { .. })),
            "{name}: {code:?}"
        );
        ops
    };
    let direct = ops(&mut interpreter, "'(scheme base)", "car");
    assert_eq!(direct, [InlineOp::Unary(UnaryOp::Car)]);
    assert_eq!(
        ops(
            &mut interpreter,
            "'(only (scheme base) lambda) '(prefix (srfi 1) s:)",
            "s:car"
        ),
        direct
    );
    assert_eq!(
        ops(
            &mut interpreter,
            "'(only (scheme base) lambda) '(srfi 1)",
            "car"
        ),
        direct
    );
}

#[test]
fn a_provided_library_is_found_with_no_resolver() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[("(cond-expand ((library (srfi 128)) 'y) (else 'n))", "y")],
    );
    run(&mut interpreter, "(import (srfi 128))");
}

#[test]
fn provided_names_are_bound_only_by_importing_their_library() {
    let mut interpreter = Interpreter::new();
    let procedures: Vec<&str> = SRFI_128_NAMES
        .iter()
        .copied()
        .filter(|name| !["hash-bound", "hash-salt", "comparator-if<=>"].contains(name))
        .collect();
    for name in SRFI_128_NAMES {
        assert_raises(&mut interpreter, name, "unbound variable", &[name]);
        assert_program_raises(
            &mut interpreter,
            &format!("(import (scheme base)) {name}"),
            "unbound variable",
            &[name],
        );
    }
    for name in &procedures {
        let source = format!("(import (scheme base) (srfi 128)) (procedure? {name})");
        assert_programs(&mut interpreter, &[(&source, "#t")]);
    }
    let only = format!("(only (srfi 128) {})", SRFI_128_NAMES.join(" "));
    assert_programs(
        &mut interpreter,
        &[(
            &format!("(import (scheme base) {only}) (list (hash-bound) (comparator? =?))"),
            "(4294967296 #f)",
        )],
    );
    eval(&mut interpreter, &format!("(import {only})"));
    for name in &procedures {
        assert_values(&mut interpreter, &[(&format!("(procedure? {name})"), "#t")]);
    }
}

#[test]
fn the_syntax_of_a_provided_library_imports_like_its_procedures() {
    let mut interpreter = Interpreter::new();
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (scheme base) (srfi 128)) (hash-bound)",
                "4294967296",
            ),
            (
                "(import (scheme base) (only (srfi 128) hash-salt)) (hash-salt)",
                "0",
            ),
            (
                "(import (scheme base) (prefix (srfi 128) s:)) (list (s:hash-bound) (s:hash-salt))",
                "(4294967296 0)",
            ),
            (
                "(import (scheme base) (rename (srfi 128) (hash-bound bound))) (bound)",
                "4294967296",
            ),
            (
                "(import (scheme base) (prefix (only (srfi 128) comparator-if<=>) s:)) \
                 (s:comparator-if<=> 1 2 'lt 'eq 'gt)",
                "lt",
            ),
        ],
    );
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base) (only (srfi 128) hash-salt)) (hash-bound)",
        "unbound variable",
        &["hash-bound"],
    );
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base) (except (srfi 128) hash-bound)) (hash-bound)",
        "unbound variable",
        &["hash-bound"],
    );
}

#[test]
fn a_provided_library_imports_like_any_other() {
    let mut interpreter = Interpreter::new();
    assert_programs(
        &mut interpreter,
        &[(
            "(import (scheme base) (srfi 128) (srfi 128)) (comparator? 1)",
            "#f",
        )],
    );
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base) (only (srfi 128) make-comparator)) (comparator? 1)",
        "unbound variable",
        &["comparator?"],
    );
    assert_programs(
        &mut interpreter,
        &[(
            "(import (scheme base) (rename (only (srfi 128) comparator?) (comparator? c?))) \
             (c? 1)",
            "#f",
        )],
    );
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base) (only (srfi 128) no-such-name))",
        "identifier not in import set",
        &["no-such-name", "(srfi 128)"],
    );
}

#[test]
fn the_hashmap_library_is_provided_beside_the_other_two_that_share_a_name() {
    let mut interpreter = Interpreter::new();
    let calls = serve_libraries(&mut interpreter, &[]);
    assert_values(
        &mut interpreter,
        &[
            (
                "(cond-expand ((library (srfi 146 hash)) 'y) (else 'n))",
                "y",
            ),
            ("(import (srfi 146 hash)) (hashmap? 1)", "#f"),
        ],
    );
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (scheme base) (srfi 128) (srfi 146) (srfi 146 hash))
                 (list (comparator? 1) (mapping? 1) (hashmap? 1))",
                "(#f #f #f)",
            ),
            (
                "(import (scheme base) (srfi 146 hash) (srfi 146) (srfi 128))
                 (hashmap-size (hashmap (make-default-comparator) 'a 1))",
                "1",
            ),
        ],
    );
    assert!(calls.borrow().is_empty());
}

#[test]
fn the_four_provided_libraries_import_together_with_no_resolver_call() {
    let mut interpreter = Interpreter::new();
    let calls = serve_libraries(&mut interpreter, &[]);
    assert_values(
        &mut interpreter,
        &[
            ("(cond-expand ((library (srfi 113)) 'y) (else 'n))", "y"),
            (
                "(cond-expand ((library (srfi 146 hash)) 'y) (else 'n))",
                "y",
            ),
        ],
    );
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (scheme base) (srfi 128) (srfi 146) (srfi 146 hash) (srfi 113))
                 (list (comparator? 1) (mapping? 1) (hashmap? 1) (set? 1) (bag? 1))",
                "(#f #f #f #f #f)",
            ),
            (
                "(import (scheme base) (srfi 113) (srfi 146 hash) (srfi 146) (srfi 128))
                 (bag-size (bag (make-default-comparator) 'a 'a))",
                "2",
            ),
        ],
    );
    assert!(calls.borrow().is_empty());
}

#[test]
fn a_fresh_evaluation_binds_none_of_the_provided_names() {
    let mut interpreter = Interpreter::new();
    for name in [
        "mapping",
        "set",
        "bag",
        "make-comparator",
        "comparator-if<=>",
        "bag-sum",
    ] {
        assert_raises(&mut interpreter, name, "unbound variable", &[name]);
    }
}
