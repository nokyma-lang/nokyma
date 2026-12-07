//! RFC 7519 JWT (`HS256` + `EdDSA/Ed25519`) y RFC 2898 `PBKDF2-HMAC-SHA256` con cero dependencias externas.

use crate::crypto::{
    bytes_to_hex, constant_time_eq_bytes, hex_to_bytes, hmac_sha256_bytes,
};
use crate::ed25519::{ed25519_sign_bytes, ed25519_verify_bytes};
use nokyma_json::{JsonVal, escape_json_str, parse_json_str};

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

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

fn decode_claims_json(raw: &str) -> Result<JwtClaims, String> {
    let val = parse_json_str(raw)?;
    let JsonVal::Obj(map) = val else {
        return Err("JWT payload is not a JSON object".into());
    };
    let get_str = |k: &str| -> String {
        match map.get(k) {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => String::new(),
        }
    };
    let get_i64 = |k: &str| -> i64 {
        match map.get(k) {
            Some(JsonVal::Num(n)) => *n as i64,
            _ => 0,
        }
    };
    Ok(JwtClaims {
        sub: get_str("sub"),
        roles: get_str("roles"),
        scopes: get_str("scopes"),
        iat: get_i64("iat"),
        exp: get_i64("exp"),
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

/// Verifica un JWT `HS256` en tiempo constante y valida `exp` contra `now_secs`.
pub fn jwt_verify_hs256(secret: &str, token: &str, now_secs: i64) -> Result<JwtClaims, String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err("INVALID_TOKEN".into());
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let expected_sig = hmac_sha256_bytes(secret.as_bytes(), signing_input.as_bytes());
    let got_sig = base64url_decode(parts[2]).map_err(|_| "INVALID_TOKEN".to_string())?;
    if !constant_time_eq_bytes(&expected_sig, &got_sig) {
        return Err("INVALID_TOKEN".into());
    }
    let payload_bytes = base64url_decode(parts[1]).map_err(|_| "INVALID_TOKEN".to_string())?;
    let payload_str = std::str::from_utf8(&payload_bytes).map_err(|_| "INVALID_TOKEN".to_string())?;
    let claims = decode_claims_json(payload_str).map_err(|_| "INVALID_TOKEN".to_string())?;
    if claims.exp > 0 && now_secs >= claims.exp {
        return Err("TOKEN_EXPIRED".into());
    }
    Ok(claims)
}

/// Firma un JWT con `EdDSA` (`Ed25519` RFC 8032).
pub fn jwt_sign_eddsa(seed_hex: &str, claims: &JwtClaims) -> Result<String, String> {
    let seed_vec = hex_to_bytes(seed_hex)?;
    if seed_vec.len() != 32 {
        return Err("Ed25519 seed must be 32 bytes (64 hex chars)".into());
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&seed_vec);
    let hdr = base64url_encode(b"{\"alg\":\"EdDSA\",\"typ\":\"JWT\"}");
    let pay = base64url_encode(encode_claims_json(claims).as_bytes());
    let signing_input = format!("{}.{}", hdr, pay);
    let sig = ed25519_sign_bytes(&seed, signing_input.as_bytes());
    Ok(format!("{}.{}", signing_input, base64url_encode(&sig)))
}

/// Verifica un JWT `EdDSA` (`Ed25519`) y valida `exp` contra `now_secs`.
pub fn jwt_verify_eddsa(pub_hex: &str, token: &str, now_secs: i64) -> Result<JwtClaims, String> {
    let pub_vec = hex_to_bytes(pub_hex).map_err(|_| "INVALID_TOKEN".to_string())?;
    if pub_vec.len() != 32 {
        return Err("INVALID_TOKEN".into());
    }
    let mut pk = [0u8; 32];
    pk.copy_from_slice(&pub_vec);
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err("INVALID_TOKEN".into());
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let sig_vec = base64url_decode(parts[2]).map_err(|_| "INVALID_TOKEN".to_string())?;
    if sig_vec.len() != 64 {
        return Err("INVALID_TOKEN".into());
    }
    let mut sig = [0u8; 64];
    sig.copy_from_slice(&sig_vec);
    if !ed25519_verify_bytes(&pk, signing_input.as_bytes(), &sig) {
        return Err("INVALID_TOKEN".into());
    }
    let payload_bytes = base64url_decode(parts[1]).map_err(|_| "INVALID_TOKEN".to_string())?;
    let payload_str = std::str::from_utf8(&payload_bytes).map_err(|_| "INVALID_TOKEN".to_string())?;
    let claims = decode_claims_json(payload_str).map_err(|_| "INVALID_TOKEN".to_string())?;
    if claims.exp > 0 && now_secs >= claims.exp {
        return Err("TOKEN_EXPIRED".into());
    }
    Ok(claims)
}

/// Deriva una clave de 32 bytes con PBKDF2-HMAC-SHA256 (RFC 2898).
fn pbkdf2_hmac_sha256_32(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let iters = iterations.max(1);
    let mut msg = Vec::with_capacity(salt.len() + 4);
    msg.extend_from_slice(salt);
    msg.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256_bytes(password, &msg);
    let mut acc = u;
    for _ in 1..iters {
        u = hmac_sha256_bytes(password, &u);
        for j in 0..32 {
            acc[j] ^= u[j];
        }
    }
    acc
}

/// Genera un hash de contraseña autocontenido `pbkdf2_sha256$<iter>$<salt_hex>$<dk_hex>`.
pub fn pbkdf2_sha256_hash(password: &str, salt: &str, iterations: u32) -> String {
    let iters = iterations.max(1_000);
    let dk = pbkdf2_hmac_sha256_32(password.as_bytes(), salt.as_bytes(), iters);
    format!(
        "pbkdf2_sha256${}${}${}",
        iters,
        bytes_to_hex(salt.as_bytes()),
        bytes_to_hex(&dk)
    )
}

/// Verifica una contraseña contra un hash `pbkdf2_sha256$...` en tiempo constante.
pub fn pbkdf2_sha256_verify(password: &str, encoded: &str) -> bool {
    let parts: Vec<&str> = encoded.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2_sha256" {
        return false;
    }
    let Ok(iters) = parts[1].parse::<u32>() else {
        return false;
    };
    let Ok(salt_bytes) = hex_to_bytes(parts[2]) else {
        return false;
    };
    let Ok(expected_dk) = hex_to_bytes(parts[3]) else {
        return false;
    };
    let actual_dk = pbkdf2_hmac_sha256_32(password.as_bytes(), &salt_bytes, iters);
    constant_time_eq_bytes(&actual_dk, &expected_dk)
}
