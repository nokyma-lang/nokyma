use super::Value;
use crate::frontend::ast::{BinaryOp, UnaryOp};

pub(crate) fn eval_unary(op: &UnaryOp, val: Value) -> Result<Value, String> {
    match (op, val) {
        (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
        (UnaryOp::Neg, Value::Int(i)) => Ok(Value::Int(-i)),
        (UnaryOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
        _ => Err(format!(
            "Operador unario {:?} no soportado para este valor",
            op
        )),
    }
}

pub(crate) fn eval_binary(op: &BinaryOp, l_val: Value, r_val: Value) -> Result<Value, String> {
    match (op, l_val, r_val) {
        // Aritmética y relacionales sobre Int
        (BinaryOp::Add, Value::Int(l), Value::Int(r)) => Ok(Value::Int(l + r)),
        (BinaryOp::Sub, Value::Int(l), Value::Int(r)) => Ok(Value::Int(l - r)),
        (BinaryOp::Mul, Value::Int(l), Value::Int(r)) => Ok(Value::Int(l * r)),
        (BinaryOp::Div, Value::Int(l), Value::Int(r)) => {
            if r == 0 {
                return Err("División por cero".into());
            }
            Ok(Value::Int(l / r))
        }
        (BinaryOp::Mod, Value::Int(l), Value::Int(r)) => {
            if r == 0 {
                return Err("Módulo por cero".into());
            }
            Ok(Value::Int(l % r))
        }
        (BinaryOp::Gt, Value::Int(l), Value::Int(r)) => Ok(Value::Bool(l > r)),
        (BinaryOp::Lt, Value::Int(l), Value::Int(r)) => Ok(Value::Bool(l < r)),
        (BinaryOp::Gte, Value::Int(l), Value::Int(r)) => Ok(Value::Bool(l >= r)),
        (BinaryOp::Lte, Value::Int(l), Value::Int(r)) => Ok(Value::Bool(l <= r)),
        (BinaryOp::Eq, Value::Int(l), Value::Int(r)) => Ok(Value::Bool(l == r)),
        (BinaryOp::Neq, Value::Int(l), Value::Int(r)) => Ok(Value::Bool(l != r)),

        // Aritmética y relacionales sobre Float
        (BinaryOp::Add, Value::Float(l), Value::Float(r)) => Ok(Value::Float(l + r)),
        (BinaryOp::Sub, Value::Float(l), Value::Float(r)) => Ok(Value::Float(l - r)),
        (BinaryOp::Mul, Value::Float(l), Value::Float(r)) => Ok(Value::Float(l * r)),
        (BinaryOp::Div, Value::Float(l), Value::Float(r)) => {
            if r == 0.0 {
                return Err("División por cero (Float)".into());
            }
            Ok(Value::Float(l / r))
        }
        (BinaryOp::Gt, Value::Float(l), Value::Float(r)) => Ok(Value::Bool(l > r)),
        (BinaryOp::Lt, Value::Float(l), Value::Float(r)) => Ok(Value::Bool(l < r)),
        (BinaryOp::Gte, Value::Float(l), Value::Float(r)) => Ok(Value::Bool(l >= r)),
        (BinaryOp::Lte, Value::Float(l), Value::Float(r)) => Ok(Value::Bool(l <= r)),
        (BinaryOp::Eq, Value::Float(l), Value::Float(r)) => Ok(Value::Bool(l == r)),
        (BinaryOp::Neq, Value::Float(l), Value::Float(r)) => Ok(Value::Bool(l != r)),

        // Operaciones sobre String
        (BinaryOp::Add, Value::String(l), Value::String(r)) => {
            Ok(Value::from_string(format!("{}{}", l, r)))
        }
        (BinaryOp::Eq, Value::String(l), Value::String(r)) => Ok(Value::Bool(l == r)),
        (BinaryOp::Neq, Value::String(l), Value::String(r)) => Ok(Value::Bool(l != r)),
        (BinaryOp::Lt, Value::String(l), Value::String(r)) => Ok(Value::Bool(l < r)),
        (BinaryOp::Lte, Value::String(l), Value::String(r)) => Ok(Value::Bool(l <= r)),
        (BinaryOp::Gt, Value::String(l), Value::String(r)) => Ok(Value::Bool(l > r)),
        (BinaryOp::Gte, Value::String(l), Value::String(r)) => Ok(Value::Bool(l >= r)),

        // Lógicos y relacionales sobre Bool
        (BinaryOp::And, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(l && r)),
        (BinaryOp::Or, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(l || r)),
        (BinaryOp::Eq, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(l == r)),
        (BinaryOp::Neq, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(l != r)),
        (BinaryOp::Lt, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(!l && r)),
        (BinaryOp::Lte, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(!l || r)),
        (BinaryOp::Gt, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(l && !r)),
        (BinaryOp::Gte, Value::Bool(l), Value::Bool(r)) => Ok(Value::Bool(l || !r)),

        _ => Err(format!("Operador binario {:?} no soportado", op)),
    }
}
