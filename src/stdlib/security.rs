pub use nokyma_sec::ed25519::{
    ed25519_public_from_seed, ed25519_sign_bytes, ed25519_verify_bytes, sha512_bytes,
};
pub use nokyma_sec::envelope::{EnvelopeOutcome, seal_envelope_str, verify_envelope_str};

use crate::runtime::vm::Value;
use nokyma_sec::{
    bytes_to_hex, constant_time_eq_bytes, hex_to_bytes, hmac_sha256_bytes, sha256_bytes,
};

fn parse_32_hex(hex: &str, label: &str) -> Result<[u8; 32], String> {
    let raw = hex_to_bytes(hex).map_err(|e| format!("{}: {}", label, e))?;
    raw.try_into()
        .map_err(|_| format!("{}: se esperaban 32 bytes (64 hex chars)", label))
}

fn parse_64_hex(hex: &str, label: &str) -> Result<[u8; 64], String> {
    let raw = hex_to_bytes(hex).map_err(|e| format!("{}: {}", label, e))?;
    raw.try_into()
        .map_err(|_| format!("{}: se esperaban 64 bytes (128 hex chars)", label))
}

pub fn verify_envelope_val(secret: &str, raw: &str, min_seq: i64) -> Value {
    match verify_envelope_str(secret, raw, min_seq) {
        EnvelopeOutcome::Verified {
            sender,
            seq,
            payload,
        } => Value::enum_val(
            "EnvelopeResult",
            "Verified",
            vec![
                Value::from_string(sender),
                Value::Int(seq),
                Value::from_string(payload),
            ],
        ),
        EnvelopeOutcome::Rejected(reason) => Value::enum_val(
            "EnvelopeResult",
            "Rejected",
            vec![Value::from_string(reason)],
        ),
    }
}

