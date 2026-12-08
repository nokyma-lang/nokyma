from csv_row import parse_csv_row


def test_csv_row() -> None:
    assert parse_csv_row('sku_1,"Cat, Small","He said ""hi""",,42') == [
        "sku_1",
        "Cat, Small",
        'He said "hi"',
        "",
        "42",
    ]
