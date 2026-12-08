from dataclasses import dataclass


@dataclass(frozen=True)
class Posting:
    account: str
    amount_cents: int


def is_balanced(postings: list[Posting]) -> bool:
    if not postings:
        return False
    return sum(p.amount_cents for p in postings) == 0
