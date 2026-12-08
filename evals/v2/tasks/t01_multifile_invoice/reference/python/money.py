def apply_bps(amount_cents: int, bps: int) -> int:
    if amount_cents <= 0 or bps <= 0:
        return 0
    return (amount_cents * bps + 5000) // 10000


def add_cents(a: int, b: int) -> int:
    return a + b
