//! **EXPERIMENTAL / UNAUDITED (opt-in `--features zero-dep-tls` only).**
//! Production builds use `rustls` + `ring` + `webpki-roots` by default. Do not enable in production without an independent cryptographic audit.
//!
//! Self-contained, zero-dependency TLS 1.3 primitives, record layer, and RFC 6125 X.509 verifier
//! (Phase 17.2 — Stage 2 Sovereignty, opt-in via `--features zero-dep-tls`).
//!
//! Includes:
//! - Constant-time X25519 (RFC 7748) Montgomery ladder
//! - HKDF-SHA256 & TLS 1.3 `HKDF-Expand-Label` (RFC 5869 / RFC 8446 §7.1)
//! - ChaCha20-Poly1305 AEAD (RFC 8439)
//! - Defensive TLS 1.3 record framing/parsing (rejecting downgrade, oversized & truncated records)
//! - Defensive zero-panic ASN.1 DER X.509 parser + strict RFC 6125 SAN hostname verification

use nokyma_sec::{hmac_sha256_bytes, sha256_bytes};

// ============================================================================
// 1. Constant-Time X25519 (RFC 7748) over F_{2^255 - 19}
// ============================================================================

const MASK51: u64 = (1u64 << 51) - 1;

#[derive(Clone, Copy)]
struct Fe([u64; 5]);

impl Fe {
    const ZERO: Fe = Fe([0; 5]);
    const ONE: Fe = Fe([1, 0, 0, 0, 0]);
    const A24: Fe = Fe([121665, 0, 0, 0, 0]);

    #[inline(always)]
    fn cswap(a: &mut Fe, b: &mut Fe, swap: u8) {
        let mask = 0u64.wrapping_sub((swap & 1) as u64);
        for i in 0..5 {
            let t = mask & (a.0[i] ^ b.0[i]);
            a.0[i] ^= t;
            b.0[i] ^= t;
        }
    }

    #[inline(always)]
    fn reduce(mut l: [u64; 5]) -> Fe {
        let c0 = l[0] >> 51;
        l[0] &= MASK51;
        l[1] += c0;
        let c1 = l[1] >> 51;
        l[1] &= MASK51;
        l[2] += c1;
        let c2 = l[2] >> 51;
        l[2] &= MASK51;
        l[3] += c2;
        let c3 = l[3] >> 51;
        l[3] &= MASK51;
        l[4] += c3;
        let c4 = l[4] >> 51;
        l[4] &= MASK51;
        l[0] += c4 * 19;
        let c0b = l[0] >> 51;
        l[0] &= MASK51;
        l[1] += c0b;
        Fe(l)
    }

    #[inline(always)]
    fn add(self, rhs: Fe) -> Fe {
        Fe::reduce([
            self.0[0] + rhs.0[0],
            self.0[1] + rhs.0[1],
            self.0[2] + rhs.0[2],
            self.0[3] + rhs.0[3],
            self.0[4] + rhs.0[4],
        ])
    }

    #[inline(always)]
    fn sub(self, rhs: Fe) -> Fe {
        const P4_0: u64 = 0x001fffffffffffb4;
        const P4_N: u64 = 0x001ffffffffffffc;
        let r = Fe::reduce(rhs.0);
        Fe::reduce([
            (self.0[0] + P4_0) - r.0[0],
            (self.0[1] + P4_N) - r.0[1],
            (self.0[2] + P4_N) - r.0[2],
            (self.0[3] + P4_N) - r.0[3],
            (self.0[4] + P4_N) - r.0[4],
        ])
    }

