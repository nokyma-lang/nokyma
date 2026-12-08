from pagination import PageMeta, paginate


def test_pagination() -> None:
    assert paginate(45, 2, 20) == PageMeta(2, 20, 3, 20, True, True)
    assert paginate(45, 99, 500) == PageMeta(1, 100, 1, 0, False, False)
    assert paginate(0, -5, 0) == PageMeta(1, 1, 1, 0, False, False)
