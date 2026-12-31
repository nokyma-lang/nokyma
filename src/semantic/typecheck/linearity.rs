use super::expr::ArgumentProvenance;
use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::{HashMap, HashSet};

impl TypeChecker {
    /// Verifica si un tipo lleva el calificador lineal `unique`.
    pub(super) fn is_unique_type(ty: &TypeExpr) -> bool {
        match ty {
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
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

    fn place_root_name(expr: &Expr) -> Option<&str> {
        match expr {
            Expr::Variable(name) => Some(name),
            Expr::FieldAccess { base, .. } | Expr::Index { base, .. } => {
                Self::place_root_name(base)
            }
            _ => None,
        }
    }

    /// Consume una proyección completa solo cuando el tipo inferido es unique.
    /// En v1, si la raíz contiene identidad, mover cualquier proyección consume la raíz.
    pub(super) fn consume_expr_if_unique_typed(
        &self,
        expr: &Expr,
        actual_type: &TypeExpr,
        env: &mut HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        if !Self::is_unique_type(actual_type) {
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
        if !Self::is_unique_type(&binding.ty) && !self.identity_class(&binding.ty).may_alias() {
            return Ok(());
        }
        let borrowed_root = matches!(
            &binding.ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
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
        binding.moved = true;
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
            Expr::Call { callee, args, .. } => {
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
            Expr::StructUpdate { base, updates } => {
                self.consume_spawn_captures(base, env, span)?;
                for (_, val) in updates {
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
            Expr::Path {
                args: Some(args), ..
            } => {
                for a in args {
                    self.consume_spawn_captures(a, env, span)?;
                }
            }
            Expr::Try(inner) => self.consume_spawn_captures(inner, env, span)?,
            Expr::Lambda { params, body } => {
                let bound: Vec<&str> = params.iter().map(|p| p.name.as_str()).collect();
                self.consume_spawn_captures_excluding(body, env, &bound, span)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn consume_spawn_captures_excluding(
        &self,
        expr: &Expr,
        env: &mut HashMap<String, VarBinding>,
        bound: &[&str],
        span: &Span,
    ) -> Result<(), TypeError> {
        match expr {
            Expr::Variable(name) => {
                if !bound.contains(&name.as_str()) {
                    self.consume_expr_if_unique(expr, env, span)?;
                }
            }
            Expr::Pipeline { left, right } => {
                self.consume_spawn_captures_excluding(left, env, bound, span)?;
                self.consume_spawn_captures_excluding(right, env, bound, span)?;
            }
            Expr::Call { callee, args, .. } => {
                self.consume_spawn_captures_excluding(callee, env, bound, span)?;
                for arg in args {
                    self.consume_spawn_captures_excluding(arg, env, bound, span)?;
                }
            }
            Expr::FieldAccess { base, .. } => {
                self.consume_spawn_captures_excluding(base, env, bound, span)?
            }
            Expr::Binary { left, right, .. } => {
                self.consume_spawn_captures_excluding(left, env, bound, span)?;
                self.consume_spawn_captures_excluding(right, env, bound, span)?;
            }
            Expr::Unary { operand, .. } => {
                self.consume_spawn_captures_excluding(operand, env, bound, span)?
            }
            Expr::StructInit { fields, .. } => {
                for (_, val) in fields {
                    self.consume_spawn_captures_excluding(val, env, bound, span)?;
                }
            }
            Expr::StructUpdate { base, updates } => {
                self.consume_spawn_captures_excluding(base, env, bound, span)?;
                for (_, val) in updates {
                    self.consume_spawn_captures_excluding(val, env, bound, span)?;
                }
            }
            Expr::ListLiteral(elems) => {
                for e in elems {
                    self.consume_spawn_captures_excluding(e, env, bound, span)?;
                }
            }
            Expr::Index { base, index } => {
                self.consume_spawn_captures_excluding(base, env, bound, span)?;
                self.consume_spawn_captures_excluding(index, env, bound, span)?;
            }
            Expr::Path {
                args: Some(args), ..
            } => {
                for a in args {
                    self.consume_spawn_captures_excluding(a, env, bound, span)?;
                }
            }
            Expr::Try(inner) => self.consume_spawn_captures_excluding(inner, env, bound, span)?,
            Expr::Lambda { params, body } => {
                let mut inner_bound = bound.to_vec();
                for p in params {
                    inner_bound.push(p.name.as_str());
                }
                self.consume_spawn_captures_excluding(body, env, &inner_bound, span)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Detects expressions that derive identity-bearing values from a borrowed binding.
    /// Such values cannot be materialized locally unless the expression is proven Fresh.
    pub(super) fn expr_uses_borrowed_binding(
        &self,
        expr: &Expr,
        env: &HashMap<String, VarBinding>,
    ) -> bool {
        let mut bound = HashSet::new();
        self.expr_uses_borrowed_binding_inner(expr, env, &mut bound)
    }

    fn expr_uses_borrowed_binding_inner(
        &self,
        expr: &Expr,
        env: &HashMap<String, VarBinding>,
        bound: &mut HashSet<String>,
    ) -> bool {
        match expr {
            Expr::Variable(name) => {
                !bound.contains(name)
                    && env
                        .get(name)
                        .is_some_and(|binding| Self::contains_borrow_type(&binding.ty))
            }
            Expr::Tuple(items) => items
                .iter()
                .any(|item| self.expr_uses_borrowed_binding_inner(item, env, bound)),
            Expr::Call { callee, args, .. } => {
                self.expr_uses_borrowed_binding_inner(callee, env, bound)
                    || args
                        .iter()
                        .any(|arg| self.expr_uses_borrowed_binding_inner(arg, env, bound))
            }
            Expr::FieldAccess { base, .. } => {
                self.expr_uses_borrowed_binding_inner(base, env, bound)
            }
            Expr::Pipeline { left, right } | Expr::Binary { left, right, .. } => {
                self.expr_uses_borrowed_binding_inner(left, env, bound)
                    || self.expr_uses_borrowed_binding_inner(right, env, bound)
            }
            Expr::Match { target, arms } => {
                if self.expr_uses_borrowed_binding_inner(target, env, bound) {
                    return true;
                }
                arms.iter().any(|arm| {
                    let mut arm_bound = bound.clone();
                    Self::collect_pattern_names(&arm.pattern, &mut arm_bound);
                    self.expr_uses_borrowed_binding_inner(&arm.body, env, &mut arm_bound)
                })
            }
            Expr::Unary { operand, .. } | Expr::Try(operand) => {
                self.expr_uses_borrowed_binding_inner(operand, env, bound)
            }
            Expr::Block(block) => self.block_uses_borrowed_binding(block, env, bound),
            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.expr_uses_borrowed_binding_inner(condition, env, bound)
                    || self.block_uses_borrowed_binding(then_branch, env, &mut bound.clone())
                    || else_branch.as_ref().is_some_and(|block| {
                        self.block_uses_borrowed_binding(block, env, &mut bound.clone())
                    })
            }
            Expr::StructInit { fields, .. } => fields
                .iter()
                .any(|(_, value)| self.expr_uses_borrowed_binding_inner(value, env, bound)),
            Expr::StructUpdate { base, updates } => {
                self.expr_uses_borrowed_binding_inner(base, env, bound)
                    || updates
                        .iter()
                        .any(|(_, value)| self.expr_uses_borrowed_binding_inner(value, env, bound))
            }
            Expr::ListLiteral(elements) => elements
                .iter()
                .any(|element| self.expr_uses_borrowed_binding_inner(element, env, bound)),
            Expr::Index { base, index } => {
                self.expr_uses_borrowed_binding_inner(base, env, bound)
                    || self.expr_uses_borrowed_binding_inner(index, env, bound)
            }
            Expr::Path {
                args: Some(args), ..
            } => args
                .iter()
                .any(|arg| self.expr_uses_borrowed_binding_inner(arg, env, bound)),
            Expr::Lambda { params, body } => {
                let mut lambda_bound = bound.clone();
                for param in params {
                    lambda_bound.insert(param.name.clone());
                }
                self.expr_uses_borrowed_binding_inner(body, env, &mut lambda_bound)
            }
            Expr::NamedArg { value, .. } => {
                self.expr_uses_borrowed_binding_inner(value, env, bound)
            }
            Expr::Literal(_) | Expr::Path { args: None, .. } => false,
        }
    }

    fn block_uses_borrowed_binding(
        &self,
        block: &Block,
        env: &HashMap<String, VarBinding>,
        bound: &mut HashSet<String>,
    ) -> bool {
        let mut local_bound = bound.clone();
        for statement in &block.statements {
            let uses_borrowed = match &statement.node {
                Statement::Let { name, value, .. } => {
                    let uses = self.expr_uses_borrowed_binding_inner(value, env, &mut local_bound);
                    local_bound.insert(name.clone());
                    uses
                }
                Statement::LetTuple { names, value, .. } => {
                    let uses = self.expr_uses_borrowed_binding_inner(value, env, &mut local_bound);
                    for n in names {
                        if n != "_" {
                            local_bound.insert(n.clone());
                        }
                    }
                    uses
                }
                Statement::Assignment { value, .. }
                | Statement::Expr(value)
                | Statement::Return(Some(value))
                | Statement::Spawn(value) => {
                    self.expr_uses_borrowed_binding_inner(value, env, &mut local_bound)
                }
                Statement::IndexAssignment { index, value, .. } => {
                    self.expr_uses_borrowed_binding_inner(index, env, &mut local_bound)
                        || self.expr_uses_borrowed_binding_inner(value, env, &mut local_bound)
                }
                Statement::Sync(inner) => {
                    self.block_uses_borrowed_binding(inner, env, &mut local_bound.clone())
                }
                Statement::While { condition, body } => {
                    self.expr_uses_borrowed_binding_inner(condition, env, &mut local_bound)
                        || self.block_uses_borrowed_binding(body, env, &mut local_bound.clone())
                }
                Statement::For {
                    pattern,
                    iter,
                    body,
                } => {
                    let iter_uses = match iter {
                        ForIter::Expr(e) => {
                            self.expr_uses_borrowed_binding_inner(e, env, &mut local_bound)
                        }
                        ForIter::Range { start, end, .. } => {
                            self.expr_uses_borrowed_binding_inner(start, env, &mut local_bound)
                                || self.expr_uses_borrowed_binding_inner(end, env, &mut local_bound)
                        }
                    };
                    let mut for_bound = local_bound.clone();
                    match pattern {
                        ForPattern::Ident(n) => {
                            for_bound.insert(n.clone());
                        }
                        ForPattern::Tuple(k, v) => {
                            for_bound.insert(k.clone());
                            for_bound.insert(v.clone());
                        }
                    }
                    iter_uses || self.block_uses_borrowed_binding(body, env, &mut for_bound)
                }
                Statement::Return(None) | Statement::Break | Statement::Continue => false,
            };
            if uses_borrowed {
                return true;
            }
        }
        false
    }

    pub(super) fn expression_is_borrowed_identity(
        &self,
        expr: &Expr,
        ty: &TypeExpr,
        env: &HashMap<String, VarBinding>,
    ) -> bool {
        if !self.expr_uses_borrowed_binding(expr, env) || !self.identity_class(ty).may_alias() {
            return false;
        }

        // These constructors validate each stored field/element before producing the container.
        if matches!(
            expr,
            Expr::StructInit { .. }
                | Expr::StructUpdate { .. }
                | Expr::ListLiteral(_)
                | Expr::Path { args: Some(_), .. }
        ) {
            return false;
        }

        match self.argument_provenance(expr, ty, env, false) {
            ArgumentProvenance::Place(path) => env
                .values()
                .find(|binding| binding.id == path.root)
                .is_some_and(|binding| Self::contains_borrow_type(&binding.ty)),
            ArgumentProvenance::Unknown | ArgumentProvenance::Consumed => true,
            ArgumentProvenance::Fresh | ArgumentProvenance::None => false,
        }
    }

    fn collect_pattern_names(pattern: &Pattern, bound: &mut HashSet<String>) {
        match pattern {
            Pattern::Variable(name) => {
                bound.insert(name.clone());
            }
            Pattern::Variant { subpatterns, .. } => {
                for pattern in subpatterns {
                    Self::collect_pattern_names(pattern, bound);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) => {}
        }
    }

    /// Prohibe que un closure reutilizable capture variables `unique` del entorno exterior.
    pub(super) fn forbid_unique_captures_in_lambda(
        &self,
        expr: &Expr,
        outer_env: &HashMap<String, VarBinding>,
        bound: &[&str],
        span: &Span,
    ) -> Result<(), TypeError> {
        match expr {
            Expr::Variable(name) => {
                if !bound.contains(&name.as_str())
                    && let Some(binding) = outer_env.get(name)
                {
                    if Self::is_unique_type(&binding.ty) {
                        return Err(TypeError {
                            message: format!(
                                "Error de linealidad: el closure no puede capturar la variable 'unique' '{}' porque un closure puede invocarse múltiples veces.",
                                name
                            ),
                            span: span.clone(),
                        });
                    }
                    if matches!(
                        binding.ty,
                        TypeExpr::Simple {
                            qualifier: Some(
                                LinearQualifier::Borrow | LinearQualifier::MutableBorrow
                            ),
                            ..
                        }
                    ) {
                        return Err(TypeError {
                            message: format!(
                                "Error de ownership: el closure no puede capturar la referencia prestada ('borrow') '{}' porque puede escapar de su ámbito.",
                                name
                            ),
                            span: span.clone(),
                        });
                    }
                }
            }
            Expr::Pipeline { left, right } | Expr::Binary { left, right, .. } => {
                self.forbid_unique_captures_in_lambda(left, outer_env, bound, span)?;
                self.forbid_unique_captures_in_lambda(right, outer_env, bound, span)?;
            }
            Expr::Call { callee, args, .. } => {
                self.forbid_unique_captures_in_lambda(callee, outer_env, bound, span)?;
                for a in args {
                    self.forbid_unique_captures_in_lambda(a, outer_env, bound, span)?;
                }
            }
            Expr::FieldAccess { base, .. } => {
                self.forbid_unique_captures_in_lambda(base, outer_env, bound, span)?;
            }
            Expr::Unary { operand, .. } | Expr::Try(operand) => {
                self.forbid_unique_captures_in_lambda(operand, outer_env, bound, span)?;
            }
            Expr::StructInit { fields, .. } => {
                for (_, v) in fields {
                    self.forbid_unique_captures_in_lambda(v, outer_env, bound, span)?;
                }
            }
            Expr::StructUpdate { base, updates } => {
                self.forbid_unique_captures_in_lambda(base, outer_env, bound, span)?;
                for (_, v) in updates {
                    self.forbid_unique_captures_in_lambda(v, outer_env, bound, span)?;
                }
            }
            Expr::ListLiteral(elems) => {
                for e in elems {
                    self.forbid_unique_captures_in_lambda(e, outer_env, bound, span)?;
                }
            }
            Expr::Index { base, index } => {
                self.forbid_unique_captures_in_lambda(base, outer_env, bound, span)?;
                self.forbid_unique_captures_in_lambda(index, outer_env, bound, span)?;
            }
            Expr::Path {
                args: Some(args), ..
            } => {
                for a in args {
                    self.forbid_unique_captures_in_lambda(a, outer_env, bound, span)?;
                }
            }
            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.forbid_unique_captures_in_lambda(condition, outer_env, bound, span)?;
                self.forbid_unique_captures_in_block(then_branch, outer_env, bound)?;
                if let Some(eb) = else_branch {
                    self.forbid_unique_captures_in_block(eb, outer_env, bound)?;
                }
            }
            Expr::Match { target, arms } => {
                self.forbid_unique_captures_in_lambda(target, outer_env, bound, span)?;
                for arm in arms {
                    self.forbid_unique_captures_in_lambda(&arm.body, outer_env, bound, span)?;
                }
            }
            Expr::Block(b) => self.forbid_unique_captures_in_block(b, outer_env, bound)?,
            Expr::Lambda { params, body } => {
                let mut inner_bound = bound.to_vec();
                for p in params {
                    inner_bound.push(p.name.as_str());
                }
                self.forbid_unique_captures_in_lambda(body, outer_env, &inner_bound, span)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn forbid_unique_captures_in_block(
        &self,
        block: &Block,
        outer_env: &HashMap<String, VarBinding>,
        bound: &[&str],
    ) -> Result<(), TypeError> {
        let mut local_bound: Vec<&str> = bound.to_vec();
        for stmt in &block.statements {
            match &stmt.node {
                Statement::Let { name, value, .. } => {
                    self.forbid_unique_captures_in_lambda(
                        value,
                        outer_env,
                        &local_bound,
                        &stmt.span,
                    )?;
                    local_bound.push(name.as_str());
                }
                Statement::LetTuple { names, value, .. } => {
                    self.forbid_unique_captures_in_lambda(
                        value,
                        outer_env,
                        &local_bound,
                        &stmt.span,
                    )?;
                    for n in names {
                        if n != "_" {
                            local_bound.push(n.as_str());
                        }
                    }
                }
                Statement::Expr(e)
                | Statement::Assignment { value: e, .. }
                | Statement::Return(Some(e))
                | Statement::Spawn(e) => {
                    self.forbid_unique_captures_in_lambda(e, outer_env, &local_bound, &stmt.span)?;
                }
                Statement::IndexAssignment { index, value, .. } => {
                    self.forbid_unique_captures_in_lambda(
                        index,
                        outer_env,
                        &local_bound,
                        &stmt.span,
                    )?;
                    self.forbid_unique_captures_in_lambda(
                        value,
                        outer_env,
                        &local_bound,
                        &stmt.span,
                    )?;
                }
                Statement::Sync(b) => {
                    self.forbid_unique_captures_in_block(b, outer_env, &local_bound)?;
                }
                Statement::While { condition, body } => {
                    self.forbid_unique_captures_in_lambda(
                        condition,
                        outer_env,
                        &local_bound,
                        &stmt.span,
                    )?;
                    self.forbid_unique_captures_in_block(body, outer_env, &local_bound)?;
                }
                Statement::For {
                    pattern,
                    iter,
                    body,
                } => {
                    match iter {
                        ForIter::Expr(e) => {
                            self.forbid_unique_captures_in_lambda(
                                e,
                                outer_env,
                                &local_bound,
                                &stmt.span,
                            )?;
                        }
                        ForIter::Range { start, end, .. } => {
                            self.forbid_unique_captures_in_lambda(
                                start,
                                outer_env,
                                &local_bound,
                                &stmt.span,
                            )?;
                            self.forbid_unique_captures_in_lambda(
                                end,
                                outer_env,
                                &local_bound,
                                &stmt.span,
                            )?;
                        }
                    }
                    let mut for_bound = local_bound.clone();
                    match pattern {
                        ForPattern::Ident(n) => for_bound.push(n.as_str()),
                        ForPattern::Tuple(k, v) => {
                            for_bound.push(k.as_str());
                            for_bound.push(v.as_str());
                        }
                    }
                    self.forbid_unique_captures_in_block(body, outer_env, &for_bound)?;
                }
                Statement::Return(None) | Statement::Break | Statement::Continue => {}
            }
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
            if !before_binding.moved
                && let Some(after_binding) = after.get(name)
                && after_binding.id == before_binding.id
                && after_binding.moved
            {
                return Err(TypeError {
                    message: format!(
                        "Error de linealidad: la variable '{}' (unique) se consume dentro de un bucle 'while' y no estaría disponible en la siguiente iteración.",
                        name
                    ),
                    span: span.clone(),
                });
            }
        }
        Ok(())
    }

    /// Propaga el estado `moved` desde ramas de control (`if`/ `else` o `match`) hacia el entorno padre.
    pub(super) fn merge_branch_moves(
        parent: &mut HashMap<String, VarBinding>,
        branches: &[(&HashMap<String, VarBinding>, bool)],
    ) {
        for (name, binding) in parent.iter_mut() {
            if binding.moved {
                continue;
            }
            for (branch_env, diverges) in branches {
                if !diverges
                    && let Some(b) = branch_env.get(name)
                    && b.id == binding.id
                    && b.moved
                {
                    binding.moved = true;
                    break;
                }
            }
        }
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
