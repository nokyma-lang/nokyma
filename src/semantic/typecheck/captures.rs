use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::HashMap;

impl TypeChecker {
    pub(super) fn verify_block_spawn_captures(
        &self,
        block: &Block,
        env: &HashMap<String, VarBinding>,
    ) -> Result<(), TypeError> {
        for stmt in &block.statements {
            match &stmt.node {
                Statement::Expr(e)
                | Statement::Let { value: e, .. }
                | Statement::LetTuple { value: e, .. }
                | Statement::Assignment { value: e, .. }
                | Statement::Return(Some(e))
                | Statement::Spawn(e) => {
                    self.verify_spawn_captures(e, env, &stmt.span)?;
                }
                Statement::IndexAssignment { index, value, .. } => {
                    self.verify_spawn_captures(index, env, &stmt.span)?;
                    self.verify_spawn_captures(value, env, &stmt.span)?;
                }
                Statement::Sync(inner) => {
                    self.verify_block_spawn_captures(inner, env)?;
                }
                Statement::While { condition, body } => {
                    self.verify_spawn_captures(condition, env, &stmt.span)?;
                    self.verify_block_spawn_captures(body, env)?;
                }
                Statement::For { iter, body, .. } => {
                    match iter {
                        ForIter::Expr(e) => self.verify_spawn_captures(e, env, &stmt.span)?,
                        ForIter::Range { start, end, .. } => {
                            self.verify_spawn_captures(start, env, &stmt.span)?;
                            self.verify_spawn_captures(end, env, &stmt.span)?;
                        }
                    }
                    self.verify_block_spawn_captures(body, env)?;
                }
                Statement::Return(None) | Statement::Break | Statement::Continue => {}
            }
        }
        Ok(())
    }

    pub(super) fn verify_spawn_captures(
        &self,
        expr: &Expr,
        env: &HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        match expr {
            Expr::Variable(name) => {
                if let Some(VarBinding {
                    ty:
                        TypeExpr::Simple {
                            qualifier:
                                Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                            ..
                        },
                    ..
                }) = env.get(name)
                {
                    return Err(TypeError {
                        message: format!(
                            "Concurrencia Share-Nothing violada: la variable '{}' es prestada (borrow) y un hilo (spawn) no puede capturarla.",
                            name
                        ),
                        span: span.clone(),
                    });
                }
            }
            Expr::Pipeline { left, right } => {
                self.verify_spawn_captures(left, env, span)?;
                self.verify_spawn_captures(right, env, span)?;
            }
            Expr::Call { callee, args, .. } => {
                self.verify_spawn_captures(callee, env, span)?;
                for arg in args {
                    self.verify_spawn_captures(arg, env, span)?;
                }
            }
            Expr::FieldAccess { base, .. } => self.verify_spawn_captures(base, env, span)?,
            Expr::Binary { left, right, .. } => {
                self.verify_spawn_captures(left, env, span)?;
                self.verify_spawn_captures(right, env, span)?;
            }
            Expr::Unary { operand, .. } => self.verify_spawn_captures(operand, env, span)?,
            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.verify_spawn_captures(condition, env, span)?;
                self.verify_block_spawn_captures(then_branch, env)?;
                if let Some(else_b) = else_branch {
                    self.verify_block_spawn_captures(else_b, env)?;
                }
            }
            Expr::StructInit { fields, .. } => {
                for (_, val_expr) in fields {
                    self.verify_spawn_captures(val_expr, env, span)?;
                }
            }
            Expr::StructUpdate { base, updates } => {
                self.verify_spawn_captures(base, env, span)?;
                for (_, val_expr) in updates {
                    self.verify_spawn_captures(val_expr, env, span)?;
                }
            }
            Expr::ListLiteral(elements) => {
                for elem in elements {
                    self.verify_spawn_captures(elem, env, span)?;
                }
            }
            Expr::Index { base, index } => {
                self.verify_spawn_captures(base, env, span)?;
                self.verify_spawn_captures(index, env, span)?;
            }
            Expr::Path {
                args: Some(args), ..
            } => {
                for arg in args {
                    self.verify_spawn_captures(arg, env, span)?;
                }
            }
            Expr::Match { target, arms } => {
                self.verify_spawn_captures(target, env, span)?;
                for arm in arms {
                    self.verify_spawn_captures(&arm.body, env, span)?;
                }
            }
            Expr::Block(b) => self.verify_block_spawn_captures(b, env)?,
            Expr::Try(inner) => self.verify_spawn_captures(inner, env, span)?,
            Expr::Lambda { params, body } => {
                let mut filtered_env = env.clone();
                for p in params {
                    filtered_env.remove(&p.name);
                }
                self.verify_spawn_captures(body, &filtered_env, span)?;
            }
            _ => {}
        }
        Ok(())
    }
}
