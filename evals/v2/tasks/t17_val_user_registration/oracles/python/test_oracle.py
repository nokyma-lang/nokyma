from registration import validate_registration


def test_registration() -> None:
    assert validate_registration("ada_99", "ada@example.com", 32) == []
    assert validate_registration("a!", "bad-email", 9) == [
        "USERNAME_LENGTH",
        "USERNAME_CHARS",
        "INVALID_EMAIL",
        "INVALID_AGE",
    ]
