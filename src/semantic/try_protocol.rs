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
    /// `true` when the error variant carries a single payload (e.g. `Result::Err(E)`),
    /// `false` when it is a unit variant (e.g. `Option::None`).
    pub error_has_payload: bool,
}

/// Resolve the result/option protocols supported by the `?` lowering.
/// User ADTs use the canonical Ok/Err pair; built-ins are keyed by identity.
pub fn resolve_try_protocol(enum_name: &str, variants: &[Variant]) -> Result<TryProtocol, String> {
    let (success_name, error_name, allow_empty_error) = match enum_name {
        "Option" => ("Some", "None", true),
        "JsonParseResult" => ("JsonOk", "JsonInvalid", false),
        "HttpResult" => ("HttpOk", "HttpErr", false),
        "Result" | "PgCommitResult" | "StdResult" => ("Ok", "Err", false),
        _ => ("Ok", "Err", false),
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

    if success[0].parameters.len() != 1 {
        return Err(format!(
            "type '{}' success variant '{}' must have exactly one payload to support '?'",
            enum_name, success_name
        ));
    }

    let error_has_payload = match error[0].parameters.len() {
        1 => true,
        0 if allow_empty_error => false,
        _ => {
            return Err(format!(
                "type '{}' error variant '{}' must have {} payload to support '?'",
                enum_name,
                error_name,
                if allow_empty_error {
                    "zero or one"
                } else {
                    "exactly one"
                }
            ));
        }
    };

    Ok(TryProtocol {
        success_variant: success_name.to_string(),
        error_variant: error_name.to_string(),
        error_has_payload,
    })
}
