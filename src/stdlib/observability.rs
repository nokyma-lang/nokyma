//! Primitivas de Observabilidad Empresarial (Fase 9.2):
//! - Logging estructurado JSON (`log_json`) con `trace_id` automático y campos `Map`.
//! - Métricas in-process estilo Prometheus (`metric_inc`, `metric_observe`, `metrics_prometheus`).

use crate::runtime::vm::Value;
use nokyma_json::escape_json_str;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
struct MetricsRegistry {
    counters: BTreeMap<String, i64>,
    summaries: BTreeMap<String, (u64, f64, f64, f64)>, // (count, sum, min, max)
}

fn metrics() -> &'static Mutex<MetricsRegistry> {
    static REG: OnceLock<Mutex<MetricsRegistry>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(MetricsRegistry::default()))
}

static TRACE_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_trace_id() -> String {
    let seq = TRACE_SEQ.fetch_add(1, Ordering::Relaxed);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    format!("nk-{:x}-{:04x}", ts & 0xFFFF_FFFF, seq & 0xFFFF)
}

fn value_to_json_fragment(v: &Value) -> String {
    match v {
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format!("{}", f),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => escape_json_str(s),
        Value::Map(m) => {
            let entries: Vec<String> = m
                .iter()
                .map(|(k, val)| format!("{}:{}", escape_json_str(k), value_to_json_fragment(val)))
                .collect();
            format!("{{{}}}", entries.join(","))
        }
        _ => escape_json_str(&format!("{:?}", v)),
    }
}

pub fn try_call_observability(
    func_name: &str,
    eval_args: &[Value],
) -> Option<Result<Value, String>> {
    match func_name {
        "log_json" => {
            if eval_args.len() != 3 {
                return Some(Err(
                    "log_json espera 3 argumentos (level, msg, fields)".into()
                ));
            }
            let level = match &eval_args[0] {
                Value::String(s) => s.to_uppercase(),
                _ => return Some(Err("log_json: argumento 1 (level) debe ser String".into())),
            };
            let msg = match &eval_args[1] {
                Value::String(s) => s.clone(),
                _ => return Some(Err("log_json: argumento 2 (msg) debe ser String".into())),
            };
            let fields = match &eval_args[2] {
                Value::Map(m) => m,
                _ => return Some(Err("log_json: argumento 3 (fields) debe ser Map".into())),
            };
            let trace_id = fields
                .get("trace_id")
                .and_then(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    _ => None,
                })
                .unwrap_or_else(next_trace_id);
            let ts_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let fields_json = value_to_json_fragment(&Value::Map(fields.clone()));
            let line = format!(
                "{{\"ts_ms\":{},\"level\":{},\"trace_id\":{},\"msg\":{},\"fields\":{}}}",
                ts_ms,
                escape_json_str(&level),
                escape_json_str(&trace_id),
                escape_json_str(&msg),
                fields_json
            );
            Some(Ok(Value::String(line)))
        }
        "metric_inc" => {
            if eval_args.len() != 2 {
                return Some(Err("metric_inc espera 2 argumentos (name, delta)".into()));
            }
            let name = match &eval_args[0] {
                Value::String(s) => s.clone(),
                _ => return Some(Err("metric_inc: name debe ser String".into())),
            };
            let delta = match &eval_args[1] {
                Value::Int(i) => *i,
                _ => return Some(Err("metric_inc: delta debe ser Int".into())),
            };
            let mut reg = metrics().lock().unwrap();
            let entry = reg.counters.entry(name).or_insert(0);
            *entry += delta;
            Some(Ok(Value::Int(*entry)))
        }
        "metric_observe" => {
            if eval_args.len() != 2 {
                return Some(Err(
                    "metric_observe espera 2 argumentos (name, value)".into()
                ));
            }
            let name = match &eval_args[0] {
                Value::String(s) => s.clone(),
                _ => return Some(Err("metric_observe: name debe ser String".into())),
            };
            let val = match &eval_args[1] {
                Value::Float(f) => *f,
                Value::Int(i) => *i as f64,
                _ => return Some(Err("metric_observe: value debe ser Float o Int".into())),
            };
            let mut reg = metrics().lock().unwrap();
            let entry =
                reg.summaries
                    .entry(name)
                    .or_insert((0, 0.0, f64::INFINITY, f64::NEG_INFINITY));
            entry.0 += 1;
            entry.1 += val;
            if val < entry.2 {
                entry.2 = val;
            }
            if val > entry.3 {
                entry.3 = val;
            }
            Some(Ok(Value::Float(val)))
        }
        "metrics_prometheus" => {
            if !eval_args.is_empty() {
                return Some(Err("metrics_prometheus no espera argumentos".into()));
            }
            let reg = metrics().lock().unwrap();
            let mut out = String::new();
            for (name, val) in &reg.counters {
                out.push_str(&format!("# TYPE {} counter\n{} {}\n", name, name, val));
            }
            for (name, (count, sum, min_v, max_v)) in &reg.summaries {
                out.push_str(&format!(
                    "# TYPE {} summary\n{}_count {}\n{}_sum {:.6}\n{}_min {:.6}\n{}_max {:.6}\n",
                    name, name, count, name, sum, name, min_v, name, max_v
                ));
            }
            Some(Ok(Value::String(out)))
        }
        _ => None,
    }
}
