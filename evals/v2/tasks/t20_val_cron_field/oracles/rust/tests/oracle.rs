use t20_val_cron_field::expand_cron_field;

#[test]
fn t20_cron() {
    assert_eq!(expand_cron_field("*/15", 0, 59), vec![0, 15, 30, 45]);
    assert_eq!(expand_cron_field("5,1-3,2", 0, 10), vec![1, 2, 3, 5]);
    assert_eq!(expand_cron_field("*/0", 0, 59), Vec::<i64>::new());
    assert_eq!(expand_cron_field("60", 0, 59), Vec::<i64>::new());
}
