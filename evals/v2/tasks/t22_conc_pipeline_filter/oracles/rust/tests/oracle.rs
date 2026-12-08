use t22_conc_pipeline_filter::run_even_double_pipeline;

#[test]
fn t22_pipeline() {
    assert_eq!(run_even_double_pipeline(&[1, 2, 3, 4, 5, 6], 2), 24);
    assert_eq!(run_even_double_pipeline(&[1, 3, 5], 1), 0);
}
