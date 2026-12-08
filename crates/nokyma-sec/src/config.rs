//! Configuración empresarial Multi-Stage CI/CD (`ConfigCapData`).

use crate::caps::{EnvCapData, FsCapData};
use nokyma_json::{JsonVal, parse_json_str};
use std::collections::BTreeMap;
use std::fs;

#[derive(Clone, Debug)]
pub struct ConfigCapData {
    pub stage: String,
    pub root: BTreeMap<String, JsonVal>,
}

fn validate_stage_ident(stage: &str) -> Result<(), String> {
    if stage.is_empty()
        || !stage
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "Violación ConfigCap: nombre de stage inválido '{}' (solo [a-zA-Z0-9_-])",
            stage
        ));
    }
    Ok(())
}

fn merge_json_strict(
    base: &mut BTreeMap<String, JsonVal>,
    overlay: BTreeMap<String, JsonVal>,
    prefix: &str,
    stage: &str,
) -> Result<(), String> {
    for (k, over_val) in overlay {
        let full_key = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{}.{}", prefix, k)
        };
        match base.get_mut(&k) {
            Some(JsonVal::Obj(base_sub)) => match over_val {
                JsonVal::Obj(over_sub) => {
                    merge_json_strict(base_sub, over_sub, &full_key, stage)?;
                }
                other => {
                    return Err(format!(
                        "Error ConfigCap [stage={}]: conflicto de esquema en '{}' (base es Object, stage define {})",
                        stage,
                        full_key,
                        other.kind_name()
                    ));
                }
            },
            Some(existing) => {
                if existing.kind_name() != over_val.kind_name() {
                    return Err(format!(
                        "Error ConfigCap [stage={}]: conflicto de tipo en '{}' (base es {}, stage define {})",
                        stage,
                        full_key,
                        existing.kind_name(),
                        over_val.kind_name()
                    ));
                }
                *existing = over_val;
            }
            None => {
                base.insert(k, over_val);
            }
        }
    }
    Ok(())
}

fn apply_env_override_recursive(
    node: &mut BTreeMap<String, JsonVal>,
    segments: &[&str],
    raw_val: &str,
    env_key: &str,
) -> Result<bool, String> {
    if segments.is_empty() {
        return Ok(false);
    }
    let head = segments[0];
    let matched_key = node.keys().find(|k| k.eq_ignore_ascii_case(head)).cloned();

    let Some(real_key) = matched_key else {
        return Ok(false);
    };

    if segments.len() == 1 {
        let target = node.get_mut(&real_key).unwrap();
        let coerced = match target {
            JsonVal::Str(_) => JsonVal::Str(raw_val.to_string()),
            JsonVal::Bool(_) => match raw_val.trim().to_ascii_lowercase().as_str() {
                "true" | "1" => JsonVal::Bool(true),
                "false" | "0" => JsonVal::Bool(false),
                _ => {
                    return Err(format!(
                        "Error ConfigCap: override '{}' tiene valor '{}' pero se esperaba Bool (true/false)",
                        env_key, raw_val
                    ));
                }
            },
            JsonVal::Num(_) => {
                let n = raw_val.trim().parse::<f64>().map_err(|_| {
                    format!(
                        "Error ConfigCap: override '{}' tiene valor '{}' pero se esperaba Number",
                        env_key, raw_val
                    )
                })?;
                JsonVal::Num(n)
            }
            other => {
                return Err(format!(
                    "Error ConfigCap: no se puede sobreescribir '{}' de tipo {} vía variable '{}'",
                    real_key,
                    other.kind_name(),
                    env_key
                ));
            }
        };
        *target = coerced;
        return Ok(true);
    }

    if let Some(JsonVal::Obj(sub)) = node.get_mut(&real_key) {
        return apply_env_override_recursive(sub, &segments[1..], raw_val, env_key);
    }
    Ok(false)
}

pub fn load_and_validate_stage_config(
    fs_cap: &FsCapData,
    env_cap: Option<&EnvCapData>,
    stage: &str,
    require_stage_file: bool,
) -> Result<ConfigCapData, String> {
    validate_stage_ident(stage)?;

    let default_path = fs_cap.resolve_confined("default.json", false)?;
    if !default_path.exists() {
        return Err(format!(
            "Error ConfigCap: no existe fichero base obligatorio 'default.json' en '{}'",
            fs_cap.root.display()
        ));
    }
    let default_raw = fs::read_to_string(&default_path)
        .map_err(|e| format!("Error ConfigCap leyendo 'default.json': {}", e))?;
    let mut merged = match parse_json_str(&default_raw)? {
        JsonVal::Obj(map) => map,
        _ => return Err("Error ConfigCap: 'default.json' debe tener un objeto JSON raíz".into()),
    };

    if stage != "default" {
        let stage_rel = format!("{}.json", stage);
        let stage_path = fs_cap.resolve_confined(&stage_rel, false)?;
        if stage_path.exists() {
            let stage_raw = fs::read_to_string(&stage_path)
                .map_err(|e| format!("Error ConfigCap leyendo '{}': {}", stage_rel, e))?;
            let overlay = match parse_json_str(&stage_raw)? {
                JsonVal::Obj(map) => map,
                _ => {
                    return Err(format!(
                        "Error ConfigCap: '{}' debe tener un objeto JSON raíz",
                        stage_rel
                    ));
                }
            };
            merge_json_strict(&mut merged, overlay, "", stage)?;
        } else if require_stage_file {
            return Err(format!(
                "Error ConfigCap: no se encontró el fichero del stage '{}' ('{}')",
                stage, stage_rel
            ));
        }
    }

    if let Some(ecap) = env_cap {
        let mut sorted_keys: Vec<&String> = ecap.allowed_keys.iter().collect();
        sorted_keys.sort();
        for env_key in sorted_keys {
            if let Some(rest) = env_key.strip_prefix("NOKYMA_CFG__")
                && let Ok(val) = std::env::var(env_key)
                && !val.is_empty()
            {
                let segments: Vec<&str> = rest.split("__").filter(|s| !s.is_empty()).collect();
                let _ = apply_env_override_recursive(&mut merged, &segments, &val, env_key)?;
            }
        }
    }

    Ok(ConfigCapData {
        stage: stage.to_string(),
        root: merged,
    })
}

pub fn lookup_dotted<'a>(root: &'a BTreeMap<String, JsonVal>, dotted: &str) -> Option<&'a JsonVal> {
    let mut parts = dotted.split('.');
    let first = parts.next()?;
    let mut current = root.get(first)?;
    for seg in parts {
        match current {
            JsonVal::Obj(map) => current = map.get(seg)?,
            _ => return None,
        }
    }
    Some(current)
}
