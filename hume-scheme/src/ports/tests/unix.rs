use super::*;

#[test]
fn a_port_over_a_file_that_is_not_regular_may_wait() {
    let mut interpreter = Interpreter::new();
    assert_values(
        &mut interpreter,
        &[
            (
                "(let ((p (open-input-file \"/dev/null\"))) \
                   (list (char-ready? p) (eof-object? (read-char p)) (char-ready? p)))",
                "(#f #t #t)",
            ),
            (
                "(let ((p (open-binary-input-file \"/dev/null\"))) \
                   (list (u8-ready? p) (eof-object? (read-u8 p)) (u8-ready? p)))",
                "(#f #t #t)",
            ),
        ],
    );
}
