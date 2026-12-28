//! Enterprise Observability Primitives (Prometheus v2.49+/v3.x & Structured JSON Logging):
//! - Structured JSON logging (`log_json`) with automatic `trace_id` and `Map` fields.
//! - Prometheus metrics (`metric_inc`, `metric_inc_labeled`, `metric_gauge_set`,
//!   `metric_gauge_set_labeled`, `metric_histogram_observe`, `metric_observe`,
//!   `metrics_prometheus`) with strict `# TYPE <family>` grouping, label escaping,
//!   gauges, and cumulative latency histogram buckets (`_bucket{le="..."}`).

use crate::runtime::vm::Value;
use nokyma_json::escape_json_str;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_HISTOGRAM_BUCKETS: &[f64] = &[
    1.0, 2.5, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2500.0, 5000.0,
];

type LabelSet = BTreeMap<String, String>;

struct HistogramSeries {
    bucket_counts: Vec<u64>, // non-cumulative per-bucket counts; rendered cumulatively
    count: u64,
    sum: f64,
}

impl Default for HistogramSeries {
    fn default() -> Self {
        Self::new()
    }
}

impl HistogramSeries {
    fn new() -> Self {
        Self {
            bucket_counts: vec![0; DEFAULT_HISTOGRAM_BUCKETS.len()],
            count: 0,
            sum: 0.0,
        }
    }

    fn observe(&mut self, val: f64) {
        self.count += 1;
        self.sum += val;
        for (idx, &bound) in DEFAULT_HISTOGRAM_BUCKETS.iter().enumerate() {
            if val <= bound {
                self.bucket_counts[idx] += 1;
                break;
            }
        }
    }
}

#[derive(Default)]
struct MetricsRegistry {
    counters: BTreeMap<String, BTreeMap<LabelSet, i64>>,
    gauges: BTreeMap<String, BTreeMap<LabelSet, f64>>,
    histograms: BTreeMap<String, BTreeMap<LabelSet, HistogramSeries>>,
    #[allow(clippy::type_complexity)]
    summaries: BTreeMap<String, BTreeMap<LabelSet, (u64, f64, f64, f64)>>, // (count, sum, min, max)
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

fn is_valid_prom_ident(s: &str, allow_colon: bool) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let ok_first = first.is_ascii_alphabetic() || first == '_' || (allow_colon && first == ':');
    if !ok_first {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || (allow_colon && c == ':'))
}

/// Normalizes either a bare metric name (`"http_requests_total"`) or an inline labeled string
/// (`"http_requests_total{method=\"GET\",status=\"200\"}"`) into `(family_name, LabelSet)`.
fn split_metric_and_inline_labels(raw: &str) -> Result<(String, LabelSet), String> {
    let trimmed = raw.trim();
    if let Some(open_idx) = trimmed.find('{') {
        if !trimmed.ends_with('}') {
            return Err(format!("Invalid Prometheus metric series name: '{}'", raw));
        }
        let family = trimmed[..open_idx].trim();
        if !is_valid_prom_ident(family, true) {
            return Err(format!(
                "Invalid Prometheus metric family name: '{}'",
                family
            ));
        }
        let inner = trimmed[open_idx + 1..trimmed.len() - 1].trim();
        let mut labels = LabelSet::new();
        if !inner.is_empty() {
            for pair in inner.split(',') {
                let p = pair.trim();
                if p.is_empty() {
                    continue;
                }
                let Some((k, v)) = p.split_once('=') else {
                    return Err(format!("Invalid inline Prometheus label '{}'", p));
                };
                let key = k.trim();
                if !is_valid_prom_ident(key, false) {
                    return Err(format!("Invalid Prometheus label key: '{}'", key));
                }
                let val = v.trim().trim_matches('"').replace("\\\"", "\"");
                labels.insert(key.to_string(), val);
            }
        }
        Ok((family.to_string(), labels))
    } else {
        if !is_valid_prom_ident(trimmed, true) {
            return Err(format!("Invalid Prometheus metric name: '{}'", trimmed));
        }
        Ok((trimmed.to_string(), LabelSet::new()))
    }
}

fn extract_label_map(val: &Value, fn_name: &str) -> Result<LabelSet, String> {
    let Value::Map(m) = val else {
        return Err(format!("{}: labels must be Map[String, String]", fn_name));
    };
    let mut out = LabelSet::new();
    for (k, v) in m.iter() {
        if !is_valid_prom_ident(k, false) {
            return Err(format!(
                "{}: invalid Prometheus label name '{}'",
                fn_name, k
            ));
        }
        if k == "le" || k == "quantile" {
            return Err(format!(
                "{}: label '{}' is reserved by Prometheus exposition format",
                fn_name, k
            ));
        }
        let s = match v {
            Value::String(s) => s.as_ref().clone(),
            Value::Int(i) => i.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Float(f) => f.to_string(),
            other => format!("{:?}", other),
        };
        out.insert(k.clone(), s);
    }
    Ok(out)
}

