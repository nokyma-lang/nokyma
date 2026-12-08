use crate::frontend::ast::Literal;
use crate::ir::*;

/// Sustituye referencias a `from_var` (p. ej. `value` en un tipo refinado) por `replacement`.
pub(super) fn substitute_var(expr: &IrExpr, from_var: &str, replacement: &IrExpr) -> IrExpr {
    match expr {
        IrExpr::Var(name) if name == from_var => replacement.clone(),
        IrExpr::Move(name) if name == from_var => replacement.clone(),
        IrExpr::FieldAccess { base, field } => IrExpr::FieldAccess {
            base: Box::new(substitute_var(base, from_var, replacement)),
            field: field.clone(),
        },
        IrExpr::Call { callee, args } => IrExpr::Call {
            callee: Box::new(substitute_var(callee, from_var, replacement)),
            args: args
                .iter()
                .map(|a| substitute_var(a, from_var, replacement))
                .collect(),
        },
        IrExpr::Binary { op, left, right } => IrExpr::Binary {
            op: op.clone(),
            left: Box::new(substitute_var(left, from_var, replacement)),
            right: Box::new(substitute_var(right, from_var, replacement)),
        },
        IrExpr::Unary { op, operand } => IrExpr::Unary {
            op: op.clone(),
            operand: Box::new(substitute_var(operand, from_var, replacement)),
        },
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => IrExpr::If {
            condition: Box::new(substitute_var(condition, from_var, replacement)),
            then_branch: then_branch
                .iter()
                .map(|s| substitute_var_stmt(s, from_var, replacement))
                .collect(),
            else_branch: else_branch.as_ref().map(|b| {
                b.iter()
                    .map(|s| substitute_var_stmt(s, from_var, replacement))
                    .collect()
            }),
        },
        IrExpr::StructInit { name, fields } => IrExpr::StructInit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), substitute_var(v, from_var, replacement)))
                .collect(),
        },
        IrExpr::ListLiteral(elems) => IrExpr::ListLiteral(
            elems
                .iter()
                .map(|e| substitute_var(e, from_var, replacement))
                .collect(),
        ),
        IrExpr::Index { base, index } => IrExpr::Index {
            base: Box::new(substitute_var(base, from_var, replacement)),
            index: Box::new(substitute_var(index, from_var, replacement)),
        },
        IrExpr::EnumInit {
            enum_name,
            variant,
            args,
        } => IrExpr::EnumInit {
            enum_name: enum_name.clone(),
            variant: variant.clone(),
            args: args
                .iter()
                .map(|a| substitute_var(a, from_var, replacement))
                .collect(),
        },
        IrExpr::Block(stmts) => IrExpr::Block(
            stmts
                .iter()
                .map(|s| substitute_var_stmt(s, from_var, replacement))
                .collect(),
        ),
        IrExpr::Match { target, arms } => IrExpr::Match {
            target: Box::new(substitute_var(target, from_var, replacement)),
            arms: arms
                .iter()
                .map(|arm| IrMatchArm {
                    pattern: arm.pattern.clone(),
                    body: arm
                        .body
                        .iter()
                        .map(|s| substitute_var_stmt(s, from_var, replacement))
                        .collect(),
                })
                .collect(),
        },
        other => other.clone(),
    }
}

fn substitute_var_stmt(stmt: &IrStmt, from_var: &str, replacement: &IrExpr) -> IrStmt {
    match stmt {
        IrStmt::Let { name, value } => IrStmt::Let {
            name: name.clone(),
            value: substitute_var(value, from_var, replacement),
        },
        IrStmt::Assign { target, value } => IrStmt::Assign {
            target: target.clone(),
            value: substitute_var(value, from_var, replacement),
        },
        IrStmt::ListPush { target, value } => IrStmt::ListPush {
            target: target.clone(),
            value: substitute_var(value, from_var, replacement),
        },
        IrStmt::While { condition, body } => IrStmt::While {
            condition: substitute_var(condition, from_var, replacement),
            body: body
                .iter()
                .map(|s| substitute_var_stmt(s, from_var, replacement))
                .collect(),
        },
        IrStmt::Expr(e) => IrStmt::Expr(substitute_var(e, from_var, replacement)),
        IrStmt::Return(opt_e) => IrStmt::Return(
            opt_e
                .as_ref()
                .map(|e| substitute_var(e, from_var, replacement)),
        ),
        IrStmt::Sync(inner) => IrStmt::Sync(
            inner
                .iter()
                .map(|s| substitute_var_stmt(s, from_var, replacement))
                .collect(),
        ),
        IrStmt::Spawn(e) => IrStmt::Spawn(substitute_var(e, from_var, replacement)),
        IrStmt::Assert { condition, message } => IrStmt::Assert {
            condition: substitute_var(condition, from_var, replacement),
            message: message.clone(),
        },
        other => other.clone(),
    }
}

