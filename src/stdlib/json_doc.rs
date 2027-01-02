//! Motor JSON de pasada única (`JsonDoc`) con acceso en memoria `O(log K)` / `O(1)` y cero re-parseo.
//!
//! Resuelve el cuello de botella de re-parsear un `String` en cada `json_has_key` / `json_get_*` /
//! `json_array_get`: `json_parse(raw)` construye un árbol inmutable compartido `Arc<JsonVal>` una sola vez
//! y devuelve el ADT seguro `JsonParseResult::JsonOk(doc) | JsonInvalid(motivo)`.

use super::caps::NativeHandle;
use crate::runtime::vm::{ResourceBudget, TrackedJsonDoc, Value, VmLimits, budget};
use nokyma_json::{Document as JsonVal, parse_document};
use std::collections::BTreeMap;
use std::sync::Arc;

fn borrow_jdoc<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a JsonVal, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::JsonDoc(doc)) => Ok(doc.as_ref()),
        _ => Err(format!("{}: se esperaba JsonDoc", fn_name)),
    }
}

fn borrow_jobj<'a>(
    val: Option<&'a Value>,
    fn_name: &str,
) -> Result<&'a BTreeMap<String, JsonVal>, String> {
    match borrow_jdoc(val, fn_name)? {
        JsonVal::Obj(map) => Ok(map),
        _ => Err(format!(
            "{}: el JsonDoc no es un objeto JSON '{{...}}'",
            fn_name
        )),
    }
}

