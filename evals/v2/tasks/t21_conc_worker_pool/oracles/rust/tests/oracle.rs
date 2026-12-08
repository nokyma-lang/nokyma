use t21_conc_worker_pool::parallel_square_sum;

#[test]
fn t21_pool() {
    assert_eq!(parallel_square_sum(&[1, 2, 3, 4, 5, 6], 3, 2), 91);
    assert_eq!(parallel_square_sum(&[], 2, 2), 0);
}
