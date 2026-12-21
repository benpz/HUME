use super::*;

#[test]
fn no_keywords_are_an_untyped_count_without_extend() {
    assert_eq!(call_keywords(None, None), (Count::UNTYPED, false));
}

#[test]
fn a_count_and_an_extend_flag_are_read_together_or_alone() {
    assert_eq!(call_keywords(Some(3), None), (Count::typed(3), false));
    assert_eq!(call_keywords(None, Some(true)), (Count::UNTYPED, true));
    assert_eq!(call_keywords(Some(3), Some(true)), (Count::typed(3), true));
    assert_eq!(
        call_keywords(Some(3), Some(false)),
        (Count::typed(3), false)
    );
}

/// Zero is the script spelling of "no count typed", as a command's
/// procedure reads it.
#[test]
fn a_count_of_zero_is_the_untyped_count() {
    assert_eq!(call_keywords(Some(0), None), (Count::UNTYPED, false));
}

/// A script can pass any integer, so a count clamps to the ceiling the
/// keyboard's own count stops at.
#[test]
fn a_huge_count_is_clamped_as_a_typed_one_is() {
    let (count, _) = call_keywords(Some(usize::MAX), None);
    assert_eq!(count.get(), Count::MAX);
    assert!(count.is_typed());
}
