use crate::runtime::vm::{ChannelHandle, Value};
use std::sync::{Mutex, OnceLock};

/// Converts any supported scalar `Map[K, V]` key (`String`, `Int`, `Bool`, `Float`) to its canonical key string.
pub fn map_key_to_string(v: &Value) -> Result<String, String> {
    match v {
        Value::String(s) => Ok(s.as_ref().clone()),
        Value::Int(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        Value::Float(f) => Ok(f.to_string()),
        _ => Err("Map key must be a scalar value (String, Int, Bool, or Float)".into()),
    }
}

fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn fnv1a_value_hash(val: &Value) -> i64 {
    let repr = match val {
        Value::Int(n) => format!("I:{}", n),
        Value::Bool(b) => format!("B:{}", b),
        Value::String(s) => format!("S:{}", s),
        Value::Float(f) => format!("F:{}", f.to_bits()),
        Value::Unit => "U".into(),
        other => format!("V:{}", format_value(other)),
    };
    (fnv1a_bytes(repr.as_bytes()) & 0x7fff_ffff_ffff_ffff) as i64
}

fn stdout_sink() -> &'static Mutex<Option<Vec<String>>> {
    static SINK: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();
    SINK.get_or_init(|| Mutex::new(None))
}

/// Enables capturing `print(...)` lines instead of writing directly to process stdout.
pub fn begin_stdout_capture() {
    if let Ok(mut guard) = stdout_sink().lock() {
        *guard = Some(Vec::new());
    }
}

/// Disables stdout capture and returns all captured `print(...)` lines.
pub fn finish_stdout_capture() -> Vec<String> {
    if let Ok(mut guard) = stdout_sink().lock() {
        guard.take().unwrap_or_default()
    } else {
        Vec::new()
    }
}

