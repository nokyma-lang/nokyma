def _parse_uint(s: str) -> int:
    return int(s) if s.isdigit() else -1


def expand_cron_field(expr: str, min_val: int, max_val: int) -> list[int]:
    if not expr.strip() or min_val > max_val:
        return []
    vals: set[int] = set()
    for raw in expr.split(","):
        item = raw.strip()
        if item == "*":
            vals.update(range(min_val, max_val + 1))
        elif item.startswith("*/"):
            step = _parse_uint(item[2:])
            if step <= 0:
                return []
            vals.update(range(min_val, max_val + 1, step))
        elif "-" in item:
            parts = item.split("-")
            if len(parts) != 2:
                return []
            a, b = _parse_uint(parts[0]), _parse_uint(parts[1])
            if a < min_val or b > max_val or a > b:
                return []
            vals.update(range(a, b + 1))
        else:
            n = _parse_uint(item)
            if n < min_val or n > max_val:
                return []
            vals.add(n)
    return sorted(vals)
