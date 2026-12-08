from locale_neg import negotiate_locale


def test_negotiate() -> None:
    sup = ["en", "es", "de"]
    assert negotiate_locale("fr-CH, es-MX;q=0.9, en;q=0.8", sup, "en") == "es"
    assert negotiate_locale("es;q=0, de;q=0.5", sup, "en") == "de"
    assert negotiate_locale("ja, ko;q=0.9", sup, "en") == "en"
