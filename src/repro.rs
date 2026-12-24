//! Deterministic minimal reproduction bundle generation for failing `nokymac` checks/tests.

use nokyma_json::escape_json_str;
use nokyma_sec::crypto::sha256_bytes;
use std::fs;
use std::path::{Path, PathBuf};

/// Writes a deterministic reproduction bundle (`repro.nk`, `diagnostic.json`, `metadata.json`, `repro.sh`).
pub fn write_repro_bundle(
    repro_dir: &Path,
    command: &str,
    file_label: &str,
    source: &str,
    diagnostic_json: &str,
    filter: Option<&str>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(repro_dir).map_err(|e| {
        format!(
            "Could not create repro directory '{}': {}",
            repro_dir.display(),
            e
        )
    })?;

    let repro_nk = repro_dir.join("repro.nk");
    let diag_file = repro_dir.join("diagnostic.json");
    let meta_file = repro_dir.join("metadata.json");
    let script_file = repro_dir.join("repro.sh");

    fs::write(&repro_nk, source)
        .map_err(|e| format!("Could not write '{}': {}", repro_nk.display(), e))?;
    fs::write(&diag_file, format!("{}\n", diagnostic_json.trim()))
        .map_err(|e| format!("Could not write '{}': {}", diag_file.display(), e))?;

    let digest = sha256_bytes(source.as_bytes());
    let mut sha_hex = String::with_capacity(64);
    for b in digest {
        sha_hex.push_str(&format!("{:02x}", b));
    }

    let filter_json = match filter {
        Some(f) => escape_json_str(f),
        None => "null".to_string(),
    };
    let metadata = format!(
        "{{\"command\":{},\"file\":{},\"filter\":{},\"nokymac_version\":{},\"source_sha256\":{}}}\n",
        escape_json_str(command),
        escape_json_str(file_label),
        filter_json,
        escape_json_str(env!("CARGO_PKG_VERSION")),
        escape_json_str(&sha_hex),
    );
    fs::write(&meta_file, metadata)
        .map_err(|e| format!("Could not write '{}': {}", meta_file.display(), e))?;

    let shell_cmd = match (command, filter) {
        ("test", Some(f)) => format!(
            "#!/usr/bin/env sh\nset -eu\nnokymac test --filter '{}' --json \"$(dirname \"$0\")/repro.nk\"\n",
            f.replace('\'', "'\\''")
        ),
        ("test", None) => {
            "#!/usr/bin/env sh\nset -eu\nnokymac test --json \"$(dirname \"$0\")/repro.nk\"\n"
                .to_string()
        }
        _ => "#!/usr/bin/env sh\nset -eu\nnokymac check --json \"$(dirname \"$0\")/repro.nk\"\n"
            .to_string(),
    };
    fs::write(&script_file, shell_cmd)
        .map_err(|e| format!("Could not write '{}': {}", script_file.display(), e))?;

    Ok(repro_dir.to_path_buf())
}