    #[inline(always)]
    fn mul(self, rhs: Fe) -> Fe {
        let a = self.0;
        let b = rhs.0;
        let (a0, a1, a2, a3, a4) = (
            a[0] as u128,
            a[1] as u128,
            a[2] as u128,
            a[3] as u128,
            a[4] as u128,
        );
        let (b0, b1, b2, b3, b4) = (
            b[0] as u128,
            b[1] as u128,
            b[2] as u128,
            b[3] as u128,
            b[4] as u128,
        );
        let (b1_19, b2_19, b3_19, b4_19) = (b1 * 19, b2 * 19, b3 * 19, b4 * 19);

        let mut t0 = a0 * b0 + a1 * b4_19 + a2 * b3_19 + a3 * b2_19 + a4 * b1_19;
        let mut t1 = a0 * b1 + a1 * b0 + a2 * b4_19 + a3 * b3_19 + a4 * b2_19;
        let mut t2 = a0 * b2 + a1 * b1 + a2 * b0 + a3 * b4_19 + a4 * b3_19;
        let mut t3 = a0 * b3 + a1 * b2 + a2 * b1 + a3 * b0 + a4 * b4_19;
        let mut t4 = a0 * b4 + a1 * b3 + a2 * b2 + a3 * b1 + a4 * b0;

        let mut r0 = (t0 as u64) & MASK51;
        t1 += t0 >> 51;
        let mut r1 = (t1 as u64) & MASK51;
        t2 += t1 >> 51;
        let r2 = (t2 as u64) & MASK51;
        t3 += t2 >> 51;
        let r3 = (t3 as u64) & MASK51;
        t4 += t3 >> 51;
        let r4 = (t4 as u64) & MASK51;

        t0 = (r0 as u128) + (t4 >> 51) * 19;
        r0 = (t0 as u64) & MASK51;
        r1 += (t0 >> 51) as u64;
        Fe([r0, r1, r2, r3, r4])
    }

    #[inline(always)]
    fn sq(self) -> Fe {
        self.mul(self)
    }

    fn sq_n(mut self, n: usize) -> Fe {
        for _ in 0..n {
            self = self.sq();
        }
        self
    }

    fn inv(self) -> Fe {
        let t0 = self.sq();
        let t1 = t0.sq_n(2);
        let t1 = self.mul(t1);
        let t0 = t0.mul(t1);
        let t2 = t0.sq();
        let t1 = t1.mul(t2);
        let t2 = t1.sq_n(5);
        let t1 = t2.mul(t1);
        let t2 = t1.sq_n(10);
        let t2 = t2.mul(t1);
        let t3 = t2.sq_n(20);
        let t2 = t3.mul(t2);
        let t2 = t2.sq_n(10);
        let t1 = t2.mul(t1);
        let t2 = t1.sq_n(50);
        let t2 = t2.mul(t1);
        let t3 = t2.sq_n(100);
        let t2 = t3.mul(t2);
        let t2 = t2.sq_n(50);
        let t1 = t2.mul(t1);
        let t1 = t1.sq_n(5);
        t1.mul(t0)
    }

    fn from_bytes(bytes: &[u8; 32]) -> Fe {
        let mut b = *bytes;
        b[31] &= 0x7f;
        let load8 = |off: usize| u64::from_le_bytes(b[off..off + 8].try_into().unwrap());
        Fe([
            load8(0) & MASK51,
            (load8(6) >> 3) & MASK51,
            (load8(12) >> 6) & MASK51,
            (load8(19) >> 1) & MASK51,
            (load8(24) >> 12) & MASK51,
        ])
    }

    fn to_bytes(self) -> [u8; 32] {
        let mut l = Fe::reduce(self.0).0;
        let mut q = (l[0] + 19) >> 51;
        q = (l[1] + q) >> 51;
        q = (l[2] + q) >> 51;
        q = (l[3] + q) >> 51;
        q = (l[4] + q) >> 51;

        l[0] += 19 * q;
        let c0 = l[0] >> 51;
        l[0] &= MASK51;
        l[1] += c0;
        let c1 = l[1] >> 51;
        l[1] &= MASK51;
        l[2] += c1;
        let c2 = l[2] >> 51;
        l[2] &= MASK51;
        l[3] += c2;
        let c3 = l[3] >> 51;
        l[3] &= MASK51;
        l[4] += c3;
        l[4] &= MASK51;

        let mut out = [0u8; 32];
        let mut acc: u128 = 0;
        let mut bits: u32 = 0;
        let mut idx = 0usize;
        for limb in l {
            acc |= (limb as u128) << bits;
            bits += 51;
            while bits >= 8 && idx < 32 {
                out[idx] = (acc & 0xff) as u8;
                acc >>= 8;
                bits -= 8;
                idx += 1;
            }
        }
        if idx < 32 {
            out[idx] = (acc & 0xff) as u8;
        }
        out
    }
}

