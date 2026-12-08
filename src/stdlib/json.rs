pub use nokyma_json::{JsonVal, count_json_nodes, escape_json_str, parse_json_str};

use crate::runtime::vm::Value;

/// Convierte cualquier `Value` de Nokyma a JSON canónico determinista (claves ordenadas).
pub fn value_to_canonical_json(val: &Value) -> String {
    match val {
        Value::Unit => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::String(s) => escape_json_str(s),
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(value_to_canonical_json).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Map(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}:{}", escape_json_str(k), value_to_canonical_json(v)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Struct { fields, .. } => {
            let mut sorted: Vec<(&String, &Value)> = fields.iter().collect();
            sorted.sort_by_key(|(k, _)| *k);
            let parts: Vec<String> = sorted
                .into_iter()
                .map(|(k, v)| format!("{}:{}", escape_json_str(k), value_to_canonical_json(v)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Enum { variant, args, .. } => {
            if args.is_empty() {
                format!("{{\"tag\":{}}}", escape_json_str(variant))
            } else {
                let parts: Vec<String> = args.iter().map(value_to_canonical_json).collect();
                format!(
                    "{{\"args\":[{}],\"tag\":{}}}",
                    parts.join(","),
                    escape_json_str(variant)
                )
            }
        }
        other => escape_json_str(&format!("{:?}", other)),
    }
}

fn get_obj_field(raw: &str, key: &str) -> Result<Option<JsonVal>, String> {
    match parse_json_str(raw)? {
        JsonVal::Obj(mut map) => Ok(map.remove(key)),
        _ => Err("Se esperaba un objeto JSON '{...}'".into()),
    }
}

pub fn try_call_json(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "json_stringify" => Some(match args.first() {
            Some(v) => Ok(Value::String(value_to_canonical_json(v))),
            None => Err("json_stringify espera 1 argumento".into()),
        }),
        "json_valid" => Some(match args.first() {
            Some(Value::String(s)) => Ok(Value::Bool(parse_json_str(s).is_ok())),
            _ => Err("json_valid espera (String)".into()),
        }),
        "json_canonicalize" => Some(match args.first() {
            Some(Value::String(s)) => {
                parse_json_str(s).map(|v| Value::String(v.to_canonical_string()))
            }
            _ => Err("json_canonicalize espera (String)".into()),
        }),
        "json_has_key" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(raw)), Some(Value::String(key))) => {
                get_obj_field(raw, key).map(|opt| Value::Bool(opt.is_some()))
            }
            _ => Err("json_has_key espera (String, String)".into()),
        }),
        "json_get_str" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(raw)), Some(Value::String(key))) => match get_obj_field(raw, key) {
                Ok(Some(JsonVal::Str(s))) => Ok(Value::String(s)),
                Ok(Some(_)) => Err(format!("El campo JSON '{}' no es String", key)),
                Ok(None) => Err(format!("Clave JSON '{}' no encontrada", key)),
                Err(e) => Err(e),
            },
            _ => Err("json_get_str espera (String, String)".into()),
        }),
        "json_get_int" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(raw)), Some(Value::String(key))) => match get_obj_field(raw, key) {
                Ok(Some(JsonVal::Num(n))) => Ok(Value::Int(n as i64)),
                Ok(Some(_)) => Err(format!("El campo JSON '{}' no es numérico", key)),
                Ok(None) => Err(format!("Clave JSON '{}' no encontrada", key)),
                Err(e) => Err(e),
            },
            _ => Err("json_get_int espera (String, String)".into()),
        }),
        "json_get_float" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(raw)), Some(Value::String(key))) => match get_obj_field(raw, key) {
                Ok(Some(JsonVal::Num(n))) => Ok(Value::Float(n)),
                Ok(Some(_)) => Err(format!("El campo JSON '{}' no es numérico", key)),
                Ok(None) => Err(format!("Clave JSON '{}' no encontrada", key)),
                Err(e) => Err(e),
            },
            _ => Err("json_get_float espera (String, String)".into()),
        }),
        "json_get_bool" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(raw)), Some(Value::String(key))) => match get_obj_field(raw, key) {
                Ok(Some(JsonVal::Bool(b))) => Ok(Value::Bool(b)),
                Ok(Some(_)) => Err(format!("El campo JSON '{}' no es Bool", key)),
                Ok(None) => Err(format!("Clave JSON '{}' no encontrada", key)),
                Err(e) => Err(e),
            },
            _ => Err("json_get_bool espera (String, String)".into()),
        }),
        "json_array_len" => Some(match args.first() {
            Some(Value::String(raw)) => match parse_json_str(raw) {
                Ok(JsonVal::Arr(items)) => Ok(Value::Int(items.len() as i64)),
                Ok(_) => Err("json_array_len: se esperaba un array JSON '[...]'".into()),
                Err(e) => Err(e),
            },
            _ => Err("json_array_len espera (String)".into()),
        }),
        "json_array_get" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(raw)), Some(Value::Int(idx))) => match parse_json_str(raw) {
                Ok(JsonVal::Arr(items)) => {
                    if *idx < 0 || (*idx as usize) >= items.len() {
                        Err(format!(
                            "json_array_get: índice {} fuera de rango (len={})",
                            idx,
                            items.len()
                        ))
                    } else {
                        Ok(Value::String(items[*idx as usize].to_canonical_string()))
                    }
                }
                Ok(_) => Err("json_array_get: se esperaba un array JSON '[...]'".into()),
                Err(e) => Err(e),
            },
            _ => Err("json_array_get espera (String, Int)".into()),
        }),
        _ => None,
    }
}
