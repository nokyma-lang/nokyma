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
        let resolved_ver = if is_semver_range(&dep.version) {
            let index_bytes = fetch_bytes(registry, "index.json")?;
            let index_str = String::from_utf8(index_bytes)
                .map_err(|e| format!("Invalid UTF-8 in registry index.json: {}", e))?;
            let req = SemVerReq::parse(&dep.version)?;
            resolve_semver_from_index(&index_str, &dep.name, &req)?
        } else {
            dep.version.clone()
        };

        let lib_rel = format!("packages/{}/{}/lib.nk", dep.name, resolved_ver);
        let pkg_rel = format!(
            "packages/{}/{}/{}",
            dep.name, resolved_ver, MANIFEST_FILENAME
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

        // P0-1: Fail-closed — an empty `allow_caps = []` permits ZERO capabilities (pure computation only).
        let allow_slice = Some(dep.allow_caps.as_slice());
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
            version: resolved_ver,
            pubkey: verified.pubkey,
            ast_sha256: verified.ast_sha256,
            local_path: format!("vendor/{}/lib.nk", dep.name),
        });
    }

    write_lockfile(&project_dir.join(LOCKFILE_FILENAME), &locked)?;
    Ok(locked)
}

/// Zero-dependency Semantic Version (`MAJOR.MINOR.PATCH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() != 3 {
            return Err(format!(
                "Invalid SemVer '{}': expected MAJOR.MINOR.PATCH",
                raw
            ));
        }
        let major = parts[0]
            .parse::<u64>()
            .map_err(|_| format!("Invalid SemVer major in '{}'", raw))?;
        let minor = parts[1]
            .parse::<u64>()
            .map_err(|_| format!("Invalid SemVer minor in '{}'", raw))?;
        let patch_str = parts[2].split(['-', '+']).next().unwrap_or(parts[2]);
        let patch = patch_str
            .parse::<u64>()
            .map_err(|_| format!("Invalid SemVer patch in '{}'", raw))?;
        Ok(Self {
            major,
            minor,
            patch,
        })
    }
}

/// Semantic Version requirement supporting exact, caret (`^`), tilde (`~`), `>=`, and `*`/`latest`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemVerReq {
    Any,
    Exact(SemVer),
    Caret(SemVer),
    Tilde(SemVer),
    Gte(SemVer),
}

impl SemVerReq {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim();
        if s.is_empty() || s == "*" || s.eq_ignore_ascii_case("latest") {
            return Ok(Self::Any);
        }
        if let Some(rest) = s.strip_prefix('^') {
            return Ok(Self::Caret(SemVer::parse(rest)?));
        }
        if let Some(rest) = s.strip_prefix('~') {
            return Ok(Self::Tilde(SemVer::parse(rest)?));
        }
        if let Some(rest) = s.strip_prefix(">=") {
            return Ok(Self::Gte(SemVer::parse(rest)?));
        }
        if let Some(rest) = s.strip_prefix('=') {
            return Ok(Self::Exact(SemVer::parse(rest)?));
        }
        Ok(Self::Exact(SemVer::parse(s)?))
    }

    pub fn matches(&self, v: SemVer) -> bool {
        match *self {
            Self::Any => true,
            Self::Exact(req) => v == req,
            Self::Gte(req) => v >= req,
            Self::Tilde(req) => v >= req && v.major == req.major && v.minor == req.minor,
            Self::Caret(req) => {
                if v < req {
                    return false;
                }
                if req.major > 0 {
                    v.major == req.major
                } else if req.minor > 0 {
                    v.major == 0 && v.minor == req.minor
                } else {
                    v == req
                }
            }
        }
    }
}

fn is_semver_range(v: &str) -> bool {
    let t = v.trim();
    t == "*"
        || t.eq_ignore_ascii_case("latest")
        || t.starts_with('^')
        || t.starts_with('~')
        || t.starts_with(">=")
        || t.starts_with('=')
}

/// Resolves the highest matching SemVer for `name` from a registry `index.json`.
pub fn resolve_semver_from_index(
    index_json: &str,
    name: &str,
    req: &SemVerReq,
) -> Result<String, String> {
    let parsed = nokyma_json::parse_json_str(index_json)
        .map_err(|e| format!("Failed to parse registry index.json: {}", e))?;
    let nokyma_json::JsonVal::Obj(entries) = parsed else {
        return Err("Registry index.json root must be a JSON object".to_string());
    };

    let mut best: Option<(SemVer, String)> = None;
    for (_key, val) in entries {
        let nokyma_json::JsonVal::Obj(obj) = val else {
            continue;
        };
        let entry_name = obj.iter().find_map(|(k, v)| {
            if k == "name"
                && let nokyma_json::JsonVal::Str(s) = v
            {
                return Some(s.as_str());
            }
            None
        });
        let entry_ver = obj.iter().find_map(|(k, v)| {
            if k == "version"
                && let nokyma_json::JsonVal::Str(s) = v
            {
                return Some(s.as_str());
            }
            None
        });
        if entry_name == Some(name)
            && let Some(ver_str) = entry_ver
            && let Ok(sv) = SemVer::parse(ver_str)
            && req.matches(sv)
            && best.as_ref().is_none_or(|(b, _)| sv > *b)
        {
            best = Some((sv, ver_str.to_string()));
        }
    }

    best.map(|(_, s)| s).ok_or_else(|| {
        format!(
            "No version of package '{}' in registry index satisfies requirement '{:?}'",
            name, req
        )
    })
}