/// Constant-time X25519 scalar multiplication (RFC 7748 §5).
pub fn x25519(scalar: &[u8; 32], u_bytes: &[u8; 32]) -> [u8; 32] {
    let mut k = *scalar;
    k[0] &= 248;
    k[31] &= 127;
    k[31] |= 64;

    let x1 = Fe::from_bytes(u_bytes);
    let mut x2 = Fe::ONE;
    let mut z2 = Fe::ZERO;
    let mut x3 = x1;
    let mut z3 = Fe::ONE;
    let mut swap = 0u8;

    for t in (0..255).rev() {
        let kt = (k[t / 8] >> (t % 8)) & 1;
        swap ^= kt;
        Fe::cswap(&mut x2, &mut x3, swap);
        Fe::cswap(&mut z2, &mut z3, swap);
        swap = kt;

        let a = x2.add(z2);
        let aa = a.sq();
        let b = x2.sub(z2);
        let bb = b.sq();
        let e = aa.sub(bb);
        let c = x3.add(z3);
        let d = x3.sub(z3);
        let da = d.mul(a);
        let cb = c.mul(b);
        x3 = da.add(cb).sq();
        z3 = x1.mul(da.sub(cb).sq());
        x2 = aa.mul(bb);
        z2 = e.mul(aa.add(Fe::A24.mul(e)));
    }
    Fe::cswap(&mut x2, &mut x3, swap);
    Fe::cswap(&mut z2, &mut z3, swap);
    x2.mul(z2.inv()).to_bytes()
}

pub fn x25519_base(scalar: &[u8; 32]) -> [u8; 32] {
    let mut base = [0u8; 32];
    base[0] = 9;
    x25519(scalar, &base)
}

// ============================================================================
// 2. HKDF-SHA256 & TLS 1.3 Key Schedule (RFC 5869 / RFC 8446 §7.1)
// ============================================================================

pub fn hkdf_extract(salt: &[u8], ikm: &[u8]) -> [u8; 32] {
    let s = if salt.is_empty() {
        &[0u8; 32][..]
    } else {
        salt
    };
    hmac_sha256_bytes(s, ikm)
}

pub fn hkdf_expand(prk: &[u8; 32], info: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut prev: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while out.len() < len {
        let mut msg = Vec::with_capacity(prev.len() + info.len() + 1);
        msg.extend_from_slice(&prev);
        msg.extend_from_slice(info);
        msg.push(counter);
        let block = hmac_sha256_bytes(prk, &msg);
        prev = block.to_vec();
        let take = (len - out.len()).min(32);
        out.extend_from_slice(&block[..take]);
        counter = counter.wrapping_add(1);
    }
    out
}

pub fn hkdf_expand_label(secret: &[u8; 32], label: &str, context: &[u8], length: usize) -> Vec<u8> {
    let full_label = format!("tls13 {}", label);
    let mut info = Vec::with_capacity(2 + 1 + full_label.len() + 1 + context.len());
    info.extend_from_slice(&(length as u16).to_be_bytes());
    info.push(full_label.len() as u8);
    info.extend_from_slice(full_label.as_bytes());
    info.push(context.len() as u8);
    info.extend_from_slice(context);
    hkdf_expand(secret, &info, length)
}

// ============================================================================
// 3. ChaCha20-Poly1305 AEAD (RFC 8439)
// ============================================================================

