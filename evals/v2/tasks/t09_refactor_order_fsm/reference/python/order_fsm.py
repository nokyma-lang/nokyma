_TRANSITIONS: dict[tuple[str, str], str] = {
    ("Draft", "confirm"): "Confirmed",
    ("Draft", "cancel"): "Cancelled",
    ("Confirmed", "pay"): "Paid",
    ("Confirmed", "cancel"): "Cancelled",
    ("Paid", "ship"): "Shipped",
}


def apply_order_event(state: str, event: str) -> str:
    nxt = _TRANSITIONS.get((state, event))
    if nxt is not None:
        return f"OK:{nxt}"
    return f"ERR:INVALID_TRANSITION:{state}:{event}"
