from worker_pool import parallel_square_sum


def test_worker_pool() -> None:
    assert parallel_square_sum([1, 2, 3, 4, 5, 6], 3, 2) == 91
    assert parallel_square_sum([], 2, 2) == 0
