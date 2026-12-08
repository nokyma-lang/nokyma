from split import split_cents


def test_split_cents() -> None:
    assert split_cents(100, 3) == [34, 33, 33]
    assert split_cents(5, 3) == [2, 2, 1]
    assert split_cents(100, 0) == []
    assert split_cents(-10, 2) == []
