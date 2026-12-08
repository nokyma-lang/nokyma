def _parse_part(s: str) -> int:
    if not s or not s.isdigit():
        return -1
    if len(s) > 1 and s.startswith("0"):
        return -1
    return int(s)


def _parse_ver(s: str) -> tuple[int, int, int] | None:
    parts = s.split(".")
    if len(parts) != 3:
        return None
    nums = [_parse_part(p) for p in parts]
    if any(n < 0 for n in nums):
        return None
    return (nums[0], nums[1], nums[2])


def compare_semver(a: str, b: str) -> str:
    va = _parse_ver(a)
    vb = _parse_ver(b)
    if va is None or vb is None:
        return "ERR:INVALID_SEMVER"
    if va < vb:
        return "LT"
    if va > vb:
        return "GT"
    return "EQ"
