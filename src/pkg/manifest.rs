//! Manifiestos criptográficos de paquetes (`nokyma.pkg.json`) firmados con **Ed25519 (RFC 8032)**
//! o **HMAC-SHA256**, anclados al hash canónico del AST y al perfil estático de capacidades.

use super::ast_hash::canonical_ast_sha256;
use crate::frontend::loader::load_program_raw_no_policy;
use crate::mcp::introspect::inspect_program;
use nokyma_json::{JsonVal, parse_json_str};
use nokyma_sec::{
    bytes_to_hex, constant_time_eq_bytes, ed25519_public_from_seed, ed25519_sign_bytes,
    ed25519_verify_bytes, hex_to_bytes, hmac_sha256_bytes, sha256_bytes,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MANIFEST_FILENAME: &str = "nokyma.pkg.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageManifest {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub ast_sha256: String,
    pub pure_computation: bool,
    pub capabilities_required: Vec<String>,
    pub capabilities_minted: Vec<String>,
    pub scheme: String,
    pub pubkey: String,
    pub signature: String,
}

impl PackageManifest {
    pub fn canonical_signing_payload(&self) -> String {
        format!(
            "NOKYMA-PKG-V1|{}|{}|{}|{}|pure={}|req={}|mint={}",
            self.name,
            self.version,
            self.entry,
            self.ast_sha256,
            self.pure_computation,
            self.capabilities_required.join(","),
            self.capabilities_minted.join(",")
        )
    }

    pub fn to_json_pretty(&self) -> String {
        let mut map = BTreeMap::new();
        map.insert("ast_sha256".into(), JsonVal::Str(self.ast_sha256.clone()));
        map.insert(
            "capabilities_minted".into(),
            JsonVal::Arr(
                self.capabilities_minted
                    .iter()
                    .cloned()
                    .map(JsonVal::Str)
                    .collect(),
            ),
        );
        map.insert(
            "capabilities_required".into(),
            JsonVal::Arr(
                self.capabilities_required
                    .iter()
                    .cloned()
                    .map(JsonVal::Str)
                    .collect(),
            ),
        );
        map.insert("entry".into(), JsonVal::Str(self.entry.clone()));
        map.insert("name".into(), JsonVal::Str(self.name.clone()));
        map.insert("pubkey".into(), JsonVal::Str(self.pubkey.clone()));
        map.insert(
            "pure_computation".into(),
            JsonVal::Bool(self.pure_computation),
        );
        map.insert("scheme".into(), JsonVal::Str(self.scheme.clone()));
        map.insert("signature".into(), JsonVal::Str(self.signature.clone()));
        map.insert("version".into(), JsonVal::Str(self.version.clone()));
        JsonVal::Obj(map).to_canonical_string()
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let JsonVal::Obj(map) = parse_json_str(raw)? else {
            return Err("nokyma.pkg.json debe ser un objeto JSON".into());
        };
        let get_s = |k: &str| -> Result<String, String> {
            match map.get(k) {
                Some(JsonVal::Str(s)) => Ok(s.clone()),
                _ => Err(format!("nokyma.pkg.json: falta campo String '{}'", k)),
            }
        };
        let get_arr = |k: &str| -> Result<Vec<String>, String> {
            match map.get(k) {
                Some(JsonVal::Arr(items)) => items
                    .iter()
                    .map(|v| match v {
                        JsonVal::Str(s) => Ok(s.clone()),
                        _ => Err(format!("nokyma.pkg.json: '{}' debe contener Strings", k)),
                    })
                    .collect(),
                _ => Err(format!("nokyma.pkg.json: falta array '{}'", k)),
            }
        };
        let pure_computation = match map.get("pure_computation") {
            Some(JsonVal::Bool(b)) => *b,
            _ => return Err("nokyma.pkg.json: falta Bool 'pure_computation'".into()),
        };

        Ok(Self {
            name: get_s("name")?,
            version: get_s("version")?,
            entry: get_s("entry")?,
            ast_sha256: get_s("ast_sha256")?,
            pure_computation,
            capabilities_required: get_arr("capabilities_required")?,
            capabilities_minted: get_arr("capabilities_minted")?,
            scheme: get_s("scheme")?,
            pubkey: get_s("pubkey")?,
            signature: get_s("signature")?,
        })
    }
}

