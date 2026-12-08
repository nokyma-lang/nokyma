//! RFC 7519 JWT (`HS256` + `EdDSA/Ed25519`) fail-closed y RFC 2898 `PBKDF2-HMAC-SHA256`
//! endurecido (OWASP ≥600,000 iteraciones, sal CSPRNG, `AuthError` tipado).

use crate::crypto::{
    bytes_to_hex, constant_time_eq_bytes, hex_to_bytes, hmac_sha256_bytes, sha256_bytes,
};
use crate::ed25519::{ed25519_sign_bytes, ed25519_verify_bytes};
use nokyma_json::{escape_json_str, parse_json_str, JsonVal};
use zeroize::Zeroize;

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// OWASP minimum recommended PBKDF2-HMAC-SHA256 iteration count.
pub const PBKDF2_MIN_ITERATIONS: u32 = 600_000;
/// Upper bound on iterations accepted during `pbkdf2_sha256_verify` to prevent CPU DoS.
pub const PBKDF2_MAX_ITERATIONS: u32 = 5_000_000;

/// Typed authentication & token verification errors (replaces untyped string errors).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    InvalidToken,
    InvalidAlgorithm,
    MissingExpiration,
    TokenExpired,
    TokenNotYetValid,
    InvalidIssuer,
    InvalidAudience,
    InvalidKey,
}

impl AuthError {
    /// Stable machine-readable error code for Nokyma stdlib / i18n layers.
    pub fn as_code(&self) -> &'static str {
        match self {
            AuthError::InvalidToken => "INVALID_TOKEN",
            AuthError::InvalidAlgorithm => "INVALID_ALGORITHM",
            AuthError::MissingExpiration => "MISSING_EXPIRATION",
            AuthError::TokenExpired => "TOKEN_EXPIRED",
            AuthError::TokenNotYetValid => "TOKEN_NOT_YET_VALID",
            AuthError::InvalidIssuer => "INVALID_ISSUER",
            AuthError::InvalidAudience => "INVALID_AUDIENCE",
            AuthError::InvalidKey => "INVALID_KEY",
        }
    }
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_code())
    }
}

impl std::error::Error for AuthError {}

/// Optional expected claim constraints (`iss`, `aud`) for JWT verification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JwtVerifyOptions {
    pub expected_iss: Option<String>,
    pub expected_aud: Option<String>,
}

/// Codifica bytes en Base64URL sin padding (RFC 4648 §5).
pub fn base64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[(n & 0x3F) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = (input[i] as u32) << 16;
        out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
    } else if rem == 2 {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
        out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
    }
    out
}

fn b64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

/// Decodifica una cadena Base64URL sin padding (RFC 4648 §5).
pub fn base64url_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let a = b64_val(bytes[i]).ok_or("Invalid base64url char")?;
        let b = b64_val(bytes[i + 1]).ok_or("Invalid base64url char")?;
        let c = b64_val(bytes[i + 2]).ok_or("Invalid base64url char")?;
        let d = b64_val(bytes[i + 3]).ok_or("Invalid base64url char")?;
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xFF) as u8);
        out.push(((n >> 8) & 0xFF) as u8);
        out.push((n & 0xFF) as u8);
        i += 4;
    }
    let rem = bytes.len() - i;
    if rem == 2 {
        let a = b64_val(bytes[i]).ok_or("Invalid base64url char")?;
        let b = b64_val(bytes[i + 1]).ok_or("Invalid base64url char")?;
        let n = (a << 18) | (b << 12);
        out.push(((n >> 16) & 0xFF) as u8);
    } else if rem == 3 {
        let a = b64_val(bytes[i]).ok_or("Invalid base64url char")?;
        let b = b64_val(bytes[i + 1]).ok_or("Invalid base64url char")?;
        let c = b64_val(bytes[i + 2]).ok_or("Invalid base64url char")?;
        let n = (a << 18) | (b << 12) | (c << 6);
        out.push(((n >> 16) & 0xFF) as u8);
        out.push(((n >> 8) & 0xFF) as u8);
    } else if rem == 1 {
        return Err("Invalid base64url length".into());
    }
    Ok(out)
}

/// Claims estándar de autenticación y autorización en Nokyma.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JwtClaims {
    pub sub: String,
    pub roles: String,
    pub scopes: String,
    pub iat: i64,
    pub exp: i64,
}

fn encode_claims_json(c: &JwtClaims) -> String {
    format!(
        "{{\"exp\":{},\"iat\":{},\"roles\":{},\"scopes\":{},\"sub\":{}}}",
        c.exp,
        c.iat,
        escape_json_str(&c.roles),
        escape_json_str(&c.scopes),
        escape_json_str(&c.sub)
    )
}

fn verify_jwt_header_alg(header_b64: &str, expected_alg: &str) -> Result<(), AuthError> {
    let hdr_bytes = base64url_decode(header_b64).map_err(|_| AuthError::InvalidToken)?;
    let hdr_str = std::str::from_utf8(&hdr_bytes).map_err(|_| AuthError::InvalidToken)?;
    let JsonVal::Obj(map) = parse_json_str(hdr_str).map_err(|_| AuthError::InvalidToken)? else {
        return Err(AuthError::InvalidToken);
    };
    match map.get("alg") {
        Some(JsonVal::Str(alg)) if alg == expected_alg => Ok(()),
        _ => Err(AuthError::InvalidAlgorithm),
    }
}

