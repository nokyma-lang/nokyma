use nokyma_sec::crypto::{bytes_to_hex, hex_to_bytes, hmac_sha256_bytes};
use nokyma_sec::ed25519::{ed25519_public_from_seed, ed25519_sign_bytes, ed25519_verify_bytes};
use nokyma_sec::jwt::{
    AuthError, JwtClaims, JwtVerifyOptions, PBKDF2_MIN_ITERATIONS, base64url_encode,
    jwt_sign_eddsa, jwt_sign_hs256, jwt_verify_eddsa, jwt_verify_hs256,
    jwt_verify_hs256_with_options, pbkdf2_hmac_sha256_32, pbkdf2_sha256_hash, pbkdf2_sha256_verify,
};

#[test]
fn p14_03_rfc8032_and_wycheproof_ed25519_vectors() {
    // RFC 8032 §7.1 Test Vector 1 (empty message)
    let seed: [u8; 32] =
        hex_to_bytes("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
            .unwrap()
            .try_into()
            .unwrap();
    let expected_pk = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    let expected_sig = "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b";

    let pk = ed25519_public_from_seed(&seed);
    assert_eq!(bytes_to_hex(&pk), expected_pk);

    let sig = ed25519_sign_bytes(&seed, b"");
    assert_eq!(bytes_to_hex(&sig), expected_sig);
    assert!(ed25519_verify_bytes(&pk, b"", &sig));

    // Wycheproof negative 1: Malleable S (S + L, non-canonical scalar >= L) MUST be rejected
    let mut malleable = sig;
    // Set highest bit of S to make it >= L
    malleable[63] |= 0x80;
    assert!(
        !ed25519_verify_bytes(&pk, b"", &malleable),
        "malleable S must be rejected by verify_strict"
    );

    // Wycheproof negative 2: Small-order public key (identity point [1, 0, 0, ...]) MUST be rejected
    let mut small_order_pk = [0u8; 32];
    small_order_pk[0] = 1;
    let fake_sig = [0u8; 64];
    assert!(
        !ed25519_verify_bytes(&small_order_pk, b"hello", &fake_sig),
        "small-order pubkey must be rejected"
    );
}

#[test]
fn p14_03_rfc4231_hmac_and_rfc6070_pbkdf2_vectors() {
    // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
    let mac = hmac_sha256_bytes(b"Jefe", b"what do ya want for nothing?");
    assert_eq!(
        bytes_to_hex(&mac),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );

    // RFC 6070 / PBKDF2-HMAC-SHA256 vector: password="password", salt="salt", c=1
    let dk1 = pbkdf2_hmac_sha256_32(b"password", b"salt", 1);
    assert_eq!(
        bytes_to_hex(&dk1),
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );

    // RFC 6070 / PBKDF2-HMAC-SHA256 vector: password="password", salt="salt", c=2
    let dk2 = pbkdf2_hmac_sha256_32(b"password", b"salt", 2);
    assert_eq!(
        bytes_to_hex(&dk2),
        "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
    );

    // Verify PBKDF2 DoS cap rejects excessive iteration counts immediately
    assert!(!pbkdf2_sha256_verify(
        "pw",
        "pbkdf2_sha256$99999999$73616c74$120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    ));
    assert!(!pbkdf2_sha256_verify(
        "pw",
        "pbkdf2_sha256$0$73616c74$120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    ));

    // Verify PBKDF2_MIN_ITERATIONS (600,000) is enforced + CSPRNG salt generated when empty
    let h = pbkdf2_sha256_hash("correct-horse", "", 1_000);
    assert!(
        h.starts_with(&format!("pbkdf2_sha256${}$", PBKDF2_MIN_ITERATIONS)),
        "must enforce OWASP >=600k minimum iterations: {}",
        h
    );
    assert!(pbkdf2_sha256_verify("correct-horse", &h));
    assert!(!pbkdf2_sha256_verify("wrong-horse", &h));
}

#[test]
fn p14_03_jwt_fail_closed_alg_exp_nbf_iss_aud() {
    let secret = "super-secret-key-2026";
    let now = 1_770_000_000;

    // 1. alg: none MUST be rejected with InvalidAlgorithm
    let hdr_none = base64url_encode(b"{\"alg\":\"none\",\"typ\":\"JWT\"}");
    let pay_ok = base64url_encode(b"{\"sub\":\"admin\",\"exp\":1770003600}");
    let tok_none = format!("{}.{}.", hdr_none, pay_ok);
    assert_eq!(
        jwt_verify_hs256(secret, &tok_none, now),
        Err(AuthError::InvalidAlgorithm)
    );

    // 2. Algorithm confusion: EdDSA header signed with HS256 secret MUST be rejected
    let hdr_ed = base64url_encode(b"{\"alg\":\"EdDSA\",\"typ\":\"JWT\"}");
    let signing_in = format!("{}.{}", hdr_ed, pay_ok);
    let mac = hmac_sha256_bytes(secret.as_bytes(), signing_in.as_bytes());
    let tok_confused = format!("{}.{}", signing_in, base64url_encode(&mac));
    assert_eq!(
        jwt_verify_hs256(secret, &tok_confused, now),
        Err(AuthError::InvalidAlgorithm)
    );

    // 3. Missing or zero `exp` MUST be rejected with MissingExpiration (never treated as immortal)
    let hdr_hs = base64url_encode(b"{\"alg\":\"HS256\",\"typ\":\"JWT\"}");
    for bad_payload in [
        b"{\"sub\":\"u1\"}".as_slice(),
        b"{\"sub\":\"u1\",\"exp\":0}".as_slice(),
        b"{\"sub\":\"u1\",\"exp\":\"never\"}".as_slice(),
    ] {
        let p = base64url_encode(bad_payload);
        let si = format!("{}.{}", hdr_hs, p);
        let s = hmac_sha256_bytes(secret.as_bytes(), si.as_bytes());
        let t = format!("{}.{}", si, base64url_encode(&s));
        assert_eq!(
            jwt_verify_hs256(secret, &t, now),
            Err(AuthError::MissingExpiration),
            "must reject missing/zero/non-numeric exp"
        );
    }

    // 4. nbf (Not Before) & iss / aud validation
    let pay_nbf = base64url_encode(
        b"{\"sub\":\"u1\",\"exp\":1770003600,\"nbf\":1770001000,\"iss\":\"nokyma-auth\",\"aud\":\"petshop\"}",
    );
    let si = format!("{}.{}", hdr_hs, pay_nbf);
    let s = hmac_sha256_bytes(secret.as_bytes(), si.as_bytes());
    let tok_nbf = format!("{}.{}", si, base64url_encode(&s));
    assert_eq!(
        jwt_verify_hs256(secret, &tok_nbf, now),
        Err(AuthError::TokenNotYetValid)
    );
    let opts = JwtVerifyOptions {
        expected_iss: Some("nokyma-auth".into()),
        expected_aud: Some("petshop".into()),
    };
    assert!(jwt_verify_hs256_with_options(secret, &tok_nbf, now + 1500, &opts).is_ok());

    let wrong_iss = JwtVerifyOptions {
        expected_iss: Some("other-iss".into()),
        expected_aud: Some("petshop".into()),
    };
    assert_eq!(
        jwt_verify_hs256_with_options(secret, &tok_nbf, now + 1500, &wrong_iss),
        Err(AuthError::InvalidIssuer)
    );

    // 5. Happy path HS256 & EdDSA roundtrip
    let claims = JwtClaims {
        sub: "usr_42".into(),
        roles: "ADMIN".into(),
        scopes: "pets:write".into(),
        iat: now,
        exp: now + 3600,
    };
    let hs_tok = jwt_sign_hs256(secret, &claims);
    assert_eq!(
        jwt_verify_hs256(secret, &hs_tok, now + 10),
        Ok(claims.clone())
    );
    assert_eq!(
        jwt_verify_hs256(secret, &hs_tok, now + 3600),
        Err(AuthError::TokenExpired)
    );

    let seed_hex = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
    let pk_hex = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    let ed_tok = jwt_sign_eddsa(seed_hex, &claims).unwrap();
    assert_eq!(jwt_verify_eddsa(pk_hex, &ed_tok, now + 10), Ok(claims));
}
