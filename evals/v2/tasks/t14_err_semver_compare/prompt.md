# Task: Strict SemVer Comparator

Implement `compare_semver(a, b) -> String`:
- Both `a` and `b` must strictly match `MAJOR.MINOR.PATCH` where each component is a non-negative integer with NO leading zeros (except `"0"` itself) and only ASCII digits.
- If either version is invalid, return `"ERR:INVALID_SEMVER"`.
- Otherwise return `"LT"` if `a < b`, `"GT"` if `a > b`, or `"EQ"` if equal.
