pub use nokyma_json::{JsonVal, count_json_nodes, escape_json_str, parse_json_str};

use crate::runtime::vm::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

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
        Value::Enum {
            enum_name,
            variant,
            args,
        } => {
            if enum_name == "Option" {
                return match (variant.as_str(), args.first()) {
                    ("None", _) => "null".into(),
                    ("Some", Some(inner)) => value_to_canonical_json(inner),
                    _ => "null".into(),
                };
            }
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

pub fn make_decode_error_value(path: &str, expected: &str, found: &str, message: &str) -> Value {
    let mut fields = std::collections::HashMap::new();
    fields.insert("path".to_string(), Value::String(path.to_string()));
    fields.insert("expected".to_string(), Value::String(expected.to_string()));
    fields.insert("found".to_string(), Value::String(found.to_string()));
    fields.insert("message".to_string(), Value::String(message.to_string()));
    Value::Struct {
        name: "DecodeError".to_string(),
        fields,
    }
}

fn wrap_decode_result(res: Result<Value, Value>) -> Value {
    match res {
        Ok(v) => Value::Enum {
            enum_name: "Result".into(),
            variant: "Ok".into(),
            args: vec![v],
        },
        Err(e) => Value::Enum {
            enum_name: "Result".into(),
            variant: "Err".into(),
            args: vec![e],
        },
    }
}

fn describe_json_val(v: &JsonVal) -> String {
    match v {
        JsonVal::Null => "null".into(),
        JsonVal::Bool(b) => format!("Bool({})", b),
        JsonVal::Num(n) => format!("Number({})", n),
        JsonVal::Str(s) => {
            if s.len() <= 24 {
                format!("String({:?})", s)
            } else {
                "String".into()
            }
        }
        JsonVal::Arr(a) => format!("Array(len={})", a.len()),
        JsonVal::Obj(_) => "Object".into(),
    }
}

fn schema_str<'a>(obj: &'a BTreeMap<String, JsonVal>, key: &str) -> Option<&'a str> {
    match obj.get(key) {
        Some(JsonVal::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn describe_schema(schema: &JsonVal) -> String {
    let JsonVal::Obj(obj) = schema else {
        return "Value".into();
    };
    if let Some(label) = schema_str(obj, "label") {
        return label.to_string();
    }
    match schema_str(obj, "k").unwrap_or("Value") {
        "Option" => {
            let inner = obj
                .get("inner")
                .map(describe_schema)
                .unwrap_or_else(|| "T".into());
            format!("Option[{}]", inner)
        }
        "List" => {
            let inner = obj
                .get("inner")
                .map(describe_schema)
                .unwrap_or_else(|| "T".into());
            format!("List[{}]", inner)
        }
        "Map" => {
            let inner = obj
                .get("inner")
                .map(describe_schema)
                .unwrap_or_else(|| "T".into());
            format!("Map[String, {}]", inner)
        }
        "Struct" | "Enum" => schema_str(obj, "name").unwrap_or("Struct").to_string(),
        other => other.to_string(),
    }
}

fn decode_against_schema(val: &JsonVal, schema: &JsonVal, path: &str) -> Result<Value, Value> {
    let JsonVal::Obj(sobj) = schema else {
        return Err(make_decode_error_value(
            path,
            "valid_schema",
            "corrupt_schema",
            "Internal compiler error: malformed json_decode schema descriptor",
        ));
    };
    let expected_label = describe_schema(schema);
    let kind = schema_str(sobj, "k").unwrap_or("");

    match kind {
        "Int" => match val {
            JsonVal::Num(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && *n >= (i64::MIN as f64)
                    && *n <= (i64::MAX as f64) =>
            {
                Ok(Value::Int(*n as i64))
            }
            other => {
                let found = describe_json_val(other);
                Err(make_decode_error_value(
                    path,
                    &expected_label,
                    &found,
                    &format!("Expected {} at {}, found {}", expected_label, path, found),
                ))
            }
        },
        "Float" => match val {
            JsonVal::Num(n) if n.is_finite() => Ok(Value::Float(*n)),
            other => {
                let found = describe_json_val(other);
                Err(make_decode_error_value(
                    path,
                    &expected_label,
                    &found,
                    &format!("Expected {} at {}, found {}", expected_label, path, found),
                ))
            }
        },
        "Bool" => match val {
            JsonVal::Bool(b) => Ok(Value::Bool(*b)),
            other => {
                let found = describe_json_val(other);
                Err(make_decode_error_value(
                    path,
                    &expected_label,
                    &found,
                    &format!("Expected {} at {}, found {}", expected_label, path, found),
                ))
            }
        },
        "String" => match val {
            JsonVal::Str(s) => Ok(Value::String(s.clone())),
            other => {
                let found = describe_json_val(other);
                Err(make_decode_error_value(
                    path,
                    &expected_label,
                    &found,
                    &format!("Expected {} at {}, found {}", expected_label, path, found),
                ))
            }
        },
        "Option" => {
            if matches!(val, JsonVal::Null) {
                return Ok(Value::Enum {
                    enum_name: "Option".into(),
                    variant: "None".into(),
                    args: vec![],
                });
            }
            let inner_schema = sobj.get("inner").ok_or_else(|| {
                make_decode_error_value(path, &expected_label, "schema", "Missing Option inner")
            })?;
            let inner_val = decode_against_schema(val, inner_schema, path)?;
            Ok(Value::Enum {
                enum_name: "Option".into(),
                variant: "Some".into(),
                args: vec![inner_val],
            })
        }
        "List" => {
            let JsonVal::Arr(items) = val else {
                let found = describe_json_val(val);
                return Err(make_decode_error_value(
                    path,
                    &expected_label,
                    &found,
                    &format!(
                        "Expected JSON array ({}) at {}, found {}",
                        expected_label, path, found
                    ),
                ));
            };
            let inner_schema = sobj.get("inner").ok_or_else(|| {
                make_decode_error_value(path, &expected_label, "schema", "Missing List inner")
            })?;
            let mut out = Vec::with_capacity(items.len());
            for (idx, item) in items.iter().enumerate() {
                let item_path = format!("{}[{}]", path, idx);
                out.push(decode_against_schema(item, inner_schema, &item_path)?);
            }
            Ok(Value::List(out))
        }
        "Map" => {
            let JsonVal::Obj(entries) = val else {
                let found = describe_json_val(val);
                return Err(make_decode_error_value(
                    path,
                    &expected_label,
                    &found,
                    &format!(
                        "Expected JSON object ({}) at {}, found {}",
                        expected_label, path, found
                    ),
                ));
            };
            let inner_schema = sobj.get("inner").ok_or_else(|| {
                make_decode_error_value(path, &expected_label, "schema", "Missing Map inner")
            })?;
            let mut out = BTreeMap::new();
            for (k, v) in entries {
                let entry_path = format!("{}.{}", path, k);
                out.insert(
                    k.clone(),
                    decode_against_schema(v, inner_schema, &entry_path)?,
                );
            }
            Ok(Value::Map(Arc::new(out)))
        }
        "Struct" => {
            let struct_name = schema_str(sobj, "name").unwrap_or("Struct");
            let JsonVal::Obj(obj) = val else {
                let found = describe_json_val(val);
                return Err(make_decode_error_value(
                    path,
                    struct_name,
                    &found,
                    &format!(
                        "Expected JSON object for '{}' at {}, found {}",
                        struct_name, path, found
                    ),
                ));
            };
            let Some(JsonVal::Arr(fields_spec)) = sobj.get("fields") else {
                return Err(make_decode_error_value(
                    path,
                    struct_name,
                    "schema",
                    "Missing struct fields descriptor",
                ));
            };
            let mut out_fields = std::collections::HashMap::new();
            for fspec in fields_spec {
                let JsonVal::Obj(fobj) = fspec else { continue };
                let Some(fname) = schema_str(fobj, "n") else {
                    continue;
                };
                let Some(fschema) = fobj.get("t") else {
                    continue;
                };
                let fpath = format!("{}.{}", path, fname);
                match obj.get(fname) {
                    Some(raw_fval) => {
                        let decoded = decode_against_schema(raw_fval, fschema, &fpath)?;
                        out_fields.insert(fname.to_string(), decoded);
                    }
                    None => {
                        let is_opt = matches!(
                            fschema,
                            JsonVal::Obj(fo) if schema_str(fo, "k") == Some("Option")
                        );
                        if is_opt {
                            out_fields.insert(
                                fname.to_string(),
                                Value::Enum {
                                    enum_name: "Option".into(),
                                    variant: "None".into(),
                                    args: vec![],
                                },
                            );
                        } else {
                            let exp = describe_schema(fschema);
                            return Err(make_decode_error_value(
                                &fpath,
                                &exp,
                                "missing",
                                &format!(
                                    "Missing required field '{}' (expected {}) at {}",
                                    fname, exp, fpath
                                ),
                            ));
                        }
                    }
                }
            }
            Ok(Value::Struct {
                name: struct_name.to_string(),
                fields: out_fields,
            })
        }
        "Enum" => {
            let enum_name = schema_str(sobj, "name").unwrap_or("Enum");
            let Some(JsonVal::Arr(variants_spec)) = sobj.get("variants") else {
                return Err(make_decode_error_value(
                    path,
                    enum_name,
                    "schema",
                    "Missing enum variants descriptor",
                ));
            };
            let (tag_str, raw_args): (&str, Vec<&JsonVal>) = match val {
                JsonVal::Str(s) => (s.as_str(), Vec::new()),
                JsonVal::Obj(obj) => {
                    let Some(JsonVal::Str(t)) = obj.get("tag") else {
                        return Err(make_decode_error_value(
                            path,
                            enum_name,
                            "Object(missing 'tag')",
                            &format!(
                                "Expected enum '{}' object with 'tag' field at {}",
                                enum_name, path
                            ),
                        ));
                    };
                    let args_vec = match obj.get("args") {
                        Some(JsonVal::Arr(a)) => a.iter().collect(),
                        None => Vec::new(),
                        Some(other) => {
                            let found = describe_json_val(other);
                            return Err(make_decode_error_value(
                                &format!("{}.args", path),
                                "Array",
                                &found,
                                &format!(
                                    "Expected 'args' array for {}::{} at {}.args",
                                    enum_name, t, path
                                ),
                            ));
                        }
                    };
                    (t.as_str(), args_vec)
                }
                other => {
                    let found = describe_json_val(other);
                    return Err(make_decode_error_value(
                        path,
                        enum_name,
                        &found,
                        &format!("Expected enum '{}' at {}, found {}", enum_name, path, found),
                    ));
                }
            };

            for vspec in variants_spec {
                let JsonVal::Obj(vobj) = vspec else { continue };
                if schema_str(vobj, "n") != Some(tag_str) {
                    continue;
                }
                let params = match vobj.get("p") {
                    Some(JsonVal::Arr(p)) => p.as_slice(),
                    _ => &[],
                };
                if raw_args.len() != params.len() {
                    return Err(make_decode_error_value(
                        path,
                        &format!("{}::{}({} args)", enum_name, tag_str, params.len()),
                        &format!("{} args", raw_args.len()),
                        &format!(
                            "Variant {}::{} expects {} argument(s), found {} at {}",
                            enum_name,
                            tag_str,
                            params.len(),
                            raw_args.len(),
                            path
                        ),
                    ));
                }
                let mut decoded_args = Vec::with_capacity(params.len());
                for (i, (rarg, pschema)) in raw_args.iter().zip(params.iter()).enumerate() {
                    let apath = format!("{}.args[{}]", path, i);
                    decoded_args.push(decode_against_schema(rarg, pschema, &apath)?);
                }
                return Ok(Value::Enum {
                    enum_name: enum_name.to_string(),
                    variant: tag_str.to_string(),
                    args: decoded_args,
                });
            }

            Err(make_decode_error_value(
                path,
                enum_name,
                &format!("tag={:?}", tag_str),
                &format!(
                    "Unknown variant '{}' for enum '{}' at {}",
                    tag_str, enum_name, path
                ),
            ))
        }
        _ => Err(make_decode_error_value(
            path,
            &expected_label,
            "unsupported_type",
            &format!("Unsupported json_decode schema kind '{}' at {}", kind, path),
        )),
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
        "json_stringify" | "json_encode" => Some(match args.first() {
            Some(v) => Ok(Value::String(value_to_canonical_json(v))),
            None => Err(format!("{} expects 1 argument", func_name)),
        }),
        "__json_decode_schema" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(raw)), Some(Value::String(schema_raw))) => {
                let schema = match parse_json_str(schema_raw) {
                    Ok(s) => s,
                    Err(e) => {
                        return Some(Ok(wrap_decode_result(Err(make_decode_error_value(
                            "$",
                            "schema",
                            "invalid_schema",
                            &e,
                        )))));
                    }
                };
                let parsed = match parse_json_str(raw) {
                    Ok(j) => j,
                    Err(e) => {
                        let exp = describe_schema(&schema);
                        return Some(Ok(wrap_decode_result(Err(make_decode_error_value(
                            "$",
                            &exp,
                            "invalid_json",
                            &format!("Malformed JSON input: {}", e),
                        )))));
                    }
                };
                Ok(wrap_decode_result(decode_against_schema(
                    &parsed, &schema, "$",
                )))
            }
            _ => Err("__json_decode_schema expects (String, String)".into()),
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
