def backoff_schedule(base_ms: int, cap_ms: int, attempts: int, max_total_ms: int) -> list[int]:
    if base_ms <= 0 or cap_ms < base_ms or attempts <= 0 or max_total_ms <= 0:
        return []
    out: list[int] = []
    delay = base_ms
    total = 0
    for _ in range(attempts):
        d = min(cap_ms, delay)
        if total + d > max_total_ms:
            break
        out.append(d)
        total += d
        if delay < cap_ms:
            delay *= 2
    return out
