use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::HashMap;

impl TypeChecker {
    /// Verifica si un tipo lleva el calificador lineal `unique`.
    pub(super) fn is_unique_type(ty: &TypeExpr) -> bool {
        matches!(
            ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Unique),
                ..
            }
        )
    }

    /// Marca una variable como consumida si es `unique` y se transfiere su propiedad.
    pub(super) fn consume_expr_if_unique(
        &self,
        expr: &Expr,
        env: &mut HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        if let Expr::Variable(name) = expr {
            if let Some(binding) = env.get_mut(name) {
                if Self::is_unique_type(&binding.ty) {
                    if binding.moved {
                        return Err(TypeError {
                            message: format!(
                                "Error de linealidad (use-after-move): la variable '{}' ya fue consumida y no puede volver a moverse.",
                                name
                            ),
                            span: span.clone(),
                        });
                    }
                    binding.moved = true;
                }
            }
        }
        Ok(())
    }

    /// En `spawn expr`, cualquier variable `unique` capturada transfiere su propiedad al hilo hijo.
    pub(super) fn consume_spawn_captures(
        &self,
        expr: &Expr,
        env: &mut HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        match expr {
            Expr::Variable(_) => self.consume_expr_if_unique(expr, env, span)?,
            Expr::Pipeline { left, right } => {
                self.consume_spawn_captures(left, env, span)?;
                self.consume_spawn_captures(right, env, span)?;
            }
            Expr::Call { callee, args } => {
                self.consume_spawn_captures(callee, env, span)?;
                for arg in args {
                    self.consume_spawn_captures(arg, env, span)?;
                }
            }
            Expr::FieldAccess { base, .. } => self.consume_spawn_captures(base, env, span)?,
            Expr::Binary { left, right, .. } => {
                self.consume_spawn_captures(left, env, span)?;
                self.consume_spawn_captures(right, env, span)?;
            }
            Expr::Unary { operand, .. } => self.consume_spawn_captures(operand, env, span)?,
            Expr::StructInit { fields, .. } => {
                for (_, val) in fields {
                    self.consume_spawn_captures(val, env, span)?;
                }
            }
            Expr::ListLiteral(elems) => {
                for e in elems {
                    self.consume_spawn_captures(e, env, span)?;
                }
            }
            Expr::Index { base, index } => {
                self.consume_spawn_captures(base, env, span)?;
                self.consume_spawn_captures(index, env, span)?;
            }
            Expr::Path { args: Some(args), .. } => {
                for a in args {
                    self.consume_spawn_captures(a, env, span)?;
                }
            }
            Expr::Try(inner) => self.consume_spawn_captures(inner, env, span)?,
            _ => {}
        }
        Ok(())
    }

    /// Comprueba que un bucle `while` no consuma una variable `unique` declarada fuera del bucle.
    pub(super) fn check_loop_moves(
        before: &HashMap<String, VarBinding>,
        after: &HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        for (name, before_binding) in before {
            if !before_binding.moved {
                if let Some(after_binding) = after.get(name) {
                    if after_binding.moved {
                        return Err(TypeError {
                            message: format!(
                                "Error de linealidad: la variable '{}' (unique) se consume dentro de un bucle 'while' y no estaría disponible en la siguiente iteración.",
                                name
                            ),
                            span: span.clone(),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Propaga el estado `moved` desde ramas de control (`if`/`else` o `match`) hacia el entorno padre.
    pub(super) fn merge_branch_moves(
        parent: &mut HashMap<String, VarBinding>,
        branches: &[(&HashMap<String, VarBinding>, bool)],
    ) {
        for (name, binding) in parent.iter_mut() {
            if binding.moved {
                continue;
            }
            for (branch_env, diverges) in branches {
                if !diverges {
                    if let Some(b) = branch_env.get(name) {
                        if b.moved {
                            binding.moved = true;
                            break;
                        }
                    }
                }
            }
        }
    }
}
