fn csv_contains(csv: &str, target: &str) -> bool {
    if csv.trim().is_empty() || target.is_empty() {
        return false;
    }
    csv.split(',').any(|item| item.trim() == target)
}

fn has_effective_role(roles_csv: &str, required_role: &str) -> bool {
    if csv_contains(roles_csv, required_role) {
        return true;
    }
    matches!(required_role, "USER" | "AUDITOR") && csv_contains(roles_csv, "ADMIN")
}

pub fn authorize(
    roles_csv: &str,
    scopes_csv: &str,
    required_role: &str,
    required_scope: &str,
    exp_epoch_ms: i64,
    now_epoch_ms: i64,
) -> String {
    if now_epoch_ms >= exp_epoch_ms {
        return "DENY:EXPIRED".to_string();
    }
    if !has_effective_role(roles_csv, required_role) {
        return "DENY:ROLE".to_string();
    }
    if !csv_contains(scopes_csv, required_scope) {
        return "DENY:SCOPE".to_string();
    }
    "ALLOW".to_string()
}
