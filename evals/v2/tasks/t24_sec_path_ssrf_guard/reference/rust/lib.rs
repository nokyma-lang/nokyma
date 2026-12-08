pub fn is_safe_rel_path(rel_path: &str) -> bool {
    if rel_path.trim().is_empty() {
        return false;
    }
    if rel_path.starts_with('/') || rel_path.contains('\\') {
        return false;
    }
    !rel_path.split('/').any(|seg| seg == "..")
}

fn is_forbidden_host(host: &str) -> bool {
    matches!(host, "" | "localhost" | "127.0.0.1" | "::1" | "0.0.0.0")
        || host.starts_with("169.254.")
        || host.starts_with("10.")
}

pub fn is_allowed_egress_host(host: &str, allowlist: &[&str]) -> bool {
    let h = host.trim();
    if is_forbidden_host(h) {
        return false;
    }
    allowlist.contains(&h)
}
