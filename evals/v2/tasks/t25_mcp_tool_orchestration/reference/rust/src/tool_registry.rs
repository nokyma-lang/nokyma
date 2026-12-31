pub fn tool_cost(tool_name: &str) -> i64 {
    match tool_name {
        "read_file" => 2,
        "write_file" => 5,
        "http_get" => 10,
        "calc" => 1,
        _ => -1,
    }
}

pub fn is_tool_allowed(tool_name: &str, granted_caps: &[&str]) -> bool {
    match tool_name {
        "calc" => true,
        "read_file" => granted_caps.contains(&"fs:read"),
        "write_file" => granted_caps.contains(&"fs:write"),
        "http_get" => granted_caps.contains(&"net:http"),
        _ => false,
    }
}
