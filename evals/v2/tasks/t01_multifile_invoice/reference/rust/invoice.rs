use crate::money::{add_cents, apply_bps};

pub fn compute_invoice_total(line_totals_cents: &[i64], discount_bps: i64, vat_bps: i64) -> i64 {
    let mut subtotal: i64 = 0;
    for &item in line_totals_cents {
        subtotal = add_cents(subtotal, item);
    }
    let discount = apply_bps(subtotal, discount_bps);
    let net = (subtotal - discount).max(0);
    let vat = apply_bps(net, vat_bps);
    add_cents(net, vat)
}
