from pricing import final_price_cents


def test_pricing() -> None:
    assert final_price_cents(1000, 10, 500, 30) == 8500
    assert final_price_cents(1000, 10, 5000, 25) == 7500
    assert final_price_cents(1000, 5, 0, 50) == 4750
    assert final_price_cents(1000, 0, 100, 50) == 0
