use t01_multifile_invoice::invoice::compute_invoice_total;
use t01_multifile_invoice::money::apply_bps;

#[test]
fn t01_standard_invoice() {
    assert_eq!(compute_invoice_total(&[10000, 5000], 1000, 2100), 16335);
}

#[test]
fn t01_half_up_and_edges() {
    assert_eq!(apply_bps(333, 1500), 50);
    assert_eq!(compute_invoice_total(&[1000], 15000, 2100), 0);
    assert_eq!(compute_invoice_total(&[], 500, 2100), 0);
}
