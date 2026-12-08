use nokyma_http::tls13_zerodep::{
    CONTENT_TYPE_APPLICATION_DATA, CONTENT_TYPE_HANDSHAKE, build_tls13_client_hello,
    chacha20_poly1305_open, chacha20_poly1305_seal, decrypt_tls13_record, encrypt_tls13_record,
    hkdf_expand, hkdf_expand_label, hkdf_extract, parse_tls_record, parse_x509_der,
    validate_server_hello_no_downgrade, verify_hostname_rfc6125, x25519, x25519_base,
};
use nokyma_sec::{bytes_to_hex, hex_to_bytes};
use std::fs;
use std::process::Command;

#[test]
fn p17_02_rfc7748_x25519_and_rfc5869_hkdf_and_rfc8439_aead_vectors() {
    // 1. RFC 7748 §6.1 X25519 Diffie-Hellman test vector
    let alice_priv: [u8; 32] =
        hex_to_bytes("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
            .unwrap()
            .try_into()
            .unwrap();
    let bob_priv: [u8; 32] =
        hex_to_bytes("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb")
            .unwrap()
            .try_into()
            .unwrap();
    let alice_pub = x25519_base(&alice_priv);
    let bob_pub = x25519_base(&bob_priv);
    assert_eq!(
        bytes_to_hex(&alice_pub),
        "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
    );
    assert_eq!(
        bytes_to_hex(&bob_pub),
        "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"
    );
    let shared_a = x25519(&alice_priv, &bob_pub);
    let shared_b = x25519(&bob_priv, &alice_pub);
    assert_eq!(shared_a, shared_b);
    assert_eq!(
        bytes_to_hex(&shared_a),
        "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"
    );

    // 2. RFC 5869 Test Case 1 (HKDF-SHA256)
    let ikm = [0x0bu8; 22];
    let salt = hex_to_bytes("000102030405060708090a0b0c").unwrap();
    let info = hex_to_bytes("f0f1f2f3f4f5f6f7f8f9").unwrap();
    let prk = hkdf_extract(&salt, &ikm);
    assert_eq!(
        bytes_to_hex(&prk),
        "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5"
    );
    let okm = hkdf_expand(&prk, &info, 42);
    assert_eq!(
        bytes_to_hex(&okm),
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
    );

    // 3. RFC 8439 §2.8.2 ChaCha20-Poly1305 AEAD vector
    let key: [u8; 32] =
        hex_to_bytes("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f")
            .unwrap()
            .try_into()
            .unwrap();
    let nonce: [u8; 12] = hex_to_bytes("070000004041424344454647")
        .unwrap()
        .try_into()
        .unwrap();
    let aad = hex_to_bytes("50515253c0c1c2c3c4c5c6c7").unwrap();
    let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    let (ct, tag) = chacha20_poly1305_seal(&key, &nonce, &aad, pt);
    assert_eq!(
        bytes_to_hex(&tag),
        "1ae10b594f09e26a7e902ecbd0600691",
        "RFC 8439 §2.8.2 tag mismatch"
    );
    let opened = chacha20_poly1305_open(&key, &nonce, &aad, &ct, &tag).expect("AEAD open");
    assert_eq!(opened.as_slice(), pt);

    // Tampered tag must fail closed
    let mut bad_tag = tag;
    bad_tag[0] ^= 1;
    assert!(chacha20_poly1305_open(&key, &nonce, &aad, &ct, &bad_tag).is_err());
}

#[test]
fn p17_02_tls13_record_roundtrip_and_downgrade_rejection() {
    let secret = hkdf_extract(&[], &[0x55u8; 32]);
    let key: [u8; 32] = hkdf_expand_label(&secret, "key", &[], 32)
        .try_into()
        .unwrap();
    let iv: [u8; 12] = hkdf_expand_label(&secret, "iv", &[], 12)
        .try_into()
        .unwrap();

    let ch = build_tls13_client_hello("api.nokyma.dev", &[0x11u8; 32], &[0x22u8; 32]);
    let (rec, consumed) = parse_tls_record(&ch).expect("valid ClientHello record");
    assert_eq!(consumed, ch.len());
    assert_eq!(rec.content_type, CONTENT_TYPE_HANDSHAKE);

    // Encrypted TLS 1.3 record roundtrip
    let enc = encrypt_tls13_record(
        &key,
        &iv,
        0,
        CONTENT_TYPE_APPLICATION_DATA,
        b"GET / HTTP/1.1\r\n\r\n",
    );
    let (inner_ct, pt) = decrypt_tls13_record(&key, &iv, 0, &enc).expect("decrypt record");
    assert_eq!(inner_ct, CONTENT_TYPE_APPLICATION_DATA);
    assert_eq!(pt, b"GET / HTTP/1.1\r\n\r\n");

    // Wrong sequence number or modified byte fails closed
    assert!(decrypt_tls13_record(&key, &iv, 1, &enc).is_err());
    let mut tampered = enc.clone();
    tampered[6] ^= 0xff;
    assert!(decrypt_tls13_record(&key, &iv, 0, &tampered).is_err());

    // Downgrade protection (RFC 8446 §4.1.3)
    assert!(validate_server_hello_no_downgrade(&[0xaa; 32], 0x0304).is_ok());
    assert!(validate_server_hello_no_downgrade(&[0xaa; 32], 0x0303).is_err());
    let mut downgrade_rand = [0u8; 32];
    downgrade_rand[24..32].copy_from_slice(&[0x44, 0x4f, 0x57, 0x4e, 0x47, 0x52, 0x44, 0x01]);
    assert!(validate_server_hello_no_downgrade(&downgrade_rand, 0x0304).is_err());
}

#[test]
fn p17_02_x509_der_rfc6125_hostname_verification_and_fuzz_zero_panics() {
    // Generate a real X.509 DER cert with SAN `DNS:api.nokyma.dev,DNS:*.svc.nokyma.dev` via openssl
    let tmp = std::env::temp_dir().join(format!("nokyma_p17_02_{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp);
    let cert_der = tmp.join("cert.der");
    let key_pem = tmp.join("key.pem");
    let st = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:prime256v1",
            "-keyout",
            key_pem.to_str().unwrap(),
            "-outform",
            "DER",
            "-out",
            cert_der.to_str().unwrap(),
            "-days",
            "1",
            "-nodes",
            "-subj",
            "/CN=fallback.ignored.example",
            "-addext",
            "subjectAltName=DNS:api.nokyma.dev,DNS:*.svc.nokyma.dev",
        ])
        .output()
        .expect("openssl req");
    assert!(
        st.status.success(),
        "openssl failed: {}",
        String::from_utf8_lossy(&st.stderr)
    );

    let der_bytes = fs::read(&cert_der).unwrap();
    let _ = fs::remove_dir_all(&tmp);

    let info = parse_x509_der(&der_bytes).expect("valid X.509 DER");
    assert!(verify_hostname_rfc6125(&info, "api.nokyma.dev"));
    assert!(verify_hostname_rfc6125(&info, "API.NOKYMA.DEV"));
    assert!(verify_hostname_rfc6125(&info, "orders.svc.nokyma.dev"));
    // Multi-label wildcard must fail per RFC 6125
    assert!(!verify_hostname_rfc6125(&info, "a.b.svc.nokyma.dev"));
    // Wrong host must fail
    assert!(!verify_hostname_rfc6125(&info, "evil.nokyma.dev"));
    // CN must be ignored when SANs are present (RFC 6125 §6.4.4)
    assert!(!verify_hostname_rfc6125(&info, "fallback.ignored.example"));

    // Deterministic fuzzing (10,000 mutated/truncated DER & TLS record inputs -> 0 panics)
    let mut rng: u64 = 0x1234_5678_9abc_def0;
    let next = |s: &mut u64| -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    };
    for _ in 0..5_000 {
        let len = (next(&mut rng) % 128) as usize;
        let mut buf = vec![0u8; len];
        for b in &mut buf {
            *b = (next(&mut rng) & 0xff) as u8;
        }
        let _ = parse_x509_der(&buf);
        let _ = parse_tls_record(&buf);
    }
    for _ in 0..5_000 {
        let mut mutated = der_bytes.clone();
        let pos = (next(&mut rng) as usize) % mutated.len();
        mutated[pos] ^= (next(&mut rng) & 0xff) as u8;
        let trunc = (next(&mut rng) as usize) % (mutated.len() + 1);
        let _ = parse_x509_der(&mutated[..trunc]);
    }
}
