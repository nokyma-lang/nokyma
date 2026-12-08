from semver import compare_semver


def test_semver() -> None:
    assert compare_semver("1.2.10", "1.2.2") == "GT"
    assert compare_semver("0.9.0", "1.0.0") == "LT"
    assert compare_semver("1.1.0", "1.1.0") == "EQ"
    assert compare_semver("01.2.3", "1.2.3") == "ERR:INVALID_SEMVER"
    assert compare_semver("1.2", "1.2.0") == "ERR:INVALID_SEMVER"