pub fn try_call_json_doc(
    func_name: &str,
    args: &[Value],
    limits: &VmLimits,
    exec_budget: Option<&Arc<ResourceBudget>>,
) -> Option<Result<Value, String>> {
    match func_name {
        "json_parse" => Some(match args.first() {
            Some(Value::String(raw)) => {
                if let Err(e) = limits.check_alloc(raw.len(), "JsonParse") {
                    return Some(Err(e));
                }
                match parse_document(raw) {
                    Ok(val) => {
                        let nodes = budget::count_json_nodes(&val);
                        if let Err(e) = limits.check_alloc(nodes, "JsonParse") {
                            return Some(Err(e));
                        }
                        let tracked =
                            match TrackedJsonDoc::with_budget(val, raw.len(), nodes, exec_budget) {
                                Ok(t) => t,
                                Err(e) => return Some(Err(e)),
                            };
                        Ok(Value::enum_val(
                            "JsonParseResult",
                            "JsonOk",
                            vec![Value::handle(NativeHandle::JsonDoc(Arc::new(tracked)))],
                        ))
                    }
                    Err(reason) => Ok(Value::enum_val(
                        "JsonParseResult",
                        "JsonInvalid",
                        vec![Value::from_string(reason)],
                    )),
                }
            }
            _ => Err("json_parse espera (String)".into()),
        }),
        "jdoc_has" => Some(match (borrow_jobj(args.first(), "jdoc_has"), args.get(1)) {
            (Ok(map), Some(Value::String(key))) => Ok(Value::Bool(map.contains_key(key.as_str()))),
            (Err(e), _) => Err(e),
            _ => Err("jdoc_has espera (JsonDoc, String)".into()),
        }),
        "jdoc_has_all" => Some(
            match (borrow_jobj(args.first(), "jdoc_has_all"), args.get(1)) {
                (Ok(map), Some(Value::List(keys))) => {
                    for item in keys.iter() {
                        match item {
                            Value::String(k) => {
                                if !map.contains_key(k.as_str()) {
                                    return Some(Ok(Value::Bool(false)));
                                }
                            }
                            _ => {
                                return Some(Err(
                                    "jdoc_has_all espera List[String] en el segundo argumento"
                                        .into(),
                                ));
                            }
                        }
                    }
                    Ok(Value::Bool(true))
                }
                (Err(e), _) => Err(e),
                _ => Err("jdoc_has_all espera (JsonDoc, List[String])".into()),
            },
        ),
        "jdoc_str" => Some(match (borrow_jobj(args.first(), "jdoc_str"), args.get(1)) {
            (Ok(map), Some(Value::String(key))) => match map.get(key.as_str()) {
                Some(JsonVal::Str(s)) => Ok(Value::from_string(s.clone())),
                Some(_) => Err(format!("jdoc_str: el campo '{}' no es String", key)),
                None => Err(format!("jdoc_str: clave '{}' no encontrada", key)),
            },
            (Err(e), _) => Err(e),
            _ => Err("jdoc_str espera (JsonDoc, String)".into()),
        }),
        "jdoc_str_or" => Some(
            match (
                borrow_jobj(args.first(), "jdoc_str_or"),
                args.get(1),
                args.get(2),
            ) {
                (Ok(map), Some(Value::String(key)), Some(Value::String(fallback))) => {
                    match map.get(key.as_str()) {
                        Some(JsonVal::Str(s)) => Ok(Value::from_string(s.clone())),
                        None | Some(JsonVal::Null) => Ok(Value::String(Arc::clone(fallback))),
                        Some(_) => Err(format!(
                            "jdoc_str_or: el campo '{}' existe pero no es String",
                            key
                        )),
                    }
                }
                (Err(e), _, _) => Err(e),
                _ => Err("jdoc_str_or espera (JsonDoc, String, String)".into()),
            },
        ),
        "jdoc_int" => Some(match (borrow_jobj(args.first(), "jdoc_int"), args.get(1)) {
            (Ok(map), Some(Value::String(key))) => match map.get(key.as_str()) {
                Some(JsonVal::Num(n)) => n
                    .integer()
                    .map(Value::Int)
                    .ok_or_else(|| "jdoc_int: expected an exact signed 64-bit integer".into()),
                Some(JsonVal::Null) => Err("jdoc_int: null".into()),
                Some(_) => Err("jdoc_int: wrong type".into()),
                None => Err("jdoc_int: missing field".into()),
            },
            (Err(e), _) => Err(e),
            _ => Err("jdoc_int espera (JsonDoc, String)".into()),
        }),
        "jdoc_int_or" => Some(
            match (
                borrow_jobj(args.first(), "jdoc_int_or"),
                args.get(1),
                args.get(2),
            ) {
                (Ok(map), Some(Value::String(key)), Some(Value::Int(fallback))) => {
                    match map.get(key.as_str()) {
                        Some(JsonVal::Num(n)) => n.integer().map(Value::Int).ok_or_else(|| {
                            "jdoc_int_or: expected an exact signed 64-bit integer".into()
                        }),
                        None | Some(JsonVal::Null) => Ok(Value::Int(*fallback)),
                        Some(_) => Err(format!(
                            "jdoc_int_or: el campo '{}' existe pero no es numérico",
                            key
                        )),
                    }
                }
                (Err(e), _, _) => Err(e),
                _ => Err("jdoc_int_or espera (JsonDoc, String, Int)".into()),
            },
        ),
        "jdoc_float" => Some(
            match (borrow_jobj(args.first(), "jdoc_float"), args.get(1)) {
                (Ok(map), Some(Value::String(key))) => match map.get(key.as_str()) {
                    Some(JsonVal::Num(n)) => Ok(Value::Float(n.float())),
                    Some(_) => Err(format!("jdoc_float: el campo '{}' no es numérico", key)),
                    None => Err(format!("jdoc_float: clave '{}' no encontrada", key)),
                },
                (Err(e), _) => Err(e),
                _ => Err("jdoc_float espera (JsonDoc, String)".into()),
            },
        ),
        "jdoc_float_or" => Some(
            match (
                borrow_jobj(args.first(), "jdoc_float_or"),
                args.get(1),
                args.get(2),
            ) {
                (Ok(map), Some(Value::String(key)), Some(Value::Float(fallback))) => {
                    match map.get(key.as_str()) {
                        Some(JsonVal::Num(n)) => Ok(Value::Float(n.float())),
                        None | Some(JsonVal::Null) => Ok(Value::Float(*fallback)),
                        Some(_) => Err(format!(
                            "jdoc_float_or: el campo '{}' existe pero no es numérico",
                            key
                        )),
                    }
                }
                (Err(e), _, _) => Err(e),
                _ => Err("jdoc_float_or espera (JsonDoc, String, Float)".into()),
            },
        ),
        "jdoc_bool" => Some(
            match (borrow_jobj(args.first(), "jdoc_bool"), args.get(1)) {
                (Ok(map), Some(Value::String(key))) => match map.get(key.as_str()) {
                    Some(JsonVal::Bool(b)) => Ok(Value::Bool(*b)),
                    Some(_) => Err(format!("jdoc_bool: el campo '{}' no es Bool", key)),
                    None => Err(format!("jdoc_bool: clave '{}' no encontrada", key)),
                },
                (Err(e), _) => Err(e),
                _ => Err("jdoc_bool espera (JsonDoc, String)".into()),
            },
        ),
        "jdoc_bool_or" => Some(
            match (
                borrow_jobj(args.first(), "jdoc_bool_or"),
                args.get(1),
                args.get(2),
            ) {
                (Ok(map), Some(Value::String(key)), Some(Value::Bool(fallback))) => {
                    match map.get(key.as_str()) {
                        Some(JsonVal::Bool(b)) => Ok(Value::Bool(*b)),
                        None | Some(JsonVal::Null) => Ok(Value::Bool(*fallback)),
                        Some(_) => Err(format!(
                            "jdoc_bool_or: el campo '{}' existe pero no es Bool",
                            key
                        )),
                    }
                }
                (Err(e), _, _) => Err(e),
                _ => Err("jdoc_bool_or espera (JsonDoc, String, Bool)".into()),
            },
        ),
        "jdoc_len" => Some(
            borrow_jdoc(args.first(), "jdoc_len").and_then(|doc| match doc {
                JsonVal::Arr(items) => Ok(Value::Int(items.len() as i64)),
                JsonVal::Obj(map) => Ok(Value::Int(map.len() as i64)),
                _ => Err("jdoc_len: solo aplica a JsonDoc de tipo Array u Object".into()),
            }),
        ),
        "jdoc_get" => Some(match (borrow_jobj(args.first(), "jdoc_get"), args.get(1)) {
            (Ok(map), Some(Value::String(key))) => match map.get(key.as_str()) {
                Some(val) => {
                    let tracked = match TrackedJsonDoc::with_budget_doc(val.clone(), exec_budget) {
                        Ok(t) => t,
                        Err(e) => return Some(Err(e)),
                    };
                    Ok(Value::handle(NativeHandle::JsonDoc(Arc::new(tracked))))
                }
                None => Err(format!("jdoc_get: clave '{}' no encontrada", key)),
            },
            (Err(e), _) => Err(e),
            _ => Err("jdoc_get espera (JsonDoc, String)".into()),
        }),
        "jdoc_at" => Some(match (borrow_jdoc(args.first(), "jdoc_at"), args.get(1)) {
            (Ok(JsonVal::Arr(items)), Some(Value::Int(idx))) => {
                if *idx < 0 || (*idx as usize) >= items.len() {
                    Err(format!(
                        "jdoc_at: índice {} fuera de rango (len={})",
                        idx,
                        items.len()
                    ))
                } else {
                    let tracked = match TrackedJsonDoc::with_budget_doc(
                        items[*idx as usize].clone(),
                        exec_budget,
                    ) {
                        Ok(t) => t,
                        Err(e) => return Some(Err(e)),
                    };
                    Ok(Value::handle(NativeHandle::JsonDoc(Arc::new(tracked))))
                }
            }
            (Ok(_), _) => Err("jdoc_at: el JsonDoc no es un Array JSON '[...]'".into()),
            (Err(e), _) => Err(e),
        }),
        "jdoc_to_json" => Some(
            borrow_jdoc(args.first(), "jdoc_to_json")
                .map(|doc| Value::from_string(doc.to_canonical_string())),
        ),
        _ => None,
    }
}