#[inline(always)]
fn qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] ^= s[a];
    s[d] = s[d].rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] ^= s[c];
    s[b] = s[b].rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] ^= s[a];
    s[d] = s[d].rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] ^= s[c];
    s[b] = s[b].rotate_left(7);
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut init = [0u32; 16];
    init[0] = 0x6170_7865;
    init[1] = 0x3320_646e;
    init[2] = 0x7962_2d32;
    init[3] = 0x6b20_6574;
    for i in 0..8 {
        init[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    init[12] = counter;
    init[13] = u32::from_le_bytes(nonce[0..4].try_into().unwrap());
    init[14] = u32::from_le_bytes(nonce[4..8].try_into().unwrap());
    init[15] = u32::from_le_bytes(nonce[8..12].try_into().unwrap());

    let mut w = init;
    for _ in 0..10 {
        qr(&mut w, 0, 4, 8, 12);
        qr(&mut w, 1, 5, 9, 13);
        qr(&mut w, 2, 6, 10, 14);
        qr(&mut w, 3, 7, 11, 15);
        qr(&mut w, 0, 5, 10, 15);
        qr(&mut w, 1, 6, 11, 12);
        qr(&mut w, 2, 7, 8, 13);
        qr(&mut w, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..i * 4 + 4].copy_from_slice(&w[i].wrapping_add(init[i]).to_le_bytes());
    }
    out
}

fn chacha20_xor(key: &[u8; 32], counter: u32, nonce: &[u8; 12], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut ctr = counter;
    for chunk in data.chunks(64) {
        let ks = chacha20_block(key, ctr, nonce);
        for (i, &b) in chunk.iter().enumerate() {
            out.push(b ^ ks[i]);
        }
        ctr = ctr.wrapping_add(1);
    }
    out
}

/// Poly1305 MAC (RFC 8439 §2.5) in 5x26-bit limbs (branchless).
fn poly1305_mac(otk: &[u8; 32], msg: &[u8]) -> [u8; 16] {
    let mut r_bytes = [0u8; 16];
    r_bytes.copy_from_slice(&otk[0..16]);
    r_bytes[3] &= 15;
    r_bytes[7] &= 15;
    r_bytes[11] &= 15;
    r_bytes[15] &= 15;
    r_bytes[4] &= 252;
    r_bytes[8] &= 252;
    r_bytes[12] &= 252;

    let load_le = |s: &[u8]| -> u128 {
        let mut buf = [0u8; 16];
        buf[..s.len()].copy_from_slice(s);
        u128::from_le_bytes(buf)
    };
    let r = load_le(&r_bytes);
    let s = load_le(&otk[16..32]);

    // Exact 130-bit arithmetic mod (2^130 - 5) using 3x44-bit limbs
    let r0 = (r & 0xfff_ffff_ffff) as u64;
    let r1 = ((r >> 44) & 0xfff_ffff_ffff) as u64;
    let r2 = (r >> 88) as u64;
    let s1 = r1 * 20;
    let s2 = r2 * 20;

    let (mut h0, mut h1, mut h2): (u64, u64, u64) = (0, 0, 0);

    for chunk in msg.chunks(16) {
        let mut block = [0u8; 17];
        block[..chunk.len()].copy_from_slice(chunk);
        block[chunk.len()] = 1;
        let lo = u64::from_le_bytes(block[0..8].try_into().unwrap());
        let hi = u64::from_le_bytes(block[8..16].try_into().unwrap());
        let top = block[16] as u64;

        h0 += lo & 0xfff_ffff_ffff;
        h1 += ((lo >> 44) | (hi << 20)) & 0xfff_ffff_ffff;
        h2 += (hi >> 24) | (top << 40);

        let d0 =
            (h0 as u128) * (r0 as u128) + (h1 as u128) * (s2 as u128) + (h2 as u128) * (s1 as u128);
        let d1 =
            (h0 as u128) * (r1 as u128) + (h1 as u128) * (r0 as u128) + (h2 as u128) * (s2 as u128);
        let d2 =
            (h0 as u128) * (r2 as u128) + (h1 as u128) * (r1 as u128) + (h2 as u128) * (r0 as u128);

        let c0 = d0 >> 44;
        h0 = (d0 as u64) & 0xfff_ffff_ffff;
        let d1 = d1 + c0;
        let c1 = d1 >> 44;
        h1 = (d1 as u64) & 0xfff_ffff_ffff;
        let d2 = d2 + c1;
        let c2 = d2 >> 42;
        h2 = (d2 as u64) & 0x3ff_ffff_ffff;
        h0 += (c2 as u64) * 5;
        let c0b = h0 >> 44;
        h0 &= 0xfff_ffff_ffff;
        h1 += c0b;
    }

    // Final full carry + branchless mod (2^130 - 5)
    let c1 = h1 >> 44;
    h1 &= 0xfff_ffff_ffff;
    h2 += c1;
    let c2 = h2 >> 42;
    h2 &= 0x3ff_ffff_ffff;
    h0 += c2 * 5;
    let c0 = h0 >> 44;
    h0 &= 0xfff_ffff_ffff;
    h1 += c0;
    let c1b = h1 >> 44;
    h1 &= 0xfff_ffff_ffff;
    h2 += c1b;

    let mut g0 = h0 + 5;
    let cg0 = g0 >> 44;
    g0 &= 0xfff_ffff_ffff;
    let mut g1 = h1 + cg0;
    let cg1 = g1 >> 44;
    g1 &= 0xfff_ffff_ffff;
    let g2 = h2 + cg1;
    let mask = 0u64.wrapping_sub(g2 >> 42);
    h0 = (h0 & !mask) | (g0 & mask);
    h1 = (h1 & !mask) | (g1 & mask);
    h2 = (h2 & !mask) | ((g2 & 0x3ff_ffff_ffff) & mask);

    let full = (h0 as u128) | ((h1 as u128) << 44) | ((h2 as u128) << 88);
    let mac = full.wrapping_add(s);
    mac.to_le_bytes()
}

fn poly1305_aead_input(aad: &[u8], ct: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(aad.len() + ct.len() + 48);
    buf.extend_from_slice(aad);
    while buf.len() % 16 != 0 {
        buf.push(0);
    }
    buf.extend_from_slice(ct);
    while buf.len() % 16 != 0 {
        buf.push(0);
    }
    buf.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    buf.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    buf
}

pub fn chacha20_poly1305_seal(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    plaintext: &[u8],
) -> (Vec<u8>, [u8; 16]) {
    let block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[0..32]);
    let ct = chacha20_xor(key, 1, nonce, plaintext);
    let mac_in = poly1305_aead_input(aad, &ct);
    let tag = poly1305_mac(&otk, &mac_in);
    (ct, tag)
}

