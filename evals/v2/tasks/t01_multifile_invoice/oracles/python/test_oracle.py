from invoice import compute_invoice_total
from money import apply_bps


def test_standard_invoice() -> None:
    assert compute_invoice_total([10000, 5000], 1000, 2100) == 16335


def test_half_up_and_edges() -> None:
    assert apply_bps(333, 1500) == 50
    assert compute_invoice_total([1000], 15000, 2100) == 0
    assert compute_invoice_total([], 500, 2100) == 0