fn escape_prom_label_value(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for ch in v.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out
}

fn format_labels(labels: &LabelSet, extra: Option<(&str, &str)>) -> String {
    if labels.is_empty() && extra.is_none() {
        return String::new();
    }
    let mut parts: Vec<String> = labels
        .iter()
        .map(|(k, v)| format!("{}=\"{}\"", k, escape_prom_label_value(v)))
        .collect();
    if let Some((ek, ev)) = extra {
        parts.push(format!("{}=\"{}\"", ek, escape_prom_label_value(ev)));
    }
    format!("{{{}}}", parts.join(","))
}

fn format_prom_float(v: f64) -> String {
    if v.is_nan() {
        "NaN".into()
    } else if v == f64::INFINITY {
        "+Inf".into()
    } else if v == f64::NEG_INFINITY {
        "-Inf".into()
    } else if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{:.6}", v)
    }
}

fn format_bucket_bound(b: f64) -> String {
    if b.fract() == 0.0 {
        format!("{}", b as i64)
    } else {
        format!("{}", b)
    }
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
                    Value::String(s) => Some(s.as_ref().clone()),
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
            Some(Ok(Value::from_string(line)))
        }
        "metric_inc" => {
            if eval_args.len() != 2 {
                return Some(Err("metric_inc espera 2 argumentos (name, delta)".into()));
            }
            let raw_name = match &eval_args[0] {
                Value::String(s) => s,
                _ => return Some(Err("metric_inc: name debe ser String".into())),
            };
            let delta = match &eval_args[1] {
                Value::Int(i) => *i,
                _ => return Some(Err("metric_inc: delta debe ser Int".into())),
            };
            let (family, labels) = match split_metric_and_inline_labels(raw_name) {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let mut reg = metrics().lock().unwrap();
            let entry = reg
                .counters
                .entry(family)
                .or_default()
                .entry(labels)
                .or_insert(0);
            *entry += delta;
            Some(Ok(Value::Int(*entry)))
        }
        "metric_inc_labeled" => {
            if eval_args.len() != 3 {
                return Some(Err(
                    "metric_inc_labeled expects 3 arguments (name, labels, delta)".into(),
                ));
            }
            let raw_name = match &eval_args[0] {
                Value::String(s) => s.trim(),
                _ => return Some(Err("metric_inc_labeled: name must be String".into())),
            };
            if !is_valid_prom_ident(raw_name, true) {
                return Some(Err(format!(
                    "metric_inc_labeled: invalid Prometheus metric name '{}'",
                    raw_name
                )));
            }
            let labels = match extract_label_map(&eval_args[1], "metric_inc_labeled") {
                Ok(l) => l,
                Err(e) => return Some(Err(e)),
            };
            let delta = match &eval_args[2] {
                Value::Int(i) => *i,
                _ => return Some(Err("metric_inc_labeled: delta must be Int".into())),
            };
            let mut reg = metrics().lock().unwrap();
            let entry = reg
                .counters
                .entry(raw_name.to_string())
                .or_default()
                .entry(labels)
                .or_insert(0);
            *entry += delta;
            Some(Ok(Value::Int(*entry)))
        }
        "metric_gauge_set" => {
            if eval_args.len() != 2 {
                return Some(Err(
                    "metric_gauge_set expects 2 arguments (name, value)".into()
                ));
            }
            let raw_name = match &eval_args[0] {
                Value::String(s) => s,
                _ => return Some(Err("metric_gauge_set: name must be String".into())),
            };
            let val = match &eval_args[1] {
                Value::Float(f) => *f,
                Value::Int(i) => *i as f64,
                _ => return Some(Err("metric_gauge_set: value must be Float or Int".into())),
            };
            let (family, labels) = match split_metric_and_inline_labels(raw_name) {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let mut reg = metrics().lock().unwrap();
            reg.gauges.entry(family).or_default().insert(labels, val);
            Some(Ok(Value::Float(val)))
        }
        "metric_gauge_set_labeled" => {
            if eval_args.len() != 3 {
                return Some(Err(
                    "metric_gauge_set_labeled expects 3 arguments (name, labels, value)".into(),
                ));
            }
            let raw_name = match &eval_args[0] {
                Value::String(s) => s.trim(),
                _ => return Some(Err("metric_gauge_set_labeled: name must be String".into())),
            };
            if !is_valid_prom_ident(raw_name, true) {
                return Some(Err(format!(
                    "metric_gauge_set_labeled: invalid Prometheus metric name '{}'",
                    raw_name
                )));
            }
            let labels = match extract_label_map(&eval_args[1], "metric_gauge_set_labeled") {
                Ok(l) => l,
                Err(e) => return Some(Err(e)),
            };
            let val = match &eval_args[2] {
                Value::Float(f) => *f,
                Value::Int(i) => *i as f64,
                _ => {
                    return Some(Err(
                        "metric_gauge_set_labeled: value must be Float or Int".into()
                    ));
                }
            };
            let mut reg = metrics().lock().unwrap();
            reg.gauges
                .entry(raw_name.to_string())
                .or_default()
                .insert(labels, val);
            Some(Ok(Value::Float(val)))
        }
        "metric_histogram_observe" => {
            if eval_args.len() != 3 {
                return Some(Err(
                    "metric_histogram_observe expects 3 arguments (name, labels, value)".into(),
                ));
            }
            let raw_name = match &eval_args[0] {
                Value::String(s) => s.trim(),
                _ => return Some(Err("metric_histogram_observe: name must be String".into())),
            };
            if !is_valid_prom_ident(raw_name, true) {
                return Some(Err(format!(
                    "metric_histogram_observe: invalid Prometheus metric name '{}'",
                    raw_name
                )));
            }
            let labels = match extract_label_map(&eval_args[1], "metric_histogram_observe") {
                Ok(l) => l,
                Err(e) => return Some(Err(e)),
            };
            let val = match &eval_args[2] {
                Value::Float(f) => *f,
                Value::Int(i) => *i as f64,
                _ => {
                    return Some(Err(
                        "metric_histogram_observe: value must be Float or Int".into()
                    ));
                }
            };
            let mut reg = metrics().lock().unwrap();
            reg.histograms
                .entry(raw_name.to_string())
                .or_default()
                .entry(labels)
                .or_default()
                .observe(val);
            Some(Ok(Value::Float(val)))
        }
        "metric_observe" => {
            if eval_args.len() != 2 {
                return Some(Err(
                    "metric_observe espera 2 argumentos (name, value)".into()
                ));
            }
            let raw_name = match &eval_args[0] {
                Value::String(s) => s,
                _ => return Some(Err("metric_observe: name debe ser String".into())),
            };
            let val = match &eval_args[1] {
                Value::Float(f) => *f,
                Value::Int(i) => *i as f64,
                _ => return Some(Err("metric_observe: value debe ser Float o Int".into())),
            };
            let (family, labels) = match split_metric_and_inline_labels(raw_name) {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let mut reg = metrics().lock().unwrap();
            let entry = reg
                .summaries
                .entry(family)
                .or_default()
                .entry(labels)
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
            for (family, series) in &reg.counters {
                out.push_str(&format!("# TYPE {} counter\n", family));
                for (labels, val) in series {
                    out.push_str(&format!(
                        "{}{} {}\n",
                        family,
                        format_labels(labels, None),
                        val
                    ));
                }
            }
            for (family, series) in &reg.gauges {
                out.push_str(&format!("# TYPE {} gauge\n", family));
                for (labels, val) in series {
                    out.push_str(&format!(
                        "{}{} {}\n",
                        family,
                        format_labels(labels, None),
                        format_prom_float(*val)
                    ));
                }
            }
            for (family, series) in &reg.histograms {
                out.push_str(&format!("# TYPE {} histogram\n", family));
                for (labels, hist) in series {
                    let mut cumulative = 0u64;
                    for (idx, &bound) in DEFAULT_HISTOGRAM_BUCKETS.iter().enumerate() {
                        cumulative += hist.bucket_counts[idx];
                        let bound_s = format_bucket_bound(bound);
                        out.push_str(&format!(
                            "{}_bucket{} {}\n",
                            family,
                            format_labels(labels, Some(("le", &bound_s))),
                            cumulative
                        ));
                    }
                    out.push_str(&format!(
                        "{}_bucket{} {}\n",
                        family,
                        format_labels(labels, Some(("le", "+Inf"))),
                        hist.count
                    ));
                    out.push_str(&format!(
                        "{}_sum{} {:.6}\n",
                        family,
                        format_labels(labels, None),
                        hist.sum
                    ));
                    out.push_str(&format!(
                        "{}_count{} {}\n",
                        family,
                        format_labels(labels, None),
                        hist.count
                    ));
                }
            }
            for (family, series) in &reg.summaries {
                out.push_str(&format!("# TYPE {} summary\n", family));
                for (labels, (count, sum, _min_v, _max_v)) in series {
                    let lbl = format_labels(labels, None);
                    out.push_str(&format!(
                        "{}_count{} {}\n{}_sum{} {:.6}\n",
                        family, lbl, count, family, lbl, sum
                    ));
                }
            }
            Some(Ok(Value::from_string(out)))
        }
        _ => None,
    }
}
