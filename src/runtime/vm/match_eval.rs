use super::Value;
use crate::frontend::ast::Literal;
use crate::ir::IrPattern;

/// Comprueba la forma del patrón sin adquirir ni copiar sus payloads.
pub(crate) fn pattern_matches(pattern: &IrPattern, value: &Value) -> bool {
    match pattern {
        IrPattern::Wildcard | IrPattern::Variable(_) => true,
        IrPattern::Literal(lit) => match (lit, value) {
            (Literal::Int(a), Value::Int(b)) => a == b,
            (Literal::Float(a), Value::Float(b)) => (a - b).abs() < f64::EPSILON,
            (Literal::Bool(a), Value::Bool(b)) => a == b,
            (Literal::String(a), Value::String(b)) => a == b,
            _ => false,
        },
        IrPattern::Variant {
            variant,
            subpatterns,
            ..
        } => match value {
            Value::Enum {
                variant: value_variant,
                args,
                ..
            } => {
                value_variant == variant
                    && subpatterns.len() == args.len()
                    && subpatterns
                        .iter()
                        .zip(args)
                        .all(|(subpattern, arg)| pattern_matches(subpattern, arg))
            }
            _ => false,
        },
    }
}

/// Extrae bindings moviendo los valores desde el scrutinee ya validado.
/// No clona payloads: el patrón recibe la propiedad que tenía el ADT.
pub(crate) fn bind_pattern(pattern: &IrPattern, value: Value) -> Vec<(String, Value)> {
    let mut bindings = Vec::new();
    bind_inner(pattern, value, &mut bindings);
    bindings
}

fn bind_inner(pattern: &IrPattern, value: Value, bindings: &mut Vec<(String, Value)>) {
    match pattern {
        IrPattern::Wildcard | IrPattern::Literal(_) => drop(value),
        IrPattern::Variable(name) => bindings.push((name.clone(), value)),
        IrPattern::Variant { subpatterns, .. } => {
            if let Value::Enum { args, .. } = value {
                for (subpattern, arg) in subpatterns.iter().zip(args) {
                    bind_inner(subpattern, arg, bindings);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Value, bind_pattern, pattern_matches};
    use crate::ir::IrPattern;

    #[test]
    fn variant_pattern_binds_payload_by_move_without_cloning() {
        let pattern = IrPattern::Variant {
            enum_name: Some("Option".into()),
            variant: "Some".into(),
            subpatterns: vec![IrPattern::Variable("payload".into())],
        };
        let value = Value::Enum {
            enum_name: "Option".into(),
            variant: "Some".into(),
            args: vec![Value::Tensor(7)],
        };

        assert!(pattern_matches(&pattern, &value));
        let bindings = bind_pattern(&pattern, value);

        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].0, "payload");
        assert!(matches!(bindings[0].1, Value::Tensor(7)));
    }

    #[test]
    fn variant_mismatch_does_not_claim_payload() {
        let pattern = IrPattern::Variant {
            enum_name: Some("Option".into()),
            variant: "None".into(),
            subpatterns: Vec::new(),
        };
        let value = Value::Enum {
            enum_name: "Option".into(),
            variant: "Some".into(),
            args: vec![Value::Tensor(7)],
        };

        assert!(!pattern_matches(&pattern, &value));
    }
}
