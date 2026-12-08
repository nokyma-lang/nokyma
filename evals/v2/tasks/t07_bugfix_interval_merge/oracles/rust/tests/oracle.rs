use t07_bugfix_interval_merge::{merge_intervals, Interval};

#[test]
fn t07_merge() {
    let res = merge_intervals(&[
        Interval { start: 8, end: 10 },
        Interval { start: 1, end: 3 },
        Interval { start: 3, end: 5 },
        Interval { start: 2, end: 4 },
    ]);
    assert_eq!(res, vec![Interval { start: 1, end: 5 }, Interval { start: 8, end: 10 }]);
}
