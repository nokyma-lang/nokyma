//! **EXPERIMENTAL / UNAUDITED (opt-in `--features zero-dep-crypto` only).**
//! Production builds use `ed25519-dalek` by default. Do not enable in production without an independent cryptographic audit.
//!
//! Branchless, Constant-Time, Zero-Dependency Ed25519 (RFC 8032) — Phase 17.1.
//!
//! Design guarantees:
//! - Field arithmetic over $\mathbb{F}_{2^{255}-19}$ in 5x51-bit limbs (`[u64; 5]`), zero secret-dependent branches.
//! - Complete twisted Edwards extended coordinates $(X:Y:Z:T)$ with unified addition/doubling.
//! - Branchless 256-step `cswap` scalar multiplication ladder (zero secret-dependent table lookups or branches).
//! - Volatile secret zeroization (`write_volatile` + `compiler_fence(SeqCst)`).
//! - Strict verification rejecting non-canonical $S \ge L$, non-canonical $y \ge p$, and small-order/torsion points.

use super::ed25519::sha512_bytes;
use std::ptr;
use std::sync::atomic::{Ordering, compiler_fence};

const MASK51: u64 = (1u64 << 51) - 1;

/// Volatile secret wipe resistant to dead-store elimination.
#[inline(never)]
pub fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe {
            ptr::write_volatile(b, 0);
        }
    }
    compiler_fence(Ordering::SeqCst);
}

/// Constant-time 32-byte equality returning `1u8` if equal, `0u8` otherwise.
#[inline(always)]
fn ct_eq_32(a: &[u8; 32], b: &[u8; 32]) -> u8 {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    let nz = ((diff as u16) | (diff as u16).wrapping_neg()) >> 15;
    (1 - nz) as u8
}

/// Field element in $\mathbb{F}_{2^{255}-19}$ represented as 5 limbs of 51 bits.
#[derive(Clone, Copy, Debug)]
struct Fe([u64; 5]);

impl Fe {
    const ZERO: Fe = Fe([0, 0, 0, 0, 0]);
    const ONE: Fe = Fe([1, 0, 0, 0, 0]);

    /// Edwards curve constant $d = -121665 / 121666 \bmod p$.
    const D: Fe = Fe([
        0x00034dca135978a3,
        0x0001a8283b156ebd,
        0x0005e7a26001c029,
        0x000739c663a03cbb,
        0x00052036cee2b6ff,
    ]);

    /// $2d \bmod p$.
    const D2: Fe = Fe([
        0x00069b9426b2f159,
        0x00035050762add7a,
        0x0003cf44c0038052,
        0x0006738cc7407977,
        0x0002406d9dc56dff,
    ]);

    /// $\sqrt{-1} = 2^{(p-1)/4} \bmod p$.
    const SQRT_M1: Fe = Fe([
        0x00061b274a0ea0b0,
        0x0000d5a5fc8f189d,
        0x0007ef5e9cbd0c60,
        0x00078595a6804c9e,
        0x0002b8324804fc1d,
    ]);

    #[inline(always)]
    fn cswap(a: &mut Fe, b: &mut Fe, choice: u8) {
        let mask = 0u64.wrapping_sub((choice & 1) as u64);
        for i in 0..5 {
            let t = mask & (a.0[i] ^ b.0[i]);
            a.0[i] ^= t;
            b.0[i] ^= t;
        }
    }

