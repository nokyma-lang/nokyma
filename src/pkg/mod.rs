//! Registro criptográfico de paquetes multi-agente (`nokyma.pkg.json`) y auditoría estática
//! Zero-Trust de políticas de capacidades (`nokyma.policy.json`).

pub mod ast_hash;
pub mod contract;
pub mod manifest;
pub mod policy;
pub mod registry;

pub use ast_hash::canonical_ast_sha256;
pub use contract::{
    CONTRACT_FILENAME, CONTRACT_SCHEMA_VERSION, ContractChange, ContractDiffReport,
    ContractDocument, ContractFunction, ContractParam, ContractSignature, ContractType,
    diff_contracts, emit_contract_from_file, emit_contract_from_program, type_expr_to_json_schema,
    verify_contract_signature,
};
pub use manifest::{
    MANIFEST_FILENAME, PackageManifest, enforce_capability_ceiling, generate_ed25519_keypair,
    sign_package_ed25519, verify_package_entry,
};
pub use policy::{DependencyRule, KeyStatus, POLICY_FILENAME, ProjectPolicy, TrustedKeyEntry};
