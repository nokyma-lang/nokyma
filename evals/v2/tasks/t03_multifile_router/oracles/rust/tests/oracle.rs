use t03_multifile_router::router::resolve_pet_request;

#[test]
fn t03_router() {
    assert_eq!(resolve_pet_request("/pets/42?lang=es&currency=EUR"), "pet:42:es");
    assert_eq!(resolve_pet_request("/pets/luna"), "pet:luna:en");
    assert_eq!(resolve_pet_request("/pets/"), "not_found");
    assert_eq!(resolve_pet_request("/orders/42"), "not_found");
}
