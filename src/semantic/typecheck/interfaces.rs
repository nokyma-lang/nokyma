use super::{FnSignature, TypeChecker, TypeError};
use crate::frontend::ast::*;
use std::collections::{HashMap, HashSet};

pub(crate) fn mangle_method_name(type_name: &str, method_name: &str) -> String {
    format!("{}__{}", type_name, method_name)
}

pub(crate) fn substitute_self_in_type(ty: &TypeExpr, target_type: &str) -> TypeExpr {
    match ty {
        TypeExpr::Simple {
            qualifier,
            name,
            generics,
        } => TypeExpr::Simple {
            qualifier: qualifier.clone(),
            name: if name == "Self" {
                target_type.to_string()
            } else {
                name.clone()
            },
            generics: generics
                .iter()
                .map(|g| substitute_self_in_type(g, target_type))
                .collect(),
        },
        TypeExpr::Channel(inner) => {
            TypeExpr::Channel(Box::new(substitute_self_in_type(inner, target_type)))
        }
        TypeExpr::Fn { params, ret } => TypeExpr::Fn {
            params: params
                .iter()
                .map(|p| substitute_self_in_type(p, target_type))
                .collect(),
            ret: Box::new(substitute_self_in_type(ret, target_type)),
        },
        TypeExpr::Sum(variants) => TypeExpr::Sum(
            variants
                .iter()
                .map(|v| Variant {
                    name: v.name.clone(),
                    parameters: v
                        .parameters
                        .iter()
                        .map(|p| substitute_self_in_type(p, target_type))
                        .collect(),
                })
                .collect(),
        ),
        TypeExpr::Product(fields) => TypeExpr::Product(
            fields
                .iter()
                .map(|f| FieldDecl {
                    name: f.name.clone(),
                    type_expr: substitute_self_in_type(&f.type_expr, target_type),
                    constraint: f.constraint.clone(),
                })
                .collect(),
        ),
    }
}

fn substitute_vars_in_expr(expr: &Expr, map: &HashMap<String, String>) -> Expr {
    match expr {
        Expr::Literal(l) => Expr::Literal(l.clone()),
        Expr::Tuple(elems) => Expr::Tuple(
            elems
                .iter()
                .map(|e| substitute_vars_in_expr(e, map))
                .collect(),
        ),
        Expr::Variable(name) => {
            if let Some(new_name) = map.get(name) {
                Expr::Variable(new_name.clone())
            } else {
                Expr::Variable(name.clone())
            }
        }
        Expr::NamedArg { name, value } => Expr::NamedArg {
            name: name.clone(),
            value: Box::new(substitute_vars_in_expr(value, map)),
        },
        Expr::FieldAccess { base, field } => Expr::FieldAccess {
            base: Box::new(substitute_vars_in_expr(base, map)),
            field: field.clone(),
        },
        Expr::Call {
            callee,
            type_args,
            args,
        } => Expr::Call {
            callee: Box::new(substitute_vars_in_expr(callee, map)),
            type_args: type_args.clone(),
            args: args
                .iter()
                .map(|a| substitute_vars_in_expr(a, map))
                .collect(),
        },
        Expr::Pipeline { left, right } => Expr::Pipeline {
            left: Box::new(substitute_vars_in_expr(left, map)),
            right: Box::new(substitute_vars_in_expr(right, map)),
        },
        Expr::Binary { op, left, right } => Expr::Binary {
            op: op.clone(),
            left: Box::new(substitute_vars_in_expr(left, map)),
            right: Box::new(substitute_vars_in_expr(right, map)),
        },
        Expr::Unary { op, operand } => Expr::Unary {
            op: op.clone(),
            operand: Box::new(substitute_vars_in_expr(operand, map)),
        },
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => Expr::If {
            condition: Box::new(substitute_vars_in_expr(condition, map)),
            then_branch: substitute_vars_in_block(then_branch, map),
            else_branch: else_branch
                .as_ref()
                .map(|b| substitute_vars_in_block(b, map)),
        },
        Expr::Block(b) => Expr::Block(substitute_vars_in_block(b, map)),
        Expr::StructInit { name, fields } => Expr::StructInit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), substitute_vars_in_expr(v, map)))
                .collect(),
        },
        Expr::StructUpdate { base, updates } => Expr::StructUpdate {
            base: Box::new(substitute_vars_in_expr(base, map)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), substitute_vars_in_expr(v, map)))
                .collect(),
        },
        Expr::ListLiteral(items) => Expr::ListLiteral(
            items
                .iter()
                .map(|e| substitute_vars_in_expr(e, map))
                .collect(),
        ),
        Expr::Index { base, index } => Expr::Index {
            base: Box::new(substitute_vars_in_expr(base, map)),
            index: Box::new(substitute_vars_in_expr(index, map)),
        },
        Expr::Path {
            type_name,
            member,
            args,
        } => Expr::Path {
            type_name: type_name.clone(),
            member: member.clone(),
            args: args.as_ref().map(|list| {
                list.iter()
                    .map(|a| substitute_vars_in_expr(a, map))
                    .collect()
            }),
        },
        Expr::Try(inner) => Expr::Try(Box::new(substitute_vars_in_expr(inner, map))),
        Expr::Match { target, arms } => Expr::Match {
            target: Box::new(substitute_vars_in_expr(target, map)),
            arms: arms
                .iter()
                .map(|arm| MatchArm {
                    pattern: arm.pattern.clone(),
                    body: substitute_vars_in_expr(&arm.body, map),
                })
                .collect(),
        },
        Expr::Lambda { params, body } => Expr::Lambda {
            params: params.clone(),
            body: Box::new(substitute_vars_in_expr(body, map)),
        },
    }
}