fn decode_and_validate_claims(
    payload_b64: &str,
    now_secs: i64,
    opts: &JwtVerifyOptions,
) -> Result<JwtClaims, AuthError> {
    let payload_bytes = base64url_decode(payload_b64).map_err(|_| AuthError::InvalidToken)?;
    let payload_str = std::str::from_utf8(&payload_bytes).map_err(|_| AuthError::InvalidToken)?;
    let JsonVal::Obj(map) = parse_json_str(payload_str).map_err(|_| AuthError::InvalidToken)?
    else {
        return Err(AuthError::InvalidToken);
    };

    // Fail-closed: `exp` MUST be present and strictly positive numeric timestamp.
    let exp = match map.get("exp") {
        Some(JsonVal::Num(n)) if n.is_finite() && *n > 0.0 => *n as i64,
        _ => return Err(AuthError::MissingExpiration),
    };
    if now_secs >= exp {
        return Err(AuthError::TokenExpired);
    }

    // Optional `nbf` (Not Before) enforcement if present
    if let Some(nbf_val) = map.get("nbf") {
        let JsonVal::Num(n) = nbf_val else {
            return Err(AuthError::InvalidToken);
        };
        if !n.is_finite() {
            return Err(AuthError::InvalidToken);
        }
        if now_secs < (*n as i64) {
            return Err(AuthError::TokenNotYetValid);
        }
    }

    // Optional `iss` and `aud` enforcement when configured
    if let Some(ref exp_iss) = opts.expected_iss {
        match map.get("iss") {
            Some(JsonVal::Str(s)) if s == exp_iss => {}
            _ => return Err(AuthError::InvalidIssuer),
        }
    }
    if let Some(ref exp_aud) = opts.expected_aud {
        match map.get("aud") {
            Some(JsonVal::Str(s)) if s == exp_aud => {}
            _ => return Err(AuthError::InvalidAudience),
        }
    }

    let get_str = |k: &str| -> String {
        match map.get(k) {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => String::new(),
        }
    };
    let iat = match map.get("iat") {
        Some(JsonVal::Num(n)) if n.is_finite() => *n as i64,
        _ => 0,
    };

    Ok(JwtClaims {
        sub: get_str("sub"),
        roles: get_str("roles"),
        scopes: get_str("scopes"),
        iat,
        exp,
    })
}

/// Firma un JWT con `HS256` (`HMAC-SHA256`).
pub fn jwt_sign_hs256(secret: &str, claims: &JwtClaims) -> String {
    let hdr = base64url_encode(b"{\"alg\":\"HS256\",\"typ\":\"JWT\"}");
    let pay = base64url_encode(encode_claims_json(claims).as_bytes());
    let signing_input = format!("{}.{}", hdr, pay);
    let sig = hmac_sha256_bytes(secret.as_bytes(), signing_input.as_bytes());
    format!("{}.{}", signing_input, base64url_encode(&sig))
}

/// Verifica un JWT `HS256` en tiempo constante (algoritmo exacto, `exp > 0` obligatorio, `nbf`).
pub fn jwt_verify_hs256(secret: &str, token: &str, now_secs: i64) -> Result<JwtClaims, AuthError> {
    jwt_verify_hs256_with_options(secret, token, now_secs, &JwtVerifyOptions::default())
}

/// Verifica un JWT `HS256` con validación opcional de `iss`/`aud`.
pub fn jwt_verify_hs256_with_options(
    secret: &str,
    token: &str,
    now_secs: i64,
    opts: &JwtVerifyOptions,
) -> Result<JwtClaims, AuthError> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(AuthError::InvalidToken);
    }
    verify_jwt_header_alg(parts[0], "HS256")?;
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let expected_sig = hmac_sha256_bytes(secret.as_bytes(), signing_input.as_bytes());
    let got_sig = base64url_decode(parts[2]).map_err(|_| AuthError::InvalidToken)?;
    if !constant_time_eq_bytes(&expected_sig, &got_sig) {
        return Err(AuthError::InvalidToken);
    }
    decode_and_validate_claims(parts[1], now_secs, opts)
}

/// Firma un JWT con `EdDSA` (`Ed25519` RFC 8032 en tiempo constante con zeroize).
pub fn jwt_sign_eddsa(seed_hex: &str, claims: &JwtClaims) -> Result<String, String> {
    let mut seed_vec = hex_to_bytes(seed_hex)?;
    if seed_vec.len() != 32 {
        seed_vec.zeroize();
        return Err("Ed25519 seed must be 32 bytes (64 hex chars)".into());
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&seed_vec);
    seed_vec.zeroize();
    let hdr = base64url_encode(b"{\"alg\":\"EdDSA\",\"typ\":\"JWT\"}");
    let pay = base64url_encode(encode_claims_json(claims).as_bytes());
    let signing_input = format!("{}.{}", hdr, pay);
    let sig = ed25519_sign_bytes(&seed, signing_input.as_bytes());
    seed.zeroize();
    Ok(format!("{}.{}", signing_input, base64url_encode(&sig)))
}

