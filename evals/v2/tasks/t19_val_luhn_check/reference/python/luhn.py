def is_valid_luhn(raw: str) -> bool:
    digits: list[int] = []
    for ch in raw:
        if ch in (" ", "-"):
            continue
        if not ch.isdigit():
            return False
        digits.append(int(ch))
    if len(digits) < 2:
        return False
    total = 0
    dbl = False
    for d in reversed(digits):
        v = d * 2 if dbl else d
        if v > 9:
            v -= 9
        total += v
        dbl = not dbl
    return total % 10 == 0
