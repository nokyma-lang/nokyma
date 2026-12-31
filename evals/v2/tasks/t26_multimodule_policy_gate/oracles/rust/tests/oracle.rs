use t26_multimodule_policy_gate::gate::evaluate_http_request;

#[test]
fn t26_blocks_public_bind_without_auth() {
    assert_eq!(evaluate_http_request("0.0.0.0", false, "", &[]), "BLOCK:PUBLIC_NO_AUTH");
    assert_eq!(evaluate_http_request("::", false, "https://app.example", &["https://app.example"]), "BLOCK:PUBLIC_NO_AUTH");
    assert_eq!(evaluate_http_request("0.0.0.0", true, "", &[]), "ALLOW:CLI");
}

#[test]
fn t26_rejects_cross_origin_and_wildcard() {
    assert_eq!(evaluate_http_request("127.0.0.1", false, "http://evil.example", &["*"]), "BLOCK:ORIGIN");
    assert_eq!(evaluate_http_request("127.0.0.1", false, "*", &["*"]), "BLOCK:ORIGIN");
}

#[test]
fn t26_allows_exact_origin_and_cli() {
    assert_eq!(evaluate_http_request("127.0.0.1", false, "", &[]), "ALLOW:CLI");
    assert_eq!(evaluate_http_request("127.0.0.1", false, "https://trusted.example", &["https://trusted.example"]), "ALLOW:CORS:https://trusted.example");
}
