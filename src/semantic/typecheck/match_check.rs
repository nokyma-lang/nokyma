use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::{HashMap, HashSet};

impl TypeChecker {
    pub(super) fn check_match(
        &self,
        target: &Expr,
        arms: &[MatchArm],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        if arms.is_empty() {
            return Err(TypeError {
                message: "Un bloque 'match' debe tener al menos una rama.".into(),
                span: span.clone(),
            });
        }

        let raw_target_ty = self.infer_expr(target, env, fn_return_type, loop_depth, span)?;
        if self.identity_class(&raw_target_ty).may_alias()
            && self.expr_uses_borrowed_binding(target, env)
            && !matches!(
                self.argument_provenance(target, &raw_target_ty, env, false),
                super::ArgumentProvenance::Fresh
            )
        {
            return Err(TypeError {
                message: "Error de ownership: no se puede desestructurar con 'match' un recurso derivado de un préstamo; la v1 conserva la identidad solo a través de llamadas directas.".into(),
                span: span.clone(),
            });
        }
        // Matching transfers ownership of a linear scrutinee into its selected pattern.
        // Consume before cloning branch environments so no arm can leave the container reusable.
        if Self::is_unique_type(&raw_target_ty) {
            self.consume_expr_if_unique_typed(target, &raw_target_ty, env, span)?;
        }
        let target_ty = self.resolve_base_type(&raw_target_ty);
        let target_name = match &target_ty {
            TypeExpr::Simple { name, .. } => name.clone(),
            _ => "Complex".into(),
        };

        let mut covered_variants: HashSet<String> = HashSet::new();
        let mut has_catch_all = false;
        let mut seen_true = false;
        let mut seen_false = false;

        let mut expected_arm_ty: Option<TypeExpr> = None;
        let mut branch_states: Vec<(HashMap<String, VarBinding>, bool)> = Vec::new();

        for arm in arms {
            let mut arm_env = env.clone();
            self.bind_pattern(
                &arm.pattern,
                &target_ty,
                &mut arm_env,
                true,
                &mut covered_variants,
                &mut has_catch_all,
                &mut seen_true,
                &mut seen_false,
                span,
            )?;

            let (arm_ty, arm_diverges) = match &arm.body {
                Expr::Block(b) => {
                    let ty = self.check_block(b, &mut arm_env, fn_return_type, loop_depth)?;
                    (ty, Self::block_diverges(b))
                }
                other => {
                    let ty =
                        self.infer_expr(other, &mut arm_env, fn_return_type, loop_depth, span)?;
                    (ty, false)
                }
            };

            if !arm_diverges {
                if let Some(ref exp_ty) = expected_arm_ty {
                    self.expect_type(exp_ty, &arm_ty, span)?;
                } else {
                    expected_arm_ty = Some(arm_ty);
                }
            }

            branch_states.push((arm_env, arm_diverges));
        }

        let branch_refs: Vec<(&HashMap<String, VarBinding>, bool)> =
            branch_states.iter().map(|(e, d)| (e, *d)).collect();
        Self::merge_branch_moves(env, &branch_refs);

        // Validación de exhaustividad
        if !has_catch_all {
            if let Some(variants) = self.enums.get(&target_name) {
                let missing: Vec<String> = variants
                    .iter()
                    .filter(|v| !covered_variants.contains(&v.name))
                    .map(|v| v.name.clone())
                    .collect();
                if !missing.is_empty() {
                    return Err(TypeError {
                        message: format!(
                            "Match no exhaustivo sobre '{}': faltan las variantes {:?} (o un comodín '_').",
                            target_name, missing
                        ),
                        span: span.clone(),
                    });
                }
            } else if target_name == "Bool" {
                if !(seen_true && seen_false) {
                    return Err(TypeError {
                        message:
                            "Match no exhaustivo sobre 'Bool': cubre 'true' y 'false' o usa '_'."
                                .into(),
                        span: span.clone(),
                    });
                }
            } else {
                return Err(TypeError {
                    message: format!(
                        "Match no exhaustivo sobre '{}': incluye una rama comodín '_'.",
                        target_name
                    ),
                    span: span.clone(),
                });
            }
        }

        Ok(expected_arm_ty.unwrap_or_else(|| Self::simple_type("Unit")))
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_pattern(
        &self,
        pattern: &Pattern,
        expected_ty: &TypeExpr,
        arm_env: &mut HashMap<String, VarBinding>,
        is_top_level: bool,
        covered_variants: &mut HashSet<String>,
        has_catch_all: &mut bool,
        seen_true: &mut bool,
        seen_false: &mut bool,
        span: &Span,
    ) -> Result<(), TypeError> {
        match pattern {
            Pattern::Wildcard => {
                if is_top_level {
                    *has_catch_all = true;
                }
                Ok(())
            }
            Pattern::Literal(lit) => {
                let lit_ty = match lit {
                    Literal::Int(_) => Self::simple_type("Int"),
                    Literal::Float(_) => Self::simple_type("Float"),
                    Literal::String(_) => Self::simple_type("String"),
                    Literal::Bool(b) => {
                        if is_top_level {
                            if *b {
                                *seen_true = true;
                            } else {
                                *seen_false = true;
                            }
                        }
                        Self::simple_type("Bool")
                    }
                };
                self.expect_type(expected_ty, &lit_ty, span)
            }
            Pattern::Variable(name) => {
                // Si coincide con una variante unitaria (sin campos) del tipo suma esperado,
                // la tratamos como patrón de variante en lugar de variable comodín.
                if let TypeExpr::Simple {
                    name: enum_name, ..
                } = expected_ty
                    && let Some(variants) = self.enums.get(enum_name)
                    && let Some(v) = variants.iter().find(|v| &v.name == name)
                {
                    if !v.parameters.is_empty() {
                        return Err(TypeError {
                            message: format!(
                                "La variante '{}::{}' espera {} parámetros en el patrón.",
                                enum_name,
                                name,
                                v.parameters.len()
                            ),
                            span: span.clone(),
                        });
                    }
                    if is_top_level {
                        covered_variants.insert(name.clone());
                    }
                    return Ok(());
                }

                arm_env.insert(
                    name.clone(),
                    VarBinding {
                        id: self.fresh_binding_id(),
                        ty: expected_ty.clone(),
                        mutable: false,
                        moved: false,
                    },
                );
                if is_top_level {
                    *has_catch_all = true;
                }
                Ok(())
            }
            Pattern::Variant {
                enum_name,
                name,
                subpatterns,
            } => {
                let (target_enum, target_generics) = match expected_ty {
                    TypeExpr::Simple {
                        name: n, generics, ..
                    } => (n, generics),
                    _ => {
                        return Err(TypeError {
                            message: format!(
                                "No se puede hacer pattern matching de variante '{}' sobre {:?}",
                                name, expected_ty
                            ),
                            span: span.clone(),
                        });
                    }
                };

                if let Some(explicit_enum) = enum_name
                    && explicit_enum != target_enum
                {
                    return Err(TypeError {
                        message: format!(
                            "La variante '{}::{}' no corresponde al tipo '{}'.",
                            explicit_enum, name, target_enum
                        ),
                        span: span.clone(),
                    });
                }

                let variants = self.enums.get(target_enum).ok_or_else(|| TypeError {
                    message: format!("El tipo '{}' no es un tipo suma (ADT).", target_enum),
                    span: span.clone(),
                })?;

                let variant =
                    variants
                        .iter()
                        .find(|v| &v.name == name)
                        .ok_or_else(|| TypeError {
                            message: format!(
                                "La variante '{}' no existe en el tipo suma '{}'.",
                                name, target_enum
                            ),
                            span: span.clone(),
                        })?;

                if subpatterns.len() != variant.parameters.len() {
                    return Err(TypeError {
                        message: format!(
                            "La variante '{}::{}' espera {} parámetros, pero el patrón tiene {}.",
                            target_enum,
                            name,
                            variant.parameters.len(),
                            subpatterns.len()
                        ),
                        span: span.clone(),
                    });
                }

                let mut subst: HashMap<String, TypeExpr> = HashMap::new();
                if let Some(gparams) = self.enum_generics.get(target_enum) {
                    for (gp, concrete) in gparams.iter().zip(target_generics.iter()) {
                        subst.insert(gp.clone(), concrete.clone());
                    }
                }

                for (subpat, param_ty) in subpatterns.iter().zip(&variant.parameters) {
                    let resolved_ty = if subst.is_empty() {
                        param_ty.clone()
                    } else {
                        Self::substitute_type(param_ty, &subst)
                    };
                    self.bind_pattern(
                        subpat,
                        &resolved_ty,
                        arm_env,
                        false,
                        covered_variants,
                        has_catch_all,
                        seen_true,
                        seen_false,
                        span,
                    )?;
                }

                if is_top_level {
                    covered_variants.insert(name.clone());
                }
                Ok(())
            }
        }
    }
}
