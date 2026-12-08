use std::collections::BTreeMap;
use crate::defaults::default_config;

pub fn merge_and_validate(overrides: &BTreeMap<String, String>, required_keys: &[&str]) -> String {
    let mut cfg = default_config();
    for (k, v) in overrides {
        cfg.insert(k.clone(), v.clone());
    }
    for &rk in required_keys {
        let v = cfg.get(rk).map(|s| s.trim()).unwrap_or("");
        if v.is_empty() {
            return format!("ERR:MISSING:{}", rk);
        }
    }
    let port_str = cfg.get("port").map(|s| s.trim()).unwrap_or("");
    let Ok(port) = port_str.parse::<i64>() else {
        return "ERR:INVALID_PORT".to_string();
    };
    if !(1..=65535).contains(&port) {
        return "ERR:INVALID_PORT".to_string();
    }
    format!(
        "OK:{}:{}:{}",
        cfg.get("host").cloned().unwrap_or_default(),
        port_str,
        cfg.get("stage").cloned().unwrap_or_default()
    )
}