/// Genera un par de claves Ed25519 `(secret_seed_hex, public_key_hex)`.
pub fn generate_ed25519_keypair(seed_hex_opt: Option<&str>) -> Result<(String, String), String> {
    let seed: [u8; 32] = if let Some(s) = seed_hex_opt {
        let bytes = hex_to_bytes(s)?;
        bytes.try_into().map_err(|_| {
            "La semilla Ed25519 debe tener exactamente 32 bytes (64 hex chars)".to_string()
        })?
    } else {
        let mut entropy = [0u8; 32];
        if let Ok(mut urandom) = fs::File::open("/dev/urandom") {
            if urandom.read_exact(&mut entropy).is_err() {
                entropy = fallback_entropy();
            }
        } else {
            entropy = fallback_entropy();
        }
        entropy
    };
    let pubkey = ed25519_public_from_seed(&seed);
    Ok((bytes_to_hex(&seed), bytes_to_hex(&pubkey)))
}

fn fallback_entropy() -> [u8; 32] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    sha256_bytes(format!("nokyma-entropy:{}:{}", std::process::id(), nanos).as_bytes())
}

/// Calcula el manifiesto de `entry_file`, lo firma con Ed25519 y escribe `nokyma.pkg.json` en su directorio.
pub fn sign_package_ed25519(
    entry_file: &Path,
    name: &str,
    version: &str,
    seed_hex: &str,
) -> Result<PackageManifest, String> {
    let seed_vec = hex_to_bytes(seed_hex)?;
    let seed: [u8; 32] = seed_vec.try_into().map_err(|_| {
        "Clave privada Ed25519 inválida: se esperaban 32 bytes (64 hex chars)".to_string()
    })?;

    let (ast, _) = load_program_raw_no_policy(entry_file).map_err(|e| {
        format!(
            "Error cargando paquete '{}': {}",
            entry_file.display(),
            e.message
        )
    })?;
    let ast_sha256 = canonical_ast_sha256(&ast);
    let entry_name = entry_file
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Nombre de archivo de entrada inválido")?
        .to_string();
    let intro = inspect_program(&entry_name, &ast);

    let pubkey_hex = bytes_to_hex(&ed25519_public_from_seed(&seed));
    let mut manifest = PackageManifest {
        name: name.to_string(),
        version: version.to_string(),
        entry: entry_name,
        ast_sha256,
        pure_computation: intro.pure_computation,
        capabilities_required: intro.capabilities_required,
        capabilities_minted: intro.capabilities_minted,
        scheme: "ed25519".into(),
        pubkey: pubkey_hex,
        signature: String::new(),
    };
    let payload = manifest.canonical_signing_payload();
    manifest.signature = bytes_to_hex(&ed25519_sign_bytes(&seed, payload.as_bytes()));

    let pkg_dir = entry_file.parent().unwrap_or_else(|| Path::new("."));
    let out_path = pkg_dir.join(MANIFEST_FILENAME);
    fs::write(&out_path, manifest.to_json_pretty().as_bytes())
        .map_err(|e| format!("Error escribiendo '{}': {}", out_path.display(), e))?;

    Ok(manifest)
}

