use t02_multifile_ledger::entry::{is_balanced, Posting};
use t02_multifile_ledger::ledger::account_balance;

#[test]
fn t02_balanced_ledger() {
    let ps = vec![
        Posting { account: "cash".into(), amount_cents: 5000 },
        Posting { account: "revenue".into(), amount_cents: -4000 },
        Posting { account: "tax".into(), amount_cents: -1000 },
    ];
    assert!(is_balanced(&ps));
    assert_eq!(account_balance(&ps, "cash"), 5000);
    assert_eq!(account_balance(&ps, "tax"), -1000);
    assert_eq!(account_balance(&ps, "missing"), 0);
}

#[test]
fn t02_unbalanced_and_empty() {
    let bad = vec![Posting { account: "cash".into(), amount_cents: 100 }];
    assert!(!is_balanced(&bad));
    assert_eq!(account_balance(&bad, "cash"), -1);
    assert!(!is_balanced(&[]));
}
