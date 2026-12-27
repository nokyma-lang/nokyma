//! Phase 30 (`v1.2.0`) polymorphic stdlib primitives: typed JSON decoding/encoding,
//! numeric helpers (`abs`/`min`/`max`/`clamp`) and generic list/map helpers.
//!
//! Every arity error uses the canonical `"La función '<name>' espera <N> argumentos, pero se
//! pasaron <M>"` wording so the diagnostics layer always classifies it as `NK1004`.

use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::{HashMap, HashSet};

impl TypeChecker {
    fn arity_error(name: &str, expected: usize, got: usize, span: &Span) -> TypeError {
        TypeError {
            message: format!(
                "La función '{}' espera {} argumentos, pero se pasaron {}",
                name, expected, got
            ),
            span: span.clone(),
        }
    }

    fn generic_type(name: &str, generics: Vec<TypeExpr>) -> TypeExpr {
        TypeExpr::Simple {
            qualifier: None,
            name: name.into(),
            generics,
        }
    }

    /// Returns the element type `T` of a `List[T]` (or `Unknown` when not inferable).
    fn list_elem_type(
        &self,
        ty: &TypeExpr,
        fname: &str,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        match self.resolve_base_type(ty) {
            TypeExpr::Simple { name, generics, .. } if name == "List" => Ok(generics
                .first()
                .cloned()
                .unwrap_or_else(|| Self::simple_type("Unknown"))),
            TypeExpr::Simple { name, .. } if name == "Unknown" => Ok(Self::simple_type("Unknown")),
            other => Err(TypeError {
                message: format!(
                    "Incompatibilidad de tipos. Esperado: List[T], Encontrado: {} (en '{}')",
                    crate::i18n::type_to_string(&other),
                    fname
                ),
                span: span.clone(),
            }),
        }
    }

    /// Returns the value type `V` of a `Map[String, V]`.
    fn map_value_type(&self, ty: &TypeExpr, span: &Span) -> Result<TypeExpr, TypeError> {
        match self.resolve_base_type(ty) {
            TypeExpr::Simple { name, generics, .. } if name == "Map" => Ok(generics
                .get(1)
                .cloned()
                .unwrap_or_else(|| Self::simple_type("Unknown"))),
            TypeExpr::Simple { name, .. } if name == "Unknown" => Ok(Self::simple_type("Unknown")),
            other => Err(TypeError {
                message: format!(
                    "Incompatibilidad de tipos. Esperado: Map[String, V], Encontrado: {}",
                    crate::i18n::type_to_string(&other)
                ),
                span: span.clone(),
            }),
        }
    }

    fn numeric_name(&self, ty: &TypeExpr) -> Option<String> {
        match self.resolve_base_type(ty) {
            TypeExpr::Simple {
                qualifier: None,
                name,
                generics,
            } if generics.is_empty() && matches!(name.as_str(), "Int" | "Float" | "Unknown") => {
                Some(name)
            }
            _ => None,
        }
    }

