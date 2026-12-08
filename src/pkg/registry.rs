//! Project manifest (`nokyma.toml`), deterministic lockfile (`nokyma.lock`), and
//! distributed Ed25519 package registry (`init`, `publish`, `fetch`) with zero external dependencies.

use crate::pkg::manifest::{
    MANIFEST_FILENAME, PackageManifest, sign_package_ed25519, verify_package_entry,
};
use nokyma_json::escape_json_str;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};

pub const PROJECT_MANIFEST_FILENAME: &str = "nokyma.toml";
pub const LOCKFILE_FILENAME: &str = "nokyma.lock";

#[derive(Debug, Clone)]
pub struct DependencySpec {
    pub name: String,
    pub version: String,
    pub pubkey: Option<String>,
    pub allow_caps: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ProjectManifest {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub dependencies: Vec<DependencySpec>,
}

#[derive(Debug, Clone)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    pub pubkey: String,
    pub ast_sha256: String,
    pub local_path: String,
}

/// Scaffolds a new Nokyma project (`nokyma.toml` + `nokyma.policy.json`).
pub fn init_project(dir: &Path, name: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir)
        .map_err(|e| format!("Could not create directory '{}': {}", dir.display(), e))?;
    let toml_path = dir.join(PROJECT_MANIFEST_FILENAME);
    let toml_content = format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nentry = \"main.nk\"\n\n[dependencies]\n# example = {{ version = \"1.0.0\", pubkey = \"<hex>\", allow_caps = [\"PURE_COMPUTATION\"] }}\n",
        name
    );
    fs::write(&toml_path, toml_content)
        .map_err(|e| format!("Could not write '{}': {}", toml_path.display(), e))?;

    let policy_path = dir.join(crate::pkg::POLICY_FILENAME);
    if !policy_path.exists() {
        let policy = "{\n  \"dependencies\": []\n}\n";
        fs::write(&policy_path, policy)
            .map_err(|e| format!("Could not write '{}': {}", policy_path.display(), e))?;
    }
    Ok(toml_path)
}

/// Parses a `nokyma.toml` manifest using a strict zero-dependency TOML subset parser.
pub fn parse_project_manifest(content: &str) -> Result<ProjectManifest, String> {
    let mut section = String::new();
    let mut name = String::from("unnamed");
    let mut version = String::from("0.1.0");
    let mut entry = String::from("main.nk");
    let mut dependencies = Vec::new();

    for (line_no, raw_line) in content.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("nokyma.toml:{}: expected key = value", line_no + 1))?;
        let key = k.trim();
        let val = v.trim();
        match section.as_str() {
            "package" => {
                let s = unquote(val)?;
                match key {
                    "name" => name = s,
                    "version" => version = s,
                    "entry" => entry = s,
                    _ => {}
                }
            }
            "dependencies" => {
                let dep = parse_inline_dep(key, val, line_no + 1)?;
                dependencies.push(dep);
            }
            _ => {}
        }
    }

    Ok(ProjectManifest {
        name,
        version,
        entry,
        dependencies,
    })
}

fn unquote(s: &str) -> Result<String, String> {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        Ok(t[1..t.len() - 1].to_string())
    } else {
        Err(format!("Expected quoted string, got '{}'", t))
    }
}

