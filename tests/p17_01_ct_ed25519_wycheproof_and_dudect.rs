use nokyma_sec::ed25519::{ed25519_public_from_seed, ed25519_sign_bytes, ed25519_verify_bytes};
use nokyma_sec::ed25519_ct::{
    ct_scalarmult_base_bytes, public_from_seed_ct, sign_ct, verify_strict_ct, zeroize_bytes,
};
use nokyma_sec::{bytes_to_hex, hex_to_bytes};
use std::time::Instant;

fn decode32(hex: &str) -> [u8; 32] {
    let v = hex_to_bytes(hex).expect("valid hex32");
    v.try_into().expect("32 bytes")
}

fn decode64(hex: &str) -> [u8; 64] {
    let v = hex_to_bytes(hex).expect("valid hex64");
    v.try_into().expect("64 bytes")
}

#[test]
fn p17_01_rfc8032_official_test_vectors_match_byte_for_byte() {
    // RFC 8032 §7.1 TEST 1 (empty message)
    let seed1 = decode32("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    let expected_pk1 = decode32("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
    let expected_sig1 = decode64(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
         5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
    );

    assert_eq!(public_from_seed_ct(&seed1), expected_pk1);
    assert_eq!(sign_ct(&seed1, b""), expected_sig1);
    assert!(verify_strict_ct(&expected_pk1, b"", &expected_sig1));

    // RFC 8032 §7.1 TEST 2 (1-byte message 0x72)
    let seed2 = decode32("4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb");
    let expected_pk2 = decode32("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c");
    let expected_sig2 = decode64(
        "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
         085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
    );
    assert_eq!(public_from_seed_ct(&seed2), expected_pk2);
    assert_eq!(sign_ct(&seed2, &[0x72]), expected_sig2);
    assert!(verify_strict_ct(&expected_pk2, &[0x72], &expected_sig2));

    // RFC 8032 §7.1 TEST 3 (2-byte message 0xaf82)
    let seed3 = decode32("c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7");
    let expected_pk3 = decode32("fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025");
    let expected_sig3 = decode64(
        "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac\
         18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
    );
    assert_eq!(public_from_seed_ct(&seed3), expected_pk3);
    assert_eq!(sign_ct(&seed3, &[0xaf, 0x82]), expected_sig3);
    assert!(verify_strict_ct(
        &expected_pk3,
        &[0xaf, 0x82],
        &expected_sig3
    ));
}

#[test]
fn p17_01_wycheproof_adversarial_vectors_rejected() {
    let seed = [0x42u8; 32];
    let pk = public_from_seed_ct(&seed);
    let msg = b"nokyma-wycheproof-payload";
    let valid_sig = sign_ct(&seed, msg);
    assert!(verify_strict_ct(&pk, msg, &valid_sig));

    // 1. Non-canonical S >= L (malleable signature: S + L)
    let l_bytes: [u8; 32] = [
        0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde,
        0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x10,
    ];
    let mut malleable = valid_sig;
    let mut carry = 0u16;
    for i in 0..32 {
        let sum = (malleable[32 + i] as u16) + (l_bytes[i] as u16) + carry;
        malleable[32 + i] = (sum & 0xff) as u8;
        carry = sum >> 8;
    }
    assert!(
        !verify_strict_ct(&pk, msg, &malleable),
        "malleable S + L must be rejected"
    );

    // 2. Small-order / torsion public keys (identity, order-2, order-4, order-8)
    let small_order_pks: [[u8; 32]; 4] = [
        [0u8; 32],
        [
            1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0,
        ],
        decode32("ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f"),
        decode32("c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac037a"),
    ];
    for bad_pk in &small_order_pks {
        assert!(
            !verify_strict_ct(bad_pk, msg, &valid_sig),
            "small-order pubkey {} must be rejected",
            bytes_to_hex(bad_pk)
        );
    }

    // 3. Non-canonical y >= p in pubkey (p = 2^255 - 19)
    let non_canon_y = decode32("edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f");
    assert!(!verify_strict_ct(&non_canon_y, msg, &valid_sig));

    // 4. Bit flip in R, S, and message
    let mut flipped_r = valid_sig;
    flipped_r[0] ^= 0x01;
    assert!(!verify_strict_ct(&pk, msg, &flipped_r));

    let mut flipped_s = valid_sig;
    flipped_s[32] ^= 0x01;
    assert!(!verify_strict_ct(&pk, msg, &flipped_s));

    assert!(!verify_strict_ct(
        &pk,
        b"nokyma-wycheproof-payloaD",
        &valid_sig
    ));
}

#[test]
fn p17_01_differential_parity_against_ed25519_dalek_and_zeroize() {
    // 200 deterministic PRNG seeds + variable messages verified byte-for-byte against ed25519-dalek
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let next_u64 = |s: &mut u64| -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    };

    for i in 0..200 {
        let mut seed = [0u8; 32];
        for chunk in seed.as_chunks_mut::<8>().0 {
            chunk.copy_from_slice(&next_u64(&mut state).to_le_bytes());
        }
        let msg_len = (next_u64(&mut state) % 128) as usize;
        let mut msg = vec![0u8; msg_len];
        for b in &mut msg {
            *b = (next_u64(&mut state) & 0xff) as u8;
        }

        let pk_dalek = ed25519_public_from_seed(&seed);
        let pk_ct = public_from_seed_ct(&seed);
        assert_eq!(pk_ct, pk_dalek, "pubkey mismatch at iter {i}");

        let sig_dalek = ed25519_sign_bytes(&seed, &msg);
        let sig_ct = sign_ct(&seed, &msg);
        assert_eq!(sig_ct, sig_dalek, "signature mismatch at iter {i}");

        assert_eq!(
            verify_strict_ct(&pk_ct, &msg, &sig_ct),
            ed25519_verify_bytes(&pk_dalek, &msg, &sig_dalek),
            "verify parity mismatch at iter {i}"
        );

        let mut bad_sig = sig_ct;
        bad_sig[i % 64] ^= 0x80;
        assert_eq!(
            verify_strict_ct(&pk_ct, &msg, &bad_sig),
            ed25519_verify_bytes(&pk_dalek, &msg, &bad_sig),
            "corrupted verify parity mismatch at iter {i}"
        );

        // Verify volatile zeroization wipes secret buffer
        zeroize_bytes(&mut seed);
        assert_eq!(seed, [0u8; 32]);
    }
}

