//! R7RS programs: their imports, their values and their errors.

use super::*;
use crate::testing::{TestHost, assert_raises, serve_libraries};

#[test]
fn standard_bindings_are_shared_between_libraries() {
    let mut interpreter = Interpreter::new();
    assert_programs(
        &mut interpreter,
        &[
            ("(import (scheme base) (scheme r5rs)) (car '(1 2))", "1"),
            (
                "(import (scheme lazy) (scheme r5rs)) (force (delay 3))",
                "3",
            ),
            (
                "(import (scheme base) (scheme r5rs) (scheme eval) (scheme load)) \
                 (eval '(* 2 3) (environment '(scheme base)))",
                "6",
            ),
        ],
    );
}

#[test]
fn a_program_starts_empty() {
    let mut interpreter = Interpreter::new();
    let prefixed = "(import (prefix (scheme base) b:)) ";
    assert_programs(
        &mut interpreter,
        &[
            (&format!("{prefixed}(b:car (b:quote (1 2)))"), "1"),
            (&format!("{prefixed}(b:cond (b:else 7))"), "7"),
        ],
    );
    for (form, name) in [("(car 1)", "car"), ("'x", "quote")] {
        assert_program_raises(
            &mut interpreter,
            &format!("{prefixed}{form}"),
            "unbound variable",
            &[name],
        );
    }
    assert_program_raises(
        &mut interpreter,
        "(import (only (scheme base) car)) (if 1 2 3)",
        "unbound variable",
        &["if"],
    );
}

#[test]
fn imports_are_immutable_in_a_program() {
    let mut interpreter = Interpreter::new();
    for form in [
        "(set! car cdr)",
        "(define car 1)",
        "(define-syntax car (syntax-rules ()))",
    ] {
        assert_program_raises(
            &mut interpreter,
            &format!("(import (scheme base)) {form}"),
            "immutable binding",
            &["car"],
        );
    }
    for name in ["else", "_", "..."] {
        assert_program_raises(
            &mut interpreter,
            &format!("(import (scheme base)) {name}"),
            "keyword used as a variable",
            &[name],
        );
    }
}

/// R7RS §5.2: "it is an error ... to redefine or mutate an imported
/// binding with a definition or with set!, or to refer to an identifier
/// before it is imported". An import of a name a library already defined
/// or referenced raises an error of its own.
#[test]
fn an_import_of_a_name_used_before_it_raises() {
    let mut interpreter = Interpreter::new();
    serve_libraries(
        &mut interpreter,
        &[
            (
                "(defined)",
                "(define-library (defined) (export) (import (only (scheme base) define)) \
                 (begin (define car 1)) (import (only (scheme base) car)))",
            ),
            (
                "(referenced)",
                "(define-library (referenced) (export) (import (only (scheme base) define)) \
                 (begin (define (f) car)) (import (only (scheme base) car)))",
            ),
        ],
    );
    for library in ["(defined)", "(referenced)"] {
        assert_program_raises(
            &mut interpreter,
            &format!("(import {library})"),
            "identifier used before its import",
            &["car"],
        );
    }
}

#[test]
fn an_identifier_is_imported_once() {
    let mut interpreter = Interpreter::new();
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base) (rename (only (scheme base) cdr) (cdr car)))",
        "identifier imported twice",
        &["car"],
    );
    run(
        &mut interpreter,
        "(import (scheme base) (only (scheme base) car))",
    );
    for set in [
        "(rename (scheme base) (- +))",
        "(only (rename (scheme base) (- +)) +)",
    ] {
        assert_program_raises(
            &mut interpreter,
            &format!("(import {set})"),
            "identifier imported twice",
            &["+"],
        );
    }
    assert_programs(
        &mut interpreter,
        &[
            (
                "(import (except (rename (scheme base) (- +)) +) (only (scheme base) car)) \
                 (car '(1 2))",
                "1",
            ),
            (
                "(import (rename (scheme base) (car cdr) (cdr car))) (car '(1 2))",
                "(2)",
            ),
        ],
    );
}

#[test]
fn rewrites_reach_standard_procedures_in_a_program() {
    let mut interpreter = Interpreter::new();
    let program = |imports: &str| {
        format!(
            "(import (only (scheme base) {imports})) \
             (define (cons a b) 'mine) `(1 ,(+ 0 2))"
        )
    };
    assert_programs(
        &mut interpreter,
        &[
            (&program("quasiquote unquote define quote +"), "(1 2)"),
            (
                &program("quasiquote define quote +"),
                "(1 (unquote (+ 0 2)))",
            ),
        ],
    );
}

#[test]
fn feature_requirements_need_no_imports() {
    let mut interpreter = Interpreter::new();
    let value = run(
        &mut interpreter,
        "(import (only (scheme base) cond-expand define +)) \
         (cond-expand ((not no-such-feature) (define a 1))) \
         (cond-expand ((library (scheme base)) (define b 2))) \
         (define library 1) (define not 2) \
         (cond-expand ((library (scheme base)) (define c 3))) \
         (cond-expand ((not no-such-feature) (define d 4))) \
         (+ a b c d)",
    );
    assert_eq!(written(&interpreter, value), "10");
}

