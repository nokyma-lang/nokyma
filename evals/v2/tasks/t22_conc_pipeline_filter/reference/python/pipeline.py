import queue
import threading


def run_even_double_pipeline(inputs: list[int], queue_cap: int) -> int:
    cap = max(1, queue_cap)
    ch1: queue.Queue[int | None] = queue.Queue(maxsize=cap)
    ch2: queue.Queue[int | None] = queue.Queue(maxsize=cap)
    ch3: queue.Queue[int | None] = queue.Queue(maxsize=cap)

    def feed() -> None:
        for x in inputs:
            ch1.put(x)
        ch1.put(None)

    def filt() -> None:
        while True:
            item = ch1.get()
            if item is None:
                ch2.put(None)
                return
            if item % 2 == 0:
                ch2.put(item)

    def dbl() -> None:
        while True:
            item = ch2.get()
            if item is None:
                ch3.put(None)
                return
            ch3.put(item * 2)

    threads = [
        threading.Thread(target=feed),
        threading.Thread(target=filt),
        threading.Thread(target=dbl),
    ]
    for t in threads:
        t.start()
    total = 0
    while True:
        val = ch3.get()
        if val is None:
            break
        total += val
    for t in threads:
        t.join()
    return total