/// Verifica firma criptográfica, integridad AST y techo declarativo de capacidades (`allow_caps`).
pub fn verify_package_entry(
    entry_file: &Path,
    expected_pubkey_hex: Option<&str>,
    hmac_secret: Option<&str>,
    allow_caps: Option<&[String]>,
) -> Result<PackageManifest, String> {
    let pkg_dir = entry_file.parent().unwrap_or_else(|| Path::new("."));
    let manifest_path = pkg_dir.join(MANIFEST_FILENAME);
    let raw_manifest = fs::read_to_string(&manifest_path).map_err(|_| {
        format!(
            "Violación Zero-Trust de paquete: falta manifiesto firmado '{}' junto a '{}'",
            MANIFEST_FILENAME,
            entry_file.display()
        )
    })?;
    let manifest = PackageManifest::from_json_str(&raw_manifest)?;

    // 1. Verificar firma criptográfica (Ed25519 o HMAC-SHA256)
    let payload = manifest.canonical_signing_payload();
    match manifest.scheme.as_str() {
        "ed25519" => {
            if let Some(exp_pk) = expected_pubkey_hex
                && !exp_pk.eq_ignore_ascii_case(&manifest.pubkey)
            {
                return Err(format!(
                    "Violación de identidad en paquete '{}': clave pública '{}' no coincide con la clave autorizada '{}'",
                    manifest.name, manifest.pubkey, exp_pk
                ));
            }
            let pk_bytes: [u8; 32] = hex_to_bytes(&manifest.pubkey)?
                .try_into()
                .map_err(|_| "Clave pública Ed25519 corrupta en manifiesto".to_string())?;
            let sig_bytes: [u8; 64] = hex_to_bytes(&manifest.signature)?
                .try_into()
                .map_err(|_| "Firma Ed25519 corrupta en manifiesto".to_string())?;
            if !ed25519_verify_bytes(&pk_bytes, payload.as_bytes(), &sig_bytes) {
                return Err(format!(
                    "Firma criptográfica Ed25519 inválida en paquete '{}' (manifiesto alterado o impostor)",
                    manifest.name
                ));
            }
        }
        "hmac-sha256" => {
            let secret = hmac_secret.ok_or_else(|| {
                "El paquete usa 'hmac-sha256' pero no se proporcionó clave secreta".to_string()
            })?;
            let expected_mac =
                bytes_to_hex(&hmac_sha256_bytes(secret.as_bytes(), payload.as_bytes()));
            if !constant_time_eq_bytes(expected_mac.as_bytes(), manifest.signature.as_bytes()) {
                return Err(format!(
                    "Firma HMAC-SHA256 inválida en paquete '{}'",
                    manifest.name
                ));
            }
        }
        other => {
            return Err(format!(
                "Esquema de firma desconocido '{}' en '{}'",
                other, manifest.name
            ));
        }
    }

    // 2. Recalcular hash canónico del AST real en disco y detectar cualquier adulteración post-firma
    let (live_ast, _) = load_program_raw_no_policy(entry_file).map_err(|e| {
        format!(
            "Error parseando dependencia '{}': {}",
            entry_file.display(),
            e.message
        )
    })?;
    let live_hash = canonical_ast_sha256(&live_ast);
    if !constant_time_eq_bytes(live_hash.as_bytes(), manifest.ast_sha256.as_bytes()) {
        return Err(format!(
            "Adulteración de código detectada en paquete '{}': el AST actual ({}) no coincide con el hash firmado ({})",
            manifest.name, live_hash, manifest.ast_sha256
        ));
    }

    // 3. Auditar capacidades estáticas contra el manifiesto y contra la política declarativa del consumidor
    let live_intro = inspect_program(&manifest.entry, &live_ast);
    if live_intro.pure_computation != manifest.pure_computation
        || live_intro.capabilities_required != manifest.capabilities_required
        || live_intro.capabilities_minted != manifest.capabilities_minted
    {
        return Err(format!(
            "Discrepancia en perfil de capacidades del paquete '{}'",
            manifest.name
        ));
    }

    if let Some(allowed) = allow_caps {
        enforce_capability_ceiling(
            &manifest.name,
            &live_intro.capabilities_required,
            &live_intro.capabilities_minted,
            live_intro.pure_computation,
            allowed,
        )?;
    }

    Ok(manifest)
}

pub fn enforce_capability_ceiling(
    pkg_name: &str,
    required: &[String],
    minted: &[String],
    is_pure: bool,
    allow_caps: &[String],
) -> Result<(), String> {
    let pure_only = allow_caps.len() == 1 && allow_caps[0] == "PURE_COMPUTATION";
    if pure_only {
        if !is_pure || !required.is_empty() || !minted.is_empty() {
            return Err(format!(
                "Violación de política de capacidades en paquete '{}': se exigió PURE_COMPUTATION, pero usa req={:?}, mint={:?}",
                pkg_name, required, minted
            ));
        }
        return Ok(());
    }

    let allowed_set: BTreeSet<&str> = allow_caps
        .iter()
        .map(|s| s.as_str())
        .filter(|&s| s != "PURE_COMPUTATION")
        .collect();

    for cap in required.iter().chain(minted.iter()) {
        if !allowed_set.contains(cap.as_str()) {
            return Err(format!(
                "Violación de política de capacidades en paquete '{}': capacidad '{}' no autorizada por allow_caps={:?}",
                pkg_name, cap, allow_caps
            ));
        }
    }
    Ok(())
}
