#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posting {
    pub account: String,
    pub amount_cents: i64,
}

pub fn is_balanced(postings: &[Posting]) -> bool {
    if postings.is_empty() {
        return false;
    }
    postings.iter().map(|p| p.amount_cents).sum::<i64>() == 0
}
