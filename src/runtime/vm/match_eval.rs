use super::Value;
use crate::frontend::ast::Literal;
use crate::ir::IrPattern;

pub(crate) fn match_pattern(pattern: &IrPattern, value: &Value) -> Option<Vec<(String, Value)>> {
    let mut bindings = Vec::new();
    if match_inner(pattern, value, &mut bindings) {
        Some(bindings)
    } else {
        None
    }
}

fn match_inner(pattern: &IrPattern, value: &Value, bindings: &mut Vec<(String, Value)>) -> bool {
    match pattern {
        IrPattern::Wildcard => true,
        IrPattern::Variable(name) => {
            bindings.push((name.clone(), value.clone()));
            true
        }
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
        } => {
            if let Value::Enum {
                variant: val_variant,
                args,
                ..
            } = value
            {
                if val_variant != variant || subpatterns.len() != args.len() {
                    return false;
                }
                for (subpat, arg_val) in subpatterns.iter().zip(args.iter()) {
                    if !match_inner(subpat, arg_val, bindings) {
                        return false;
                    }
                }
                true
            } else {
                false
            }
        }
    }
}
