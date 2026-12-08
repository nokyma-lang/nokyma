pub fn apply_order_event(state: &str, event: &str) -> String {
    match (state, event) {
        ("Draft", "confirm") => "OK:Confirmed".to_string(),
        ("Draft" | "Confirmed", "cancel") => "OK:Cancelled".to_string(),
        ("Confirmed", "pay") => "OK:Paid".to_string(),
        ("Paid", "ship") => "OK:Shipped".to_string(),
        _ => format!("ERR:INVALID_TRANSITION:{}:{}", state, event),
    }
}
