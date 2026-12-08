from entry import Posting, is_balanced
from ledger import account_balance


def test_balanced_ledger() -> None:
    ps = [
        Posting("cash", 5000),
        Posting("revenue", -4000),
        Posting("tax", -1000),
    ]
    assert is_balanced(ps)
    assert account_balance(ps, "cash") == 5000
    assert account_balance(ps, "tax") == -1000
    assert account_balance(ps, "missing") == 0


def test_unbalanced_and_empty() -> None:
    assert not is_balanced([Posting("cash", 100)])
    assert account_balance([Posting("cash", 100)], "cash") == -1
    assert not is_balanced([])