fn parse_inline_dep(name: &str, val: &str, line_no: usize) -> Result<DependencySpec, String> {
    if val.starts_with('"') {
        return Ok(DependencySpec {
            name: name.to_string(),
            version: unquote(val)?,
            pubkey: None,
            allow_caps: vec!["PURE_COMPUTATION".to_string()],
        });
    }
    if !(val.starts_with('{') && val.ends_with('}')) {
        return Err(format!(
            "nokyma.toml:{}: dependency '{}' must be a version string or inline table {{ ... }}",
            line_no, name
        ));
    }
    let inner = &val[1..val.len() - 1];
    let fields = split_top_level_commas(inner);
    let mut version = None;
    let mut pubkey = None;
    let mut allow_caps = Vec::new();

    for field in fields {
        let trimmed = field.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (fk, fv) = trimmed.split_once('=').ok_or_else(|| {
            format!(
                "nokyma.toml:{}: invalid inline field '{}'",
                line_no, trimmed
            )
        })?;
        match fk.trim() {
            "version" => version = Some(unquote(fv.trim())?),
            "pubkey" => pubkey = Some(unquote(fv.trim())?),
            "allow_caps" => {
                let arr = fv.trim();
                if !(arr.starts_with('[') && arr.ends_with(']')) {
                    return Err(format!(
                        "nokyma.toml:{}: allow_caps must be a string array",
                        line_no
                    ));
                }
                for item in arr[1..arr.len() - 1].split(',') {
                    let it = item.trim();
                    if !it.is_empty() {
                        allow_caps.push(unquote(it)?);
                    }
                }
            }
            _ => {}
        }
    }

    Ok(DependencySpec {
        name: name.to_string(),
        version: version.ok_or_else(|| {
            format!(
                "nokyma.toml:{}: dependency '{}' missing 'version'",
                line_no, name
            )
        })?,
        pubkey,
        allow_caps,
    })
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '"' => in_str = !in_str,
            '[' if !in_str => depth += 1,
            ']' if !in_str => depth = depth.saturating_sub(1),
            ',' if !in_str && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        parts.push(&s[start..]);
    }
    parts
}

/// Signs and publishes a `.nk` package into a local registry directory (ready to be served over HTTP or Git).
pub fn publish_package(
    entry_nk: &Path,
    name: &str,
    version: &str,
    priv_hex: &str,
    registry_dir: &Path,
) -> Result<PackageManifest, String> {
    let pkg_dir = registry_dir.join("packages").join(name).join(version);
    fs::create_dir_all(&pkg_dir).map_err(|e| {
        format!(
            "Could not create registry dir '{}': {}",
            pkg_dir.display(),
            e
        )
    })?;

    let target_lib = pkg_dir.join("lib.nk");
    fs::copy(entry_nk, &target_lib)
        .map_err(|e| format!("Could not copy '{}' to registry: {}", entry_nk.display(), e))?;

    let manifest = sign_package_ed25519(&target_lib, name, version, priv_hex)?;
    let manifest_path = pkg_dir.join(MANIFEST_FILENAME);
    fs::write(&manifest_path, manifest.to_json_pretty()).map_err(|e| {
        format!(
            "Could not write manifest '{}': {}",
            manifest_path.display(),
            e
        )
    })?;

    update_registry_index(registry_dir, &manifest)?;
    Ok(manifest)
}

fn update_registry_index(registry_dir: &Path, manifest: &PackageManifest) -> Result<(), String> {
    let index_path = registry_dir.join("index.json");
    let mut entries: BTreeMap<String, String> = BTreeMap::new();

    if index_path.exists()
        && let Ok(raw) = fs::read_to_string(&index_path)
        && let Ok(nokyma_json::JsonVal::Obj(obj)) = nokyma_json::parse_json_str(&raw)
    {
        for (k, v) in obj {
            entries.insert(k, v.to_canonical_string());
        }
    }

    let key = format!("{}@{}", manifest.name, manifest.version);
    let val = format!(
        r#"{{"name":{},"version":{},"pubkey":{},"ast_sha256":{},"signature":{},"path":{}}}"#,
        escape_json_str(&manifest.name),
        escape_json_str(&manifest.version),
        escape_json_str(&manifest.pubkey),
        escape_json_str(&manifest.ast_sha256),
        escape_json_str(&manifest.signature),
        escape_json_str(&format!(
            "packages/{}/{}/lib.nk",
            manifest.name, manifest.version
        ))
    );
    entries.insert(key, val);

    let mut out = String::from("{\n");
    for (i, (k, v)) in entries.iter().enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        out.push_str("  ");
        out.push_str(&escape_json_str(k));
        out.push_str(": ");
        out.push_str(v);
    }
    out.push_str("\n}\n");

    fs::write(&index_path, out).map_err(|e| {
        format!(
            "Could not write registry index '{}': {}",
            index_path.display(),
            e
        )
    })
}

