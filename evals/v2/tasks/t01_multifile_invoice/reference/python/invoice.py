from money import add_cents, apply_bps


def compute_invoice_total(line_totals_cents: list[int], discount_bps: int, vat_bps: int) -> int:
    subtotal = 0
    for item in line_totals_cents:
        subtotal = add_cents(subtotal, item)
    discount = apply_bps(subtotal, discount_bps)
    net = max(0, subtotal - discount)
    vat = apply_bps(net, vat_bps)
    return add_cents(net, vat)