    /// Recursively verifies that `ty` is a pure data type decodable from JSON:
    /// scalars, `Option`, `List`, `Map[String, _]`, structs, ADTs and refined aliases.
    /// Capabilities, linear handles, channels and closures are rejected.
    pub(super) fn is_json_decodable(&self, ty: &TypeExpr, visiting: &mut HashSet<String>) -> bool {
        match ty {
            TypeExpr::Simple {
                qualifier: Some(_), ..
            } => false,
            TypeExpr::Simple { name, generics, .. } => match name.as_str() {
                "Int" | "Float" | "Bool" | "String" => generics.is_empty(),
                "Option" | "List" => {
                    generics.len() == 1 && self.is_json_decodable(&generics[0], visiting)
                }
                "Map" => {
                    generics.len() == 2
                        && matches!(&generics[0], TypeExpr::Simple { name, .. } if name == "String")
                        && self.is_json_decodable(&generics[1], visiting)
                }
                _ => {
                    if visiting.contains(name) {
                        // Recursive types have no finite schema descriptor in v1.2.
                        return false;
                    }
                    if let Some(info) = self.refined_types.get(name) {
                        visiting.insert(name.clone());
                        let ok = self.is_json_decodable(&info.base_type.clone(), visiting);
                        visiting.remove(name);
                        return ok;
                    }
                    if let Some(fields) = self.structs.get(name) {
                        let gparams = self.struct_generics.get(name).cloned().unwrap_or_default();
                        if gparams.len() != generics.len() {
                            return false;
                        }
                        let subst: HashMap<String, TypeExpr> =
                            gparams.into_iter().zip(generics.iter().cloned()).collect();
                        visiting.insert(name.clone());
                        let ok = fields.iter().all(|f| {
                            self.is_json_decodable(
                                &Self::substitute_type(&f.type_expr, &subst),
                                visiting,
                            )
                        });
                        visiting.remove(name);
                        return ok;
                    }
                    if let Some(variants) = self.enums.get(name) {
                        if matches!(name.as_str(), "Result") {
                            return false;
                        }
                        let gparams = self.enum_generics.get(name).cloned().unwrap_or_default();
                        if gparams.len() != generics.len() {
                            return false;
                        }
                        let subst: HashMap<String, TypeExpr> =
                            gparams.into_iter().zip(generics.iter().cloned()).collect();
                        visiting.insert(name.clone());
                        let ok = variants.iter().all(|v| {
                            v.parameters.iter().all(|p| {
                                self.is_json_decodable(&Self::substitute_type(p, &subst), visiting)
                            })
                        });
                        visiting.remove(name);
                        return ok;
                    }
                    false
                }
            },
            TypeExpr::Product(fields) => fields
                .iter()
                .all(|f| self.is_json_decodable(&f.type_expr, visiting)),
            TypeExpr::Sum(variants) => variants.iter().all(|v| {
                v.parameters
                    .iter()
                    .all(|p| self.is_json_decodable(p, visiting))
            }),
            TypeExpr::Channel(_) | TypeExpr::Fn { .. } => false,
        }
    }

