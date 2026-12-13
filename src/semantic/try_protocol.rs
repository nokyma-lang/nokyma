//! Shared semantic contract for the `?` propagation operator.

use crate::frontend::ast::Variant;

/// The resolved success/error discriminants for one ADT participating in `?`.
///
/// This is deliberately independent of generic substitution: the resolver establishes
/// the ADT's protocol shape, while the typechecker substitutes concrete payload types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TryProtocol {
    pub success_variant: String,
    pub error_variant: String,
}

/// Resolve the only result protocols supported by the current single-payload `?`
/// lowering. User ADTs use the canonical Ok/Err pair; built-ins are keyed by identity.
pub fn resolve_try_protocol(enum_name: &str, variants: &[Variant]) -> Result<TryProtocol, String> {
    let (success_name, error_name) = match enum_name {
        "JsonParseResult" => ("JsonOk", "JsonInvalid"),
        "HttpResult" => ("HttpOk", "HttpErr"),
        "Result" | "PgCommitResult" | "StdResult" => ("Ok", "Err"),
        _ => ("Ok", "Err"),
    };

    if variants.len() != 2 {
        return Err(format!(
            "type '{}' must contain exactly its success and error variants to support '?'",
            enum_name
        ));
    }

    let success = variants
        .iter()
        .filter(|v| v.name == success_name)
        .collect::<Vec<_>>();
    let error = variants
        .iter()
        .filter(|v| v.name == error_name)
        .collect::<Vec<_>>();
    if success.len() != 1 || error.len() != 1 {
        return Err(format!(
            "type '{}' must use the unambiguous '{}'/'{}' protocol to support '?'",
            enum_name, success_name, error_name
        ));
    }

    if success[0].parameters.len() != 1 || error[0].parameters.len() != 1 {
        return Err(format!(
            "type '{}' success and error variants must each have exactly one payload to support '?'",
            enum_name
        ));
    }

    Ok(TryProtocol {
        success_variant: success_name.to_string(),
        error_variant: error_name.to_string(),
    })
}
