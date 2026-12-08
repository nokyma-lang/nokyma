use std::collections::BTreeMap;
use t15_err_tx_rollback::transfer_atomic;

#[test]
fn t15_transfer() {
    let mut m = BTreeMap::new();
    m.insert("alice".into(), 1000);
    m.insert("bob".into(), 500);
    let r1 = transfer_atomic(&m, "alice", "bob", 400);
    assert!(r1.ok && r1.balances["alice"] == 600 && r1.balances["bob"] == 900);
    let r2 = transfer_atomic(&m, "alice", "bob", 5000);
    assert!(!r2.ok && r2.error == "INSUFFICIENT_FUNDS" && r2.balances == m);
    assert_eq!(transfer_atomic(&m, "alice", "alice", 10).error, "SAME_ACCOUNT");
}