#[test]
fn a_program_has_its_shape() {
    let mut interpreter = Interpreter::new();
    for source in [
        "",
        "   ; nothing\n",
        "(define x 1)",
        "1 (import (scheme base))",
    ] {
        assert_program_raises(
            &mut interpreter,
            source,
            "program has no import declaration",
            &[],
        );
    }
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base)) (define x 1) (import (scheme cxr))",
        "import declaration after the start of a program",
        &["(import (scheme cxr))"],
    );
    assert_program_raises(
        &mut interpreter,
        "(import (scheme base)) 1 (import)",
        "malformed import",
        &["(import)"],
    );
    assert_programs(
        &mut interpreter,
        &[
            ("(import (scheme base)) 1 2 (+ 1 2)", "3"),
            (
                "(import (scheme base)) (import (scheme cxr)) (define x 1) x",
                "1",
            ),
        ],
    );
    let value = run(
        &mut interpreter,
        "(import (scheme base)) (import (scheme cxr))",
    );
    assert!(matches!(value, Value::Unspecified));
}

/// A form headed by `import` is an import declaration only where one may
/// be and while its environment binds no `import`. R7RS §7.1.6: "⟨program⟩
/// −→ ⟨import declaration⟩+ ⟨command or definition⟩+", and `import` is no
/// reserved identifier, so a program may call a procedure it names so.
#[test]
fn a_procedure_named_import_is_called() {
    const DEFINE: &str = "(define (import x) (list 'called x))";
    let mut interpreter = Interpreter::new();
    eval(&mut interpreter, DEFINE);
    assert_values(&mut interpreter, &[("(import 5)", "(called 5)")]);
    let mut interpreter = Interpreter::new();
    assert_programs(
        &mut interpreter,
        &[(
            &format!("(import (scheme base)) {DEFINE} (import 5)"),
            "(called 5)",
        )],
    );
}

#[test]
fn a_program_keeps_its_definitions_to_itself() {
    let mut interpreter = Interpreter::new();
    run(
        &mut interpreter,
        "(import (scheme base)) (define mine 1) (define-syntax my-macro (syntax-rules () ((_) 2)))",
    );
    for (source, name) in [("mine", "mine"), ("(my-macro)", "my-macro")] {
        assert_raises(&mut interpreter, source, "unbound variable", &[name]);
        assert_program_raises(
            &mut interpreter,
            &format!("(import (scheme base)) {source}"),
            "unbound variable",
            &[name],
        );
    }
}

/// How many locations, closures and pairs are live after a collection.
fn live_counts(interpreter: &mut Interpreter) -> (usize, usize, usize) {
    interpreter.collect();
    let census = interpreter.heap.census();
    (
        interpreter.heap.locations().live(),
        census.closures.live,
        census.pairs.live,
    )
}

#[test]
fn a_program_leaves_nothing_behind() {
    let program = "(import (scheme base)) (define (double n) (* n 2)) (define items (list 1 2 3)) \
                   (double (car items))";
    let mut interpreter = Interpreter::new();
    run(&mut interpreter, program);
    let baseline = live_counts(&mut interpreter);
    for _ in 0..1000 {
        run(&mut interpreter, program);
    }
    assert_eq!(live_counts(&mut interpreter), baseline);

    let escaping = run(
        &mut interpreter,
        "(import (scheme base)) (define x (list 41)) (lambda () (car x))",
    );
    let escaping = interpreter.root(escaping);
    let held = live_counts(&mut interpreter);
    assert!(held > baseline);
    let value = *interpreter
        .call(&mut (), &escaping, &[])
        .expect("the procedure reads its variable")
        .get();
    assert_eq!(written(&interpreter, value), "41");
    drop(escaping);
    assert_eq!(live_counts(&mut interpreter), baseline);
}

#[test]
fn a_program_macro_survives_a_collection() {
    let mut interpreter = Interpreter::new();
    let collections = interpreter.heap.stats.collections;
    let value = run(
        &mut interpreter,
        "(import (scheme base)) \
         (define-syntax twice (syntax-rules () ((_ x) (list x x)))) \
         (define v 5) \
         (define (spin n) (if (= n 0) 'done (begin (make-vector 10000 0) (spin (- n 1))))) \
         (spin 500) \
         (twice v)",
    );
    assert!(interpreter.heap.stats.collections > collections);
    assert_eq!(written(&interpreter, value), "(5 5)");
}

