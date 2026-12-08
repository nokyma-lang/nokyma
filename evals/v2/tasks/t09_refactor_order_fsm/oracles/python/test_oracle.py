from order_fsm import apply_order_event


def test_order_fsm() -> None:
    assert apply_order_event("Draft", "confirm") == "OK:Confirmed"
    assert apply_order_event("Confirmed", "pay") == "OK:Paid"
    assert apply_order_event("Paid", "ship") == "OK:Shipped"
    assert apply_order_event("Paid", "cancel") == "ERR:INVALID_TRANSITION:Paid:cancel"
    assert apply_order_event("Shipped", "cancel") == "ERR:INVALID_TRANSITION:Shipped:cancel"
