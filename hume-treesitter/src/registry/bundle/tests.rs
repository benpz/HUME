use super::*;

/// A grammar loads only with an ABI in `GRAMMAR_ABI`, both ends included.
#[test]
fn require_abi_accepts_the_supported_range_and_refuses_either_side() {
    let (min, max) = (*GRAMMAR_ABI.start(), *GRAMMAR_ABI.end());
    assert!(require_abi("zlang", min).is_ok());
    assert!(require_abi("zlang", max).is_ok());
    for abi in [min - 1, max + 1] {
        assert!(
            matches!(
                require_abi("zlang", abi),
                Err(RegisterError::AbiIncompatible { ref name, abi: got })
                    if name == "zlang" && got == abi
            ),
            "ABI {abi} must be refused"
        );
    }
}