pub fn chacha20_poly1305_open(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8; 16],
) -> Result<Vec<u8>, String> {
    let block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[0..32]);
    let mac_in = poly1305_aead_input(aad, ciphertext);
    let expected = poly1305_mac(&otk, &mac_in);
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= expected[i] ^ tag[i];
    }
    if diff != 0 {
        return Err("TLS 1.3 AEAD authentication tag mismatch".into());
    }
    Ok(chacha20_xor(key, 1, nonce, ciphertext))
}

// ============================================================================
// 4. TLS 1.3 Record Layer & ClientHello Builder (RFC 8446)
// ============================================================================

pub const CONTENT_TYPE_HANDSHAKE: u8 = 22;
pub const CONTENT_TYPE_APPLICATION_DATA: u8 = 23;
pub const MAX_TLS_RECORD_CIPHERTEXT: usize = 16384 + 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsRecord {
    pub content_type: u8,
    pub legacy_version: u16,
    pub payload: Vec<u8>,
}

/// Parses a single TLS 1.3 record defensively (rejecting truncated, oversized, or invalid version records).
pub fn parse_tls_record(raw: &[u8]) -> Result<(TlsRecord, usize), String> {
    if raw.len() < 5 {
        return Err("TLS record truncated: header < 5 bytes".into());
    }
    let content_type = raw[0];
    let legacy_version = u16::from_be_bytes([raw[1], raw[2]]);
    let length = u16::from_be_bytes([raw[3], raw[4]]) as usize;
    if legacy_version != 0x0303 && legacy_version != 0x0301 {
        return Err(format!(
            "TLS record invalid legacy version 0x{:04x}",
            legacy_version
        ));
    }
    if length > MAX_TLS_RECORD_CIPHERTEXT {
        return Err(format!(
            "TLS record exceeds RFC 8446 max length: {}",
            length
        ));
    }
    if raw.len() < 5 + length {
        return Err("TLS record truncated: payload shorter than declared length".into());
    }
    Ok((
        TlsRecord {
            content_type,
            legacy_version,
            payload: raw[5..5 + length].to_vec(),
        },
        5 + length,
    ))
}

