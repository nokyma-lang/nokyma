from transfer import transfer_atomic


def test_transfer_atomic() -> None:
    m = {"alice": 1000, "bob": 500}
    r1 = transfer_atomic(m, "alice", "bob", 400)
    assert r1.ok and r1.balances == {"alice": 600, "bob": 900}
    r2 = transfer_atomic(m, "alice", "bob", 5000)
    assert not r2.ok and r2.error == "INSUFFICIENT_FUNDS" and r2.balances == m
    assert transfer_atomic(m, "alice", "alice", 10).error == "SAME_ACCOUNT"
