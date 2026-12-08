use t13_err_config_parser::parse_kv_config;

#[test]
fn t13_kv() {
    assert_eq!(parse_kv_config("# comment
HOST=127.0.0.1

PORT=8080"), "OK:2");
    assert_eq!(parse_kv_config("A=1
BADLINE
B=2"), "ERR:LINE:2:SYNTAX");
    assert_eq!(parse_kv_config("A=1
B=2
A=3"), "ERR:LINE:3:DUPLICATE:A");
}