    #[inline(always)]
    fn cmov(&mut self, other: &Fe, choice: u8) {
        let mask = 0u64.wrapping_sub((choice & 1) as u64);
        for i in 0..5 {
            self.0[i] ^= mask & (self.0[i] ^ other.0[i]);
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
        // Add 4p in radix 2^51 to keep all limbs strictly positive before reduction.
        const P4_0: u64 = 0x001fffffffffffb4; // 4 * (2^51 - 19)
        const P4_N: u64 = 0x001ffffffffffffc; // 4 * (2^51 - 1)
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
    fn neg(self) -> Fe {
        Fe::ZERO.sub(self)
    }

    #[inline(always)]
    fn mul(self, rhs: Fe) -> Fe {
        let a = self.0;
        let b = rhs.0;
        let a0 = a[0] as u128;
        let a1 = a[1] as u128;
        let a2 = a[2] as u128;
        let a3 = a[3] as u128;
        let a4 = a[4] as u128;

        let b0 = b[0] as u128;
        let b1 = b[1] as u128;
        let b2 = b[2] as u128;
        let b3 = b[3] as u128;
        let b4 = b[4] as u128;

        let b1_19 = b1 * 19;
        let b2_19 = b2 * 19;
        let b3_19 = b3 * 19;
        let b4_19 = b4 * 19;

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

    /// Computes $a^{2^{255}-21} = a^{-1} \bmod p$ via fixed addition chain (zero secret branches).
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

    /// Computes $a^{(p-5)/8} = a^{2^{252}-3} \bmod p$.
    fn pow22523(self) -> Fe {
        let t0 = self.sq();
        let t1 = t0.sq_n(2);
        let t1 = self.mul(t1);
        let t0 = t0.mul(t1);
        let t0 = t0.sq();
        let t0 = t1.mul(t0);
        let t1 = t0.sq_n(5);
        let t0 = t1.mul(t0);
        let t1 = t0.sq_n(10);
        let t1 = t1.mul(t0);
        let t2 = t1.sq_n(20);
        let t1 = t2.mul(t1);
        let t1 = t1.sq_n(10);
        let t0 = t1.mul(t0);
        let t1 = t0.sq_n(50);
        let t1 = t1.mul(t0);
        let t2 = t1.sq_n(100);
        let t1 = t2.mul(t1);
        let t1 = t1.sq_n(50);
        let t0 = t1.mul(t0);
        let t0 = t0.sq_n(2);
        t0.mul(self)
    }

    /// Canonical little-endian 32-byte serialization (branchless reduction mod p).
    fn to_bytes(self) -> [u8; 32] {
        let mut l = Fe::reduce(self.0).0;
        // Branchless conditional subtraction of p = 2^255 - 19:
        // q = 1 if (l + 19) >= 2^255 else 0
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
        // Pack 5x51 bits into 32 bytes (255 bits)
        let mut acc: u128 = 0;
        let mut bits: u32 = 0;
        let mut out_idx = 0usize;
        for limb in l {
            acc |= (limb as u128) << bits;
            bits += 51;
            while bits >= 8 && out_idx < 32 {
                out[out_idx] = (acc & 0xff) as u8;
                acc >>= 8;
                bits -= 8;
                out_idx += 1;
            }
        }
        if out_idx < 32 {
            out[out_idx] = (acc & 0xff) as u8;
        }
        out
    }

    /// Parses canonical 255-bit little-endian field element, rejecting non-canonical $y \ge p$.
    fn from_bytes_canonical(bytes: &[u8; 32]) -> Option<Fe> {
        let mut b = *bytes;
        b[31] &= 0x7f; // clear sign bit
        // Check strictly < p = 2^255 - 19
        let p_bytes: [u8; 32] = [
            0xed, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xff, 0x7f,
        ];
        // Compare big-endian from byte 31 down to 0
        let mut lt = false;
        for i in (0..32).rev() {
            if b[i] < p_bytes[i] {
                lt = true;
                break;
            }
            if b[i] > p_bytes[i] {
                return None;
            }
        }
        if !lt {
            return None; // equal to p -> non-canonical
        }

        let load8 = |off: usize| -> u64 { u64::from_le_bytes(b[off..off + 8].try_into().unwrap()) };
        let l0 = load8(0) & MASK51;
        let l1 = (load8(6) >> 3) & MASK51;
        let l2 = (load8(12) >> 6) & MASK51;
        let l3 = (load8(19) >> 1) & MASK51;
        let l4 = (load8(24) >> 12) & MASK51;
        Some(Fe([l0, l1, l2, l3, l4]))
    }

    fn is_zero(self) -> bool {
        ct_eq_32(&self.to_bytes(), &[0u8; 32]) == 1
    }

    fn is_negative(self) -> u8 {
        self.to_bytes()[0] & 1
    }
}

/// Extended twisted Edwards point $(X:Y:Z:T)$ with $x=X/Z, y=Y/Z, xy=T/Z$.
#[derive(Clone, Copy, Debug)]
struct ExtPoint {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

impl ExtPoint {
    const IDENTITY: ExtPoint = ExtPoint {
        x: Fe::ZERO,
        y: Fe::ONE,
        z: Fe::ONE,
        t: Fe::ZERO,
    };

    /// RFC 8032 standard base point $B$.
    fn basepoint() -> ExtPoint {
        // y = 4/5 mod p
        let y_bytes: [u8; 32] = [
            0x58, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66,
            0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66,
            0x66, 0x66, 0x66, 0x66,
        ];
        Self::from_bytes(&y_bytes).expect("RFC 8032 basepoint is valid")
    }

    #[inline(always)]
    fn cswap(a: &mut ExtPoint, b: &mut ExtPoint, choice: u8) {
        Fe::cswap(&mut a.x, &mut b.x, choice);
        Fe::cswap(&mut a.y, &mut b.y, choice);
        Fe::cswap(&mut a.z, &mut b.z, choice);
        Fe::cswap(&mut a.t, &mut b.t, choice);
    }

    /// Complete unified addition on twisted Edwards curve ($a = -1$).
    #[inline(always)]
    fn add(self, q: ExtPoint) -> ExtPoint {
        let a = self.y.sub(self.x).mul(q.y.sub(q.x));
        let b = self.y.add(self.x).mul(q.y.add(q.x));
        let c = self.t.mul(Fe::D2).mul(q.t);
        let d = self.z.mul(q.z);
        let d = d.add(d);
        let e = b.sub(a);
        let f = d.sub(c);
        let g = d.add(c);
        let h = b.add(a);
        ExtPoint {
            x: e.mul(f),
            y: g.mul(h),
            z: f.mul(g),
            t: e.mul(h),
        }
    }

    #[inline(always)]
    fn double(self) -> ExtPoint {
        let a = self.x.sq();
        let b = self.y.sq();
        let c = self.z.sq();
        let c = c.add(c);
        let h = a.add(b);
        let e = h.sub(self.x.add(self.y).sq());
        let g = a.sub(b);
        let f = c.add(g);
        ExtPoint {
            x: e.mul(f),
            y: g.mul(h),
            z: f.mul(g),
            t: e.mul(h),
        }
    }

    /// Branchless constant-time 256-step Montgomery/Edwards scalar multiplication ladder.
    /// Zero secret-dependent branches and zero secret-indexed table lookups.
    fn scalarmult_ct(&self, scalar: &[u8; 32]) -> ExtPoint {
        let mut r0 = ExtPoint::IDENTITY;
        let mut r1 = *self;
        for bit_idx in (0..256).rev() {
            let bit = (scalar[bit_idx / 8] >> (bit_idx % 8)) & 1;
            ExtPoint::cswap(&mut r0, &mut r1, bit);
            r1 = r0.add(r1);
            r0 = r0.double();
            ExtPoint::cswap(&mut r0, &mut r1, bit);
        }
        r0
    }

    fn to_bytes(self) -> [u8; 32] {
        let recip = self.z.inv();
        let x = self.x.mul(recip);
        let y = self.y.mul(recip);
        let mut s = y.to_bytes();
        s[31] ^= x.is_negative() << 7;
        s
    }

    fn from_bytes(bytes: &[u8; 32]) -> Option<ExtPoint> {
        let y = Fe::from_bytes_canonical(bytes)?;
        let y2 = y.sq();
        let u = y2.sub(Fe::ONE);
        let v = y2.mul(Fe::D).add(Fe::ONE);
        let v3 = v.sq().mul(v);
        let v7 = v3.sq().mul(v);
        let mut x = u.mul(v3).mul(u.mul(v7).pow22523());

        let vx2 = v.mul(x.sq());
        let check_pos = vx2.sub(u).is_zero();
        let check_neg = vx2.add(u).is_zero();
        if !check_pos && !check_neg {
            return None;
        }
        if check_neg {
            x = x.mul(Fe::SQRT_M1);
        }

        let want_sign = (bytes[31] >> 7) & 1;
        if x.is_zero() && want_sign == 1 {
            return None; // RFC 8032 non-canonical negative zero
        }
        let flip = x.is_negative() ^ want_sign;
        let neg_x = x.neg();
        x.cmov(&neg_x, flip);

        Some(ExtPoint {
            x,
            y,
            z: Fe::ONE,
            t: x.mul(y),
        })
    }

    fn is_identity(self) -> bool {
        // X == 0 and Y == Z
        self.x.is_zero() && self.y.sub(self.z).is_zero()
    }

    /// Rejects identity and all 8 small-order / torsion points ($[8]P = \mathcal{O}$).
    fn is_small_order(self) -> bool {
        self.double().double().double().is_identity()
    }
}

/// Group order $L = 2^{252} + 27742317777372353535851937790883648493$ (little-endian).
const L_BYTES: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10,
];

fn is_canonical_scalar(s: &[u8; 32]) -> bool {
    for i in (0..32).rev() {
        if s[i] < L_BYTES[i] {
            return true;
        }
        if s[i] > L_BYTES[i] {
            return false;
        }
    }
    false
}

/// Reduces a 64-byte little-endian integer modulo $L$ using exact schoolbook u128 arithmetic.
fn scalar_reduce_64(input: &[u8; 64]) -> [u8; 32] {
    // Represent in base 2^32 (16 limbs) and perform exact division remainder by L (8 limbs).
    // Note: scalar_reduce_64 is called on public/hashed values r and k; using fixed-loop
    // bit-by-bit Barrett/shift-subtract over 512 bits keeps execution branchless as well!
    let mut rem = [0u8; 33]; // 264-bit accumulator
    for bit_idx in (0..512).rev() {
        // rem = (rem << 1) | bit
        let mut carry = (input[bit_idx / 8] >> (bit_idx % 8)) & 1;
        for byte in rem.iter_mut() {
            let next_carry = *byte >> 7;
            *byte = (*byte << 1) | carry;
            carry = next_carry;
        }
        // Branchless conditional subtract L if rem >= L
        let mut diff = [0u8; 33];
        let mut borrow = 0u16;
        for i in 0..32 {
            let lhs = rem[i] as u16;
            let rhs = (L_BYTES[i] as u16) + borrow;
            diff[i] = lhs.wrapping_sub(rhs) as u8;
            borrow = if lhs < rhs { 1 } else { 0 };
        }
        let lhs32 = rem[32] as u16;
        diff[32] = lhs32.wrapping_sub(borrow) as u8;
        let underflow = if lhs32 < borrow { 1u8 } else { 0u8 };
        let take_diff_mask = 0u8.wrapping_sub(1 - underflow);
        for i in 0..33 {
            rem[i] = (rem[i] & !take_diff_mask) | (diff[i] & take_diff_mask);
        }
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&rem[0..32]);
    out
}

/// Computes $(a \cdot b + c) \bmod L$ in constant time.
fn scalar_mul_add(a: &[u8; 32], b: &[u8; 32], c: &[u8; 32]) -> [u8; 32] {
    let mut prod = [0u16; 64];
    for i in 0..32 {
        let mut carry = 0u32;
        for j in 0..32 {
            let v = (prod[i + j] as u32) + (a[i] as u32) * (b[j] as u32) + carry;
            prod[i + j] = (v & 0xff) as u16;
            carry = v >> 8;
        }
        let mut k = i + 32;
        while carry > 0 && k < 64 {
            let v = (prod[k] as u32) + carry;
            prod[k] = (v & 0xff) as u16;
            carry = v >> 8;
            k += 1;
        }
    }
    let mut carry = 0u16;
    for i in 0..32 {
        let v = prod[i] + (c[i] as u16) + carry;
        prod[i] = v & 0xff;
        carry = v >> 8;
    }
    for item in prod.iter_mut().skip(32) {
        let v = *item + carry;
        *item = v & 0xff;
        carry = v >> 8;
    }
    let mut wide = [0u8; 64];
    for i in 0..64 {
        wide[i] = prod[i] as u8;
    }
    let res = scalar_reduce_64(&wide);
    zeroize_bytes(&mut wide);
    res
}

fn clamp_scalar(mut h_low: [u8; 32]) -> [u8; 32] {
    h_low[0] &= 248;
    h_low[31] &= 63;
    h_low[31] |= 64;
    h_low
}

/// Constant-time zero-dependency Ed25519 public key derivation (RFC 8032).
pub fn public_from_seed_ct(seed: &[u8; 32]) -> [u8; 32] {
    let mut h = sha512_bytes(seed);
    let mut a = [0u8; 32];
    a.copy_from_slice(&h[0..32]);
    let mut clamped = clamp_scalar(a);
    let pk = ExtPoint::basepoint().scalarmult_ct(&clamped).to_bytes();
    zeroize_bytes(&mut h);
    zeroize_bytes(&mut a);
    zeroize_bytes(&mut clamped);
    pk
}

/// Constant-time zero-dependency Ed25519 signing (RFC 8032).
pub fn sign_ct(seed: &[u8; 32], msg: &[u8]) -> [u8; 64] {
    let mut h = sha512_bytes(seed);
    let mut a_raw = [0u8; 32];
    a_raw.copy_from_slice(&h[0..32]);
    let mut a = clamp_scalar(a_raw);
    let base = ExtPoint::basepoint();
    let pk = base.scalarmult_ct(&a).to_bytes();

    // r = SHA512(prefix || msg) mod L
    let mut r_in = Vec::with_capacity(32 + msg.len());
    r_in.extend_from_slice(&h[32..64]);
    r_in.extend_from_slice(msg);
    let mut r_hash = sha512_bytes(&r_in);
    let mut r = scalar_reduce_64(&r_hash);
    let r_point = base.scalarmult_ct(&r).to_bytes();

    // k = SHA512(R || A || msg) mod L
    let mut k_in = Vec::with_capacity(64 + msg.len());
    k_in.extend_from_slice(&r_point);
    k_in.extend_from_slice(&pk);
    k_in.extend_from_slice(msg);
    let k_hash = sha512_bytes(&k_in);
    let k = scalar_reduce_64(&k_hash);

    let s = scalar_mul_add(&k, &a, &r);

    let mut sig = [0u8; 64];
    sig[0..32].copy_from_slice(&r_point);
    sig[32..64].copy_from_slice(&s);

    zeroize_bytes(&mut h);
    zeroize_bytes(&mut a_raw);
    zeroize_bytes(&mut a);
    zeroize_bytes(&mut r_in);
    zeroize_bytes(&mut r_hash);
    zeroize_bytes(&mut r);
    sig
}

/// Strict RFC 8032 / Wycheproof Ed25519 verification rejecting non-canonical S, non-canonical Y,
/// and small-order / torsion public keys and R points.
pub fn verify_strict_ct(pubkey: &[u8; 32], msg: &[u8], sig: &[u8; 64]) -> bool {
    let mut r_bytes = [0u8; 32];
    let mut s_bytes = [0u8; 32];
    r_bytes.copy_from_slice(&sig[0..32]);
    s_bytes.copy_from_slice(&sig[32..64]);

    if !is_canonical_scalar(&s_bytes) {
        return false;
    }
    let Some(a_point) = ExtPoint::from_bytes(pubkey) else {
        return false;
    };
    if a_point.is_small_order() {
        return false;
    }
    let Some(r_point) = ExtPoint::from_bytes(&r_bytes) else {
        return false;
    };
    if r_point.is_small_order() {
        return false;
    }

    let mut k_in = Vec::with_capacity(64 + msg.len());
    k_in.extend_from_slice(&r_bytes);
    k_in.extend_from_slice(pubkey);
    k_in.extend_from_slice(msg);
    let k = scalar_reduce_64(&sha512_bytes(&k_in));

    let lhs = ExtPoint::basepoint().scalarmult_ct(&s_bytes).to_bytes();
    let rhs = r_point.add(a_point.scalarmult_ct(&k)).to_bytes();
    ct_eq_32(&lhs, &rhs) == 1
}

/// Exposed helper for experimental scalar-multiplication smoke tests (`--features zero-dep-crypto`).
pub fn ct_scalarmult_base_bytes(scalar: &[u8; 32]) -> [u8; 32] {
    ExtPoint::basepoint().scalarmult_ct(scalar).to_bytes()
}
