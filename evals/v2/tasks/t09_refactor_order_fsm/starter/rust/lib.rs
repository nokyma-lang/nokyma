pub fn apply_order_event(_state: &str, event: &str) -> String {
    if event == "cancel" {
        return "OK:Cancelled".to_string();
    }
    format!("OK:{}", event)
}