fn substitute_vars_in_block(block: &Block, map: &HashMap<String, String>) -> Block {
    Block {
        statements: block
            .statements
            .iter()
            .map(|s| Spanned {
                span: s.span.clone(),
                node: match &s.node {
                    Statement::Let {
                        name,
                        mutable,
                        type_expr,
                        value,
                    } => Statement::Let {
                        name: name.clone(),
                        mutable: *mutable,
                        type_expr: type_expr.clone(),
                        value: substitute_vars_in_expr(value, map),
                    },
                    Statement::LetTuple {
                        names,
                        mutable,
                        type_expr,
                        value,
                    } => Statement::LetTuple {
                        names: names.clone(),
                        mutable: *mutable,
                        type_expr: type_expr.clone(),
                        value: substitute_vars_in_expr(value, map),
                    },
                    Statement::Assignment { target, value } => Statement::Assignment {
                        target: target.clone(),
                        value: substitute_vars_in_expr(value, map),
                    },
                    Statement::IndexAssignment {
                        target,
                        index,
                        value,
                    } => Statement::IndexAssignment {
                        target: target.clone(),
                        index: substitute_vars_in_expr(index, map),
                        value: substitute_vars_in_expr(value, map),
                    },
                    Statement::While { condition, body } => Statement::While {
                        condition: substitute_vars_in_expr(condition, map),
                        body: substitute_vars_in_block(body, map),
                    },
                    Statement::For {
                        pattern,
                        iter,
                        body,
                    } => Statement::For {
                        pattern: pattern.clone(),
                        iter: match iter {
                            ForIter::Expr(e) => ForIter::Expr(substitute_vars_in_expr(e, map)),
                            ForIter::Range {
                                start,
                                end,
                                inclusive,
                            } => ForIter::Range {
                                start: substitute_vars_in_expr(start, map),
                                end: substitute_vars_in_expr(end, map),
                                inclusive: *inclusive,
                            },
                        },
                        body: substitute_vars_in_block(body, map),
                    },
                    Statement::Break => Statement::Break,
                    Statement::Continue => Statement::Continue,
                    Statement::Expr(e) => Statement::Expr(substitute_vars_in_expr(e, map)),
                    Statement::Sync(b) => Statement::Sync(substitute_vars_in_block(b, map)),
                    Statement::Return(opt) => {
                        Statement::Return(opt.as_ref().map(|e| substitute_vars_in_expr(e, map)))
                    }
                    Statement::Spawn(e) => Statement::Spawn(substitute_vars_in_expr(e, map)),
                },
            })
            .collect(),
    }
}

/// Materializa un método de `impl` sustituyendo `Self -> target_type` y heredando
/// todos los contratos `requires` / `ensures` definidos en la `interface` (si aplica).
pub(crate) fn materialize_impl_method(
    imp: &ImplDecl,
    method: &FnDecl,
    iface_method: Option<&InterfaceMethod>,
) -> FnDecl {
    let params: Vec<Param> = method
        .params
        .iter()
        .map(|p| Param {
            qualifier: p.qualifier.clone(),
            name: p.name.clone(),
            type_expr: substitute_self_in_type(&p.type_expr, &imp.target_type),
            default_value: p.default_value.clone(),
        })
        .collect();

    let return_type = method
        .return_type
        .as_ref()
        .map(|rt| substitute_self_in_type(rt, &imp.target_type));

    let mut contracts = Vec::new();
    if let Some(im) = iface_method {
        let mut rename_map = HashMap::new();
        for (iface_p, impl_p) in im.params.iter().zip(method.params.iter()) {
            if iface_p.name != impl_p.name {
                rename_map.insert(iface_p.name.clone(), impl_p.name.clone());
            }
        }
        for c in &im.contracts {
            match c {
                ContractClause::Requires(e) => {
                    contracts.push(ContractClause::Requires(substitute_vars_in_expr(
                        e,
                        &rename_map,
                    )));
                }
                ContractClause::Ensures(e) => {
                    contracts.push(ContractClause::Ensures(substitute_vars_in_expr(
                        e,
                        &rename_map,
                    )));
                }
            }
        }
    }
    contracts.extend(method.contracts.clone());

    FnDecl {
        docs: method.docs.clone(),
        name: mangle_method_name(&imp.target_type, &method.name),
        generics: method.generics.clone(),
        generic_bounds: method.generic_bounds.clone(),
        params,
        return_type,
        contracts,
        body: method.body.clone(),
    }
}

