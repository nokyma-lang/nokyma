//! # `nokyma-sec` — Capacidades Zero-Trust, Configuración Multi-Stage y Criptografía Pura
//!
//! Núcleo de seguridad sin autoridad ambiental de Nokyma (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`),
//! primitivas `SHA-256` / `SHA-512` (FIPS 180-4), `HMAC-SHA256` (RFC 2104), firmas asimétricas
//! `Ed25519` (RFC 8032) y sobres autenticados anti-replay.

pub mod caps;
pub mod config;
pub mod crypto;
pub mod ed25519;
pub mod ed25519_ct;
pub mod envelope;
pub mod jwt;
pub mod media;

pub use caps::{EnvCapData, FsCapData, NetCapData};
pub use config::{ConfigCapData, load_and_validate_stage_config, lookup_dotted};
pub use crypto::{
    bytes_to_hex, constant_time_eq_bytes, hex_to_bytes, hmac_sha256_bytes, sha256_bytes,
};
pub use ed25519::{
    ed25519_public_from_seed, ed25519_sign_bytes, ed25519_verify_bytes, sha512_bytes,
};
pub use envelope::{EnvelopeOutcome, seal_envelope_str, verify_envelope_str};
pub use jwt::{
    JwtClaims, base64url_decode, base64url_encode, jwt_sign_eddsa, jwt_sign_hs256,
    jwt_verify_eddsa, jwt_verify_hs256, pbkdf2_sha256_hash, pbkdf2_sha256_verify,
};
pub use media::{base64_decode, base64_encode, sniff_safe_image_mime};
