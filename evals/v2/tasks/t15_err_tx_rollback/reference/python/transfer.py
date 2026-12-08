from dataclasses import dataclass


@dataclass(frozen=True)
class TransferOutcome:
    ok: bool
    error: str
    balances: dict[str, int]


def transfer_atomic(
    balances: dict[str, int], from_acct: str, to_acct: str, amount_cents: int
) -> TransferOutcome:
    snap = dict(balances)
    if amount_cents <= 0:
        return TransferOutcome(False, "INVALID_AMOUNT", snap)
    if from_acct == to_acct:
        return TransferOutcome(False, "SAME_ACCOUNT", snap)
    if from_acct not in snap or to_acct not in snap:
        return TransferOutcome(False, "ACCOUNT_NOT_FOUND", snap)
    if snap[from_acct] < amount_cents:
        return TransferOutcome(False, "INSUFFICIENT_FUNDS", snap)
    snap[from_acct] -= amount_cents
    snap[to_acct] += amount_cents
    return TransferOutcome(True, "", snap)
