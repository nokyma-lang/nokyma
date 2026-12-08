//! Políticas declarativas Zero-Trust (`nokyma.policy.json`) evaluadas automáticamente por el
//! cargador de módulos (`frontend::loader`) antes de compilar dependencias externas.

use super::manifest::verify_package_entry;
use nokyma_json::{JsonVal, parse_json_str};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const POLICY_FILENAME: &str = "nokyma.policy.json";

#[derive(Debug, Clone)]
pub struct DependencyRule {
    pub pubkey: Option<String>,
    pub allow_caps: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ProjectPolicy {
    pub root_dir: PathBuf,
    pub default_allow_caps: Option<Vec<String>>,
    pub dependencies: BTreeMap<PathBuf, DependencyRule>,
}

impl ProjectPolicy {
    /// Busca `nokyma.policy.json` en el directorio del archivo raíz de compilación.
    pub fn load_for_entry(entry_file: &Path) -> Result<Option<Self>, String> {
        let canon_entry = fs::canonicalize(entry_file)
            .map_err(|e| format!("No se pudo resolver '{}': {}", entry_file.display(), e))?;
        let root_dir = canon_entry
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let policy_path = root_dir.join(POLICY_FILENAME);
        if !policy_path.exists() {
            return Ok(None);
        }

        let raw = fs::read_to_string(&policy_path)
            .map_err(|e| format!("Error leyendo '{}': {}", policy_path.display(), e))?;
        let JsonVal::Obj(map) = parse_json_str(&raw)? else {
            return Err("nokyma.policy.json debe tener un objeto JSON raíz".into());
        };

        let default_allow_caps = match map.get("default_allow_caps") {
            Some(JsonVal::Arr(arr)) => Some(parse_str_vec(arr, "default_allow_caps")?),
            None => None,
            _ => return Err("nokyma.policy.json: 'default_allow_caps' debe ser un Array".into()),
        };

        let mut dependencies = BTreeMap::new();
        if let Some(deps_val) = map.get("dependencies") {
            let JsonVal::Obj(deps_map) = deps_val else {
                return Err("nokyma.policy.json: 'dependencies' debe ser un objeto JSON".into());
            };
            for (rel_dir, rule_val) in deps_map {
                let JsonVal::Obj(rule_obj) = rule_val else {
                    return Err(format!(
                        "nokyma.policy.json: la regla para '{}' debe ser un objeto",
                        rel_dir
                    ));
                };
                let pubkey = match rule_obj.get("pubkey") {
                    Some(JsonVal::Str(pk)) if !pk.is_empty() => Some(pk.clone()),
                    None => None,
                    _ => {
                        return Err(format!(
                            "nokyma.policy.json: 'pubkey' inválido en '{}'",
                            rel_dir
                        ));
                    }
                };
                let allow_caps = match rule_obj.get("allow_caps") {
                    Some(JsonVal::Arr(arr)) => parse_str_vec(arr, "allow_caps")?,
                    _ => {
                        return Err(format!(
                            "nokyma.policy.json: falta 'allow_caps' explícito en '{}'",
                            rel_dir
                        ));
                    }
                };
                let target_dir = root_dir.join(rel_dir);
                let key_dir = fs::canonicalize(&target_dir).unwrap_or(target_dir);
                dependencies.insert(key_dir, DependencyRule { pubkey, allow_caps });
            }
        }

        Ok(Some(Self {
            root_dir,
            default_allow_caps,
            dependencies,
        }))
    }

    /// Verifica un archivo importado si pertenece a un directorio externo distinto a `root_dir`.
    pub fn audit_imported_file(&self, imported_canonical: &Path) -> Result<(), String> {
        let imp_dir = imported_canonical
            .parent()
            .unwrap_or_else(|| Path::new("."));
        if imp_dir == self.root_dir {
            return Ok(());
        }

        if let Some(rule) = self.dependencies.get(imp_dir) {
            verify_package_entry(
                imported_canonical,
                rule.pubkey.as_deref(),
                None,
                Some(&rule.allow_caps),
            )?;
            return Ok(());
        }

        if let Some(ref def_caps) = self.default_allow_caps {
            verify_package_entry(imported_canonical, None, None, Some(def_caps))?;
            return Ok(());
        }

        Err(format!(
            "Violación nokyma.policy.json: dependencia externa '{}' no declarada en 'dependencies'",
            imported_canonical.display()
        ))
    }
}

fn parse_str_vec(items: &[JsonVal], field: &str) -> Result<Vec<String>, String> {
    items
        .iter()
        .map(|v| match v {
            JsonVal::Str(s) => Ok(s.clone()),
            _ => Err(format!(
                "nokyma.policy.json: '{}' solo admite Strings",
                field
            )),
        })
        .collect()
}
