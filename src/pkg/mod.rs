//! Registro criptográfico de paquetes multi-agente (`nokyma.pkg.json`) y auditoría estática
//! Zero-Trust de políticas de capacidades (`nokyma.policy.json`).

pub mod ast_hash;
pub mod manifest;
pub mod policy;
pub mod registry;

pub use ast_hash::canonical_ast_sha256;
pub use manifest::{
    MANIFEST_FILENAME, PackageManifest, enforce_capability_ceiling, generate_ed25519_keypair,
    sign_package_ed25519, verify_package_entry,
};
pub use policy::{DependencyRule, POLICY_FILENAME, ProjectPolicy};