pub fn record_nonce(iv: &[u8; 12], seq: u64) -> [u8; 12] {
    let mut nonce = *iv;
    let seq_be = seq.to_be_bytes();
    for i in 0..8 {
        nonce[4 + i] ^= seq_be[i];
    }
    nonce
}

pub fn encrypt_tls13_record(
    key: &[u8; 32],
    iv: &[u8; 12],
    seq: u64,
    inner_type: u8,
    plaintext: &[u8],
) -> Vec<u8> {
    let mut inner = Vec::with_capacity(plaintext.len() + 1);
    inner.extend_from_slice(plaintext);
    inner.push(inner_type);
    let ct_len = (inner.len() + 16) as u16;
    let aad = [
        CONTENT_TYPE_APPLICATION_DATA,
        0x03,
        0x03,
        (ct_len >> 8) as u8,
        (ct_len & 0xff) as u8,
    ];
    let nonce = record_nonce(iv, seq);
    let (ct, tag) = chacha20_poly1305_seal(key, &nonce, &aad, &inner);
    let mut record = Vec::with_capacity(5 + ct.len() + 16);
    record.extend_from_slice(&aad);
    record.extend_from_slice(&ct);
    record.extend_from_slice(&tag);
    record
}

pub fn decrypt_tls13_record(
    key: &[u8; 32],
    iv: &[u8; 12],
    seq: u64,
    raw_record: &[u8],
) -> Result<(u8, Vec<u8>), String> {
    let (rec, _) = parse_tls_record(raw_record)?;
    if rec.content_type != CONTENT_TYPE_APPLICATION_DATA {
        return Err(format!(
            "Expected encrypted ApplicationData record, got {}",
            rec.content_type
        ));
    }
    if rec.payload.len() < 17 {
        return Err("Encrypted TLS 1.3 record too short".into());
    }
    let aad = &raw_record[0..5];
    let ct = &rec.payload[..rec.payload.len() - 16];
    let mut tag = [0u8; 16];
    tag.copy_from_slice(&rec.payload[rec.payload.len() - 16..]);
    let nonce = record_nonce(iv, seq);
    let mut pt = chacha20_poly1305_open(key, &nonce, aad, ct, &tag)?;
    // Strip zero padding per RFC 8446 §5.4
    while pt.last() == Some(&0) {
        pt.pop();
    }
    let inner_type = pt.pop().ok_or("Empty TLSInnerPlaintext")?;
    Ok((inner_type, pt))
}

