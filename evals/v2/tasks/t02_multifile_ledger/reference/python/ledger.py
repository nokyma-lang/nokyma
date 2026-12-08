from entry import Posting, is_balanced


def account_balance(postings: list[Posting], account_name: str) -> int:
    if not is_balanced(postings):
        return -1
    return sum(p.amount_cents for p in postings if p.account == account_name)
