from bucket import BucketStep, consume_bucket


def test_bucket() -> None:
    assert consume_bucket(5, 10, 4, 5, 3) == BucketStep(True, 7)
    assert consume_bucket(2, 10, 1, 0, 5) == BucketStep(False, 2)
    assert consume_bucket(5, 10, 2, -3, 2) == BucketStep(True, 3)
    assert consume_bucket(5, 10, 1, 0, 0) == BucketStep(False, 5)
