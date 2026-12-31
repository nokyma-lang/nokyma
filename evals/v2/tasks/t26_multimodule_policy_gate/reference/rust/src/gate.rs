use crate::policy_rules::classify_origin;

pub fn evaluate_http_request(
    bind_host: &str,
    has_auth_key: bool,
    origin: &str,
    allowlist: &[&str],
) -> String {
    if (bind_host == "0.0.0.0" || bind_host == "::") && !has_auth_key {
        return "BLOCK:PUBLIC_NO_AUTH".to_string();
    }
    match classify_origin(origin, allowlist) {
        "CLI" => "ALLOW:CLI".to_string(),
        "ALLOWED" => format!("ALLOW:CORS:{origin}"),
        _ => "BLOCK:ORIGIN".to_string(),
    }
}
