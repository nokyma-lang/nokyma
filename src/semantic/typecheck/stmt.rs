use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::HashMap;

impl TypeChecker {
    pub(super) fn check_block(
        &self,
        block: &Block,
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
    ) -> Result<TypeExpr, TypeError> {
        let mut last_type = Self::simple_type("Unit");
        let stmt_count = block.statements.len();

        for (stmt_idx, stmt) in block.statements.iter().enumerate() {
            match &stmt.node {
                Statement::Let {
                    name,
                    mutable,
                    value,
                    type_expr,
                } => {
                    let inferred_type =
                        self.infer_expr(value, env, fn_return_type, loop_depth, &stmt.span)?;
                    let bound_type = if let Some(declared_type) = type_expr {
                        self.expect_type(declared_type, &inferred_type, &stmt.span)?;
                        declared_type.clone()
                    } else {
                        inferred_type.clone()
                    };
                    if Self::contains_borrow_type(&bound_type) {
                        return Err(TypeError {
                            message: "Error de ownership: un préstamo ('borrow' o 'borrow mut') no puede materializarse en una variable local; pásalo directamente como argumento de una llamada para mantenerlo call-scoped.".into(),
                            span: stmt.span.clone(),
                        });
                    }
                    if self.expression_is_borrowed_identity(value, &inferred_type, env) {
                        return Err(TypeError {
                            message: "Error de ownership: no se puede materializar en una variable local un recurso derivado de un préstamo; usa una llamada directa o una operación que garantice un resultado Fresh.".into(),
                            span: stmt.span.clone(),
                        });
                    }
                    if name == "_" {
                        if Self::is_unique_type(&bound_type) {
                            return Err(TypeError {
                                message: format!(
                                    "Error de linealidad: no se puede descartar con 'let _ =' un recurso lineal 'unique' ({:?}). Consúmelo explícitamente.",
                                    bound_type
                                ),
                                span: stmt.span.clone(),
                            });
                        }
                    } else {
                        env.insert(
                            name.clone(),
                            VarBinding {
                                id: self.fresh_binding_id(),
                                ty: bound_type,
                                mutable: *mutable,
                                moved: false,
                            },
                        );
                    }
                    last_type = Self::simple_type("Unit");
                }
                Statement::LetTuple {
                    names,
                    mutable,
                    value,
                    type_expr,
                } => {
                    let inferred_type =
                        self.infer_expr(value, env, fn_return_type, loop_depth, &stmt.span)?;
                    let bound_type = if let Some(declared_type) = type_expr {
                        self.expect_type(declared_type, &inferred_type, &stmt.span)?;
                        declared_type.clone()
                    } else {
                        inferred_type.clone()
                    };
                    match &bound_type {
                        TypeExpr::Simple { name, generics, .. } if name == "Tuple" => {
                            if generics.len() != names.len() {
                                return Err(TypeError {
                                    message: format!(
                                        "Tuple destructuring arity mismatch: expected {} elements, found {}",
                                        names.len(),
                                        generics.len()
                                    ),
                                    span: stmt.span.clone(),
                                });
                            }
                            for (n, elem_ty) in names.iter().zip(generics.iter()) {
                                if n == "_" {
                                    if Self::is_unique_type(elem_ty) {
                                        return Err(TypeError {
                                            message: format!(
                                                "Error de linealidad: no se puede descartar con '_' un recurso lineal 'unique' ({:?}).",
                                                elem_ty
                                            ),
                                            span: stmt.span.clone(),
                                        });
                                    }
                                } else {
                                    env.insert(
                                        n.clone(),
                                        VarBinding {
                                            id: self.fresh_binding_id(),
                                            ty: elem_ty.clone(),
                                            mutable: *mutable,
                                            moved: false,
                                        },
                                    );
                                }
                            }
                        }
                        other => {
                            return Err(TypeError {
                                message: format!(
                                    "Cannot destructure non-tuple type {:?} in 'let (...)'",
                                    other
                                ),
                                span: stmt.span.clone(),
                            });
                        }
                    }
                    last_type = Self::simple_type("Unit");
                }
                Statement::Assignment { target, value } => {
                    let binding = env.get(target).cloned().ok_or_else(|| TypeError {
                        message: format!("Variable no declarada: '{}'", target),
                        span: stmt.span.clone(),
                    })?;

                    if !binding.mutable {
                        return Err(TypeError {
                            message: format!(
                                "Error de inmutabilidad: no se puede reasignar la variable inmutable '{}'. Declárala con 'let mut {}' si necesita mutar.",
                                target, target
                            ),
                            span: stmt.span.clone(),
                        });
                    }

                    let val_type =
                        self.infer_expr(value, env, fn_return_type, loop_depth, &stmt.span)?;
                    if self.expression_is_borrowed_identity(value, &val_type, env) {
                        return Err(TypeError {
                            message: "Error de ownership: no se puede asignar a una variable local un recurso derivado de un préstamo.".into(),
                            span: stmt.span.clone(),
                        });
                    }
                    self.expect_type(&binding.ty, &val_type, &stmt.span)?;
                    if let Some(entry) = env.get_mut(target) {
                        entry.moved = false;
                    }
                    last_type = Self::simple_type("Unit");
                }
                Statement::IndexAssignment {
                    target,
                    index,
                    value,
                } => {
                    let binding = env.get(target).cloned().ok_or_else(|| TypeError {
                        message: format!("Variable no declarada: '{}'", target),
                        span: stmt.span.clone(),
                    })?;
                    if !binding.mutable {
                        return Err(TypeError {
                            message: format!(
                                "Error de inmutabilidad: no se puede modificar por índice la variable inmutable '{}'. Declárala con 'let mut {}' si necesita mutar.",
                                target, target
                            ),
                            span: stmt.span.clone(),
                        });
                    }
                    let idx_ty =
                        self.infer_expr(index, env, fn_return_type, loop_depth, &stmt.span)?;
                    let val_ty =
                        self.infer_expr(value, env, fn_return_type, loop_depth, &stmt.span)?;
                    match &binding.ty {
                        TypeExpr::Simple { name, generics, .. } if name == "Map" => {
                            let expected_k = generics
                                .first()
                                .cloned()
                                .unwrap_or_else(|| Self::simple_type("String"));
                            self.expect_type(&expected_k, &idx_ty, &stmt.span)?;
                            if let Some(expected_v) = generics.get(1) {
                                self.expect_type(expected_v, &val_ty, &stmt.span)?;
                            }
                        }
                        TypeExpr::Simple { name, generics, .. } if name == "List" => {
                            self.expect_type(&Self::simple_type("Int"), &idx_ty, &stmt.span)?;
                            if let Some(expected_elem) = generics.first() {
                                self.expect_type(expected_elem, &val_ty, &stmt.span)?;
                            }
                        }
                        other => {
                            return Err(TypeError {
                                message: format!(
                                    "Index assignment is only supported on List[T] or Map[K, V], found '{}'",
                                    crate::mcp::introspect::format_type_expr(other)
                                ),
                                span: stmt.span.clone(),
                            });
                        }
                    }
                    if let Some(entry) = env.get_mut(target) {
                        entry.moved = false;
                    }
                    last_type = Self::simple_type("Unit");
                }
                Statement::While { condition, body } => {
                    let cond_type =
                        self.infer_expr(condition, env, fn_return_type, loop_depth, &stmt.span)?;
                    self.expect_type(&Self::simple_type("Bool"), &cond_type, &stmt.span)?;

                    let mut loop_env = env.clone();
                    self.check_block(body, &mut loop_env, fn_return_type, loop_depth + 1)?;
                    Self::check_loop_moves(env, &loop_env, &stmt.span)?;
                    last_type = Self::simple_type("Unit");
                }
                Statement::For {
                    pattern,
                    iter,
                    body,
                } => {
                    let mut loop_env = env.clone();
                    match iter {
                        ForIter::Range { start, end, .. } => {
                            let start_ty = self.infer_expr(
                                start,
                                env,
                                fn_return_type,
                                loop_depth,
                                &stmt.span,
                            )?;
                            self.expect_type(&Self::simple_type("Int"), &start_ty, &stmt.span)?;
                            let end_ty =
                                self.infer_expr(end, env, fn_return_type, loop_depth, &stmt.span)?;
                            self.expect_type(&Self::simple_type("Int"), &end_ty, &stmt.span)?;
                            match pattern {
                                ForPattern::Ident(name) => {
                                    loop_env.insert(
                                        name.clone(),
                                        VarBinding {
                                            id: self.fresh_binding_id(),
                                            ty: Self::simple_type("Int"),
                                            mutable: false,
                                            moved: false,
                                        },
                                    );
                                }
                                ForPattern::Tuple(_, _) => {
                                    return Err(TypeError {
                                        message: "Range 'for' loop expects a single identifier pattern (e.g. 'for i in 0..10')".into(),
                                        span: stmt.span.clone(),
                                    });
                                }
                            }
                        }
                        ForIter::Expr(expr) => {
                            let raw_iter_ty =
                                self.infer_expr(expr, env, fn_return_type, loop_depth, &stmt.span)?;
                            let iter_ty = self.resolve_base_type(&raw_iter_ty);
                            match (pattern, &iter_ty) {
                                (
                                    ForPattern::Ident(name),
                                    TypeExpr::Simple {
                                        name: ty_name,
                                        generics,
                                        ..
                                    },
                                ) if ty_name == "List" => {
                                    let elem_ty = generics
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| Self::simple_type("Unknown"));
                                    loop_env.insert(
                                        name.clone(),
                                        VarBinding {
                                            id: self.fresh_binding_id(),
                                            ty: elem_ty,
                                            mutable: false,
                                            moved: false,
                                        },
                                    );
                                }
                                (
                                    ForPattern::Tuple(k_name, v_name),
                                    TypeExpr::Simple {
                                        name: ty_name,
                                        generics,
                                        ..
                                    },
                                ) if ty_name == "Map" => {
                                    let k_ty = generics
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| Self::simple_type("String"));
                                    let v_ty = generics
                                        .get(1)
                                        .cloned()
                                        .unwrap_or_else(|| Self::simple_type("Unknown"));
                                    loop_env.insert(
                                        k_name.clone(),
                                        VarBinding {
                                            id: self.fresh_binding_id(),
                                            ty: k_ty,
                                            mutable: false,
                                            moved: false,
                                        },
                                    );
                                    loop_env.insert(
                                        v_name.clone(),
                                        VarBinding {
                                            id: self.fresh_binding_id(),
                                            ty: v_ty,
                                            mutable: false,
                                            moved: false,
                                        },
                                    );
                                }
                                (ForPattern::Ident(_), _) => {
                                    return Err(TypeError {
                                        message: format!(
                                            "'for x in ...' requires a List[T] or integer range (a..b), got '{}'",
                                            crate::mcp::introspect::format_type_expr(&raw_iter_ty)
                                        ),
                                        span: stmt.span.clone(),
                                    });
                                }
                                (ForPattern::Tuple(_, _), _) => {
                                    return Err(TypeError {
                                        message: format!(
                                            "'for (k, v) in ...' requires a Map[K, V], got '{}'",
                                            crate::mcp::introspect::format_type_expr(&raw_iter_ty)
                                        ),
                                        span: stmt.span.clone(),
                                    });
                                }
                            }
                        }
                    }
                    self.check_block(body, &mut loop_env, fn_return_type, loop_depth + 1)?;
                    Self::check_loop_moves(env, &loop_env, &stmt.span)?;
                    last_type = Self::simple_type("Unit");
                }
                Statement::Break => {
                    if loop_depth == 0 {
                        return Err(TypeError {
                            message: "Error de control de flujo: 'break' solo puede usarse dentro de un bucle 'while'.".into(),
                            span: stmt.span.clone(),
                        });
                    }
                    last_type = Self::simple_type("Unit");
                }
                Statement::Continue => {
                    if loop_depth == 0 {
                        return Err(TypeError {
                            message: "Error de control de flujo: 'continue' solo puede usarse dentro de un bucle 'while'.".into(),
                            span: stmt.span.clone(),
                        });
                    }
                    last_type = Self::simple_type("Unit");
                }
                Statement::Return(opt_expr) => {
                    let actual_ret = match opt_expr {
                        Some(expr) => {
                            let ty =
                                self.infer_expr(expr, env, fn_return_type, loop_depth, &stmt.span)?;
                            if self.expression_is_borrowed_identity(expr, &ty, env) {
                                return Err(TypeError {
                                    message: "Error de linealidad: no se puede devolver un recurso derivado de un préstamo.".into(),
                                    span: stmt.span.clone(),
                                });
                            }
                            if Self::is_unique_type(fn_return_type) {
                                self.consume_expr_if_unique_typed(expr, &ty, env, &stmt.span)?;
                            }
                            ty
                        }
                        None => Self::simple_type("Unit"),
                    };
                    self.expect_type(fn_return_type, &actual_ret, &stmt.span)?;
                    last_type = actual_ret;
                }
                Statement::Spawn(expr) => {
                    self.verify_spawn_captures(expr, env, &stmt.span)?;
                    self.consume_spawn_captures(expr, env, &stmt.span)?;
                    last_type = Self::simple_type("Unit");
                }
                Statement::Sync(inner_block) => {
                    let mut sync_env = env.clone();
                    last_type =
                        self.check_block(inner_block, &mut sync_env, fn_return_type, loop_depth)?;
                    Self::merge_branch_moves(
                        env,
                        &[(&sync_env, Self::block_diverges(inner_block))],
                    );
                }
                Statement::Expr(expr) => {
                    let is_discarded = stmt_idx + 1 < stmt_count
                        || matches!(fn_return_type, TypeExpr::Simple { name, .. } if name == "Unit");
                    if is_discarded
                        && let Expr::Call { callee, .. } = expr
                        && let Expr::Variable(fname) = callee.as_ref()
                        && matches!(
                            fname.as_str(),
                            "map_set"
                                | "map_remove"
                                | "map_merge"
                                | "list_push"
                                | "list_concat"
                                | "list_slice"
                                | "list_reverse"
                                | "str_trim"
                                | "str_replace"
                                | "str_to_lower"
                                | "str_to_upper"
                                | "str_split"
                                | "json_encode"
                                | "sha256"
                                | "hmac_sha256"
                                | "base64_encode"
                                | "a2a_attenuate"
                                | "a2a_attenuate_caveat"
                        )
                    {
                        return Err(TypeError {
                            message: format!(
                                "Unused return value of pure function '{}': Nokyma values are immutable; assign the result (e.g. 'x = {}(...)')",
                                fname, fname
                            ),
                            span: stmt.span.clone(),
                        });
                    }
                    last_type =
                        self.infer_expr(expr, env, fn_return_type, loop_depth, &stmt.span)?;
                }
            }
        }
        Ok(last_type)
    }

    pub(super) fn expr_diverges(expr: &Expr) -> bool {
        match expr {
            Expr::Block(b) => Self::block_diverges(b),
            Expr::If {
                then_branch,
                else_branch: Some(else_b),
                ..
            } => Self::block_diverges(then_branch) && Self::block_diverges(else_b),
            Expr::Match { arms, .. } => {
                !arms.is_empty() && arms.iter().all(|arm| Self::expr_diverges(&arm.body))
            }
            _ => false,
        }
    }

    pub(super) fn block_diverges(block: &Block) -> bool {
        block.statements.iter().any(|stmt| match &stmt.node {
            Statement::Return(_) | Statement::Break | Statement::Continue => true,
            Statement::Sync(inner) => Self::block_diverges(inner),
            Statement::Expr(expr) => Self::expr_diverges(expr),
            _ => false,
        })
    }

    /// True iff every control-flow path through `expr` exits the enclosing function via `return`.
    /// Unlike `expr_diverges`, `break`/`continue` do NOT count as returning from the function.
    pub(super) fn expr_definitely_returns(expr: &Expr) -> bool {
        match expr {
            Expr::Block(b) => Self::block_definitely_returns(b),
            Expr::If {
                then_branch,
                else_branch: Some(else_b),
                ..
            } => {
                Self::block_definitely_returns(then_branch)
                    && Self::block_definitely_returns(else_b)
            }
            Expr::Match { arms, .. } => {
                !arms.is_empty()
                    && arms
                        .iter()
                        .all(|arm| Self::expr_definitely_returns(&arm.body))
            }
            _ => false,
        }
    }

    /// True iff every control-flow path through `block` exits the enclosing function via `return`.
    pub(super) fn block_definitely_returns(block: &Block) -> bool {
        block.statements.iter().any(|stmt| match &stmt.node {
            Statement::Return(_) => true,
            Statement::Sync(inner) => Self::block_definitely_returns(inner),
            Statement::Expr(expr) => Self::expr_definitely_returns(expr),
            _ => false,
        })
    }
}
