from router import resolve_pet_request


def test_router() -> None:
    assert resolve_pet_request("/pets/42?lang=es&currency=EUR") == "pet:42:es"
    assert resolve_pet_request("/pets/luna") == "pet:luna:en"
    assert resolve_pet_request("/pets/") == "not_found"
    assert resolve_pet_request("/orders/42") == "not_found"