pub fn format_value(val: &Value) -> String {
    match val {
        Value::Int(v) => v.to_string(),
        Value::Float(v) => v.to_string(),
        Value::Bool(v) => v.to_string(),
        Value::String(s) => s.as_ref().clone(),
        Value::Tensor(v) => format!("Tensor({})", v),
        Value::Unit => "()".into(),
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(format_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Map(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by_key(|(k, _)| *k);
            let parts: Vec<String> = entries
                .into_iter()
                .map(|(k, v)| format!("{}: {}", k, format_value(v)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
        Value::Channel(_) => "Channel(<open>)".into(),
        Value::Handle(h) => format!("{:?}", h),
        Value::Enum(e) => {
            if e.args.is_empty() {
                format!("{}::{}", e.enum_name, e.variant)
            } else {
                let parts: Vec<String> = e.args.iter().map(format_value).collect();
                format!("{}::{}({})", e.enum_name, e.variant, parts.join(", "))
            }
        }
        Value::Struct(s) => {
            let mut entries: Vec<(&String, &Value)> = s.fields.iter().collect();
            entries.sort_by_key(|(k, _)| *k);
            let parts: Vec<String> = entries
                .into_iter()
                .map(|(k, v)| format!("{}: {}", k, format_value(v)))
                .collect();
            format!("{} {{ {} }}", s.name, parts.join(", "))
        }
        Value::Closure(c) => format!("<fn {}>", c.fn_name),
    }
}

pub(crate) fn try_call_cancelable(
    func_name: &str,
    eval_args: Vec<Value>,
    current: &crate::runtime::vm::concurrency::CancellationToken,
) -> Option<Result<Value, String>> {
    use crate::runtime::vm::concurrency::CancellationToken;
    use crate::stdlib::caps::{CancellationTokenHandle, NativeHandle};

    fn result(variant: &str, payload: Vec<Value>) -> Value {
        Value::enum_val("Result", variant, payload)
    }

    fn token(value: Option<Value>) -> Result<CancellationToken, String> {
        match value.as_ref().and_then(Value::as_handle) {
            Some(NativeHandle::CancellationToken(handle)) => Ok(handle.token.clone()),
            _ => Err("expected opaque CancellationToken".into()),
        }
    }

    match func_name {
        "current_cancel_token" => Some(if eval_args.is_empty() {
            Ok(Value::handle(NativeHandle::CancellationToken(
                CancellationTokenHandle {
                    token: current.clone(),
                },
            )))
        } else {
            Err("current_cancel_token expects no arguments".into())
        }),
        "is_cancelled" => Some(match eval_args.as_slice() {
            [value] => token(Some(value.clone())).map(|token| Value::Bool(token.is_cancelled())),
            _ => Err("is_cancelled expects (CancellationToken)".into()),
        }),
        "cancel_token" => Some(match eval_args.as_slice() {
            [value] => token(Some(value.clone())).map(|token| {
                token.cancel();
                Value::Unit
            }),
            _ => Err("cancel_token expects (CancellationToken)".into()),
        }),
        "send_cancelable" => {
            let mut args = eval_args.into_iter();
            let channel = args.next();
            let value = args.next();
            let cancellation = token(args.next());
            let has_extra = args.next().is_some();
            Some(match (channel, value, cancellation, has_extra) {
                (Some(Value::Channel(channel)), Some(value), Ok(cancellation), false) => {
                    match channel.send_cancelable(value, &cancellation) {
                        Ok(crate::runtime::vm::concurrency::ChannelSendOutcome::Sent) => {
                            Ok(result(
                                "Ok",
                                vec![Value::enum_val("ChannelSendOutcome", "Sent", vec![])],
                            ))
                        }
                        Ok(crate::runtime::vm::concurrency::ChannelSendOutcome::Cancelled) => {
                            Ok(result(
                                "Ok",
                                vec![Value::enum_val("ChannelSendOutcome", "Cancelled", vec![])],
                            ))
                        }
                        Err(error) => Ok(result("Err", vec![Value::from_string(error)])),
                    }
                }
                (_, _, Err(error), _) => Ok(result("Err", vec![Value::from_string(error)])),
                _ => Ok(result(
                    "Err",
                    vec![Value::from_string(
                        "send_cancelable expects (Channel[T], T, CancellationToken)".into(),
                    )],
                )),
            })
        }
        "recv_cancelable" | "recv_timeout_cancelable" => {
            let mut args = eval_args.into_iter();
            let channel = args.next();
            let timeout = if func_name == "recv_timeout_cancelable" {
                match args.next() {
                    Some(Value::Int(ms)) if ms >= 0 => Some(Ok(ms as u64)),
                    Some(Value::Int(_)) => Some(Err(
                        "recv_timeout_cancelable timeout must be non-negative".to_string(),
                    )),
                    _ => None,
                }
            } else {
                None
            };
            let cancellation = token(args.next());
            let has_extra = args.next().is_some();
            Some(
                match (channel, timeout, cancellation, has_extra, func_name) {
                    (
                        Some(Value::Channel(channel)),
                        None,
                        Ok(cancellation),
                        false,
                        "recv_cancelable",
                    ) => match channel.recv_cancelable(&cancellation) {
                        Ok(outcome) => Ok(result("Ok", vec![recv_outcome_value(outcome)])),
                        Err(error) => Ok(result("Err", vec![Value::from_string(error)])),
                    },
                    (
                        Some(Value::Channel(channel)),
                        Some(Ok(timeout)),
                        Ok(cancellation),
                        false,
                        "recv_timeout_cancelable",
                    ) => match channel.recv_timeout_cancelable(timeout, &cancellation) {
                        Ok(outcome) => Ok(result("Ok", vec![recv_outcome_value(outcome)])),
                        Err(error) => Ok(result("Err", vec![Value::from_string(error)])),
                    },
                    (
                        Some(Value::Channel(_)),
                        Some(Err(error)),
                        Ok(_),
                        false,
                        "recv_timeout_cancelable",
                    ) => Ok(result("Err", vec![Value::from_string(error)])),
                    (_, _, Err(error), _, _) => Ok(result("Err", vec![Value::from_string(error)])),
                    _ => Ok(result(
                        "Err",
                        vec![Value::from_string(
                            if func_name == "recv_timeout_cancelable" {
                                "recv_timeout_cancelable expects (Channel[T], Int, CancellationToken)"
                                .into()
                            } else {
                                "recv_cancelable expects (Channel[T], CancellationToken)".into()
                            },
                        )],
                    )),
                },
            )
        }
        _ => None,
    }
}

fn recv_outcome_value(outcome: crate::runtime::vm::concurrency::ChannelRecvOutcome) -> Value {
    use crate::runtime::vm::concurrency::ChannelRecvOutcome;
    match outcome {
        ChannelRecvOutcome::Received(value) => {
            Value::enum_val("ChannelRecvOutcome", "Received", vec![value])
        }
        ChannelRecvOutcome::Cancelled => Value::enum_val("ChannelRecvOutcome", "Cancelled", vec![]),
        ChannelRecvOutcome::TimedOut => Value::enum_val("ChannelRecvOutcome", "TimedOut", vec![]),
    }
}

pub fn try_call(func_name: &str, eval_args: &[Value]) -> Option<Result<Value, String>> {
    try_call_with_budget(
        func_name,
        eval_args,
        &crate::runtime::vm::VmLimits::default(),
        None,
    )
}

pub fn try_call_with_limits(
    func_name: &str,
    eval_args: &[Value],
    limits: &crate::runtime::vm::VmLimits,
) -> Option<Result<Value, String>> {
    try_call_with_budget(func_name, eval_args, limits, None)
}

pub(crate) fn try_call_with_budget(
    func_name: &str,
    eval_args: &[Value],
    limits: &crate::runtime::vm::VmLimits,
    budget: Option<&std::sync::Arc<crate::runtime::vm::ResourceBudget>>,
) -> Option<Result<Value, String>> {
    match func_name {
        "map_new" => Some(Value::map_with_budget(
            crate::runtime::vm::new_fast_map(),
            budget,
        )),
        "map_set" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::Map(m)), Some(kv), Some(v)) => match map_key_to_string(kv) {
                    Ok(k) => {
                        let mut next = (**m).clone();
                        next.insert(k, v.clone());
                        Value::map_with_budget(next, budget)
                    }
                    Err(e) => Err(e),
                },
                _ => Err("map_set(map, key, value) requires (Map, K, V)".into()),
            },
        ),
        "__index_set" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::Map(m)), Some(kv), Some(v)) => match map_key_to_string(kv) {
                    Ok(k) => {
                        let mut next = (**m).clone();
                        next.insert(k, v.clone());
                        Value::map_with_budget(next, budget)
                    }
                    Err(e) => Err(e),
                },
                (Some(Value::List(xs)), Some(Value::Int(idx)), Some(v)) => {
                    if *idx < 0 || (*idx as usize) >= xs.len() {
                        Err(format!(
                            "Index out of bounds: index {} for list of length {}",
                            idx,
                            xs.len()
                        ))
                    } else {
                        let mut next = (**xs).clone();
                        next[*idx as usize] = v.clone();
                        Value::list_with_budget(next, budget)
                    }
                }
                _ => Err("__index_set requires (Map, K, V) or (List, Int, V)".into()),
            },
        ),
        "map_get" | "map_get_or" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::Map(m)), Some(kv), Some(default)) => match map_key_to_string(kv) {
                    Ok(k) => Ok(m
                        .get(k.as_str())
                        .cloned()
                        .unwrap_or_else(|| default.clone())),
                    Err(e) => Err(e),
                },
                _ => Err("map_get(map, key, default) requires (Map, K, V)".into()),
            },
        ),
        "map_has" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Map(m)), Some(kv)) => match map_key_to_string(kv) {
                Ok(k) => Ok(Value::Bool(m.contains_key(k.as_str()))),
                Err(e) => Err(e),
            },
            _ => Err("map_has(map, key) requires (Map, K)".into()),
        }),
        "map_remove" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Map(m)), Some(kv)) => match map_key_to_string(kv) {
                Ok(k) => {
                    let mut next = (**m).clone();
                    next.remove(k.as_str());
                    Value::map_with_budget(next, budget)
                }
                Err(e) => Err(e),
            },
            _ => Err("map_remove(map, key) requires (Map, K)".into()),
        }),
        "map_keys" => Some(match eval_args.first() {
            Some(Value::Map(m)) => {
                let mut keys: Vec<&String> = m.keys().collect();
                keys.sort();
                Value::list_with_budget(keys.into_iter().map(Value::str).collect(), budget)
            }
            _ => Err("map_keys(map) requires (Map)".into()),
        }),
        "map_len" => Some(match eval_args.first() {
            Some(Value::Map(m)) => Ok(Value::Int(m.len() as i64)),
            _ => Err("map_len(map) requires (Map)".into()),
        }),
        "err_context" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Enum(e)), Some(Value::String(ctx))) => {
                if e.variant == "Err" || e.variant == "JsonErr" || e.variant == "JsonInvalid" {
                    let prev = e.args.first().map(format_value).unwrap_or_default();
                    let wrapped = if prev.is_empty() {
                        ctx.as_ref().clone()
                    } else {
                        format!("{}: {}", ctx, prev)
                    };
                    Ok(Value::enum_val(
                        e.enum_name.clone(),
                        e.variant.clone(),
                        vec![Value::from_string(wrapped)],
                    ))
                } else {
                    Ok(Value::enum_val(
                        e.enum_name.clone(),
                        e.variant.clone(),
                        e.args.clone(),
                    ))
                }
            }
            _ => Err("err_context(result, msg) requires (Result/JsonParseResult, String)".into()),
        }),
        "assert" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Bool(true)), _) => Ok(Value::Unit),
            (Some(Value::Bool(false)), Some(Value::String(msg))) => {
                Err(format!("Assertion failed: {}", msg))
            }
            (Some(Value::Bool(false)), _) => Err("Assertion failed".to_string()),
            _ => Err("assert(cond, msg) requires (Bool, String)".to_string()),
        }),
        "print" => Some(if let Some(val) = eval_args.first() {
            let line = format_value(val);
            let captured = stdout_sink()
                .lock()
                .ok()
                .map(|mut g| {
                    if let Some(buf) = g.as_mut() {
                        buf.push(line.clone());
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
            if !captured {
                println!("{}", line);
            }
            Ok(Value::Unit)
        } else {
            Err("print espera 1 argumento".into())
        }),
        "to_string" => Some(if let Some(val) = eval_args.first() {
            Ok(Value::from_string(format_value(val)))
        } else {
            Err("to_string espera 1 argumento".into())
        }),
        "hash" => Some(if let Some(val) = eval_args.first() {
            Ok(Value::Int(fnv1a_value_hash(val)))
        } else {
            Err("hash espera 1 argumento".into())
        }),
        "to_int" => Some(match eval_args.first() {
            Some(Value::Int(i)) => Ok(Value::Int(*i)),
            Some(Value::Float(f)) => Ok(Value::Int(*f as i64)),
            Some(Value::Bool(b)) => Ok(Value::Int(if *b { 1 } else { 0 })),
            Some(Value::String(s)) => s
                .trim()
                .parse::<i64>()
                .map(Value::Int)
                .map_err(|_| format!("No se pudo convertir '{}' a Int", s)),
            _ => Err("to_int espera Int, Float, Bool o String".into()),
        }),
        "to_float" => Some(match eval_args.first() {
            Some(Value::Float(f)) => Ok(Value::Float(*f)),
            Some(Value::Int(i)) => Ok(Value::Float(*i as f64)),
            Some(Value::String(s)) => s
                .trim()
                .parse::<f64>()
                .map(Value::Float)
                .map_err(|_| format!("No se pudo convertir '{}' a Float", s)),
            _ => Err("to_float espera Int, Float o String".into()),
        }),
        "channel" => Some(Ok(Value::Channel(ChannelHandle::new()))),
        "channel_bounded" => Some(if let Some(Value::Int(cap)) = eval_args.first() {
            if *cap <= 0 {
                Err("channel_bounded(cap) requires cap > 0".into())
            } else {
                Ok(Value::Channel(ChannelHandle::bounded(*cap as usize)))
            }
        } else {
            Err("channel_bounded expects (Int)".into())
        }),
        "send" => Some(
            if let (Some(Value::Channel(ch)), Some(val)) = (eval_args.first(), eval_args.get(1)) {
                ch.send(val.clone()).map(|_| Value::Unit)
            } else {
                Err("send espera (Channel[T], T)".into())
            },
        ),
        "recv" => Some(if let Some(Value::Channel(ch)) = eval_args.first() {
            ch.recv()
        } else {
            Err("recv espera un Channel[T]".into())
        }),
        "recv_timeout_or" => Some(
            if let (Some(Value::Channel(ch)), Some(Value::Int(ms)), Some(default)) =
                (eval_args.first(), eval_args.get(1), eval_args.get(2))
            {
                let timeout = if *ms < 0 { 0u64 } else { *ms as u64 };
                ch.recv_timeout_or(timeout, default.clone())
            } else {
                Err("recv_timeout_or expects (Channel[T], Int, T)".into())
            },
        ),
        "sleep_ms" => Some(if let Some(Value::Int(ms)) = eval_args.first() {
            if *ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(*ms as u64));
            }
            Ok(Value::Unit)
        } else {
            Err("sleep_ms expects (Int)".into())
        }),
        "calculate_metrics" => {
            println!("  [VM-NATIVE] calculate_metrics() ejecutado en background.");
            Some(Ok(Value::Unit))
        }
        "normalize" => Some(if let Some(Value::Tensor(v)) = eval_args.first() {
            Ok(Value::Tensor(v + 10))
        } else {
            Err("normalize espera un Tensor".into())
        }),
        "compute" => Some(
            if let (Some(Value::Tensor(t)), Some(Value::Int(i))) =
                (eval_args.first(), eval_args.get(1))
            {
                Ok(Value::Tensor(t * i))
            } else {
                Err("compute espera (Tensor, Int)".into())
            },
        ),
        "str_starts_with" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::String(prefix))) => {
                Ok(Value::Bool(s.starts_with(prefix.as_str())))
            }
            _ => Err("str_starts_with espera (String, String)".into()),
        }),
        "str_slice" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::String(s)), Some(Value::Int(start)), Some(Value::Int(end))) => {
                    let chars: Vec<char> = s.chars().collect();
                    let st = (*start).max(0) as usize;
                    let en = (*end).max(0) as usize;
                    let st_clamped = st.min(chars.len());
                    let en_clamped = en.min(chars.len()).max(st_clamped);
                    let sub: String = chars[st_clamped..en_clamped].iter().collect();
                    Ok(Value::from_string(sub))
                }
                _ => Err("str_slice espera (String, Int, Int)".into()),
            },
        ),
        "str_contains" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::String(sub))) => {
                Ok(Value::Bool(s.contains(sub.as_str())))
            }
            _ => Err("str_contains expects (String, String)".into()),
        }),
        "str_index_of" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::String(sub))) => {
                let idx = s
                    .find(sub.as_str())
                    .map(|byte_idx| s[..byte_idx].chars().count() as i64)
                    .unwrap_or(-1);
                Ok(Value::Int(idx))
            }
            _ => Err("str_index_of expects (String, String)".into()),
        }),
        "str_trim" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(s.trim().to_string())),
            _ => Err("str_trim expects (String)".into()),
        }),
        "str_split" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::String(sep))) => Value::list_with_budget(
                s.split(sep.as_str())
                    .map(|p| Value::from_string(p.to_string()))
                    .collect(),
                budget,
            ),
            _ => Err("str_split expects (String, String)".into()),
        }),
        _ => try_call_extended_core(func_name, eval_args, limits, budget),
    }
}

