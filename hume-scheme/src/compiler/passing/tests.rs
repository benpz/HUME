use super::*;

#[test]
fn a_jump_stages_an_argument_only_when_an_operand_still_uses_its_parameter() {
    use Passed::{Direct, Kept, Staged};
    let read = |operand, parameter| Use {
        operand,
        parameter,
        assigns: false,
    };
    // `(loop (+ i 1) (+ acc i))`: the second operand reads the first
    // parameter.
    let later_reads = [read(1, 0)];
    assert_eq!(
        passing(2, |_| false, &later_reads, false),
        [(0, Staged), (1, Direct)]
    );
    assert_eq!(
        passing(2, |_| false, &later_reads, true),
        [(1, Direct), (0, Direct)]
    );
    // `(loop b a)`: each operand reads the other's parameter.
    let swap = [read(0, 1), read(1, 0)];
    assert_eq!(
        passing(2, |_| false, &swap, true),
        [(0, Staged), (1, Direct)]
    );
    // `(loop b c a)`: one temporary opens the ring. Once the first operand
    // has read `b`, the second may write it, and then the third `c`.
    let ring = [read(0, 1), read(1, 2), read(2, 0)];
    assert_eq!(
        passing(3, |_| false, &ring, true),
        [(0, Staged), (1, Direct), (2, Direct)]
    );
    // `(loop i (+ acc i))`: the first operand is its parameter, which a
    // read leaves as it is and an assignment does not.
    assert_eq!(
        passing(2, |position| position == 0, &later_reads, false),
        [(0, Kept), (1, Direct)]
    );
    let later_assigns = [Use {
        operand: 1,
        parameter: 0,
        assigns: true,
    }];
    assert_eq!(
        passing(2, |position| position == 0, &later_assigns, false),
        [(0, Staged), (1, Direct)]
    );
}
