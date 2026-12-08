//! Capacidades de objeto sin autoridad ambiental (`FsCapData`, `NetCapData`, `EnvCapData`).

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Capacidad de sistema de ficheros sin autoridad ambiental (`FsCap`).
/// Confinada de forma inmutable a `root` (canónico) y al modo `read_only`.
#[derive(Clone, Debug)]
pub struct FsCapData {
    pub root: PathBuf,
    pub read_only: bool,
}

impl FsCapData {
    pub fn new_sandbox(root_dir: &str) -> Result<Self, String> {
        if root_dir.trim().is_empty() {
            return Err("fs_sandbox: la ruta raíz no puede estar vacía".into());
        }
        fs::create_dir_all(root_dir)
            .map_err(|e| format!("fs_sandbox: no se pudo preparar '{}': {}", root_dir, e))?;
        let canonical = fs::canonicalize(root_dir)
            .map_err(|e| format!("fs_sandbox: no se pudo canonicalizar '{}': {}", root_dir, e))?;
        Ok(Self {
            root: canonical,
            read_only: false,
        })
    }

    pub fn narrow(&self, subdir: &str) -> Result<Self, String> {
        let sub_path = self.resolve_confined(subdir, !self.read_only)?;
        if !sub_path.exists() {
            if self.read_only {
                return Err(format!(
                    "Violación FsCap: subdirectorio '{}' no existe en capacidad de solo lectura",
                    subdir
                ));
            }
            fs::create_dir_all(&sub_path)
                .map_err(|e| format!("Error creando sub-sandbox '{}': {}", subdir, e))?;
        }
        match fs::canonicalize(&sub_path) {
            Ok(canon) if canon.starts_with(&self.root) => Ok(FsCapData {
                root: canon,
                read_only: self.read_only,
            }),
            _ => Err("Violación FsCap: sub-sandbox fuera de la raíz permitida".into()),
        }
    }

    /// Resuelve una ruta relativa verificando ausencia de `..`, rutas absolutas y escapes por symlink.
    pub fn resolve_confined(
        &self,
        rel_path: &str,
        create_parents: bool,
    ) -> Result<PathBuf, String> {
        if rel_path.is_empty() || rel_path.contains('\0') {
            return Err("Violación FsCap: ruta vacía o con bytes nulos".into());
        }
        let rel = Path::new(rel_path);
        if rel.is_absolute() {
            return Err(format!(
                "Violación FsCap: se rechazó la ruta absoluta '{}'",
                rel_path
            ));
        }

        let mut candidate = self.root.clone();
        for comp in rel.components() {
            match comp {
                Component::Normal(part) => candidate.push(part),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(format!(
                        "Violación FsCap: intento de escape de directorio ('..') en '{}'",
                        rel_path
                    ));
                }
            }
        }

        if let Some(parent) = candidate.parent() {
            if create_parents && !self.read_only {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Error FsCap creando directorio padre: {}", e))?;
            }
            if parent.exists() {
                let canon_parent = fs::canonicalize(parent)
                    .map_err(|e| format!("Error FsCap verificando padre: {}", e))?;
                if !canon_parent.starts_with(&self.root) {
                    return Err(format!(
                        "Violación FsCap: escape por enlace simbólico detectado en '{}'",
                        rel_path
                    ));
                }
            }
        }

        if candidate.exists() {
            let canon_target = fs::canonicalize(&candidate)
                .map_err(|e| format!("Error FsCap verificando destino: {}", e))?;
            if !canon_target.starts_with(&self.root) {
                return Err(format!(
                    "Violación FsCap: el archivo destino '{}' apunta fuera del sandbox",
                    rel_path
                ));
            }
        }

        Ok(candidate)
    }
}

/// Capacidad de red sin autoridad ambiental (`NetCap`).
#[derive(Clone, Debug)]
pub struct NetCapData {
    pub allowed_endpoints: HashSet<String>,
}

impl NetCapData {
    pub fn allows(&self, endpoint: &str) -> bool {
        let normalized = endpoint.trim().to_ascii_lowercase();
        if self.allowed_endpoints.contains(&normalized) {
            return true;
        }
        if let Some((host, _port)) = normalized.rsplit_once(':') {
            let wildcard = format!("{}:*", host);
            if self.allowed_endpoints.contains(&wildcard) {
                return true;
            }
        }
        false
    }

    pub fn narrow(&self, subset: &[String]) -> Result<Self, String> {
        let mut narrowed = HashSet::with_capacity(subset.len());
        for ep in subset {
            let norm = ep.trim().to_ascii_lowercase();
            if !self.allows(&norm) {
                return Err(format!(
                    "Violación NetCap: intento de escalada de privilegios hacia endpoint no autorizado '{}'",
                    ep
                ));
            }
            narrowed.insert(norm);
        }
        Ok(Self {
            allowed_endpoints: narrowed,
        })
    }
}

/// Capacidad de entorno sin autoridad ambiental (`EnvCap`).
#[derive(Clone, Debug)]
pub struct EnvCapData {
    pub allowed_keys: HashSet<String>,
}

impl EnvCapData {
    pub fn get_or(&self, key: &str, fallback: &str) -> Result<String, String> {
        if !self.allowed_keys.contains(key) {
            return Err(format!(
                "Violación EnvCap: lectura de variable de entorno '{}' no autorizada",
                key
            ));
        }
        Ok(std::env::var(key)
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fallback.to_string()))
    }
}
