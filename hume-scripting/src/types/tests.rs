use super::LeadingParams;

/// The pane always leads: a one-parameter procedure gets the pane, never
/// the count.
#[test]
fn a_procedure_is_passed_that_prefix_of_pane_first_and_second() {
    let all = ["pane", "first", "second"];
    for count in 0..=3u8 {
        assert_eq!(
            LeadingParams::for_test(count).leading("pane", "first", "second"),
            all[..usize::from(count)],
            "{count} params"
        );
    }
}

#[test]
fn a_procedure_with_a_rest_parameter_is_passed_all_three() {
    let params = LeadingParams::of(1, true).expect("one required parameter fits");
    assert_eq!(params.leading(1, 2, 3), [1, 2, 3]);
}