/// `(example grid)` as R7RS §5.6.2 writes it.
const EXAMPLE_GRID: &str = "(define-library (example grid)
  (export make rows cols ref each
          (rename put! set!))
  (import (scheme base))
  (begin
    ;; Create an NxM grid.
    (define (make n m)
      (let ((grid (make-vector n)))
        (do ((i 0 (+ i 1)))
            ((= i n) grid)
          (let ((v (make-vector m #false)))
            (vector-set! grid i v)))))
    (define (rows grid)
      (vector-length grid))
    (define (cols grid)
      (vector-length (vector-ref grid 0)))
    ;; Return #false if out of range.
    (define (ref grid n m)
      (and (< -1 n (rows grid))
           (< -1 m (cols grid))
           (vector-ref (vector-ref grid n) m)))
    (define (put! grid n m v)
      (vector-set! (vector-ref grid n) m v))
    (define (each grid proc)
      (do ((j 0 (+ j 1)))
          ((= j (rows grid)))
        (do ((k 0 (+ k 1)))
            ((= k (cols grid)))
          (proc j k (ref grid j k)))))))";

/// `(example life)` as R7RS §5.6.2 writes it.
const EXAMPLE_LIFE: &str = r#"(define-library (example life)
  (export life)
  (import (except (scheme base) set!)
          (scheme write)
          (example grid))
  (begin
    (define (life-count grid i j)
      (define (count i j)
        (if (ref grid i j) 1 0))
      (+ (count (- i 1) (- j 1))
         (count (- i 1) j)
         (count (- i 1) (+ j 1))
         (count i (- j 1))
         (count i (+ j 1))
         (count (+ i 1) (- j 1))
         (count (+ i 1) j)
         (count (+ i 1) (+ j 1))))
    (define (life-alive? grid i j)
      (case (life-count grid i j)
        ((3) #true)
        ((2) (ref grid i j))
        (else #false)))
    (define (life-print grid)
      (display "\x1B;[1H\x1B;[J") ; clear vt100
      (each grid
       (lambda (i j v)
         (display (if v "*" " "))
         (when (= j (- (cols grid) 1))
           (newline)))))
    (define (life grid iterations)
      (do ((i 0 (+ i 1))
           (grid0 grid grid1)
           (grid1 (make (rows grid) (cols grid))
                  grid0))
          ((= i iterations))
        (each grid0
         (lambda (j k v)
           (let ((a (life-alive? grid0 j k)))
             (set! grid1 j k a))))
        (life-print grid1)))))"#;

#[test]
fn the_report_example_runs() {
    let host = TestHost::default();
    let mut interpreter = Interpreter::with_host(host.clone());
    serve_libraries(
        &mut interpreter,
        &[
            ("(example grid)", EXAMPLE_GRID),
            ("(example life)", EXAMPLE_LIFE),
        ],
    );
    let cells = run(
        &mut interpreter,
        ";; Main program.
         (import (scheme base)
                 (only (example life) life)
                 (rename (prefix (example grid) grid-)
                         (grid-make make-grid)))
         ;; Initialize a grid with a glider.
         (define grid (make-grid 24 24))
         (grid-set! grid 1 1 #true)
         (grid-set! grid 2 2 #true)
         (grid-set! grid 3 0 #true)
         (grid-set! grid 3 1 #true)
         (grid-set! grid 3 2 #true)
         (life grid 4)
         (define cells '())
         (do ((i 0 (+ i 1))) ((= i 24))
           (do ((j 0 (+ j 1))) ((= j 24))
             (if (grid-ref grid i j) (set! cells (cons (list i j) cells)))))
         (reverse cells)",
    );
    // `life` swaps its two grids each generation, so after an even count the
    // program's own grid holds the last one. Every four generations a
    // glider takes its first shape again, one row down and one column right:
    // the cells of `.X.`, `..X`, `XXX` at rows 1 to 3 and columns 0 to 2 move
    // to rows 2 to 4 and columns 1 to 3.
    assert_eq!(
        written(&interpreter, cells),
        "((2 2) (3 3) (4 1) (4 2) (4 3))"
    );
    // Conway's rule on the start `(1 1) (2 2) (3 0) (3 1) (3 2)`, one cell
    // list per generation, as (row column).
    let generations: [&[(usize, usize)]; 4] = [
        &[(2, 0), (2, 2), (3, 1), (3, 2), (4, 1)],
        &[(2, 2), (3, 0), (3, 2), (4, 1), (4, 2)],
        &[(2, 1), (3, 2), (3, 3), (4, 1), (4, 2)],
        &[(2, 2), (3, 3), (4, 1), (4, 2), (4, 3)],
    ];
    let expected: String = generations
        .iter()
        .map(|live| {
            let rows: String = (0..24)
                .map(|row| {
                    let line: String = (0..24)
                        .map(|column| {
                            if live.contains(&(row, column)) {
                                '*'
                            } else {
                                ' '
                            }
                        })
                        .collect();
                    format!("{line}\n")
                })
                .collect();
            format!("\x1B[1H\x1B[J{rows}")
        })
        .collect();
    assert_eq!(host.output.text(), expected);
}
