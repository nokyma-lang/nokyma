use crate::runtime::vm::{ChannelHandle, Value};
use std::sync::{Mutex, OnceLock};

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
        Value::String(s) => s.clone(),
        Value::Tensor(v) => format!("Tensor({})", v),
        Value::Unit => "()".into(),
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(format_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Map(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", k, format_value(v)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
        Value::Channel(_) => "Channel(<open>)".into(),
        Value::Handle(h) => format!("{:?}", h),
        Value::Enum {
            enum_name,
            variant,
            args,
        } => {
            if args.is_empty() {
                format!("{}::{}", enum_name, variant)
            } else {
                let parts: Vec<String> = args.iter().map(format_value).collect();
                format!("{}::{}({})", enum_name, variant, parts.join(", "))
            }
        }
        Value::Struct { name, fields } => {
            let mut entries: Vec<(&String, &Value)> = fields.iter().collect();
            entries.sort_by_key(|(k, _)| *k);
            let parts: Vec<String> = entries
                .into_iter()
                .map(|(k, v)| format!("{}: {}", k, format_value(v)))
                .collect();
            format!("{} {{ {} }}", name, parts.join(", "))
        }
        Value::Closure { fn_name, .. } => format!("<fn {}>", fn_name),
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
        Value::Enum {
            enum_name: "Result".into(),
            variant: variant.into(),
            args: payload,
        }
    }

    fn token(value: Option<Value>) -> Result<CancellationToken, String> {
        match value {
            Some(Value::Handle(NativeHandle::CancellationToken(handle))) => {
                Ok(handle.token.clone())
            }
            _ => Err("expected opaque CancellationToken".into()),
        }
    }

    match func_name {
        "current_cancel_token" => Some(if eval_args.is_empty() {
            Ok(Value::Handle(NativeHandle::CancellationToken(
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
                                vec![Value::Enum {
                                    enum_name: "ChannelSendOutcome".into(),
                                    variant: "Sent".into(),
                                    args: vec![],
                                }],
                            ))
                        }
                        Ok(crate::runtime::vm::concurrency::ChannelSendOutcome::Cancelled) => {
                            Ok(result(
                                "Ok",
                                vec![Value::Enum {
                                    enum_name: "ChannelSendOutcome".into(),
                                    variant: "Cancelled".into(),
                                    args: vec![],
                                }],
                            ))
                        }
                        Err(error) => Ok(result("Err", vec![Value::String(error)])),
                    }
                }
                (_, _, Err(error), _) => Ok(result("Err", vec![Value::String(error)])),
                _ => Ok(result(
                    "Err",
                    vec![Value::String(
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
                        Err(error) => Ok(result("Err", vec![Value::String(error)])),
                    },
                    (
                        Some(Value::Channel(channel)),
                        Some(Ok(timeout)),
                        Ok(cancellation),
                        false,
                        "recv_timeout_cancelable",
                    ) => match channel.recv_timeout_cancelable(timeout, &cancellation) {
                        Ok(outcome) => Ok(result("Ok", vec![recv_outcome_value(outcome)])),
                        Err(error) => Ok(result("Err", vec![Value::String(error)])),
                    },
                    (
                        Some(Value::Channel(_)),
                        Some(Err(error)),
                        Ok(_),
                        false,
                        "recv_timeout_cancelable",
                    ) => Ok(result("Err", vec![Value::String(error)])),
                    (_, _, Err(error), _, _) => Ok(result("Err", vec![Value::String(error)])),
                    _ => Ok(result(
                        "Err",
                        vec![Value::String(if func_name == "recv_timeout_cancelable" {
                            "recv_timeout_cancelable expects (Channel[T], Int, CancellationToken)"
                                .into()
                        } else {
                            "recv_cancelable expects (Channel[T], CancellationToken)".into()
                        })],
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
        ChannelRecvOutcome::Received(value) => Value::Enum {
            enum_name: "ChannelRecvOutcome".into(),
            variant: "Received".into(),
            args: vec![value],
        },
        ChannelRecvOutcome::Cancelled => Value::Enum {
            enum_name: "ChannelRecvOutcome".into(),
            variant: "Cancelled".into(),
            args: vec![],
        },
        ChannelRecvOutcome::TimedOut => Value::Enum {
            enum_name: "ChannelRecvOutcome".into(),
            variant: "TimedOut".into(),
            args: vec![],
        },
    }
}

pub fn try_call(func_name: &str, eval_args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "map_new" => Some(Ok(Value::Map(std::sync::Arc::new(
            std::collections::BTreeMap::new(),
        )))),
        "map_set" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::Map(m)), Some(Value::String(k)), Some(v)) => {
                    let mut next = (**m).clone();
                    next.insert(k.clone(), v.clone());
                    Ok(Value::Map(std::sync::Arc::new(next)))
                }
                _ => Err("map_set(map, key, value) requires (Map, String, T)".into()),
            },
        ),
        "map_get" | "map_get_or" => Some(
            match (eval_args.first(), eval_args.get(1), eval_args.get(2)) {
                (Some(Value::Map(m)), Some(Value::String(k)), Some(default)) => {
                    Ok(m.get(k).cloned().unwrap_or_else(|| default.clone()))
                }
                _ => Err("map_get(map, key, default) requires (Map, String, T)".into()),
            },
        ),
        "map_has" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Map(m)), Some(Value::String(k))) => Ok(Value::Bool(m.contains_key(k))),
            _ => Err("map_has(map, key) requires (Map, String)".into()),
        }),
        "map_remove" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::Map(m)), Some(Value::String(k))) => {
                let mut next = (**m).clone();
                next.remove(k);
                Ok(Value::Map(std::sync::Arc::new(next)))
            }
            _ => Err("map_remove(map, key) requires (Map, String)".into()),
        }),
        "map_keys" => Some(match eval_args.first() {
            Some(Value::Map(m)) => Ok(Value::List(m.keys().cloned().map(Value::String).collect())),
            _ => Err("map_keys(map) requires (Map)".into()),
        }),
        "map_len" => Some(match eval_args.first() {
            Some(Value::Map(m)) => Ok(Value::Int(m.len() as i64)),
            _ => Err("map_len(map) requires (Map)".into()),
        }),
        "err_context" => Some(match (eval_args.first(), eval_args.get(1)) {
            (
                Some(Value::Enum {
                    enum_name,
                    variant,
                    args,
                }),
                Some(Value::String(ctx)),
            ) => {
                if variant == "Err" || variant == "JsonErr" || variant == "JsonInvalid" {
                    let prev = args.first().map(format_value).unwrap_or_default();
                    let wrapped = if prev.is_empty() {
                        ctx.clone()
                    } else {
                        format!("{}: {}", ctx, prev)
                    };
                    Ok(Value::Enum {
                        enum_name: enum_name.clone(),
                        variant: variant.clone(),
                        args: vec![Value::String(wrapped)],
                    })
                } else {
                    Ok(Value::Enum {
                        enum_name: enum_name.clone(),
                        variant: variant.clone(),
                        args: args.clone(),
                    })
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
            Ok(Value::String(format_value(val)))
        } else {
            Err("to_string espera 1 argumento".into())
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
                    Ok(Value::String(sub))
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
            Some(Value::String(s)) => Ok(Value::String(s.trim().to_string())),
            _ => Err("str_trim expects (String)".into()),
        }),
        "str_split" => Some(match (eval_args.first(), eval_args.get(1)) {
            (Some(Value::String(s)), Some(Value::String(sep))) => Ok(Value::List(
                s.split(sep.as_str())
                    .map(|p| Value::String(p.to_string()))
                    .collect(),
            )),
            _ => Err("str_split expects (String, String)".into()),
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
        Value::Handle(NativeHandle::CancellationToken(CancellationTokenHandle {
            token: token.clone(),
        }))
    }

    fn result_variant(value: Value, expected: &str) -> Value {
        match value {
            Value::Enum {
                enum_name,
                variant,
                mut args,
            } if enum_name == "Result" && variant == "Ok" => {
                let outcome = args.remove(0);
                match outcome {
                    Value::Enum {
                        enum_name, variant, ..
                    } => {
                        assert_eq!(enum_name, expected);
                        Value::String(variant)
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
            Value::String(variant) if variant == "Sent"
        ));
        assert!(matches!(channel.recv().unwrap(), Value::Int(41)));
    }

    #[test]
    fn cancelable_receive_dispatch_wraps_received_outcome() {
        let channel = ChannelHandle::new();
        channel.send(Value::Int(42)).unwrap();
        let token = CancellationToken::new_root();
        let result = try_call_cancelable("recv_cancelable", vec![Value::Channel(channel), token_value(&token)], &token)
            .unwrap()
            .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelRecvOutcome"),
            Value::String(variant) if variant == "Received"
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
            Value::String(variant) if variant == "Cancelled"
        ));
        assert!(matches!(channel.recv().unwrap(), Value::Int(1)));
    }

    #[test]
    fn cancelable_receive_dispatch_forwards_cancelled_context() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        token.cancel();

        let result = try_call_cancelable("recv_cancelable", vec![Value::Channel(channel), token_value(&token)], &token)
            .unwrap()
            .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelRecvOutcome"),
            Value::String(variant) if variant == "Cancelled"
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
            Value::String(variant) if variant == "Cancelled"
        ));
    }

    #[test]
    fn cancelable_timeout_dispatch_rejects_negative_timeout() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let result = try_call_cancelable(
            "recv_timeout_cancelable",
            vec![
                Value::Channel(channel),
                Value::Int(-1),
                token_value(&token),
            ],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result,
            Value::Enum { enum_name, variant, args }
                if enum_name == "Result"
                    && variant == "Err"
                    && matches!(args.as_slice(), [Value::String(message)] if message.contains("non-negative"))
        ));
    }

    #[test]
    fn cancelable_timeout_dispatch_preserves_timeout_outcome() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let result = try_call_cancelable(
            "recv_timeout_cancelable",
            vec![
                Value::Channel(channel),
                Value::Int(0),
                token_value(&token),
            ],
            &token,
        )
        .unwrap()
        .unwrap();

        assert!(matches!(
            result_variant(result, "ChannelRecvOutcome"),
            Value::String(variant) if variant == "TimedOut"
        ));
    }
}