impl TypeChecker {
    pub(super) fn register_interface(
        &mut self,
        iface: &InterfaceDecl,
        span: &Span,
    ) -> Result<(), TypeError> {
        if self.interfaces.contains_key(&iface.name) {
            return Err(TypeError {
                message: format!("La interfaz '{}' ya fue declarada.", iface.name),
                span: span.clone(),
            });
        }
        let mut seen = HashSet::new();
        for m in &iface.methods {
            if !seen.insert(m.name.clone()) {
                return Err(TypeError {
                    message: format!(
                        "Método duplicado '{}' en la interfaz '{}'.",
                        m.name, iface.name
                    ),
                    span: span.clone(),
                });
            }
        }
        self.interfaces.insert(iface.name.clone(), iface.clone());
        Ok(())
    }

    pub(super) fn register_and_validate_impl(
        &mut self,
        imp: &ImplDecl,
        span: &Span,
    ) -> Result<Vec<FnDecl>, TypeError> {
        // Verificar que el tipo destino existe (struct, enum, tipo refinado o primitivo conocido)
        let target_exists = self.structs.contains_key(&imp.target_type)
            || self.enums.contains_key(&imp.target_type)
            || self.refined_types.contains_key(&imp.target_type)
            || crate::stdlib::builtin_opaque_types().contains(&imp.target_type.as_str())
            || matches!(
                imp.target_type.as_str(),
                "Int" | "Float" | "Bool" | "String" | "Tensor"
            );

        if !target_exists {
            return Err(TypeError {
                message: format!(
                    "No se puede implementar métodos para el tipo no declarado '{}'.",
                    imp.target_type
                ),
                span: span.clone(),
            });
        }

        let iface_decl = if let Some(ref iface_name) = imp.interface_name {
            let key = (iface_name.clone(), imp.target_type.clone());
            if !self.implemented_interfaces.insert(key) {
                return Err(TypeError {
                    message: format!(
                        "La interfaz '{}' ya fue implementada para '{}'.",
                        iface_name, imp.target_type
                    ),
                    span: span.clone(),
                });
            }
            let found = self
                .interfaces
                .get(iface_name)
                .cloned()
                .ok_or_else(|| TypeError {
                    message: format!("Interfaz no declarada: '{}'.", iface_name),
                    span: span.clone(),
                })?;
            Some(found)
        } else {
            None
        };

        // Si es un `impl Interface for Target`, verificar cobertura exacta de métodos y firmas
        if let Some(ref iface) = iface_decl {
            for req_m in &iface.methods {
                let impl_m = imp
                    .methods
                    .iter()
                    .find(|m| m.name == req_m.name)
                    .ok_or_else(|| TypeError {
                        message: format!(
                            "Falta implementar el método '{}' requerido por la interfaz '{}' en '{}'.",
                            req_m.name, iface.name, imp.target_type
                        ),
                        span: span.clone(),
                    })?;

                self.verify_method_matches_interface(iface, req_m, impl_m, &imp.target_type, span)?;
            }

            for impl_m in &imp.methods {
                if !iface.methods.iter().any(|rm| rm.name == impl_m.name) {
                    return Err(TypeError {
                        message: format!(
                            "El método '{}' no pertenece a la interfaz '{}'.",
                            impl_m.name, iface.name
                        ),
                        span: span.clone(),
                    });
                }
            }
        }

        // Materializar y registrar cada método bajo `Target__metodo`
        let mut materialized = Vec::with_capacity(imp.methods.len());
        for method in &imp.methods {
            let iface_method = iface_decl
                .as_ref()
                .and_then(|iface| iface.methods.iter().find(|m| m.name == method.name));
            let mat_fn = materialize_impl_method(imp, method, iface_method);

            if self.functions.contains_key(&mat_fn.name) {
                return Err(TypeError {
                    message: format!(
                        "El método '{}' ya está definido para el tipo '{}'.",
                        method.name, imp.target_type
                    ),
                    span: span.clone(),
                });
            }

            let params = Self::collect_param_types(&mat_fn.params);
            let return_type = mat_fn
                .return_type
                .clone()
                .unwrap_or_else(|| Self::simple_type("Unit"));

            self.functions.insert(
                mat_fn.name.clone(),
                FnSignature {
                    generics: mat_fn.generics.clone(),
                    generic_bounds: mat_fn.generic_bounds.clone(),
                    params,
                    return_type,
                },
            );
            materialized.push(mat_fn);
        }

        Ok(materialized)
    }

