use t18_val_accept_language::negotiate_locale;

#[test]
fn t18_negotiate() {
    let sup = ["en", "es", "de"];
    assert_eq!(negotiate_locale("fr-CH, es-MX;q=0.9, en;q=0.8", &sup, "en"), "es");
    assert_eq!(negotiate_locale("es;q=0, de;q=0.5", &sup, "en"), "de");
    assert_eq!(negotiate_locale("ja, ko;q=0.9", &sup, "en"), "en");
}
