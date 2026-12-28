//! Primitivas de Validación Declarativa y Errores Localizados en 8 Idiomas (Fase 10.3).
//!
//! Equivalente *zero-reflection* a Hibernate Validator: acumula todos los errores de campo
//! en una sola pasada y genera JSON HTTP 400 localizado en el idioma elegido por el usuario
//! (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`).

use crate::i18n::Lang;
use crate::runtime::vm::Value;
use nokyma_json::escape_json_str;

fn is_valid_email(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.len() < 5 || trimmed.contains(char::is_whitespace) {
        return false;
    }
    let parts: Vec<&str> = trimmed.split('@').collect();
    if parts.len() != 2 {
        return false;
    }
    let (local, domain) = (parts[0], parts[1]);
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain.split('.').all(|seg| !seg.is_empty())
}

fn is_valid_uuid(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn is_alnum(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn localized_validation_message(lang: Lang, code: &str, field: &str) -> String {
    match (lang, code) {
        (Lang::En, "REQUIRED") => format!("Field '{}' is required", field),
        (Lang::En, "INVALID_EMAIL") => format!("Field '{}' must be a valid email address", field),
        (Lang::En, "INVALID_UUID") => format!("Field '{}' must be a valid UUID", field),
        (Lang::En, "INVALID_ALNUM") => format!("Field '{}' must be alphanumeric", field),
        (Lang::En, "MIN_VALUE") => format!("Field '{}' is below the minimum allowed value", field),
        (Lang::En, "MAX_VALUE") => format!("Field '{}' exceeds the maximum allowed value", field),
        (Lang::En, "MIN_LENGTH") => format!("Field '{}' is shorter than the minimum length", field),
        (Lang::En, "MAX_LENGTH") => format!("Field '{}' exceeds the maximum length", field),
        (Lang::En, other) => format!("Field '{}' failed validation ({})", field, other),

        (Lang::Es, "REQUIRED") => format!("El campo '{}' es obligatorio", field),
        (Lang::Es, "INVALID_EMAIL") => {
            format!("El campo '{}' debe ser un correo electrónico válido", field)
        }
        (Lang::Es, "INVALID_UUID") => format!("El campo '{}' debe ser un UUID válido", field),
        (Lang::Es, "INVALID_ALNUM") => format!("El campo '{}' debe ser alfanumérico", field),
        (Lang::Es, "MIN_VALUE") => format!(
            "El campo '{}' está por debajo del valor mínimo permitido",
            field
        ),
        (Lang::Es, "MAX_VALUE") => format!("El campo '{}' supera el valor máximo permitido", field),
        (Lang::Es, "MIN_LENGTH") => {
            format!("El campo '{}' es más corto que la longitud mínima", field)
        }
        (Lang::Es, "MAX_LENGTH") => {
            format!("El campo '{}' supera la longitud máxima permitida", field)
        }
        (Lang::Es, other) => format!("El campo '{}' no superó la validación ({})", field, other),

        (Lang::Fr, "REQUIRED") => format!("Le champ '{}' est obligatoire", field),
        (Lang::Fr, "INVALID_EMAIL") => {
            format!("Le champ '{}' doit être une adresse e-mail valide", field)
        }
        (Lang::Fr, "INVALID_UUID") => format!("Le champ '{}' doit être un UUID valide", field),
        (Lang::Fr, "MIN_VALUE") => {
            format!("Le champ '{}' est inférieur à la valeur minimale", field)
        }
        (Lang::Fr, "MAX_VALUE") => format!("Le champ '{}' dépasse la valeur maximale", field),
        (Lang::Fr, other) => format!("Le champ '{}' est invalide ({})", field, other),

        (Lang::De, "REQUIRED") => format!("Das Feld '{}' ist erforderlich", field),
        (Lang::De, "INVALID_EMAIL") => {
            format!("Das Feld '{}' muss eine gültige E-Mail-Adresse sein", field)
        }
        (Lang::De, "INVALID_UUID") => format!("Das Feld '{}' muss eine gültige UUID sein", field),
        (Lang::De, "MIN_VALUE") => format!("Das Feld '{}' unterschreitet den Mindestwert", field),
        (Lang::De, "MAX_VALUE") => format!("Das Feld '{}' überschreitet den Höchstwert", field),
        (Lang::De, other) => format!("Das Feld '{}' ist ungültig ({})", field, other),

        (Lang::Pt, "REQUIRED") => format!("O campo '{}' é obrigatório", field),
        (Lang::Pt, "INVALID_EMAIL") => format!("O campo '{}' deve ser um e-mail válido", field),
        (Lang::Pt, "INVALID_UUID") => format!("O campo '{}' deve ser um UUID válido", field),
        (Lang::Pt, "MIN_VALUE") => format!("O campo '{}' está abaixo do valor mínimo", field),
        (Lang::Pt, "MAX_VALUE") => format!("O campo '{}' excede o valor máximo", field),
        (Lang::Pt, other) => format!("O campo '{}' falhou na validação ({})", field, other),

        (Lang::It, "REQUIRED") => format!("Il campo '{}' è obbligatorio", field),
        (Lang::It, "INVALID_EMAIL") => {
            format!("Il campo '{}' deve essere un indirizzo email valido", field)
        }
        (Lang::It, "INVALID_UUID") => format!("Il campo '{}' deve essere un UUID valido", field),
        (Lang::It, "MIN_VALUE") => format!("Il campo '{}' è inferiore al valore minimo", field),
        (Lang::It, "MAX_VALUE") => format!("Il campo '{}' supera il valore massimo", field),
        (Lang::It, other) => format!("Il campo '{}' non è valido ({})", field, other),

        (Lang::Ja, "REQUIRED") => format!("フィールド '{}' は必須です", field),
        (Lang::Ja, "INVALID_EMAIL") => format!(
            "フィールド '{}' は有効なメールアドレスである必要があります",
            field
        ),
        (Lang::Ja, "INVALID_UUID") => {
            format!("フィールド '{}' は有効なUUIDである必要があります", field)
        }
        (Lang::Ja, "MIN_VALUE") => format!("フィールド '{}' が最小値を下回っています", field),
        (Lang::Ja, "MAX_VALUE") => format!("フィールド '{}' が最大値を超えています", field),
        (Lang::Ja, other) => format!("フィールド '{}' の検証に失敗しました ({})", field, other),

        (Lang::Zh, "REQUIRED") => format!("字段 '{}' 为必填项", field),
        (Lang::Zh, "INVALID_EMAIL") => format!("字段 '{}' 必须是有效的电子邮件地址", field),
        (Lang::Zh, "INVALID_UUID") => format!("字段 '{}' 必须是有效的 UUID", field),
        (Lang::Zh, "MIN_VALUE") => format!("字段 '{}' 小于允许的最小值", field),
        (Lang::Zh, "MAX_VALUE") => format!("字段 '{}' 超过允许的最大值", field),
        (Lang::Zh, other) => format!("字段 '{}' 验证失败 ({})", field, other),
    }
}

pub fn try_call_validation(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "str_is_email" => Some(match args.first() {
            Some(Value::String(s)) => Ok(Value::Bool(is_valid_email(s))),
            _ => Err("str_is_email expects (String)".into()),
        }),
        "str_is_uuid" => Some(match args.first() {
            Some(Value::String(s)) => Ok(Value::Bool(is_valid_uuid(s))),
            _ => Err("str_is_uuid expects (String)".into()),
        }),
        "str_is_alnum" => Some(match args.first() {
            Some(Value::String(s)) => Ok(Value::Bool(is_alnum(s))),
            _ => Err("str_is_alnum expects (String)".into()),
        }),
        "val_new" => Some(Ok(Value::list(Vec::new()))),
        "val_check" => Some(
            match (args.first(), args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::List(acc)),
                    Some(Value::String(field)),
                    Some(Value::Bool(ok)),
                    Some(Value::String(code)),
                ) => {
                    let mut next: Vec<Value> = (**acc).clone();
                    if !*ok {
                        next.push(Value::from_string(format!("{}|{}", field, code)));
                    }
                    Ok(Value::list(next))
                }
                _ => Err("val_check expects (List[String], String, Bool, String)".into()),
            },
        ),
        "val_is_ok" => Some(match args.first() {
            Some(Value::List(acc)) => Ok(Value::Bool(acc.is_empty())),
            _ => Err("val_is_ok expects (List[String])".into()),
        }),
        "val_errors_json_i18n" => Some(match (args.first(), args.get(1)) {
            (Some(Value::List(acc)), Some(Value::String(lang_tag))) => {
                let lang = Lang::from_tag(lang_tag).unwrap_or(Lang::En);
                let mut items = Vec::with_capacity(acc.len());
                for entry in acc.iter() {
                    if let Value::String(raw) = entry {
                        let (field, code) =
                            raw.split_once('|').unwrap_or((raw.as_str(), "INVALID"));
                        let msg = localized_validation_message(lang, code, field);
                        items.push(format!(
                            "{{\"code\":{},\"field\":{},\"message\":{}}}",
                            escape_json_str(code),
                            escape_json_str(field),
                            escape_json_str(&msg)
                        ));
                    }
                }
                let valid = items.is_empty();
                let json = format!(
                    "{{\"errors\":[{}],\"lang\":{},\"valid\":{}}}",
                    items.join(","),
                    escape_json_str(lang.tag()),
                    valid
                );
                Ok(Value::from_string(json))
            }
            _ => Err("val_errors_json_i18n expects (List[String], String)".into()),
        }),
        _ => None,
    }
}
