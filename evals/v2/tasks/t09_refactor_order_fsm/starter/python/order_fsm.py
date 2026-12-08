def apply_order_event(state: str, event: str) -> str:
    if event == "cancel":
        return "OK:Cancelled"
    return f"OK:{event}"