/// Installs a single package by direct URL/directory or `<name>@<semver>` from a registry,
/// verifying its mandatory Ed25519 signature + canonical AST SHA-256 + capability ceiling,
/// and updating both `nokyma.toml` and `nokyma.lock` atomically (fail-closed on any error).
pub fn install_package(
    project_dir: &Path,
    spec: &str,
    registry: Option<&str>,
    expected_pubkey: Option<&str>,
    allow_caps: Option<&[String]>,
) -> Result<LockedPackage, String> {
    fs::create_dir_all(project_dir).map_err(|e| {
        format!(
            "Could not create project directory '{}': {}",
            project_dir.display(),
            e
        )
    })?;

    let is_direct_url = spec.starts_with("http://");
    let is_local_path = !is_direct_url && Path::new(spec).exists();

    let (lib_bytes, pkg_bytes, requested_name) = if is_direct_url || is_local_path {
        let base = spec
            .trim_end_matches('/')
            .strip_suffix("/lib.nk")
            .unwrap_or_else(|| spec.trim_end_matches('/'));
        let lib_b = fetch_bytes(base, "lib.nk")?;
        let pkg_b = fetch_bytes(base, MANIFEST_FILENAME)?;
        (lib_b, pkg_b, None)
    } else {
        let reg = registry.ok_or_else(|| {
            format!(
                "'nokymac pkg install {}' requires '--registry <dir|http://url>' (or pass a direct package URL)",
                spec
            )
        })?;
        let (name, req_str) = match spec.split_once('@') {
            Some((n, r)) => (n.trim(), r.trim()),
            None => (spec.trim(), "*"),
        };
        if name.is_empty() {
            return Err(format!("Invalid package spec '{}'", spec));
        }
        let req = SemVerReq::parse(req_str)?;
        let index_bytes = fetch_bytes(reg, "index.json")?;
        let index_str = String::from_utf8(index_bytes)
            .map_err(|e| format!("Invalid UTF-8 in registry index.json: {}", e))?;
        let resolved_ver = resolve_semver_from_index(&index_str, name, &req)?;
        let lib_rel = format!("packages/{}/{}/lib.nk", name, resolved_ver);
        let pkg_rel = format!("packages/{}/{}/{}", name, resolved_ver, MANIFEST_FILENAME);
        let lib_b = fetch_bytes(reg, &lib_rel)?;
        let pkg_b = fetch_bytes(reg, &pkg_rel)?;
        (lib_b, pkg_b, Some(name.to_string()))
    };

    // Stage into a temporary directory first so a tampered package never touches vendor/ or lockfile.
    let stage_dir = project_dir
        .join("vendor")
        .join(format!(".staging_{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir).map_err(|e| {
        format!(
            "Could not create staging directory '{}': {}",
            stage_dir.display(),
            e
        )
    })?;
    let stage_lib = stage_dir.join("lib.nk");
    let stage_pkg = stage_dir.join(MANIFEST_FILENAME);
    fs::write(&stage_lib, &lib_bytes)
        .map_err(|e| format!("Could not write '{}': {}", stage_lib.display(), e))?;
    fs::write(&stage_pkg, &pkg_bytes)
        .map_err(|e| format!("Could not write '{}': {}", stage_pkg.display(), e))?;

    let verified = match verify_package_entry(&stage_lib, expected_pubkey, None, allow_caps) {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }
    };

    if let Some(ref req_name) = requested_name
        && &verified.name != req_name
    {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!(
            "Package name mismatch: requested '{}', but signed manifest declares '{}'",
            req_name, verified.name
        ));
    }

    let final_vendor_dir = project_dir.join("vendor").join(&verified.name);
    if final_vendor_dir.exists() {
        let _ = fs::remove_dir_all(&final_vendor_dir);
    }
    fs::rename(&stage_dir, &final_vendor_dir).map_err(|e| {
        let _ = fs::remove_dir_all(&stage_dir);
        format!(
            "Could not move verified package into '{}': {}",
            final_vendor_dir.display(),
            e
        )
    })?;

    let caps_vec = allow_caps
        .map(|s| s.to_vec())
        .unwrap_or_else(|| vec!["PURE_COMPUTATION".to_string()]);
    let dep_spec = DependencySpec {
        name: verified.name.clone(),
        version: verified.version.clone(),
        pubkey: Some(verified.pubkey.clone()),
        allow_caps: caps_vec,
    };
    upsert_manifest_dep(project_dir, &dep_spec)?;

    let new_locked = LockedPackage {
        name: verified.name.clone(),
        version: verified.version.clone(),
        pubkey: verified.pubkey,
        ast_sha256: verified.ast_sha256,
        local_path: format!("vendor/{}/lib.nk", verified.name),
    };

    let lock_path = project_dir.join(LOCKFILE_FILENAME);
    let mut locked_map: BTreeMap<String, LockedPackage> = BTreeMap::new();
    for existing in read_lockfile(&lock_path) {
        locked_map.insert(existing.name.clone(), existing);
    }
    locked_map.insert(new_locked.name.clone(), new_locked.clone());
    let merged: Vec<LockedPackage> = locked_map.into_values().collect();
    write_lockfile(&lock_path, &merged)?;

    Ok(new_locked)
}