    fn infer_all(
        &self,
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<Vec<TypeExpr>, TypeError> {
        args.iter()
            .map(|a| self.infer_expr(a, env, fn_return_type, loop_depth, span))
            .collect()
    }

    /// Checks the Phase 30 polymorphic primitives. Returns `None` when `func_name` is not one.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_check_v12_builtin(
        &self,
        func_name: &str,
        type_args: &[TypeExpr],
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Option<Result<TypeExpr, TypeError>> {
        let expected_arity = match func_name {
            "json_encode" | "abs" | "hash" | "list_reverse" | "list_sort" | "list_dedup"
            | "map_values" => 1,
            "json_decode" | "min" | "max" | "list_get" | "list_concat" | "list_contains"
            | "list_index_of" | "map_get_opt" => 2,
            "clamp" | "list_slice" => 3,
            _ => return None,
        };
        if func_name != "json_decode" && !type_args.is_empty() {
            return Some(Err(TypeError {
                message: format!(
                    "La función '{}' espera 0 argumentos de tipo, pero se pasaron {}",
                    func_name,
                    type_args.len()
                ),
                span: span.clone(),
            }));
        }
        let effective_arity = if func_name == "json_decode" {
            1
        } else {
            expected_arity
        };
        if args.len() != effective_arity {
            return Some(Err(Self::arity_error(
                func_name,
                effective_arity,
                args.len(),
                span,
            )));
        }
        Some(self.check_v12_inner(
            func_name,
            type_args,
            args,
            env,
            fn_return_type,
            loop_depth,
            span,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn check_v12_inner(
        &self,
        func_name: &str,
        type_args: &[TypeExpr],
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        let tys = self.infer_all(args, env, fn_return_type, loop_depth, span)?;
        let int_t = Self::simple_type("Int");
        let bool_t = Self::simple_type("Bool");
        match func_name {
            "json_encode" => Ok(Self::simple_type("String")),
            "json_decode" => {
                if type_args.len() != 1 {
                    return Err(TypeError {
                        message: format!(
                            "La función 'json_decode' espera 1 argumentos de tipo, pero se pasaron {}. Usa json_decode[T](raw).",
                            type_args.len()
                        ),
                        span: span.clone(),
                    });
                }
                self.expect_type(&Self::simple_type("String"), &tys[0], span)?;
                let target = type_args[0].clone();
                if !self.is_json_decodable(&target, &mut HashSet::new()) {
                    return Err(TypeError {
                        message: format!(
                            "Incompatibilidad de tipos. Esperado: JsonDecodable, Encontrado: {}",
                            crate::i18n::type_to_string(&target)
                        ),
                        span: span.clone(),
                    });
                }
                Ok(Self::generic_type(
                    "Result",
                    vec![target, Self::simple_type("DecodeError")],
                ))
            }
            "hash" => {
                if self.type_satisfies_bound(&tys[0], "Hash") {
                    Ok(Self::simple_type("Int"))
                } else {
                    Err(TypeError {
                        message: format!(
                            "Restricción de trait no satisfecha en 'hash': el tipo '{}' no implementa 'Hash'",
                            crate::i18n::type_to_string(&tys[0])
                        ),
                        span: span.clone(),
                    })
                }
            }
            "abs" => match self.numeric_name(&tys[0]) {
                Some(_) => Ok(tys[0].clone()),
                None => Err(TypeError {
                    message: format!(
                        "Incompatibilidad de tipos. Esperado: Int | Float, Encontrado: {}",
                        crate::i18n::type_to_string(&tys[0])
                    ),
                    span: span.clone(),
                }),
            },
            "min" | "max" | "clamp" => {
                let first = self.numeric_name(&tys[0]).ok_or_else(|| TypeError {
                    message: format!(
                        "Incompatibilidad de tipos. Esperado: Int | Float, Encontrado: {}",
                        crate::i18n::type_to_string(&tys[0])
                    ),
                    span: span.clone(),
                })?;
                for t in &tys[1..] {
                    self.expect_type(&tys[0], t, span)?;
                }
                if first == "Unknown" {
                    return Ok(tys
                        .iter()
                        .find(|t| self.numeric_name(t).is_some_and(|n| n != "Unknown"))
                        .cloned()
                        .unwrap_or_else(|| tys[0].clone()));
                }
                Ok(tys[0].clone())
            }
            "list_get" => {
                let elem = self.list_elem_type(&tys[0], func_name, span)?;
                self.expect_type(&int_t, &tys[1], span)?;
                Ok(Self::generic_type("Option", vec![elem]))
            }
            "list_slice" => {
                self.list_elem_type(&tys[0], func_name, span)?;
                self.expect_type(&int_t, &tys[1], span)?;
                self.expect_type(&int_t, &tys[2], span)?;
                Ok(tys[0].clone())
            }
            "list_concat" => {
                self.list_elem_type(&tys[0], func_name, span)?;
                self.expect_type(&tys[0], &tys[1], span)?;
                Ok(tys[0].clone())
            }
            "list_reverse" | "list_dedup" => {
                self.list_elem_type(&tys[0], func_name, span)?;
                Ok(tys[0].clone())
            }
            "list_sort" => {
                let elem = self.list_elem_type(&tys[0], func_name, span)?;
                match self.resolve_base_type(&elem) {
                    TypeExpr::Simple { name, generics, .. }
                        if generics.is_empty()
                            && matches!(
                                name.as_str(),
                                "Int" | "Float" | "String" | "Bool" | "Unknown"
                            ) =>
                    {
                        Ok(tys[0].clone())
                    }
                    other => Err(TypeError {
                        message: format!(
                            "Incompatibilidad de tipos. Esperado: List[Int | Float | String | Bool], Encontrado: List[{}]",
                            crate::i18n::type_to_string(&other)
                        ),
                        span: span.clone(),
                    }),
                }
            }
            "list_contains" | "list_index_of" => {
                let elem = self.list_elem_type(&tys[0], func_name, span)?;
                self.expect_type(&elem, &tys[1], span)?;
                if func_name == "list_contains" {
                    Ok(bool_t)
                } else {
                    Ok(int_t)
                }
            }
            "map_get_opt" => {
                let v = self.map_value_type(&tys[0], span)?;
                self.expect_type(&Self::simple_type("String"), &tys[1], span)?;
                Ok(Self::generic_type("Option", vec![v]))
            }
            "map_values" => {
                let v = self.map_value_type(&tys[0], span)?;
                Ok(Self::generic_type("List", vec![v]))
            }
            _ => unreachable!("filtered by try_check_v12_builtin"),
        }
    }
}