pub fn try_call_security(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "sha256" => Some(match args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(bytes_to_hex(&sha256_bytes(
                s.as_bytes(),
            )))),
            _ => Err("sha256 espera (String)".into()),
        }),
        "hmac_sha256" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(key)), Some(Value::String(msg))) => Ok(Value::from_string(
                bytes_to_hex(&hmac_sha256_bytes(key.as_bytes(), msg.as_bytes())),
            )),
            _ => Err("hmac_sha256 espera (String, String)".into()),
        }),
        "constant_time_eq" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(a)), Some(Value::String(b))) => Ok(Value::Bool(
                constant_time_eq_bytes(a.as_bytes(), b.as_bytes()),
            )),
            _ => Err("constant_time_eq espera (String, String)".into()),
        }),
        "seal_envelope" => Some(
            match (args.first(), args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::String(secret)),
                    Some(Value::String(sender)),
                    Some(Value::Int(seq)),
                    Some(Value::String(payload)),
                ) => seal_envelope_str(secret, sender, *seq, payload).map(Value::from_string),
                _ => Err("seal_envelope espera (String, String, Int, String)".into()),
            },
        ),
        "verify_envelope" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::String(secret)), Some(Value::String(raw)), Some(Value::Int(min_seq))) => {
                Ok(verify_envelope_val(secret, raw, *min_seq))
            }
            _ => Err("verify_envelope espera (String, String, Int)".into()),
        }),
        "ed25519_public_key" => Some(match args.first() {
            Some(Value::String(seed_hex)) => parse_32_hex(seed_hex, "ed25519_public_key")
                .map(|seed| Value::from_string(bytes_to_hex(&ed25519_public_from_seed(&seed)))),
            _ => Err("ed25519_public_key espera (String)".into()),
        }),
        "ed25519_sign" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(seed_hex)), Some(Value::String(msg))) => {
                parse_32_hex(seed_hex, "ed25519_sign").map(|seed| {
                    Value::from_string(bytes_to_hex(&ed25519_sign_bytes(&seed, msg.as_bytes())))
                })
            }
            _ => Err("ed25519_sign espera (String, String)".into()),
        }),
        "sign_cap_from_seed" => Some(match args.first() {
            Some(Value::String(seed_hex)) => {
                parse_32_hex(seed_hex, "sign_cap_from_seed").map(|seed| {
                    Value::handle(crate::stdlib::caps::NativeHandle::SignCap(
                        std::sync::Arc::new(seed),
                    ))
                })
            }
            _ => Err("sign_cap_from_seed expects (String)".into()),
        }),
        "sign_cap_public_key" => Some(match args.first().and_then(Value::as_handle) {
            Some(crate::stdlib::caps::NativeHandle::SignCap(seed)) => Ok(Value::from_string(
                bytes_to_hex(&ed25519_public_from_seed(seed)),
            )),
            _ => Err("sign_cap_public_key expects (SignCap)".into()),
        }),
        "sign_cap_sign" => Some(
            match (args.first().and_then(Value::as_handle), args.get(1)) {
                (
                    Some(crate::stdlib::caps::NativeHandle::SignCap(seed)),
                    Some(Value::String(msg)),
                ) => Ok(Value::from_string(bytes_to_hex(&ed25519_sign_bytes(
                    seed,
                    msg.as_bytes(),
                )))),
                _ => Err("sign_cap_sign expects (SignCap, String)".into()),
            },
        ),
        "ed25519_verify" => Some(match (args.first(), args.get(1), args.get(2)) {
            (
                Some(Value::String(pub_hex)),
                Some(Value::String(msg)),
                Some(Value::String(sig_hex)),
            ) => match (
                parse_32_hex(pub_hex, "ed25519_verify(pubkey)"),
                parse_64_hex(sig_hex, "ed25519_verify(sig)"),
            ) {
                (Ok(pk), Ok(sig)) => {
                    Ok(Value::Bool(ed25519_verify_bytes(&pk, msg.as_bytes(), &sig)))
                }
                _ => Ok(Value::Bool(false)),
            },
            _ => Err("ed25519_verify espera (String, String, String)".into()),
        }),
        "hex_encode" => Some(match args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(bytes_to_hex(s.as_bytes()))),
            _ => Err("hex_encode expects (String)".into()),
        }),
        "hex_decode_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = match args.first() {
                Some(Value::String(hex)) => match hex_to_bytes(hex) {
                    Ok(raw) => String::from_utf8(raw).map(Value::from_string).map_err(|_| {
                        DriverFailure::new(
                            ErrorKind::Malformed,
                            "hex_decode_try",
                            "decoded bytes are not valid UTF-8",
                        )
                    }),
                    Err(e) => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "hex_decode_try",
                        e,
                    )),
                },
                _ => Err(DriverFailure::new(
                    ErrorKind::InvalidInput,
                    "hex_decode_try",
                    "expects (String)",
                )),
            };
            Ok(into_result_value(res))
        }),
        "base64_encode" => Some(match args.first() {
            Some(Value::String(s)) => {
                Ok(Value::from_string(nokyma_sec::base64_encode(s.as_bytes())))
            }
            _ => Err("base64_encode expects (String)".into()),
        }),
        "base64_decode_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = match args.first() {
                Some(Value::String(b64)) => match nokyma_sec::base64_decode(b64) {
                    Ok(raw) => String::from_utf8(raw).map(Value::from_string).map_err(|_| {
                        DriverFailure::new(
                            ErrorKind::Malformed,
                            "base64_decode_try",
                            "decoded bytes are not valid UTF-8",
                        )
                    }),
                    Err(e) => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "base64_decode_try",
                        e,
                    )),
                },
                _ => Err(DriverFailure::new(
                    ErrorKind::InvalidInput,
                    "base64_decode_try",
                    "expects (String)",
                )),
            };
            Ok(into_result_value(res))
        }),
        "base64_decoded_len" => Some(match args.first() {
            Some(Value::String(b64)) => match nokyma_sec::base64_decode(b64) {
                Ok(raw) => Ok(Value::Int(raw.len() as i64)),
                Err(_) => Ok(Value::Int(-1)),
            },
            _ => Err("base64_decoded_len expects (String)".into()),
        }),
        "base64_sha256" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = match args.first() {
                Some(Value::String(b64)) => match nokyma_sec::base64_decode(b64) {
                    Ok(raw) => Ok(Value::from_string(bytes_to_hex(&sha256_bytes(&raw)))),
                    Err(e) => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "base64_sha256",
                        e,
                    )),
                },
                _ => Err(DriverFailure::new(
                    ErrorKind::InvalidInput,
                    "base64_sha256",
                    "expects (String)",
                )),
            };
            Ok(into_result_value(res))
        }),
        "base64_image_mime" => Some(match args.first() {
            Some(Value::String(b64)) => {
                let opt_mime = nokyma_sec::base64_decode(b64)
                    .ok()
                    .and_then(|raw| nokyma_sec::sniff_safe_image_mime(&raw));
                Ok(match opt_mime {
                    Some(mime) => Value::enum_val(
                        "Option",
                        "Some",
                        vec![Value::from_string(mime.to_string())],
                    ),
                    None => Value::enum_val("Option", "None", vec![]),
                })
            }
            _ => Err("base64_image_mime expects (String)".into()),
        }),
        _ => None,
    }
}
