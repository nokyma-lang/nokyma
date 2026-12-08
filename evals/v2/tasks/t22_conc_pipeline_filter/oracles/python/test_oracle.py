from pipeline import run_even_double_pipeline


def test_pipeline() -> None:
    assert run_even_double_pipeline([1, 2, 3, 4, 5, 6], 2) == 24
    assert run_even_double_pipeline([1, 3, 5], 1) == 0