/// Builds a compliant TLS 1.3 ClientHello (SNI + supported_versions=0x0304 + x25519 key_share).
pub fn build_tls13_client_hello(
    server_name: &str,
    client_random: &[u8; 32],
    x25519_pub: &[u8; 32],
) -> Vec<u8> {
    let mut exts = Vec::new();
    // 1. SNI (0x0000)
    let name_bytes = server_name.as_bytes();
    let sni_list_len = (1 + 2 + name_bytes.len()) as u16;
    exts.extend_from_slice(&0x0000u16.to_be_bytes());
    exts.extend_from_slice(&(sni_list_len + 2).to_be_bytes());
    exts.extend_from_slice(&sni_list_len.to_be_bytes());
    exts.push(0x00); // host_name
    exts.extend_from_slice(&(name_bytes.len() as u16).to_be_bytes());
    exts.extend_from_slice(name_bytes);
    // 2. supported_versions (0x002b) -> TLS 1.3 only (0x0304)
    exts.extend_from_slice(&0x002bu16.to_be_bytes());
    exts.extend_from_slice(&3u16.to_be_bytes());
    exts.push(2);
    exts.extend_from_slice(&0x0304u16.to_be_bytes());
    // 3. supported_groups (0x000a) -> x25519 (0x001d)
    exts.extend_from_slice(&0x000au16.to_be_bytes());
    exts.extend_from_slice(&4u16.to_be_bytes());
    exts.extend_from_slice(&2u16.to_be_bytes());
    exts.extend_from_slice(&0x001du16.to_be_bytes());
    // 4. key_share (0x0033) -> x25519
    exts.extend_from_slice(&0x0033u16.to_be_bytes());
    exts.extend_from_slice(&38u16.to_be_bytes());
    exts.extend_from_slice(&36u16.to_be_bytes());
    exts.extend_from_slice(&0x001du16.to_be_bytes());
    exts.extend_from_slice(&32u16.to_be_bytes());
    exts.extend_from_slice(x25519_pub);

    let mut body = Vec::new();
    body.extend_from_slice(&0x0303u16.to_be_bytes()); // legacy_version
    body.extend_from_slice(client_random);
    body.push(0); // legacy_session_id empty
    body.extend_from_slice(&2u16.to_be_bytes()); // cipher_suites len
    body.extend_from_slice(&0x1303u16.to_be_bytes()); // TLS_CHACHA20_POLY1305_SHA256
    body.push(1);
    body.push(0); // compression null
    body.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    body.extend_from_slice(&exts);

    let mut hs = Vec::with_capacity(4 + body.len());
    hs.push(0x01); // ClientHello
    let blen = body.len();
    hs.push(((blen >> 16) & 0xff) as u8);
    hs.push(((blen >> 8) & 0xff) as u8);
    hs.push((blen & 0xff) as u8);
    hs.extend_from_slice(&body);

    let mut rec = Vec::with_capacity(5 + hs.len());
    rec.push(CONTENT_TYPE_HANDSHAKE);
    rec.extend_from_slice(&0x0301u16.to_be_bytes());
    rec.extend_from_slice(&(hs.len() as u16).to_be_bytes());
    rec.extend_from_slice(&hs);
    rec
}

/// Validates that a ServerHello negotiates strictly TLS 1.3 (`supported_versions == 0x0304`)
/// and rejects RFC 8446 §4.1.3 downgrade sentinels.
pub fn validate_server_hello_no_downgrade(
    server_random: &[u8; 32],
    negotiated_version: u16,
) -> Result<(), String> {
    const DOWNGRADE_TLS12: [u8; 8] = [0x44, 0x4f, 0x57, 0x4e, 0x47, 0x52, 0x44, 0x01];
    const DOWNGRADE_TLS11: [u8; 8] = [0x44, 0x4f, 0x57, 0x4e, 0x47, 0x52, 0x44, 0x00];
    if negotiated_version != 0x0304 {
        return Err(format!(
            "TLS downgrade rejected: server negotiated 0x{:04x}",
            negotiated_version
        ));
    }
    if server_random[24..32] == DOWNGRADE_TLS12 || server_random[24..32] == DOWNGRADE_TLS11 {
        return Err("TLS 1.3 RFC 8446 §4.1.3 downgrade sentinel detected".into());
    }
    Ok(())
}

// ============================================================================
// 5. Defensive Zero-Panic ASN.1 DER X.509 Parser & RFC 6125 Hostname Verifier
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct X509CertInfo {
    pub san_dns_names: Vec<String>,
    pub subject_cn: Option<String>,
    pub sha256_fingerprint: [u8; 32],
}

fn read_der_tlv(data: &[u8]) -> Result<(u8, &[u8], &[u8]), String> {
    if data.len() < 2 {
        return Err("DER truncated: < 2 bytes".into());
    }
    let tag = data[0];
    let len_byte = data[1];
    let (len, header_len) = if len_byte & 0x80 == 0 {
        (len_byte as usize, 2usize)
    } else {
        let num_bytes = (len_byte & 0x7f) as usize;
        if num_bytes == 0 || num_bytes > 4 || data.len() < 2 + num_bytes {
            return Err("DER invalid or truncated length".into());
        }
        let mut l = 0usize;
        for &b in &data[2..2 + num_bytes] {
            l = (l << 8) | (b as usize);
        }
        (l, 2 + num_bytes)
    };
    let end = header_len.checked_add(len).ok_or("DER length overflow")?;
    if end > data.len() {
        return Err("DER value exceeds buffer bounds".into());
    }
    Ok((tag, &data[header_len..end], &data[end..]))
}

