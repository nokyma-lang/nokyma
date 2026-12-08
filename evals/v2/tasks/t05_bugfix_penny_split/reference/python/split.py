def split_cents(total_cents: int, parts: int) -> list[int]:
    if parts <= 0 or total_cents < 0:
        return []
    base, rem = divmod(total_cents, parts)
    return [base + (1 if i < rem else 0) for i in range(parts)]
