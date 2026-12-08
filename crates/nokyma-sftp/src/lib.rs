//! # `nokyma-sftp` — Transferencia Segura Confinada con Verificación `.sha256`

use nokyma_sec::{FsCapData, NetCapData, bytes_to_hex, constant_time_eq_bytes, sha256_bytes};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct SftpCapData {
    pub endpoint: String,
    pub storage: Arc<FsCapData>,
}

impl SftpCapData {
    pub fn connect(
        net: &NetCapData,
        endpoint: String,
        storage: Arc<FsCapData>,
    ) -> Result<Self, String> {
        if !net.allows(&endpoint) {
            return Err(format!(
                "Violación NetCap en sftp_connect: endpoint '{}' no autorizado",
                endpoint
            ));
        }
        Ok(Self { endpoint, storage })
    }

    pub fn put_verified(&self, remote_path: &str, content: &str) -> Result<bool, String> {
        if self.storage.read_only {
            return Err("Violación SftpCap: almacenamiento en modo solo lectura".into());
        }
        let target = self.storage.resolve_confined(remote_path, true)?;
        let sum_path = sha256_sidecar(&target);
        let digest = bytes_to_hex(&sha256_bytes(content.as_bytes()));
        fs::write(&target, content.as_bytes())
            .map_err(|e| format!("Error sftp_put escribiendo payload: {}", e))?;
        fs::write(&sum_path, digest.as_bytes())
            .map_err(|e| format!("Error sftp_put escribiendo checksum: {}", e))?;
        Ok(true)
    }

    pub fn get_verified(
        &self,
        remote_path: &str,
        max_bytes: Option<usize>,
    ) -> Result<String, String> {
        let target = self.storage.resolve_confined(remote_path, false)?;
        let content = fs::read_to_string(&target)
            .map_err(|e| format!("Error sftp_get leyendo '{}': {}", remote_path, e))?;
        if let Some(limit) = max_bytes
            && content.len() > limit
        {
            return Err(format!(
                "Cuota de memoria excedida en SftpDownload: solicitó {} elementos (máximo permitido: {})",
                content.len(),
                limit
            ));
        }
        let sum_path = sha256_sidecar(&target);
        let expected_hex = fs::read_to_string(&sum_path).map_err(|_| {
            format!(
                "Violación de integridad SFTP: falta firma SHA-256 para '{}'",
                remote_path
            )
        })?;
        let actual_hex = bytes_to_hex(&sha256_bytes(content.as_bytes()));
        if !constant_time_eq_bytes(expected_hex.trim().as_bytes(), actual_hex.as_bytes()) {
            return Err(format!(
                "Violación de integridad SFTP: el archivo '{}' fue alterado en tránsito/disco",
                remote_path
            ));
        }
        Ok(content)
    }

    pub fn list_files(&self, rel_dir: &str) -> Result<Vec<String>, String> {
        let target = if rel_dir == "." || rel_dir.is_empty() {
            self.storage.root.clone()
        } else {
            self.storage.resolve_confined(rel_dir, false)?
        };
        let rd = fs::read_dir(&target).map_err(|e| format!("Error sftp_list: {}", e))?;
        let mut files: Vec<String> = rd
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .filter(|name| !name.ends_with(".sha256") && !name.starts_with(".nk_tmp_"))
            .collect();
        files.sort();
        Ok(files)
    }
}

fn sha256_sidecar(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".sha256");
    PathBuf::from(os)
}
