use crate::entry::{is_balanced, Posting};

pub fn account_balance(postings: &[Posting], account_name: &str) -> i64 {
    if !is_balanced(postings) {
        return -1;
    }
    postings
        .iter()
        .filter(|p| p.account == account_name)
        .map(|p| p.amount_cents)
        .sum()
}