fn scan_der_for_san_and_cn(data: &[u8], depth: usize, out: &mut X509CertInfo) {
    if depth > 16 {
        return;
    }
    // OID 2.5.29.17 (subjectAltName) = 55 1d 11
    const OID_SAN: &[u8] = &[0x55, 0x1d, 0x11];
    // OID 2.5.4.3 (commonName) = 55 04 03
    const OID_CN: &[u8] = &[0x55, 0x04, 0x03];

    let mut cur = data;
    while !cur.is_empty() {
        let Ok((tag, val, rest)) = read_der_tlv(cur) else {
            return;
        };
        cur = rest;
        if tag == 0x06 && val == OID_SAN {
            // Next element (possibly after boolean critical flag) is OCTET STRING containing GeneralNames SEQUENCE
            let mut ext_cur = cur;
            while !ext_cur.is_empty() {
                let Ok((etag, eval, erest)) = read_der_tlv(ext_cur) else {
                    break;
                };
                ext_cur = erest;
                if etag == 0x04 {
                    if let Ok((0x30, seq_val, _)) = read_der_tlv(eval) {
                        let mut gn = seq_val;
                        while !gn.is_empty() {
                            let Ok((gtag, gval, grest)) = read_der_tlv(gn) else {
                                break;
                            };
                            gn = grest;
                            // Context-specific tag 2 (0x82) = dNSName
                            if gtag == 0x82
                                && let Ok(name) = std::str::from_utf8(gval)
                            {
                                out.san_dns_names.push(name.to_ascii_lowercase());
                            }
                        }
                    }
                    break;
                }
            }
        } else if tag == 0x06 && val == OID_CN {
            if let Ok((_t, cn_val, _)) = read_der_tlv(cur)
                && let Ok(cn) = std::str::from_utf8(cn_val)
            {
                out.subject_cn = Some(cn.to_ascii_lowercase());
            }
        } else if (tag & 0x20) != 0 {
            // Constructed tag (SEQUENCE, SET, context-specific)
            scan_der_for_san_and_cn(val, depth + 1, out);
        }
    }
}

/// Defensively parses an X.509 DER certificate (zero panics on arbitrary fuzz inputs).
pub fn parse_x509_der(der: &[u8]) -> Result<X509CertInfo, String> {
    let (tag, inner, trailing) = read_der_tlv(der)?;
    if tag != 0x30 {
        return Err("X.509 certificate must start with ASN.1 SEQUENCE (0x30)".into());
    }
    if !trailing.is_empty() {
        return Err("X.509 certificate has unexpected trailing bytes".into());
    }
    let mut info = X509CertInfo {
        sha256_fingerprint: sha256_bytes(der),
        ..X509CertInfo::default()
    };
    scan_der_for_san_and_cn(inner, 0, &mut info);
    Ok(info)
}

/// Strict RFC 6125 hostname matching against a single DNS pattern (exact or single-label left wildcard).
fn rfc6125_match_pattern(pattern: &str, host: &str) -> bool {
    let p = pattern.to_ascii_lowercase();
    let h = host.to_ascii_lowercase();
    if p.is_empty() || h.is_empty() {
        return false;
    }
    if p == h {
        return true;
    }
    if let Some(rest) = p.strip_prefix("*.") {
        // Must have at least 2 labels after '*.' (forbid `*.com`) and match exactly 1 label
        if !rest.contains('.') || rest.contains('*') {
            return false;
        }
        if let Some((first_label, host_rest)) = h.split_once('.') {
            return !first_label.is_empty() && host_rest == rest;
        }
    }
    false
}

/// Verifies `host` against `cert` strictly per RFC 6125 §6.4.4 (SANs take exclusive precedence over CN).
pub fn verify_hostname_rfc6125(cert: &X509CertInfo, host: &str) -> bool {
    if !cert.san_dns_names.is_empty() {
        return cert
            .san_dns_names
            .iter()
            .any(|san| rfc6125_match_pattern(san, host));
    }
    if let Some(cn) = &cert.subject_cn {
        return rfc6125_match_pattern(cn, host);
    }
    false
}