/// Verifica un JWT `EdDSA` (`Ed25519`) estrictamente (algoritmo exacto, `exp > 0` obligatorio, `nbf`).
pub fn jwt_verify_eddsa(pub_hex: &str, token: &str, now_secs: i64) -> Result<JwtClaims, AuthError> {
    jwt_verify_eddsa_with_options(pub_hex, token, now_secs, &JwtVerifyOptions::default())
}

/// Verifica un JWT `EdDSA` con validación opcional de `iss`/`aud`.
pub fn jwt_verify_eddsa_with_options(
    pub_hex: &str,
    token: &str,
    now_secs: i64,
    opts: &JwtVerifyOptions,
) -> Result<JwtClaims, AuthError> {
    let pub_vec = hex_to_bytes(pub_hex).map_err(|_| AuthError::InvalidKey)?;
    if pub_vec.len() != 32 {
        return Err(AuthError::InvalidKey);
    }
    let mut pk = [0u8; 32];
    pk.copy_from_slice(&pub_vec);
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(AuthError::InvalidToken);
    }
    verify_jwt_header_alg(parts[0], "EdDSA")?;
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let sig_vec = base64url_decode(parts[2]).map_err(|_| AuthError::InvalidToken)?;
    if sig_vec.len() != 64 {
        return Err(AuthError::InvalidToken);
    }
    let mut sig = [0u8; 64];
    sig.copy_from_slice(&sig_vec);
    if !ed25519_verify_bytes(&pk, signing_input.as_bytes(), &sig) {
        return Err(AuthError::InvalidToken);
    }
    decode_and_validate_claims(parts[1], now_secs, opts)
}

/// Stack-only PBKDF2-HMAC-SHA256 (32-byte DK, zero heap allocations in the inner loop).
pub fn pbkdf2_hmac_sha256_32(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let iters = iterations.max(1);
    let mut key_block = [0u8; 64];
    if password.len() > 64 {
        let hashed = sha256_bytes(password);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..password.len()].copy_from_slice(password);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut msg = Vec::with_capacity(salt.len() + 4);
    msg.extend_from_slice(salt);
    msg.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256_bytes(password, &msg);
    let mut acc = u;

    let mut inner_buf = [0u8; 96];
    let mut outer_buf = [0u8; 96];
    inner_buf[..64].copy_from_slice(&ipad);
    outer_buf[..64].copy_from_slice(&opad);

    for _ in 1..iters {
        inner_buf[64..96].copy_from_slice(&u);
        let inner_hash = sha256_bytes(&inner_buf);
        outer_buf[64..96].copy_from_slice(&inner_hash);
        u = sha256_bytes(&outer_buf);
        for j in 0..32 {
            acc[j] ^= u[j];
        }
    }

    key_block.zeroize();
    ipad.zeroize();
    opad.zeroize();
    inner_buf.zeroize();
    outer_buf.zeroize();
    acc
}

/// Genera un hash de contraseña autocontenido `pbkdf2_sha256$<iter>$<salt_hex>$<dk_hex>`.
/// Aplica un mínimo OWASP de `600_000` iteraciones; si `salt` está vacío, genera 16 bytes CSPRNG.
pub fn pbkdf2_sha256_hash(password: &str, salt: &str, iterations: u32) -> String {
    let iters = iterations.clamp(PBKDF2_MIN_ITERATIONS, PBKDF2_MAX_ITERATIONS);
    let salt_bytes: Vec<u8> = if salt.is_empty() {
        let mut rnd = [0u8; 16];
        let _ = getrandom::getrandom(&mut rnd);
        rnd.to_vec()
    } else {
        salt.as_bytes().to_vec()
    };
    let dk = pbkdf2_hmac_sha256_32(password.as_bytes(), &salt_bytes, iters);
    format!(
        "pbkdf2_sha256${}${}${}",
        iters,
        bytes_to_hex(&salt_bytes),
        bytes_to_hex(&dk)
    )
}

/// Verifica una contraseña contra un hash `pbkdf2_sha256$...` en tiempo constante con cota anti-DoS.
pub fn pbkdf2_sha256_verify(password: &str, encoded: &str) -> bool {
    let parts: Vec<&str> = encoded.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2_sha256" {
        return false;
    }
    let Ok(iters) = parts[1].parse::<u32>() else {
        return false;
    };
    if iters == 0 || iters > PBKDF2_MAX_ITERATIONS {
        return false;
    }
    let Ok(salt_bytes) = hex_to_bytes(parts[2]) else {
        return false;
    };
    let Ok(expected_dk) = hex_to_bytes(parts[3]) else {
        return false;
    };
    if expected_dk.len() != 32 {
        return false;
    }
    let got_dk = pbkdf2_hmac_sha256_32(password.as_bytes(), &salt_bytes, iters);
    constant_time_eq_bytes(&got_dk, &expected_dk)
}
