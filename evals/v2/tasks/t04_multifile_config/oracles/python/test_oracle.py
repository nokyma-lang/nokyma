from config import merge_and_validate


def test_valid_override() -> None:
    assert merge_and_validate({"port": "9090", "jwt_secret": "s3cr3t"}, ["jwt_secret", "host"]) == "OK:127.0.0.1:9090:prod"


def test_invalid_cases() -> None:
    assert merge_and_validate({}, ["jwt_secret"]) == "ERR:MISSING:jwt_secret"
    assert merge_and_validate({"port": "70000"}, ["host"]) == "ERR:INVALID_PORT"
    assert merge_and_validate({"port": "abc"}, ["host"]) == "ERR:INVALID_PORT"
