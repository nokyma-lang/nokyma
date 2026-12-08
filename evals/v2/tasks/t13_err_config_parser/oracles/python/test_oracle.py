from kv_parser import parse_kv_config


def test_kv_parser() -> None:
    assert parse_kv_config("# comment\nHOST=127.0.0.1\n\nPORT=8080") == "OK:2"
    assert parse_kv_config("A=1\nBADLINE\nB=2") == "ERR:LINE:2:SYNTAX"
    assert parse_kv_config("A=1\nB=2\nA=3") == "ERR:LINE:3:DUPLICATE:A"
