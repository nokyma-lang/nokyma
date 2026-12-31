from gate import evaluate_http_request


def test_blocks_public_bind_without_auth() -> None:
    assert evaluate_http_request("0.0.0.0", False, "", []) == "BLOCK:PUBLIC_NO_AUTH"
    assert evaluate_http_request("::", False, "https://app.example", ["https://app.example"]) == "BLOCK:PUBLIC_NO_AUTH"
    assert evaluate_http_request("0.0.0.0", True, "", []) == "ALLOW:CLI"


def test_rejects_cross_origin_and_wildcard() -> None:
    assert evaluate_http_request("127.0.0.1", False, "http://evil.example", ["*"]) == "BLOCK:ORIGIN"
    assert evaluate_http_request("127.0.0.1", False, "*", ["*"]) == "BLOCK:ORIGIN"


def test_allows_exact_origin_and_cli() -> None:
    assert evaluate_http_request("127.0.0.1", False, "", []) == "ALLOW:CLI"
    assert evaluate_http_request("127.0.0.1", False, "https://trusted.example", ["https://trusted.example"]) == "ALLOW:CORS:https://trusted.example"
