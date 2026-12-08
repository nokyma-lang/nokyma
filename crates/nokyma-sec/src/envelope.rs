//! Sobres autenticados anti-MITM y anti-replay (`NKE1:`) para comunicación segura entre agentes.

use crate::crypto::{bytes_to_hex, constant_time_eq_bytes, hmac_sha256_bytes};

const ENV_PREFIX: &str = "NKE1:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvelopeOutcome {
    Verified {
        sender: String,
        seq: i64,
        payload: String,
    },
    Rejected(String),
}

fn canonical_mac_input(sender: &str, seq: i64, payload: &str) -> String {
    format!(
        "NOKYMA-ENV-V1|{}:{}|{}|{}",
        sender.len(),
        sender,
        seq,
        payload
    )
}

pub fn seal_envelope_str(
    secret: &str,
    sender: &str,
    seq: i64,
    payload: &str,
) -> Result<String, String> {
    if secret.len() < 8 {
        return Err("seal_envelope: la clave secreta debe tener al menos 8 bytes".into());
    }
    if sender.trim().is_empty() {
        return Err("seal_envelope: el identificador de agente emisor no puede estar vacío".into());
    }
    if seq < 0 {
        return Err("seal_envelope: el número de secuencia no puede ser negativo".into());
    }

    let mac_input = canonical_mac_input(sender, seq, payload);
    let mac_hex = bytes_to_hex(&hmac_sha256_bytes(secret.as_bytes(), mac_input.as_bytes()));
    Ok(format!(
        "{}{}:{}:{}:{}:{}",
        ENV_PREFIX,
        sender.len(),
        sender,
        seq,
        mac_hex,
        payload
    ))
}

pub fn verify_envelope_str(secret: &str, raw: &str, min_seq: i64) -> EnvelopeOutcome {
    if secret.len() < 8 {
        return EnvelopeOutcome::Rejected("clave_demasiado_corta".into());
    }
    let rest = match raw.strip_prefix(ENV_PREFIX) {
        Some(r) => r,
        None => return EnvelopeOutcome::Rejected("formato_sobre_invalido".into()),
    };

    let (len_str, after_len) = match rest.split_once(':') {
        Some(pair) => pair,
        None => return EnvelopeOutcome::Rejected("formato_longitud_invalido".into()),
    };
    let sender_len: usize = match len_str.parse() {
        Ok(n) if n > 0 && after_len.len() > n => n,
        _ => return EnvelopeOutcome::Rejected("longitud_emisor_invalida".into()),
    };
    if !after_len.is_char_boundary(sender_len) {
        return EnvelopeOutcome::Rejected("emisor_utf8_invalido".into());
    }

    let sender = &after_len[..sender_len];
    let after_sender = &after_len[sender_len..];
    let after_sender = match after_sender.strip_prefix(':') {
        Some(s) => s,
        None => return EnvelopeOutcome::Rejected("separador_emisor_invalido".into()),
    };

    let (seq_str, after_seq) = match after_sender.split_once(':') {
        Some(pair) => pair,
        None => return EnvelopeOutcome::Rejected("formato_secuencia_invalido".into()),
    };
    let seq: i64 = match seq_str.parse() {
        Ok(s) if s >= 0 => s,
        _ => return EnvelopeOutcome::Rejected("secuencia_invalida".into()),
    };

    if after_seq.len() < 65 || !after_seq.is_char_boundary(64) || &after_seq[64..65] != ":" {
        return EnvelopeOutcome::Rejected("formato_mac_invalido".into());
    }
    let provided_mac = &after_seq[..64];
    let payload = &after_seq[65..];

    let expected_input = canonical_mac_input(sender, seq, payload);
    let expected_mac = bytes_to_hex(&hmac_sha256_bytes(
        secret.as_bytes(),
        expected_input.as_bytes(),
    ));

    if !constant_time_eq_bytes(provided_mac.as_bytes(), expected_mac.as_bytes()) {
        return EnvelopeOutcome::Rejected("firma_invalida_posible_intruso".into());
    }

    if seq < min_seq {
        return EnvelopeOutcome::Rejected("replay_detectado_secuencia_antigua".into());
    }

    EnvelopeOutcome::Verified {
        sender: sender.to_string(),
        seq,
        payload: payload.to_string(),
    }
}
