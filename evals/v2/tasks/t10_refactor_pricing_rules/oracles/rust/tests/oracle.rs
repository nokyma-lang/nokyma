use t10_refactor_pricing_rules::final_price_cents;

#[test]
fn t10_pricing() {
    assert_eq!(final_price_cents(1000, 10, 500, 30), 8500);
    assert_eq!(final_price_cents(1000, 10, 5000, 25), 7500);
    assert_eq!(final_price_cents(1000, 5, 0, 50), 4750);
    assert_eq!(final_price_cents(1000, 0, 100, 50), 0);
}