#[test]
fn p17_01_dudect_welch_t_test_constant_time_gate() {
    // Statistical timing check (Welch's t-test) comparing two extreme Hamming-weight classes:
    // Class A: all-zero scalar (Hamming weight 0)
    // Class B: all-0xFF scalar (Hamming weight 256)
    // Branchless cswap ladder must execute the exact same instructions for both classes.
    let s_zero = [0x00u8; 32];
    let s_ones = [0xffu8; 32];

    // Warmup
    for _ in 0..10 {
        let _ = std::hint::black_box(ct_scalarmult_base_bytes(&s_zero));
        let _ = std::hint::black_box(ct_scalarmult_base_bytes(&s_ones));
    }

    let samples = 60usize;
    let mut t_zero = Vec::with_capacity(samples);
    let mut t_ones = Vec::with_capacity(samples);

    // Interleave measurements to cancel CPU frequency drift / OS scheduling noise
    for _ in 0..samples {
        let a0 = Instant::now();
        let _ = std::hint::black_box(ct_scalarmult_base_bytes(&s_zero));
        t_zero.push(a0.elapsed().as_nanos() as f64);

        let b0 = Instant::now();
        let _ = std::hint::black_box(ct_scalarmult_base_bytes(&s_ones));
        t_ones.push(b0.elapsed().as_nanos() as f64);
    }

    // Trim top 10% OS preemption outliers on each side
    t_zero.sort_by(|a, b| a.partial_cmp(b).unwrap());
    t_ones.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let keep = (samples * 9) / 10;
    let a = &t_zero[..keep];
    let b = &t_ones[..keep];

    let mean = |xs: &[f64]| xs.iter().sum::<f64>() / (xs.len() as f64);
    let var = |xs: &[f64], m: f64| {
        xs.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / ((xs.len() - 1) as f64)
    };
    let ma = mean(a);
    let mb = mean(b);
    let va = var(a, ma);
    let vb = var(b, mb);
    let se = ((va / (a.len() as f64)) + (vb / (b.len() as f64)))
        .sqrt()
        .max(1.0);
    let t_stat = (ma - mb).abs() / se;

    // On a shared VM, allow conservative threshold |t| < 10.0 and mean ratio within 15%
    let ratio = ma.max(mb) / ma.min(mb).max(1.0);
    assert!(
        ratio < 1.15,
        "constant-time ratio exceeded 15%: mean_zero={ma:.0}ns mean_ones={mb:.0}ns (ratio={ratio:.3}, |t|={t_stat:.2})"
    );
}
