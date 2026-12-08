from backoff import backoff_schedule


def test_backoff() -> None:
    assert backoff_schedule(100, 500, 6, 1200) == [100, 200, 400, 500]
    assert backoff_schedule(0, 500, 3, 1000) == []
    assert backoff_schedule(500, 100, 3, 1000) == []
