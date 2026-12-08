from luhn import is_valid_luhn


def test_luhn() -> None:
    assert is_valid_luhn("7992-7398-713")
    assert not is_valid_luhn("7992-7398-714")
    assert not is_valid_luhn("7992-7398-71a")
    assert not is_valid_luhn("0")