    fn verify_method_matches_interface(
        &self,
        iface: &InterfaceDecl,
        req_m: &InterfaceMethod,
        impl_m: &FnDecl,
        target_type: &str,
        span: &Span,
    ) -> Result<(), TypeError> {
        if impl_m.params.len() != req_m.params.len() {
            return Err(TypeError {
                message: format!(
                    "Firma incompatible en '{}::{}' para interfaz '{}': se esperaban {} parámetros, se encontraron {}.",
                    target_type,
                    req_m.name,
                    iface.name,
                    req_m.params.len(),
                    impl_m.params.len()
                ),
                span: span.clone(),
            });
        }

        let req_params: Vec<Param> = req_m
            .params
            .iter()
            .map(|p| Param {
                qualifier: p.qualifier.clone(),
                name: p.name.clone(),
                type_expr: substitute_self_in_type(&p.type_expr, target_type),
                default_value: p.default_value.clone(),
            })
            .collect();

        let impl_params: Vec<Param> = impl_m
            .params
            .iter()
            .map(|p| Param {
                qualifier: p.qualifier.clone(),
                name: p.name.clone(),
                type_expr: substitute_self_in_type(&p.type_expr, target_type),
                default_value: p.default_value.clone(),
            })
            .collect();

        let req_types = Self::collect_param_types(&req_params);
        let impl_types = Self::collect_param_types(&impl_params);

        for (idx, (expected_ty, actual_ty)) in req_types.iter().zip(impl_types.iter()).enumerate() {
            if Self::extract_qualifier(expected_ty) != Self::extract_qualifier(actual_ty)
                || !self.same_type_structure(expected_ty, actual_ty)
            {
                return Err(TypeError {
                    message: format!(
                        "Tipo o calificador lineal incompatible en parámetro {} de '{}::{}' (interfaz '{}'): se esperaba {:?}, se encontró {:?}.",
                        idx + 1,
                        target_type,
                        req_m.name,
                        iface.name,
                        expected_ty,
                        actual_ty
                    ),
                    span: span.clone(),
                });
            }
        }

        let req_ret = req_m
            .return_type
            .as_ref()
            .map(|t| substitute_self_in_type(t, target_type))
            .unwrap_or_else(|| Self::simple_type("Unit"));
        let impl_ret = impl_m
            .return_type
            .as_ref()
            .map(|t| substitute_self_in_type(t, target_type))
            .unwrap_or_else(|| Self::simple_type("Unit"));

        if Self::extract_qualifier(&req_ret) != Self::extract_qualifier(&impl_ret)
            || !self.same_type_structure(&req_ret, &impl_ret)
        {
            return Err(TypeError {
                message: format!(
                    "Tipo de retorno incompatible en '{}::{}' (interfaz '{}'): se esperaba {:?}, se encontró {:?}.",
                    target_type, req_m.name, iface.name, req_ret, impl_ret
                ),
                span: span.clone(),
            });
        }

        Ok(())
    }

    fn extract_qualifier(ty: &TypeExpr) -> Option<LinearQualifier> {
        match ty {
            TypeExpr::Simple { qualifier, .. } => qualifier.clone(),
            _ => None,
        }
    }

    fn same_type_structure(&self, a: &TypeExpr, b: &TypeExpr) -> bool {
        let ra = self.resolve_base_type(a);
        let rb = self.resolve_base_type(b);
        match (ra, rb) {
            (
                TypeExpr::Simple {
                    name: na,
                    generics: ga,
                    ..
                },
                TypeExpr::Simple {
                    name: nb,
                    generics: gb,
                    ..
                },
            ) => {
                na == nb
                    && ga.len() == gb.len()
                    && ga
                        .iter()
                        .zip(gb.iter())
                        .all(|(x, y)| self.same_type_structure(x, y))
            }
            (TypeExpr::Channel(ia), TypeExpr::Channel(ib)) => self.same_type_structure(&ia, &ib),
            (other_a, other_b) => other_a == other_b,
        }
    }
}
