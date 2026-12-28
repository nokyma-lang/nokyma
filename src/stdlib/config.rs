pub use nokyma_sec::config::{ConfigCapData, load_and_validate_stage_config, lookup_dotted};

use super::caps::NativeHandle;
use crate::runtime::vm::Value;
use nokyma_json::JsonVal;
use std::sync::Arc;

fn borrow_cfg<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a ConfigCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::ConfigCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba ConfigCap", fn_name)),
    }
}

pub fn try_call_config(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "config_load" => Some(
            match (
                args.first().and_then(Value::as_handle),
                args.get(1).and_then(Value::as_handle),
                args.get(2),
            ) {
                (
                    Some(NativeHandle::FsCap(fcap)),
                    Some(NativeHandle::EnvCap(ecap)),
                    Some(Value::String(stage)),
                ) => {
                    load_and_validate_stage_config(fcap.as_ref(), Some(ecap.as_ref()), stage, false)
                        .map(|c| Value::handle(NativeHandle::ConfigCap(Arc::new(c))))
                }
                _ => Err("config_load espera (FsCap, EnvCap, String)".into()),
            },
        ),
        "config_stage" => Some(
            borrow_cfg(args.first(), "config_stage").map(|c| Value::from_string(c.stage.clone())),
        ),
        "config_has" => Some(
            match (borrow_cfg(args.first(), "config_has"), args.get(1)) {
                (Ok(cfg), Some(Value::String(path))) => {
                    Ok(Value::Bool(lookup_dotted(&cfg.root, path).is_some()))
                }
                (Err(e), _) => Err(e),
                _ => Err("config_has espera (ConfigCap, String)".into()),
            },
        ),
        "config_str" => Some(
            match (borrow_cfg(args.first(), "config_str"), args.get(1)) {
                (Ok(cfg), Some(Value::String(path))) => match lookup_dotted(&cfg.root, path) {
                    Some(JsonVal::Str(s)) => Ok(Value::from_string(s.clone())),
                    Some(other) => Err(format!(
                        "Error ConfigCap [stage={}]: '{}' es {}, se esperaba String",
                        cfg.stage,
                        path,
                        other.kind_name()
                    )),
                    None => Err(format!(
                        "Error ConfigCap [stage={}]: clave '{}' no encontrada",
                        cfg.stage, path
                    )),
                },
                (Err(e), _) => Err(e),
                _ => Err("config_str espera (ConfigCap, String)".into()),
            },
        ),
        "config_int" => Some(
            match (borrow_cfg(args.first(), "config_int"), args.get(1)) {
                (Ok(cfg), Some(Value::String(path))) => match lookup_dotted(&cfg.root, path) {
                    Some(JsonVal::Num(n)) if n.fract() == 0.0 => Ok(Value::Int(*n as i64)),
                    Some(other) => Err(format!(
                        "Error ConfigCap [stage={}]: '{}' es {}, se esperaba Int",
                        cfg.stage,
                        path,
                        other.kind_name()
                    )),
                    None => Err(format!(
                        "Error ConfigCap [stage={}]: clave '{}' no encontrada",
                        cfg.stage, path
                    )),
                },
                (Err(e), _) => Err(e),
                _ => Err("config_int espera (ConfigCap, String)".into()),
            },
        ),
        "config_float" => Some(
            match (borrow_cfg(args.first(), "config_float"), args.get(1)) {
                (Ok(cfg), Some(Value::String(path))) => match lookup_dotted(&cfg.root, path) {
                    Some(JsonVal::Num(n)) => Ok(Value::Float(*n)),
                    Some(other) => Err(format!(
                        "Error ConfigCap [stage={}]: '{}' es {}, se esperaba Float",
                        cfg.stage,
                        path,
                        other.kind_name()
                    )),
                    None => Err(format!(
                        "Error ConfigCap [stage={}]: clave '{}' no encontrada",
                        cfg.stage, path
                    )),
                },
                (Err(e), _) => Err(e),
                _ => Err("config_float espera (ConfigCap, String)".into()),
            },
        ),
        "config_bool" => Some(
            match (borrow_cfg(args.first(), "config_bool"), args.get(1)) {
                (Ok(cfg), Some(Value::String(path))) => match lookup_dotted(&cfg.root, path) {
                    Some(JsonVal::Bool(b)) => Ok(Value::Bool(*b)),
                    Some(other) => Err(format!(
                        "Error ConfigCap [stage={}]: '{}' es {}, se esperaba Bool",
                        cfg.stage,
                        path,
                        other.kind_name()
                    )),
                    None => Err(format!(
                        "Error ConfigCap [stage={}]: clave '{}' no encontrada",
                        cfg.stage, path
                    )),
                },
                (Err(e), _) => Err(e),
                _ => Err("config_bool espera (ConfigCap, String)".into()),
            },
        ),
        _ => None,
    }
}
