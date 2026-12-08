def split_cents(total_cents: int, parts: int) -> list[int]:
    if parts <= 0 or total_cents < 0:
        return []
    base = total_cents // parts
    return [base for _ in range(parts)]
