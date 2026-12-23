use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::HashMap;

impl TypeChecker {
    /// Verifica si un tipo lleva el calificador lineal `unique`.
    pub(super) fn is_unique_type(ty: &TypeExpr) -> bool {
        match ty {
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow),
                ..
            } => false,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Unique),
                ..
            } => true,
            TypeExpr::Simple { generics, .. } => generics.iter().any(Self::is_unique_type),
            TypeExpr::Sum(variants) => variants
                .iter()
                .flat_map(|variant| &variant.parameters)
                .any(Self::is_unique_type),
            TypeExpr::Product(fields) => fields
                .iter()
                .any(|field| Self::is_unique_type(&field.type_expr)),
            TypeExpr::Channel(inner) => Self::is_unique_type(inner),
            // A function type describes a callable signature, not an owned closure value.
            // Closure capture ownership is checked separately by the lambda analysis.
            TypeExpr::Fn { .. } => false,
        }
    }

    /// Marca una variable como consumida si es `unique` y se transfiere su propiedad.
    fn place_root_name(expr: &Expr) -> Option<&str> {
        match expr {
            Expr::Variable(name) => Some(name),
            Expr::FieldAccess { base, .. } | Expr::Index { base, .. } => {
                Self::place_root_name(base)
            }
            _ => None,
        }
    }

    pub(super) fn consume_expr_if_unique(
        &self,
        expr: &Expr,
        env: &mut HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        if let Expr::Variable(name) = expr
            && let Some(binding) = env.get_mut(name)
            && Self::is_unique_type(&binding.ty)
        {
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
        Ok(())
    }

    pub(super) fn consume_expr_if_unique_typed(
        &self,
        expr: &Expr,
        expected_type: &TypeExpr,
        env: &mut HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        if !Self::is_unique_type(expected_type) {
            return Ok(());
        }
        let Some(name) = Self::place_root_name(expr) else {
            return Ok(());
        };
        if matches!(expr, Expr::Variable(_)) {
            return self.consume_expr_if_unique(expr, env, span);
        }
        let Some(binding) = env.get_mut(name) else {
            return Ok(());
        };
        if !Self::is_unique_type(&binding.ty)
            && !self.identity_class(&binding.ty).may_alias()
        {
            return Ok(());
        }
        let borrowed_root = matches!(
            &binding.ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow),
                ..
            }
        );
        if borrowed_root {
            return Err(TypeError {
                message: format!(
                    "Error de ownership: no se puede mover un campo o índice desde el préstamo '{}'.",
                    name
                ),
                span: span.clone(),
            });
        }
        if binding.moved {
            return Err(TypeError {
                message: format!(
                    "Error de linealidad (use-after-move): la variable '{}' ya fue consumida y no puede volver a moverse.",
                    name
                ),
                span: span.clone(),
            });
        }
        // V1 consumes the complete root when moving a projected resource.
        binding.moved = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::{lexer, parser};

    #[test]
    fn unit_linearity_rejects_use_after_move_and_loop_consume() {
        let bad_double = r#"
fn double_commit(pg: PgCap) -> PgCommitResult {
    let tx = pg_begin(pg)
    let _a = pg_commit(tx)
    return pg_commit(tx)
}
"#;
        let ast = parser::Parser::new(lexer::tokenize(bad_double).unwrap())
            .parse_program()
            .unwrap();
        let err = TypeChecker::new()
            .check_program(&ast)
            .expect_err("must reject double commit");
        assert!(err.message.contains("tx"));

        let bad_loop = r#"
fn consume_in_loop(pg: PgCap) -> Int {
    let tx = pg_begin(pg)
    let mut i = 0
    while i < 2 {
        let _r = pg_commit(tx)
        i = i + 1
    }
    return 0
}
"#;
        let ast2 = parser::Parser::new(lexer::tokenize(bad_loop).unwrap())
            .parse_program()
            .unwrap();
        let err2 = TypeChecker::new()
            .check_program(&ast2)
            .expect_err("must reject consuming unique tx inside while loop");
        assert!(err2.message.contains("while") || err2.message.contains("tx"));
    }
}