/// Fetches, verifies (Ed25519 + canonical AST SHA-256 + capability ceiling), and locks all
/// dependencies declared in `<project_dir>/nokyma.toml` from a local directory or `http://` registry.
pub fn fetch_dependencies(
    project_dir: &Path,
    registry: &str,
) -> Result<Vec<LockedPackage>, String> {
    let manifest_path = project_dir.join(PROJECT_MANIFEST_FILENAME);
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Could not read '{}': {}", manifest_path.display(), e))?;
    let proj = parse_project_manifest(&raw)?;

    let mut locked = Vec::new();
    for dep in &proj.dependencies {
        let lib_rel = format!("packages/{}/{}/lib.nk", dep.name, dep.version);
        let pkg_rel = format!(
            "packages/{}/{}/{}",
            dep.name, dep.version, MANIFEST_FILENAME
        );

        let lib_bytes = fetch_bytes(registry, &lib_rel)?;
        let pkg_bytes = fetch_bytes(registry, &pkg_rel)?;

        let vendor_dir = project_dir.join("vendor").join(&dep.name);
        fs::create_dir_all(&vendor_dir).map_err(|e| {
            format!(
                "Could not create vendor directory '{}': {}",
                vendor_dir.display(),
                e
            )
        })?;
        let local_lib = vendor_dir.join("lib.nk");
        let local_pkg = vendor_dir.join(MANIFEST_FILENAME);
        fs::write(&local_lib, &lib_bytes)
            .map_err(|e| format!("Could not write '{}': {}", local_lib.display(), e))?;
        fs::write(&local_pkg, &pkg_bytes)
            .map_err(|e| format!("Could not write '{}': {}", local_pkg.display(), e))?;

        let allow_slice = if dep.allow_caps.is_empty() {
            None
        } else {
            Some(dep.allow_caps.as_slice())
        };
        let verified =
            match verify_package_entry(&local_lib, dep.pubkey.as_deref(), None, allow_slice) {
                Ok(m) => m,
                Err(e) => {
                    let _ = fs::remove_dir_all(&vendor_dir);
                    return Err(e);
                }
            };

        locked.push(LockedPackage {
            name: dep.name.clone(),
            version: dep.version.clone(),
            pubkey: verified.pubkey,
            ast_sha256: verified.ast_sha256,
            local_path: format!("vendor/{}/lib.nk", dep.name),
        });
    }

    write_lockfile(&project_dir.join(LOCKFILE_FILENAME), &locked)?;
    Ok(locked)
}

fn fetch_bytes(registry: &str, rel_path: &str) -> Result<Vec<u8>, String> {
    if let Some(rest) = registry.strip_prefix("http://") {
        let (host_port, base_path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/')),
            None => (rest, ""),
        };
        let req_path = format!("{}/{}", base_path, rel_path);
        let mut stream = TcpStream::connect(host_port)
            .map_err(|e| format!("HTTP registry connect '{}' failed: {}", host_port, e))?;
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            req_path, host_port
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("HTTP registry write failed: {}", e))?;
        let mut resp = Vec::new();
        stream
            .read_to_end(&mut resp)
            .map_err(|e| format!("HTTP registry read failed: {}", e))?;

        let split = resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| "Malformed HTTP response from registry".to_string())?;
        let head = String::from_utf8_lossy(&resp[..split]);
        let status_line = head.lines().next().unwrap_or("");
        if !status_line.contains(" 200 ") {
            return Err(format!(
                "HTTP registry returned '{}' for {}",
                status_line, req_path
            ));
        }
        Ok(resp[split + 4..].to_vec())
    } else {
        let full = Path::new(registry).join(rel_path);
        fs::read(&full)
            .map_err(|e| format!("Local registry file '{}' not found: {}", full.display(), e))
    }
}

fn write_lockfile(path: &Path, locked: &[LockedPackage]) -> Result<(), String> {
    let mut out = String::from("# Auto-generated by `nokymac pkg fetch` — do not edit manually\n");
    for pkg in locked {
        out.push_str("\n[[package]]\n");
        out.push_str(&format!("name = \"{}\"\n", pkg.name));
        out.push_str(&format!("version = \"{}\"\n", pkg.version));
        out.push_str(&format!("pubkey = \"{}\"\n", pkg.pubkey));
        out.push_str(&format!("ast_sha256 = \"{}\"\n", pkg.ast_sha256));
        out.push_str(&format!("path = \"{}\"\n", pkg.local_path));
    }
    fs::write(path, out).map_err(|e| format!("Could not write '{}': {}", path.display(), e))
}
