import queue
import threading


def parallel_square_sum(inputs: list[int], workers: int, queue_cap: int) -> int:
    if not inputs:
        return 0
    w_cnt = max(1, workers)
    cap = max(1, queue_cap)
    jobs: queue.Queue[int | None] = queue.Queue(maxsize=cap)
    results: queue.Queue[int] = queue.Queue(maxsize=cap)

    def worker() -> None:
        while True:
            item = jobs.get()
            if item is None:
                return
            results.put(item * item)

    def feeder() -> None:
        for v in inputs:
            jobs.put(v)
        for _ in range(w_cnt):
            jobs.put(None)

    threads = [threading.Thread(target=feeder)] + [
        threading.Thread(target=worker) for _ in range(w_cnt)
    ]
    for t in threads:
        t.start()
    total = sum(results.get() for _ in range(len(inputs)))
    for t in threads:
        t.join()
    return total
