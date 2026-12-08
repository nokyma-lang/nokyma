from intervals import Interval, merge_intervals


def test_merge_intervals() -> None:
    res = merge_intervals([Interval(8, 10), Interval(1, 3), Interval(3, 5), Interval(2, 4)])
    assert res == [Interval(1, 5), Interval(8, 10)]