pub(super) fn wrap_return_with_ensures(
    ret_expr: Option<IrExpr>,
    ensures_checks: &[(IrExpr, String)],
) -> Vec<IrStmt> {
    let mut out = Vec::new();
    out.push(IrStmt::Let {
        name: "result".into(),
        value: ret_expr.unwrap_or(IrExpr::Literal(Literal::Int(0))),
    });

    for (cond, msg) in ensures_checks {
        out.push(IrStmt::Assert {
            condition: cond.clone(),
            message: msg.clone(),
        });
    }

    out.push(IrStmt::Return(Some(IrExpr::Var("result".into()))));
    out
}

pub(super) fn inject_ensures_block(
    stmts: Vec<IrStmt>,
    ensures_checks: &[(IrExpr, String)],
) -> Vec<IrStmt> {
    let mut out = Vec::new();
    for stmt in stmts {
        match stmt {
            IrStmt::Return(opt_e) => {
                let rewritten = opt_e.map(|e| inject_ensures_expr(e, ensures_checks));
                out.extend(wrap_return_with_ensures(rewritten, ensures_checks));
            }
            IrStmt::While { condition, body } => {
                out.push(IrStmt::While {
                    condition: inject_ensures_expr(condition, ensures_checks),
                    body: inject_ensures_block(body, ensures_checks),
                });
            }
            IrStmt::Sync(inner) => {
                out.push(IrStmt::Sync(inject_ensures_block(inner, ensures_checks)));
            }
            IrStmt::Let { name, value } => {
                out.push(IrStmt::Let {
                    name,
                    value: inject_ensures_expr(value, ensures_checks),
                });
            }
            IrStmt::Assign { target, value } => {
                out.push(IrStmt::Assign {
                    target,
                    value: inject_ensures_expr(value, ensures_checks),
                });
            }
            IrStmt::ListPush { target, value } => {
                out.push(IrStmt::ListPush {
                    target,
                    value: inject_ensures_expr(value, ensures_checks),
                });
            }
            IrStmt::Expr(e) => {
                out.push(IrStmt::Expr(inject_ensures_expr(e, ensures_checks)));
            }
            IrStmt::Spawn(e) => {
                out.push(IrStmt::Spawn(inject_ensures_expr(e, ensures_checks)));
            }
            IrStmt::Assert { condition, message } => {
                out.push(IrStmt::Assert {
                    condition: inject_ensures_expr(condition, ensures_checks),
                    message,
                });
            }
            other => out.push(other),
        }
    }
    out
}

fn inject_ensures_expr(expr: IrExpr, ensures_checks: &[(IrExpr, String)]) -> IrExpr {
    match expr {
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => IrExpr::If {
            condition: Box::new(inject_ensures_expr(*condition, ensures_checks)),
            then_branch: inject_ensures_block(then_branch, ensures_checks),
            else_branch: else_branch.map(|b| inject_ensures_block(b, ensures_checks)),
        },
        IrExpr::Block(stmts) => IrExpr::Block(inject_ensures_block(stmts, ensures_checks)),
        IrExpr::Match { target, arms } => IrExpr::Match {
            target: Box::new(inject_ensures_expr(*target, ensures_checks)),
            arms: arms
                .into_iter()
                .map(|arm| IrMatchArm {
                    pattern: arm.pattern,
                    body: inject_ensures_block(arm.body, ensures_checks),
                })
                .collect(),
        },
        IrExpr::ListLiteral(elems) => IrExpr::ListLiteral(
            elems
                .into_iter()
                .map(|e| inject_ensures_expr(e, ensures_checks))
                .collect(),
        ),
        IrExpr::Index { base, index } => IrExpr::Index {
            base: Box::new(inject_ensures_expr(*base, ensures_checks)),
            index: Box::new(inject_ensures_expr(*index, ensures_checks)),
        },
        IrExpr::EnumInit {
            enum_name,
            variant,
            args,
        } => IrExpr::EnumInit {
            enum_name,
            variant,
            args: args
                .into_iter()
                .map(|a| inject_ensures_expr(a, ensures_checks))
                .collect(),
        },
        IrExpr::Binary { op, left, right } => IrExpr::Binary {
            op,
            left: Box::new(inject_ensures_expr(*left, ensures_checks)),
            right: Box::new(inject_ensures_expr(*right, ensures_checks)),
        },
        IrExpr::Unary { op, operand } => IrExpr::Unary {
            op,
            operand: Box::new(inject_ensures_expr(*operand, ensures_checks)),
        },
        IrExpr::Call { callee, args } => IrExpr::Call {
            callee: Box::new(inject_ensures_expr(*callee, ensures_checks)),
            args: args
                .into_iter()
                .map(|a| inject_ensures_expr(a, ensures_checks))
                .collect(),
        },
        IrExpr::FieldAccess { base, field } => IrExpr::FieldAccess {
            base: Box::new(inject_ensures_expr(*base, ensures_checks)),
            field,
        },
        IrExpr::StructInit { name, fields } => IrExpr::StructInit {
            name,
            fields: fields
                .into_iter()
                .map(|(k, v)| (k, inject_ensures_expr(v, ensures_checks)))
                .collect(),
        },
        other => other,
    }
}
