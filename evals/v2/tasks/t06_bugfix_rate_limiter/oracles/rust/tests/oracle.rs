use t06_bugfix_rate_limiter::{consume_bucket, BucketStep};

#[test]
fn t06_bucket() {
    assert_eq!(consume_bucket(5, 10, 4, 5, 3), BucketStep { allowed: true, remaining: 7 });
    assert_eq!(consume_bucket(2, 10, 1, 0, 5), BucketStep { allowed: false, remaining: 2 });
    assert_eq!(consume_bucket(5, 10, 2, -3, 2), BucketStep { allowed: true, remaining: 3 });
    assert_eq!(consume_bucket(5, 10, 1, 0, 0), BucketStep { allowed: false, remaining: 5 });
}
