use t09_refactor_order_fsm::apply_order_event;

#[test]
fn t09_fsm() {
    assert_eq!(apply_order_event("Draft", "confirm"), "OK:Confirmed");
    assert_eq!(apply_order_event("Confirmed", "pay"), "OK:Paid");
    assert_eq!(apply_order_event("Paid", "ship"), "OK:Shipped");
    assert_eq!(apply_order_event("Paid", "cancel"), "ERR:INVALID_TRANSITION:Paid:cancel");
    assert_eq!(apply_order_event("Shipped", "cancel"), "ERR:INVALID_TRANSITION:Shipped:cancel");
}
