use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferOutcome {
    pub ok: bool,
    pub error: String,
    pub balances: BTreeMap<String, i64>,
}

pub fn transfer_atomic(
    balances: &BTreeMap<String, i64>,
    from_acct: &str,
    to_acct: &str,
    amount_cents: i64,
) -> TransferOutcome {
    let mut snap = balances.clone();
    if amount_cents <= 0 {
        return TransferOutcome { ok: false, error: "INVALID_AMOUNT".into(), balances: snap };
    }
    if from_acct == to_acct {
        return TransferOutcome { ok: false, error: "SAME_ACCOUNT".into(), balances: snap };
    }
    let (Some(&src), Some(&dst)) = (snap.get(from_acct), snap.get(to_acct)) else {
        return TransferOutcome { ok: false, error: "ACCOUNT_NOT_FOUND".into(), balances: snap };
    };
    if src < amount_cents {
        return TransferOutcome { ok: false, error: "INSUFFICIENT_FUNDS".into(), balances: snap };
    }
    snap.insert(from_acct.to_string(), src - amount_cents);
    snap.insert(to_acct.to_string(), dst + amount_cents);
    TransferOutcome { ok: true, error: String::new(), balances: snap }
}
