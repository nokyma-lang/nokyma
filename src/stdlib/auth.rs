//! Primitivas de Autenticación y Autorización Empresarial (Fase 11.1):
//! - JWT RFC 7519 (`HS256` y `EdDSA/Ed25519`) validados contra `ClockCap` determinista.
//! - Hashing de contraseñas `PBKDF2-HMAC-SHA256` en tiempo constante.
//! - Errores HTTP `401`/`403` JSON localizados en 8 idiomas (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`).

use super::caps::NativeHandle;
use crate::i18n::Lang;
use crate::runtime::vm::Value;
use nokyma_json::escape_json_str;
use nokyma_sec::jwt::{
    AuthError, JwtClaims, jwt_sign_eddsa, jwt_sign_hs256, jwt_verify_eddsa, jwt_verify_hs256,
    pbkdf2_sha256_hash, pbkdf2_sha256_verify,
};
use std::time::{SystemTime, UNIX_EPOCH};

fn clock_now_secs(val: Option<&Value>, fn_name: &str) -> Result<i64, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::ClockCap(Some(fixed_ms))) => Ok(*fixed_ms / 1000),
        Some(NativeHandle::ClockCap(None)) => Ok(SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)),
        _ => Err(format!("{}: expected ClockCap", fn_name)),
    }
}

fn verify_outcome_to_map(res: Result<JwtClaims, AuthError>) -> Value {
    let mut m = crate::runtime::vm::new_fast_map_with_capacity(6);
    match res {
        Ok(c) => {
            m.insert("ok".into(), Value::str("true"));
            m.insert("sub".into(), Value::from_string(c.sub));
            m.insert("roles".into(), Value::from_string(c.roles));
            m.insert("scopes".into(), Value::from_string(c.scopes));
            m.insert("exp".into(), Value::from_string(c.exp.to_string()));
            m.insert("error".into(), Value::from_string(String::new()));
        }
        Err(e) => {
            m.insert("ok".into(), Value::str("false"));
            m.insert("sub".into(), Value::from_string(String::new()));
            m.insert("roles".into(), Value::from_string(String::new()));
            m.insert("scopes".into(), Value::from_string(String::new()));
            m.insert("exp".into(), Value::str("0"));
            m.insert("error".into(), Value::from_string(e.as_code().to_string()));
        }
    }
    Value::map(m)
}

fn localized_auth_message(lang: Lang, code: &str) -> &'static str {
    match (lang, code) {
        (Lang::En, "UNAUTHORIZED") => "Authentication required",
        (Lang::En, "TOKEN_EXPIRED") => "Authentication token has expired",
        (Lang::En, "INVALID_TOKEN") => "Invalid authentication token",
        (Lang::En, "FORBIDDEN") => "Insufficient permissions for this action",
        (Lang::En, _) => "Authentication or authorization error",

        (Lang::Es, "UNAUTHORIZED") => "Se requiere autenticación",
        (Lang::Es, "TOKEN_EXPIRED") => "El token de autenticación ha expirado",
        (Lang::Es, "INVALID_TOKEN") => "Token de autenticación inválido",
        (Lang::Es, "FORBIDDEN") => "Permisos insuficientes para esta operación",
        (Lang::Es, _) => "Error de autenticación o autorización",

        (Lang::Fr, "UNAUTHORIZED") => "Authentification requise",
        (Lang::Fr, "TOKEN_EXPIRED") => "Le jeton d'authentification a expiré",
        (Lang::Fr, "INVALID_TOKEN") => "Jeton d'authentification invalide",
        (Lang::Fr, "FORBIDDEN") => "Autorisations insuffisantes pour cette action",
        (Lang::Fr, _) => "Erreur d'authentification ou d'autorisation",

        (Lang::De, "UNAUTHORIZED") => "Authentifizierung erforderlich",
        (Lang::De, "TOKEN_EXPIRED") => "Das Authentifizierungstoken ist abgelaufen",
        (Lang::De, "INVALID_TOKEN") => "Ungültiges Authentifizierungstoken",
        (Lang::De, "FORBIDDEN") => "Unzureichende Berechtigungen für diese Aktion",
        (Lang::De, _) => "Authentifizierungs- oder Autorisierungsfehler",

        (Lang::Pt, "UNAUTHORIZED") => "Autenticação necessária",
        (Lang::Pt, "TOKEN_EXPIRED") => "O token de autenticação expirou",
        (Lang::Pt, "INVALID_TOKEN") => "Token de autenticação inválido",
        (Lang::Pt, "FORBIDDEN") => "Permissões insuficientes para esta ação",
        (Lang::Pt, _) => "Erro de autenticação ou autorização",

        (Lang::It, "UNAUTHORIZED") => "Autenticazione richiesta",
        (Lang::It, "TOKEN_EXPIRED") => "Il token di autenticazione è scaduto",
        (Lang::It, "INVALID_TOKEN") => "Token di autenticazione non valido",
        (Lang::It, "FORBIDDEN") => "Permessi insufficienti per questa operazione",
        (Lang::It, _) => "Errore di autenticazione o autorizzazione",

        (Lang::Ja, "UNAUTHORIZED") => "認証が必要です",
        (Lang::Ja, "TOKEN_EXPIRED") => "認証トークンの有効期限が切れています",
        (Lang::Ja, "INVALID_TOKEN") => "無効な認証トークンです",
        (Lang::Ja, "FORBIDDEN") => "この操作を実行する権限がありません",
        (Lang::Ja, _) => "認証または認可エラー",

        (Lang::Zh, "UNAUTHORIZED") => "需要身份验证",
        (Lang::Zh, "TOKEN_EXPIRED") => "身份验证令牌已过期",
        (Lang::Zh, "INVALID_TOKEN") => "无效的身份验证令牌",
        (Lang::Zh, "FORBIDDEN") => "没有执行此操作的权限",
        (Lang::Zh, _) => "身份验证或授权错误",
    }
}