fn upsert_manifest_dep(project_dir: &Path, dep: &DependencySpec) -> Result<(), String> {
    let manifest_path = project_dir.join(PROJECT_MANIFEST_FILENAME);
    if !manifest_path.exists() {
        init_project(project_dir, "nokyma-app")?;
    }
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Could not read '{}': {}", manifest_path.display(), e))?;
    let caps_lit = dep
        .allow_caps
        .iter()
        .map(|c| format!("\"{}\"", c))
        .collect::<Vec<_>>()
        .join(", ");
    let dep_line = if let Some(ref pk) = dep.pubkey {
        format!(
            "{} = {{ version = \"{}\", pubkey = \"{}\", allow_caps = [{}] }}",
            dep.name, dep.version, pk, caps_lit
        )
    } else {
        format!(
            "{} = {{ version = \"{}\", allow_caps = [{}] }}",
            dep.name, dep.version, caps_lit
        )
    };

    let mut out_lines: Vec<String> = Vec::new();
    let mut in_deps = false;
    let mut replaced = false;
    let mut saw_deps_header = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_deps && !replaced {
                out_lines.push(dep_line.clone());
                replaced = true;
            }
            in_deps = trimmed == "[dependencies]";
            if in_deps {
                saw_deps_header = true;
            }
            out_lines.push(line.to_string());
            continue;
        }
        if in_deps
            && let Some((lhs, _)) = trimmed.split_once('=')
            && lhs.trim() == dep.name
        {
            out_lines.push(dep_line.clone());
            replaced = true;
            continue;
        }
        out_lines.push(line.to_string());
    }

    if !replaced {
        if !saw_deps_header {
            out_lines.push(String::new());
            out_lines.push("[dependencies]".to_string());
        }
        out_lines.push(dep_line);
    }

    let mut final_content = out_lines.join("\n");
    final_content.push('\n');
    fs::write(&manifest_path, final_content)
        .map_err(|e| format!("Could not write '{}': {}", manifest_path.display(), e))
}

fn read_lockfile(path: &Path) -> Vec<LockedPackage> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cur_name = String::new();
    let mut cur_ver = String::new();
    let mut cur_pk = String::new();
    let mut cur_sha = String::new();
    let mut cur_path = String::new();
    let mut active = false;

    let flush = |out: &mut Vec<LockedPackage>,
                 active: &mut bool,
                 name: &mut String,
                 ver: &mut String,
                 pk: &mut String,
                 sha: &mut String,
                 lp: &mut String| {
        if *active && !name.is_empty() {
            out.push(LockedPackage {
                name: std::mem::take(name),
                version: std::mem::take(ver),
                pubkey: std::mem::take(pk),
                ast_sha256: std::mem::take(sha),
                local_path: std::mem::take(lp),
            });
        }
        *active = false;
    };

    for line in raw.lines() {
        let t = line.trim();
        if t == "[[package]]" {
            flush(
                &mut out,
                &mut active,
                &mut cur_name,
                &mut cur_ver,
                &mut cur_pk,
                &mut cur_sha,
                &mut cur_path,
            );
            active = true;
            continue;
        }
        if active
            && let Some((k, v)) = t.split_once('=')
            && let Ok(val) = unquote(v)
        {
            match k.trim() {
                "name" => cur_name = val,
                "version" => cur_ver = val,
                "pubkey" => cur_pk = val,
                "ast_sha256" => cur_sha = val,
                "path" => cur_path = val,
                _ => {}
            }
        }
    }
    flush(
        &mut out,
        &mut active,
        &mut cur_name,
        &mut cur_ver,
        &mut cur_pk,
        &mut cur_sha,
        &mut cur_path,
    );
    out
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
    let mut out = String::from(
        "# Auto-generated by `nokymac pkg fetch` / `nokymac pkg install` — do not edit manually\n",
    );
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
