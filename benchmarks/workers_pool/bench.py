import queue
import threading

def main() -> None:
    n = 20_000
    jobs: queue.Queue = queue.Queue(maxsize=256)
    out: queue.Queue = queue.Queue(maxsize=256)

    def worker() -> None:
        while True:
            item = jobs.get()
            if item is None:
                return
            out.put(item * 2 + 1)

    threads = [threading.Thread(target=worker) for _ in range(4)]
    for t in threads:
        t.start()

    def producer() -> None:
        for i in range(n):
            jobs.put(i)
        for _ in range(4):
            jobs.put(None)

    pt = threading.Thread(target=producer)
    pt.start()
    total = 0
    for _ in range(n):
        total += out.get()
    pt.join()
    for t in threads:
        t.join()
    print(total)

if __name__ == "__main__":
    main()