fn value_eq_structural(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Unit, Value::Unit) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::List(xs), Value::List(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys.iter())
                    .all(|(x, y)| value_eq_structural(x, y))
        }
        (Value::Enum(ea), Value::Enum(eb)) => {
            ea.enum_name == eb.enum_name
                && ea.variant == eb.variant
                && ea.args.len() == eb.args.len()
                && ea
                    .args
                    .iter()
                    .zip(&eb.args)
                    .all(|(x, y)| value_eq_structural(x, y))
        }
        (Value::Struct(sa), Value::Struct(sb)) => {
            sa.name == sb.name
                && sa.fields.len() == sb.fields.len()
                && sa.fields.iter().all(|(k, va)| {
                    sb.fields
                        .get(k)
                        .is_some_and(|vb| value_eq_structural(va, vb))
                })
        }
        _ => false,
    }
}

fn value_cmp_scalar(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(x), Value::Float(y)) => x.total_cmp(y),
        (Value::String(x), Value::String(y)) => x.cmp(y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => std::cmp::Ordering::Equal,
    }
}

fn mk_option(opt: Option<Value>) -> Value {
    match opt {
        Some(v) => Value::enum_val("Option", "Some", vec![v]),
        None => Value::enum_val("Option", "None", vec![]),
    }
}

