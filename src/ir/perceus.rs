use crate::frontend::ast::LinearQualifier;
use crate::ir::*;
use std::collections::HashSet;

pub struct PerceusPass;

impl PerceusPass {
    pub fn transform_module(module: &mut IrModule) {
        for func in &mut module.functions {
            Self::transform_function(func);
        }
    }

    pub fn transform_function(func: &mut IrFunction) {
        let mut live_variables = HashSet::new();
        let local_bindings: HashSet<String> =
            func.params.iter().map(|param| param.name.clone()).collect();

        // Los parámetros "borrow" no se deben destruir al salir, los "unique" sí.
        let borrowed_params: HashSet<String> = func
            .params
            .iter()
            .filter(|p| {
                matches!(
                    p.qualifier,
                    Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow)
                ) || matches!(&p.ty, IrType::Borrow(_) | IrType::BorrowMut(_))
            })
            .map(|p| p.name.clone())
            .collect();

        func.body = Self::transform_block(
            &func.body,
            &mut live_variables,
            &borrowed_params,
            &local_bindings,
            None,
        );

        // Si un parámetro propio (no borrow) jamás se usa en la función, liberarlo al entrar.
        let mut unused_param_drops = Vec::new();
        for p in &func.params {
            if !borrowed_params.contains(&p.name) && !live_variables.contains(&p.name) {
                unused_param_drops.push(IrStmt::Drop(p.name.clone()));
            }
        }
        if !unused_param_drops.is_empty() {
            unused_param_drops.append(&mut func.body);
            func.body = unused_param_drops;
        }
    }

    fn transform_block(
        stmts: &[IrStmt],
        live_vars: &mut HashSet<String>,
        borrowed: &HashSet<String>,
        locals: &HashSet<String>,
        loop_ctx: Option<(&HashSet<String>, &HashSet<String>)>,
    ) -> Vec<IrStmt> {
        let mut transformed = Vec::new();
        let mut locals_before = Vec::with_capacity(stmts.len());
        let mut visible_locals = locals.clone();
        for stmt in stmts {
            locals_before.push(visible_locals.clone());
            if let IrStmt::Let { name, .. } = stmt {
                visible_locals.insert(name.clone());
            }
        }

        // BARRIDO INVERSO (Backward Analysis)
        for (stmt, stmt_locals) in stmts.iter().zip(locals_before.iter()).rev() {
            match stmt {
                IrStmt::Return(opt_expr) => {
                    live_vars.clear();
                    if let Some(expr) = opt_expr {
                        let mut dups = Vec::new();
                        let new_expr = Self::process_expr(
                            expr,
                            live_vars,
                            borrowed,
                            stmt_locals,
                            loop_ctx,
                            &mut dups,
                        );
                        transformed.push(IrStmt::Return(Some(new_expr)));
                        Self::push_dups(&mut transformed, dups);
                    } else {
                        transformed.push(IrStmt::Return(None));
                    }
                }
                IrStmt::Break => {
                    if let Some((_, exit_live)) = loop_ctx {
                        *live_vars = exit_live.clone();
                    }
                    transformed.push(IrStmt::Break);
                }
                IrStmt::Continue => {
                    if let Some((header_live, _)) = loop_ctx {
                        *live_vars = header_live.clone();
                    }
                    transformed.push(IrStmt::Continue);
                }
                IrStmt::Let { name, value } => {
                    let is_live_after = live_vars.remove(name);
                    let mut dups = Vec::new();
                    let new_value = Self::process_expr(
                        value,
                        live_vars,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                        &mut dups,
                    );

                    if !is_live_after && !borrowed.contains(name) {
                        transformed.push(IrStmt::Drop(name.clone()));
                    }

                    transformed.push(IrStmt::Let {
                        name: name.clone(),
                        value: new_value,
                    });
                    Self::push_dups(&mut transformed, dups);
                }
                IrStmt::Assign { target, value } => {
                    let is_live_after = live_vars.remove(target);
                    let mut dups = Vec::new();
                    let new_value = Self::process_expr(
                        value,
                        live_vars,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                        &mut dups,
                    );

                    if !is_live_after && !borrowed.contains(target) {
                        transformed.push(IrStmt::Drop(target.clone()));
                    }

                    transformed.push(IrStmt::Assign {
                        target: target.clone(),
                        value: new_value,
                    });
                    Self::push_dups(&mut transformed, dups);
                }
                IrStmt::ListPush { target, value } => {
                    let is_live_after = live_vars.contains(target);
                    let mut dups = Vec::new();
                    let new_value = Self::process_expr(
                        value,
                        live_vars,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                        &mut dups,
                    );

                    if !is_live_after && !borrowed.contains(target) {
                        transformed.push(IrStmt::Drop(target.clone()));
                    }

                    transformed.push(IrStmt::ListPush {
                        target: target.clone(),
                        value: new_value,
                    });
                    Self::push_dups(&mut transformed, dups);

                    // La lista destino debe seguir viva antes del push
                    live_vars.insert(target.clone());
                }
                IrStmt::While { condition, body } => {
                    // Punto fijo de liveness en la cabecera del bucle:
                    // Toda variable viva tras el bucle, leída en el cuerpo o en la condición
                    // debe permanecer viva entre iteraciones para evitar Move prematuros.
                    let loop_exit_live = live_vars.clone();
                    let mut loop_header_live = loop_exit_live.clone();
                    loop {
                        let prev_len = loop_header_live.len();

                        let mut body_live = loop_header_live.clone();
                        let _ = Self::transform_block(
                            body,
                            &mut body_live,
                            borrowed,
                            stmt_locals,
                            Some((&loop_header_live, &loop_exit_live)),
                        );

                        let mut cond_live = loop_header_live.clone();
                        cond_live.extend(body_live);
                        let mut dummy_dups = Vec::new();
                        let _ = Self::process_expr(
                            condition,
                            &mut cond_live,
                            borrowed,
                            stmt_locals,
                            loop_ctx,
                            &mut dummy_dups,
                        );

                        loop_header_live.extend(cond_live);
                        if loop_header_live.len() == prev_len {
                            break;
                        }
                    }

                    let mut body_live = loop_header_live.clone();
                    let new_body = Self::transform_block(
                        body,
                        &mut body_live,
                        borrowed,
                        stmt_locals,
                        Some((&loop_header_live, &loop_exit_live)),
                    );

                    let mut cond_live = loop_header_live.clone();
                    let mut cond_dups = Vec::new();
                    let new_condition = Self::process_expr(
                        condition,
                        &mut cond_live,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                        &mut cond_dups,
                    );

                    transformed.push(IrStmt::While {
                        condition: new_condition,
                        body: new_body,
                    });

                    *live_vars = loop_header_live;
                }
                IrStmt::Expr(expr) => {
                    let mut dups = Vec::new();
                    let new_expr = Self::process_expr(
                        expr,
                        live_vars,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                        &mut dups,
                    );
                    transformed.push(IrStmt::Expr(new_expr));
                    Self::push_dups(&mut transformed, dups);
                }
                IrStmt::Assert { condition, message } => {
                    let mut dups = Vec::new();
                    let new_condition = Self::process_expr(
                        condition,
                        live_vars,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                        &mut dups,
                    );

                    transformed.push(IrStmt::Assert {
                        condition: new_condition,
                        message: message.clone(),
                    });
                    Self::push_dups(&mut transformed, dups);
                }
                IrStmt::Sync(inner_stmts) => {
                    let inner_transformed = Self::transform_block(
                        inner_stmts,
                        live_vars,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                    );
                    transformed.push(IrStmt::Sync(inner_transformed));
                }
                IrStmt::Spawn(expr) => {
                    let mut dups = Vec::new();
                    let new_expr = Self::process_expr(
                        expr,
                        live_vars,
                        borrowed,
                        stmt_locals,
                        loop_ctx,
                        &mut dups,
                    );
                    transformed.push(IrStmt::Spawn(new_expr));
                    Self::push_dups(&mut transformed, dups);
                }
                IrStmt::Dup(v) => transformed.push(IrStmt::Dup(v.clone())),
                IrStmt::Drop(v) => transformed.push(IrStmt::Drop(v.clone())),
            }
        }

        transformed.reverse();
        transformed
    }

    fn push_dups(transformed: &mut Vec<IrStmt>, dups: Vec<String>) {
        // En orden inverso, empujar después de la sentencia hace que en orden directo
        // cada `Dup` se ejecute inmediatamente ANTES de la sentencia que comparte la variable.
        for var in dups {
            transformed.push(IrStmt::Dup(var));
        }
    }

    fn process_expr(
        expr: &IrExpr,
        live_vars: &mut HashSet<String>,
        borrowed: &HashSet<String>,
        locals: &HashSet<String>,
        loop_ctx: Option<(&HashSet<String>, &HashSet<String>)>,
        dups_before: &mut Vec<String>,
    ) -> IrExpr {
        match expr {
            IrExpr::Var(name) => {
                if live_vars.contains(name) {
                    if !borrowed.contains(name) {
                        dups_before.push(name.clone());
                    }
                    IrExpr::Var(name.clone())
                } else {
                    live_vars.insert(name.clone());
                    IrExpr::Move(name.clone())
                }
            }
            IrExpr::Call { callee, args } => {
                // Evaluamos argumentos de derecha a izquierda (orden inverso al de ejecución)
                let mut new_args: Vec<IrExpr> = args
                    .iter()
                    .rev()
                    .map(|a| {
                        Self::process_expr(a, live_vars, borrowed, locals, loop_ctx, dups_before)
                    })
                    .collect();
                new_args.reverse();

                // Las llamadas directas pueden invocar una función global o un closure local
                let new_callee = match &**callee {
                    IrExpr::Var(fn_name) => {
                        if locals.contains(fn_name) {
                            live_vars.insert(fn_name.clone());
                        }
                        IrExpr::Var(fn_name.clone())
                    }
                    other => Self::process_expr(
                        other,
                        live_vars,
                        borrowed,
                        locals,
                        loop_ctx,
                        dups_before,
                    ),
                };

                IrExpr::Call {
                    callee: Box::new(new_callee),
                    args: new_args,
                }
            }
            IrExpr::FieldAccess { base, field } => IrExpr::FieldAccess {
                base: Box::new(Self::process_expr(
                    base,
                    live_vars,
                    borrowed,
                    locals,
                    loop_ctx,
                    dups_before,
                )),
                field: field.clone(),
            },
            IrExpr::Binary { op, left, right } => {
                // Orden inverso al de ejecución: right se evalúa después que left
                let new_right =
                    Self::process_expr(right, live_vars, borrowed, locals, loop_ctx, dups_before);
                let new_left =
                    Self::process_expr(left, live_vars, borrowed, locals, loop_ctx, dups_before);
                IrExpr::Binary {
                    op: op.clone(),
                    left: Box::new(new_left),
                    right: Box::new(new_right),
                }
            }
            IrExpr::Unary { op, operand } => IrExpr::Unary {
                op: op.clone(),
                operand: Box::new(Self::process_expr(
                    operand,
                    live_vars,
                    borrowed,
                    locals,
                    loop_ctx,
                    dups_before,
                )),
            },
            IrExpr::StructInit { name, fields } => {
                let mut new_fields: Vec<(String, IrExpr)> = fields
                    .iter()
                    .rev()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            Self::process_expr(
                                v,
                                live_vars,
                                borrowed,
                                locals,
                                loop_ctx,
                                dups_before,
                            ),
                        )
                    })
                    .collect();
                new_fields.reverse();
                IrExpr::StructInit {
                    name: name.clone(),
                    fields: new_fields,
                }
            }
            IrExpr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let mut then_live = live_vars.clone();
                let mut new_then =
                    Self::transform_block(then_branch, &mut then_live, borrowed, locals, loop_ctx);

                let (mut new_else, else_live) = if let Some(else_b) = else_branch {
                    let mut e_live = live_vars.clone();
                    let transformed_else =
                        Self::transform_block(else_b, &mut e_live, borrowed, locals, loop_ctx);
                    (Some(transformed_else), e_live)
                } else {
                    (None, live_vars.clone())
                };

                // Inyección de Drop por rama (Perceus):
                // Si una variable solo está viva en una rama, se libera al entrar en la otra.
                let mut drops_for_then: Vec<String> = else_live
                    .difference(&then_live)
                    .filter(|v| !borrowed.contains(*v))
                    .cloned()
                    .collect();
                drops_for_then.sort();
                if !drops_for_then.is_empty() {
                    let mut prefixed: Vec<IrStmt> =
                        drops_for_then.into_iter().map(IrStmt::Drop).collect();
                    prefixed.extend(new_then);
                    new_then = prefixed;
                }

                let mut drops_for_else: Vec<String> = then_live
                    .difference(&else_live)
                    .filter(|v| !borrowed.contains(*v))
                    .cloned()
                    .collect();
                drops_for_else.sort();
                if !drops_for_else.is_empty() {
                    let mut prefixed: Vec<IrStmt> =
                        drops_for_else.into_iter().map(IrStmt::Drop).collect();
                    if let Some(existing_else) = new_else {
                        prefixed.extend(existing_else);
                    }
                    new_else = Some(prefixed);
                }

                let mut merged_after_branches = then_live;
                merged_after_branches.extend(else_live);

                let new_cond = Self::process_expr(
                    condition,
                    &mut merged_after_branches,
                    borrowed,
                    locals,
                    loop_ctx,
                    dups_before,
                );

                *live_vars = merged_after_branches;

                IrExpr::If {
                    condition: Box::new(new_cond),
                    then_branch: new_then,
                    else_branch: new_else,
                }
            }
            IrExpr::ListLiteral(elements) => {
                let mut new_elems: Vec<IrExpr> = elements
                    .iter()
                    .rev()
                    .map(|e| {
                        Self::process_expr(e, live_vars, borrowed, locals, loop_ctx, dups_before)
                    })
                    .collect();
                new_elems.reverse();
                IrExpr::ListLiteral(new_elems)
            }
            IrExpr::Index { base, index } => {
                let new_index =
                    Self::process_expr(index, live_vars, borrowed, locals, loop_ctx, dups_before);
                let new_base =
                    Self::process_expr(base, live_vars, borrowed, locals, loop_ctx, dups_before);
                IrExpr::Index {
                    base: Box::new(new_base),
                    index: Box::new(new_index),
                }
            }
            IrExpr::EnumInit {
                enum_name,
                variant,
                args,
            } => {
                let mut new_args: Vec<IrExpr> = args
                    .iter()
                    .rev()
                    .map(|a| {
                        Self::process_expr(a, live_vars, borrowed, locals, loop_ctx, dups_before)
                    })
                    .collect();
                new_args.reverse();
                IrExpr::EnumInit {
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    args: new_args,
                }
            }
            IrExpr::Block(stmts) => IrExpr::Block(Self::transform_block(
                stmts, live_vars, borrowed, locals, loop_ctx,
            )),
            IrExpr::Match { target, arms } => {
                let mut merged_live = HashSet::new();
                let mut new_arms = Vec::with_capacity(arms.len());

                for arm in arms {
                    let mut arm_live = live_vars.clone();
                    let mut pat_bindings = HashSet::new();
                    Self::collect_pattern_bindings(&arm.pattern, &mut pat_bindings);
                    let mut arm_locals = locals.clone();
                    arm_locals.extend(pat_bindings.iter().cloned());
                    let new_body = Self::transform_block(
                        &arm.body,
                        &mut arm_live,
                        borrowed,
                        &arm_locals,
                        loop_ctx,
                    );
                    for bound in &pat_bindings {
                        // Si la variable estaba viva fuera del match (shadowing), la conservamos
                        if !live_vars.contains(bound) {
                            arm_live.remove(bound);
                        }
                    }

                    merged_live.extend(arm_live);
                    new_arms.push(IrMatchArm {
                        pattern: arm.pattern.clone(),
                        body: new_body,
                    });
                }

                let new_target = Self::process_expr(
                    target,
                    &mut merged_live,
                    borrowed,
                    locals,
                    loop_ctx,
                    dups_before,
                );
                *live_vars = merged_live;

                IrExpr::Match {
                    target: Box::new(new_target),
                    arms: new_arms,
                }
            }
            IrExpr::Closure { fn_name, captures } => {
                for cap in captures {
                    if live_vars.contains(cap) {
                        if !borrowed.contains(cap) {
                            dups_before.push(cap.clone());
                        }
                    } else {
                        live_vars.insert(cap.clone());
                    }
                }
                IrExpr::Closure {
                    fn_name: fn_name.clone(),
                    captures: captures.clone(),
                }
            }
            other => other.clone(),
        }
    }

    fn collect_pattern_bindings(pattern: &IrPattern, out: &mut HashSet<String>) {
        match pattern {
            IrPattern::Variable(name) => {
                out.insert(name.clone());
            }
            IrPattern::Variant { subpatterns, .. } => {
                for sub in subpatterns {
                    Self::collect_pattern_bindings(sub, out);
                }
            }
            IrPattern::Wildcard | IrPattern::Literal(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::{ast::Literal, lexer, parser};
    use crate::ir::lower::LoweringContext;

    #[test]
    fn unit_perceus_inserts_move_on_last_use_and_drop_on_unused() {
        let src = r#"
fn f(x: String) -> Int {
    let unused = "drop_me"
    let y = x
    return y.length
}
"#;
        let tokens = lexer::tokenize(src).expect("lex");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        let mut ir = LoweringContext::new().lower_program(&ast);
        PerceusPass::transform_module(&mut ir);
        let body = &ir.functions[0].body;
        let has_drop_unused = body
            .iter()
            .any(|s| matches!(s, IrStmt::Drop(n) if n == "unused"));
        assert!(has_drop_unused, "Perceus must inject Drop(unused)");
    }
    #[test]
    fn direct_global_calls_are_not_tracked_as_owned_locals_across_branches() {
        let mut function = IrFunction {
            name: "main".into(),
            params: vec![],
            return_type: IrType::Unit,
            is_task: false,
            body: vec![IrStmt::Expr(IrExpr::If {
                condition: Box::new(IrExpr::Literal(Literal::Bool(true))),
                then_branch: vec![IrStmt::Expr(IrExpr::Call {
                    callee: Box::new(IrExpr::Var("global_helper".into())),
                    args: vec![],
                })],
                else_branch: Some(vec![]),
            })],
        };

        PerceusPass::transform_function(&mut function);

        let IrStmt::Expr(IrExpr::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        }) = &function.body[0]
        else {
            panic!("expected transformed if expression");
        };
        for branch in [then_branch, else_branch] {
            assert!(
                !branch
                    .iter()
                    .any(|stmt| matches!(stmt, IrStmt::Drop(name) if name == "global_helper")),
                "global function symbols must never receive ownership drops"
            );
        }
    }

    #[test]
    fn direct_local_closure_calls_remain_in_perceus_liveness() {
        let mut function = IrFunction {
            name: "main".into(),
            params: vec![],
            return_type: IrType::Unit,
            is_task: false,
            body: vec![
                IrStmt::Let {
                    name: "local_fn".into(),
                    value: IrExpr::Closure {
                        fn_name: "__closure_0".into(),
                        captures: vec![],
                    },
                },
                IrStmt::Expr(IrExpr::If {
                    condition: Box::new(IrExpr::Literal(Literal::Bool(true))),
                    then_branch: vec![IrStmt::Expr(IrExpr::Call {
                        callee: Box::new(IrExpr::Var("local_fn".into())),
                        args: vec![],
                    })],
                    else_branch: Some(vec![]),
                }),
            ],
        };

        PerceusPass::transform_function(&mut function);

        let IrStmt::Expr(IrExpr::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        }) = &function.body[1]
        else {
            panic!("expected transformed if expression");
        };
        assert!(
            then_branch.iter().any(|stmt| matches!(
                stmt,
                IrStmt::Expr(IrExpr::Call { callee, .. })
                    if matches!(&**callee, IrExpr::Var(name) if name == "local_fn")
            )),
            "local closure must remain the direct call target"
        );
        assert!(
            else_branch
                .iter()
                .any(|stmt| matches!(stmt, IrStmt::Drop(name) if name == "local_fn")),
            "the branch that does not call the local closure must release it"
        );
    }
}