pub fn try_call_auth(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "jwt_sign_hs256" => Some(
            match (
                args.first(),
                args.get(1),
                args.get(2),
                args.get(3),
                args.get(4),
                args.get(5),
            ) {
                (
                    Some(Value::String(secret)),
                    Some(Value::String(sub)),
                    Some(Value::String(roles)),
                    Some(Value::String(scopes)),
                    Some(Value::Int(ttl_secs)),
                    clk,
                ) => {
                    let now = match clock_now_secs(clk, "jwt_sign_hs256") {
                        Ok(n) => n,
                        Err(e) => return Some(Err(e)),
                    };
                    let claims = JwtClaims {
                        sub: sub.as_ref().clone(),
                        roles: roles.as_ref().clone(),
                        scopes: scopes.as_ref().clone(),
                        iat: now,
                        exp: now + *ttl_secs,
                    };
                    Ok(Value::from_string(jwt_sign_hs256(secret, &claims)))
                }
                _ => Err(
                    "jwt_sign_hs256 expects (String, String, String, String, Int, ClockCap)".into(),
                ),
            },
        ),
        "jwt_verify_hs256" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::String(secret)), Some(Value::String(token)), clk) => {
                let now = match clock_now_secs(clk, "jwt_verify_hs256") {
                    Ok(n) => n,
                    Err(e) => return Some(Err(e)),
                };
                Ok(verify_outcome_to_map(jwt_verify_hs256(secret, token, now)))
            }
            _ => Err("jwt_verify_hs256 expects (String, String, ClockCap)".into()),
        }),
        "jwt_sign_eddsa" => Some(
            match (
                args.first(),
                args.get(1),
                args.get(2),
                args.get(3),
                args.get(4),
                args.get(5),
            ) {
                (
                    Some(Value::String(seed_hex)),
                    Some(Value::String(sub)),
                    Some(Value::String(roles)),
                    Some(Value::String(scopes)),
                    Some(Value::Int(ttl_secs)),
                    clk,
                ) => {
                    let now = match clock_now_secs(clk, "jwt_sign_eddsa") {
                        Ok(n) => n,
                        Err(e) => return Some(Err(e)),
                    };
                    let claims = JwtClaims {
                        sub: sub.as_ref().clone(),
                        roles: roles.as_ref().clone(),
                        scopes: scopes.as_ref().clone(),
                        iat: now,
                        exp: now + *ttl_secs,
                    };
                    jwt_sign_eddsa(seed_hex, &claims).map(Value::from_string)
                }
                _ => Err(
                    "jwt_sign_eddsa expects (String, String, String, String, Int, ClockCap)".into(),
                ),
            },
        ),
        "jwt_verify_eddsa" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::String(pub_hex)), Some(Value::String(token)), clk) => {
                let now = match clock_now_secs(clk, "jwt_verify_eddsa") {
                    Ok(n) => n,
                    Err(e) => return Some(Err(e)),
                };
                Ok(verify_outcome_to_map(jwt_verify_eddsa(pub_hex, token, now)))
            }
            _ => Err("jwt_verify_eddsa expects (String, String, ClockCap)".into()),
        }),
        "password_hash" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::String(plain)), Some(Value::String(salt)), Some(Value::Int(iters))) => Ok(
                Value::from_string(pbkdf2_sha256_hash(plain, salt, (*iters).max(1_000) as u32)),
            ),
            _ => Err("password_hash expects (String, String, Int)".into()),
        }),
        "password_verify" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(plain)), Some(Value::String(encoded))) => {
                Ok(Value::Bool(pbkdf2_sha256_verify(plain, encoded)))
            }
            _ => Err("password_verify expects (String, String)".into()),
        }),
        "auth_error_json_i18n" => Some(match (args.first(), args.get(1), args.get(2)) {
            (
                Some(Value::Int(status)),
                Some(Value::String(code)),
                Some(Value::String(lang_tag)),
            ) => {
                let lang = Lang::from_tag(lang_tag).unwrap_or(Lang::En);
                let msg = localized_auth_message(lang, code);
                let json = format!(
                    "{{\"code\":{},\"lang\":{},\"message\":{},\"status\":{}}}",
                    escape_json_str(code),
                    escape_json_str(lang.tag()),
                    escape_json_str(msg),
                    status
                );
                Ok(Value::from_string(json))
            }
            _ => Err("auth_error_json_i18n expects (Int, String, String)".into()),
        }),
        _ => None,
    }
}