fn mk_str_result(res: Result<Value, String>) -> Value {
    match res {
        Ok(v) => Value::enum_val("Result", "Ok", vec![v]),
        Err(e) => Value::enum_val("Result", "Err", vec![Value::from_string(e)]),
    }
}

fn try_call_extended_core(
    func_name: &str,
    eval_args: &[Value],
    limits: &crate::runtime::vm::VmLimits,
    budget: Option<&std::sync::Arc<crate::runtime::vm::ResourceBudget>>,
) -> Option<Result<Value, String>> {
    match func_name {
        // --- Non-panicking scalar parsers ---
        "parse_int" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(mk_str_result(
                s.trim()
                    .parse::<i64>()
                    .map(Value::Int)
                    .map_err(|_| format!("invalid integer literal: '{}'", s)),
            )),
            _ => Err("parse_int expects (String)".into()),
        }),
        "parse_float" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(mk_str_result(
                s.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite())
                    .map(Value::Float)
                    .ok_or_else(|| format!("invalid finite float literal: '{}'", s)),
            )),
            _ => Err("parse_float expects (String)".into()),
        }),
        "parse_bool" => Some(match eval_args.first() {
            Some(Value::String(s)) => {
                let res = match s.trim().to_ascii_lowercase().as_str() {
                    "true" | "1" => Ok(Value::Bool(true)),
                    "false" | "0" => Ok(Value::Bool(false)),
                    _ => Err(format!("invalid boolean literal: '{}'", s)),
                };
                Ok(mk_str_result(res))
            }
            _ => Err("parse_bool expects (String)".into()),
        }),

        // --- Polymorphic & Scalar Math ---
        "abs" => Some(match eval_args.first() {
            Some(Value::Int(i)) => Ok(Value::Int(i.saturating_abs())),
            Some(Value::Float(f)) => Ok(Value::Float(f.abs())),
            _ => Err("abs expects (Int) or (Float)".into()),
        }),
        "min" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Int(a)), Some(Value::Int(b))) => Ok(Value::Int((*a).min(*b))),
            (Some(Value::Float(a)), Some(Value::Float(b))) => Ok(Value::Float(a.min(*b))),
            _ => Err("min expects (Int, Int) or (Float, Float)".into()),
        }),
        "max" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Int(a)), Some(Value::Int(b))) => Ok(Value::Int((*a).max(*b))),
            (Some(Value::Float(a)), Some(Value::Float(b))) => Ok(Value::Float(a.max(*b))),
            _ => Err("max expects (Int, Int) or (Float, Float)".into()),
        }),
        "clamp" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::Int(x)), Some(Value::Int(lo)), Some(Value::Int(hi))) => {
                    if lo > hi {
                        Err(format!("clamp: low bound {} exceeds high bound {}", lo, hi))
                    } else {
                        Ok(Value::Int((*x).clamp(*lo, *hi)))
                    }
                }
                (Some(Value::Float(x)), Some(Value::Float(lo)), Some(Value::Float(hi))) => {
                    if lo > hi {
                        Err(format!("clamp: low bound {} exceeds high bound {}", lo, hi))
                    } else {
                        Ok(Value::Float(x.clamp(*lo, *hi)))
                    }
                }
                _ => Err("clamp expects (Int, Int, Int) or (Float, Float, Float)".into()),
            },
        ),
        "pow" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Float(base)), Some(Value::Float(exp))) => {
                Ok(Value::Float(base.powf(*exp)))
            }
            _ => Err("pow expects (Float, Float)".into()),
        }),
        "int_pow" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Int(base)), Some(Value::Int(exp))) => {
                if *exp < 0 {
                    Err("int_pow requires non-negative exponent (exp >= 0)".into())
                } else {
                    Ok(Value::Int(base.saturating_pow(*exp as u32)))
                }
            }
            _ => Err("int_pow expects (Int, Int)".into()),
        }),
        "sqrt" => Some(match eval_args.first() {
            Some(Value::Float(x)) => Ok(Value::Float(x.sqrt())),
            _ => Err("sqrt expects (Float)".into()),
        }),
        "floor" => Some(match eval_args.first() {
            Some(Value::Float(x)) => Ok(Value::Int(x.floor() as i64)),
            _ => Err("floor expects (Float)".into()),
        }),
        "ceil" => Some(match eval_args.first() {
            Some(Value::Float(x)) => Ok(Value::Int(x.ceil() as i64)),
            _ => Err("ceil expects (Float)".into()),
        }),
        "round" => Some(match eval_args.first() {
            Some(Value::Float(x)) => Ok(Value::Int(x.round() as i64)),
            _ => Err("round expects (Float)".into()),
        }),
        "float_is_nan" => Some(match eval_args.first() {
            Some(Value::Float(x)) => Ok(Value::Bool(x.is_nan())),
            _ => Err("float_is_nan expects (Float)".into()),
        }),
        "float_is_finite" => Some(match eval_args.first() {
            Some(Value::Float(x)) => Ok(Value::Bool(x.is_finite())),
            _ => Err("float_is_finite expects (Float)".into()),
        }),

        // --- Strings, Characters & URL Encoding ---
        "str_replace" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::String(s)), Some(Value::String(from)), Some(Value::String(to))) => {
                    Ok(Value::from_string(s.replace(from.as_str(), to.as_str())))
                }
                _ => Err("str_replace expects (String, String, String)".into()),
            },
        ),
        "str_replace_first" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::String(s)), Some(Value::String(from)), Some(Value::String(to))) => Ok(
                    Value::from_string(s.replacen(from.as_str(), to.as_str(), 1)),
                ),
                _ => Err("str_replace_first expects (String, String, String)".into()),
            },
        ),
        "str_join" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::List(items)), Some(Value::String(sep))) => {
                let mut parts = Vec::with_capacity(items.len());
                for it in items.iter() {
                    match it {
                        Value::String(s) => parts.push(s.as_str()),
                        _ => return Some(Err("str_join expects List[String]".into())),
                    }
                }
                Ok(Value::from_string(parts.join(sep.as_str())))
            }
            _ => Err("str_join expects (List[String], String)".into()),
        }),
        "str_to_upper" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(s.to_uppercase())),
            _ => Err("str_to_upper expects (String)".into()),
        }),
        "str_to_lower" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(s.to_lowercase())),
            _ => Err("str_to_lower expects (String)".into()),
        }),
        "str_trim_start" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(s.trim_start().to_string())),
            _ => Err("str_trim_start expects (String)".into()),
        }),
        "str_trim_end" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(s.trim_end().to_string())),
            _ => Err("str_trim_end expects (String)".into()),
        }),
        "str_ends_with" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::String(suf))) => {
                Ok(Value::Bool(s.ends_with(suf.as_str())))
            }
            _ => Err("str_ends_with expects (String, String)".into()),
        }),
        "str_last_index_of" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::String(sub))) => {
                let idx = s
                    .rfind(sub.as_str())
                    .map(|byte_idx| s[..byte_idx].chars().count() as i64)
                    .unwrap_or(-1);
                Ok(Value::Int(idx))
            }
            _ => Err("str_last_index_of expects (String, String)".into()),
        }),
        "str_repeat" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::Int(count))) => {
                if *count <= 0 || s.is_empty() {
                    return Some(Ok(Value::from_string(String::new())));
                }
                let n = *count as usize;
                let total_bytes = s.len().saturating_mul(n);
                if let Err(e) = limits.check_alloc(total_bytes, "str_repeat") {
                    return Some(Err(e));
                }
                if total_bytes > 16 * 1024 * 1024 {
                    return Some(Err("str_repeat quota exceeded (max 16 MiB)".into()));
                }
                Ok(Value::from_string(s.repeat(n)))
            }
            _ => Err("str_repeat expects (String, Int)".into()),
        }),
        "str_pad_start" | "str_pad_end" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::String(s)), Some(Value::Int(width)), Some(Value::String(pad))) => {
                    let target_w = (*width).max(0) as usize;
                    let cur_len = s.chars().count();
                    if cur_len >= target_w {
                        return Some(Ok(Value::String(std::sync::Arc::clone(s))));
                    }
                    let fill_ch = pad.chars().next().unwrap_or(' ');
                    let pad_str: String =
                        std::iter::repeat_n(fill_ch, target_w - cur_len).collect();
                    if func_name == "str_pad_start" {
                        Ok(Value::from_string(format!("{}{}", pad_str, s)))
                    } else {
                        Ok(Value::from_string(format!("{}{}", s, pad_str)))
                    }
                }
                _ => Err(format!("{} expects (String, Int, String)", func_name)),
            },
        ),
        "str_lines" => Some(match eval_args.first() {
            Some(Value::String(s)) => Value::list_with_budget(
                s.lines()
                    .map(|l| Value::from_string(l.to_string()))
                    .collect(),
                budget,
            ),
            _ => Err("str_lines expects (String)".into()),
        }),
        "str_chars" => Some(match eval_args.first() {
            Some(Value::String(s)) => Value::list_with_budget(
                s.chars()
                    .map(|c| Value::from_string(c.to_string()))
                    .collect(),
                budget,
            ),
            _ => Err("str_chars expects (String)".into()),
        }),
        "str_char_at" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::Int(idx))) => {
                let opt = if *idx < 0 {
                    None
                } else {
                    s.chars()
                        .nth(*idx as usize)
                        .map(|c| Value::from_string(c.to_string()))
                };
                Ok(mk_option(opt))
            }
            _ => Err("str_char_at expects (String, Int)".into()),
        }),
        "str_is_digits" => Some(match eval_args.first() {
            Some(Value::String(s)) => Ok(Value::Bool(
                !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()),
            )),
            _ => Err("str_is_digits expects (String)".into()),
        }),
        "char_code" => Some(match eval_args.first() {
            Some(Value::String(s)) => {
                Ok(Value::Int(s.chars().next().map(|c| c as i64).unwrap_or(-1)))
            }
            _ => Err("char_code expects (String)".into()),
        }),
        "char_from_code" => Some(match eval_args.first() {
            Some(Value::Int(code)) => {
                let s = u32::try_from(*code)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default();
                Ok(Value::from_string(s))
            }
            _ => Err("char_from_code expects (Int)".into()),
        }),
        "url_encode" => Some(match eval_args.first() {
            Some(Value::String(s)) => {
                let mut out = String::with_capacity(s.len());
                for b in s.as_bytes() {
                    if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
                        out.push(*b as char);
                    } else {
                        out.push_str(&format!("%{:02X}", b));
                    }
                }
                Ok(Value::from_string(out))
            }
            _ => Err("url_encode expects (String)".into()),
        }),
        "url_decode" => Some(match eval_args.first() {
            Some(Value::String(s)) => {
                let bytes = s.as_bytes();
                let mut raw = Vec::with_capacity(bytes.len());
                let mut i = 0;
                let mut err_msg = None;
                while i < bytes.len() {
                    match bytes[i] {
                        b'+' => {
                            raw.push(b' ');
                            i += 1;
                        }
                        b'%' => {
                            if i + 2 >= bytes.len() {
                                err_msg = Some("incomplete '%XX' escape in url_decode".to_string());
                                break;
                            }
                            let hex = &s[i + 1..i + 3];
                            match u8::from_str_radix(hex, 16) {
                                Ok(v) => {
                                    raw.push(v);
                                    i += 3;
                                }
                                Err(_) => {
                                    err_msg = Some(format!("invalid percent escape '%{}'", hex));
                                    break;
                                }
                            }
                        }
                        other => {
                            raw.push(other);
                            i += 1;
                        }
                    }
                }
                let res = match err_msg {
                    Some(e) => Err(e),
                    None => String::from_utf8(raw)
                        .map(Value::from_string)
                        .map_err(|_| "decoded URL bytes are not valid UTF-8".to_string()),
                };
                Ok(mk_str_result(res))
            }
            _ => Err("url_decode expects (String)".into()),
        }),

        // --- Linear-time Thompson NFA Regex ---
        "regex_match" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(pat)), Some(Value::String(text))) => Ok(mk_str_result(
                crate::stdlib::regex_nfa::regex_match(pat, text).map(Value::Bool),
            )),
            _ => Err("regex_match expects (String, String)".into()),
        }),
        "regex_find" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(pat)), Some(Value::String(text))) => Ok(mk_str_result(
                crate::stdlib::regex_nfa::regex_find(pat, text)
                    .map(|opt| mk_option(opt.map(Value::from_string))),
            )),
            _ => Err("regex_find expects (String, String)".into()),
        }),

        // --- Polymorphic Lists & Maps ---
        "list_get" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::List(xs)), Some(Value::Int(idx))) => {
                let opt = if *idx < 0 {
                    None
                } else {
                    xs.get(*idx as usize).cloned()
                };
                Ok(mk_option(opt))
            }
            _ => Err("list_get expects (List[T], Int)".into()),
        }),
        "list_slice" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::List(xs)), Some(Value::Int(start)), Some(Value::Int(end))) => {
                    let st = (*start).max(0) as usize;
                    let en = (*end).max(0) as usize;
                    let st_c = st.min(xs.len());
                    let en_c = en.min(xs.len()).max(st_c);
                    Value::list_with_budget(xs[st_c..en_c].to_vec(), budget)
                }
                _ => Err("list_slice expects (List[T], Int, Int)".into()),
            },
        ),
        "list_concat" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::List(a)), Some(Value::List(b))) => {
                let mut out = Vec::with_capacity(a.len() + b.len());
                out.extend(a.iter().cloned());
                out.extend(b.iter().cloned());
                Value::list_with_budget(out, budget)
            }
            _ => Err("list_concat expects (List[T], List[T])".into()),
        }),
        "list_reverse" => Some(match eval_args.first() {
            Some(Value::List(xs)) => {
                let mut out: Vec<Value> = xs.to_vec();
                out.reverse();
                Value::list_with_budget(out, budget)
            }
            _ => Err("list_reverse expects (List[T])".into()),
        }),
        "list_contains" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::List(xs)), Some(target)) => Ok(Value::Bool(
                xs.iter().any(|x| value_eq_structural(x, target)),
            )),
            _ => Err("list_contains expects (List[T], T)".into()),
        }),
        "list_index_of" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::List(xs)), Some(target)) => {
                let pos = xs
                    .iter()
                    .position(|x| value_eq_structural(x, target))
                    .map(|i| i as i64)
                    .unwrap_or(-1);
                Ok(Value::Int(pos))
            }
            _ => Err("list_index_of expects (List[T], T)".into()),
        }),
        "list_sort" => Some(match eval_args.first() {
            Some(Value::List(xs)) => {
                let mut out: Vec<Value> = xs.to_vec();
                out.sort_by(value_cmp_scalar);
                Value::list_with_budget(out, budget)
            }
            _ => Err("list_sort expects (List[T])".into()),
        }),
        "list_dedup" => Some(match eval_args.first() {
            Some(Value::List(xs)) => {
                let mut out: Vec<Value> = Vec::with_capacity(xs.len());
                for item in xs.iter() {
                    if !out.iter().any(|seen| value_eq_structural(seen, item)) {
                        out.push(item.clone());
                    }
                }
                Value::list_with_budget(out, budget)
            }
            _ => Err("list_dedup expects (List[T])".into()),
        }),
        "list_range" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Int(start)), Some(Value::Int(end))) => {
                if *end <= *start {
                    return Some(Value::list_with_budget(Vec::new(), budget));
                }
                let count_i128 = *end as i128 - *start as i128;
                if count_i128 > 1_000_000 {
                    return Some(Err("list_range quota exceeded (max 1,000,000 items)".into()));
                }
                let count = count_i128 as usize;
                if let Err(e) = limits.check_alloc(count, "list_range") {
                    return Some(Err(e));
                }
                let out: Vec<Value> = (*start..*end).map(Value::Int).collect();
                Value::list_with_budget(out, budget)
            }
            _ => Err("list_range expects (Int, Int)".into()),
        }),
        "map_get_opt" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Map(m)), Some(Value::String(k))) => {
                Ok(mk_option(m.get(k.as_str()).cloned()))
            }
            _ => Err("map_get_opt expects (Map[String, V], String)".into()),
        }),
        "map_values" => Some(match eval_args.first() {
            Some(Value::Map(m)) => {
                let mut entries: Vec<(&String, &Value)> = m.iter().collect();
                entries.sort_by_key(|(k, _)| *k);
                Value::list_with_budget(
                    entries.into_iter().map(|(_, v)| v.clone()).collect(),
                    budget,
                )
            }
            _ => Err("map_values expects (Map[String, V])".into()),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod cancelable_dispatch_tests {
    use super::try_call_cancelable;
    use crate::runtime::vm::{ChannelHandle, Value, concurrency::CancellationToken};
    use crate::stdlib::caps::{CancellationTokenHandle, NativeHandle};

    fn token_value(token: &CancellationToken) -> Value {
        Value::handle(NativeHandle::CancellationToken(CancellationTokenHandle {
            token: token.clone(),
        }))
    }

    fn result_variant(value: Value, expected: &str) -> Value {
        match value {
            Value::Enum(mut e) if e.enum_name == "Result" && e.variant == "Ok" => {
                let outcome = e.args.remove(0);
                match outcome {
                    Value::Enum(inner) => {
                        assert_eq!(inner.enum_name, expected);
                        Value::from_string(inner.variant)
                    }
                    other => panic!("expected outcome ADT, got {other:?}"),
                }
            }
            other => panic!("expected Result::Ok, got {other:?}"),
        }
    }

    #[test]
    fn cancelable_send_dispatch_wraps_sent_outcome() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let result = try_call_cancelable(
            "send_cancelable",
            vec![
                Value::Channel(channel.clone()),
                Value::Int(41),
                token_value(&token),
            ],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelSendOutcome"),
            Value::String(variant) if variant.as_str() == "Sent"
        ));
        assert!(matches!(channel.recv().unwrap(), Value::Int(41)));
    }

    #[test]
    fn cancelable_receive_dispatch_wraps_received_outcome() {
        let channel = ChannelHandle::new();
        channel.send(Value::Int(42)).unwrap();
        let token = CancellationToken::new_root();
        let result = try_call_cancelable(
            "recv_cancelable",
            vec![Value::Channel(channel), token_value(&token)],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelRecvOutcome"),
            Value::String(variant) if variant.as_str() == "Received"
        ));
    }

    #[test]
    fn cancelable_send_dispatch_forwards_cancelled_context() {
        let channel = ChannelHandle::bounded(1);
        channel.send(Value::Int(1)).unwrap();
        let token = CancellationToken::new_root();
        token.cancel();

        let result = try_call_cancelable(
            "send_cancelable",
            vec![
                Value::Channel(channel.clone()),
                Value::Int(2),
                token_value(&token),
            ],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelSendOutcome"),
            Value::String(variant) if variant.as_str() == "Cancelled"
        ));
        assert!(matches!(channel.recv().unwrap(), Value::Int(1)));
    }

    #[test]
    fn cancelable_receive_dispatch_forwards_cancelled_context() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        token.cancel();

        let result = try_call_cancelable(
            "recv_cancelable",
            vec![Value::Channel(channel), token_value(&token)],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelRecvOutcome"),
            Value::String(variant) if variant.as_str() == "Cancelled"
        ));
    }

    #[test]
    fn cancelable_timeout_dispatch_forwards_cancelled_context() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        token.cancel();

        let result = try_call_cancelable(
            "recv_timeout_cancelable",
            vec![
                Value::Channel(channel),
                Value::Int(100),
                token_value(&token),
            ],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelRecvOutcome"),
            Value::String(variant) if variant.as_str() == "Cancelled"
        ));
    }

    #[test]
    fn cancelable_timeout_dispatch_rejects_negative_timeout() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let result = try_call_cancelable(
            "recv_timeout_cancelable",
            vec![Value::Channel(channel), Value::Int(-1), token_value(&token)],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result,
            Value::Enum(e)
                if e.enum_name == "Result"
                    && e.variant == "Err"
                    && matches!(e.args.as_slice(), [Value::String(message)] if message.contains("non-negative"))
        ));
    }

    #[test]
    fn cancelable_timeout_dispatch_preserves_timeout_outcome() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let result = try_call_cancelable(
            "recv_timeout_cancelable",
            vec![Value::Channel(channel), Value::Int(0), token_value(&token)],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelRecvOutcome"),
            Value::String(variant) if variant.as_str() == "TimedOut"
        ));
    }
}
