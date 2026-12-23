use super::interfaces::mangle_method_name;
use super::{PlacePath, PlaceProjection, TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::HashMap;

enum ArgumentProvenance {
    Place(PlacePath),
    Fresh,
    Unknown,
    None,
}

impl TypeChecker {
    fn is_borrow_type(ty: &TypeExpr) -> bool {
        matches!(
            ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow),
                ..
            }
        )
    }

    /// Infers and validates a complete call argument set before consuming any unique value.
    /// Generic substitutions are resolved first so inferred unique payloads participate in alias checks.
    pub(super) fn check_call_arguments(
        &self,
        arguments: &[&Expr],
        expected_types: &[TypeExpr],
        generic_params: &[String],
        precomputed_first: Option<&TypeExpr>,
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<HashMap<String, TypeExpr>, TypeError> {
        if arguments.len() != expected_types.len() {
            return Err(TypeError {
                message: format!(
                    "Número incorrecto de argumentos: esperados {}, encontrados {}",
                    expected_types.len(),
                    arguments.len()
                ),
                span: span.clone(),
            });
        }

        let mut substitutions = HashMap::new();
        let mut actual_types = Vec::with_capacity(arguments.len());
        for (index, (argument, expected)) in arguments.iter().zip(expected_types).enumerate() {
            let actual = if index == 0 {
                if let Some(precomputed) = precomputed_first {
                    precomputed.clone()
                } else {
                    self.infer_expr(argument, env, fn_return_type, loop_depth, span)?
                }
            } else {
                self.infer_expr(argument, env, fn_return_type, loop_depth, span)?
            };
            Self::unify_generic_type(expected, &actual, generic_params, &mut substitutions);
            actual_types.push(actual);
        }

        for generic in generic_params {
            substitutions
                .entry(generic.clone())
                .or_insert_with(|| Self::simple_type("Unknown"));
        }

        let resolved_expected: Vec<TypeExpr> = expected_types
            .iter()
            .map(|ty| Self::substitute_type(ty, &substitutions))
            .collect();
        self.validate_call_aliasing(arguments, &resolved_expected, env, span)?;

        for (expected, actual) in resolved_expected.iter().zip(&actual_types) {
            self.expect_type(expected, actual, span)?;
        }
        for (argument, expected) in arguments.iter().zip(&resolved_expected) {
            if Self::is_unique_type(expected) {
                self.consume_expr_if_unique(argument, env, span)?;
            }
        }

        Ok(substitutions)
    }

    /// Checks the complete argument set before any unique argument is consumed.
    /// Shared borrows may alias; a move may not overlap any other loan or move.
    pub(super) fn validate_call_aliasing(
        &self,
        arguments: &[&Expr],
        expected_types: &[TypeExpr],
        env: &HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        if arguments.len() != expected_types.len() {
            return Ok(());
        }

        let mut places = Vec::with_capacity(arguments.len());
        for (argument, expected) in arguments.iter().zip(expected_types) {
            let argument = *argument;
            let mode = if Self::is_borrow_type(expected) {
                1_u8 // shared loan
            } else if Self::is_unique_type(expected) {
                2_u8 // ownership move
            } else {
                0_u8
            };
            let provenance = if mode == 0
                || !self.identity_class(expected).may_alias()
            {
                ArgumentProvenance::None
            } else if let Some(path) = self.place_path(argument, env) {
                let root_ty = env
                    .values()
                    .find(|binding| binding.id == path.root)
                    .map(|binding| binding.ty.clone());
                if root_ty.is_some_and(|ty| self.identity_class(&ty).may_alias()) {
                    ArgumentProvenance::Place(path)
                } else {
                    ArgumentProvenance::None
                }
            } else {
                match argument {
                    Expr::Call { callee, .. }
                        if matches!(
                            &**callee,
                            Expr::Variable(name)
                                if matches!(
                                    name.as_str(),
                                    "pg_begin"
                                        | "kv_begin"
                                        | "queue_open"
                                        | "mongo_connect"
                                        | "tcp_connect"
                                        | "http_listen"
                                        | "matrix_zeros"
                                )
                        ) =>
                    {
                        ArgumentProvenance::Fresh
                    }
                    Expr::Path { args: None, .. } => ArgumentProvenance::Fresh,
                    Expr::Literal(_) => ArgumentProvenance::None,
                    _ => ArgumentProvenance::Unknown,
                }
            };
            places.push((provenance, mode));
        }

        for left in 0..places.len() {
            for right in (left + 1)..places.len() {
                let overlaps = match (&places[left].0, &places[right].0) {
                    (ArgumentProvenance::Place(a), ArgumentProvenance::Place(b)) => {
                        a.overlaps(b)
                    }
                    (ArgumentProvenance::Unknown, ArgumentProvenance::Place(_))
                    | (ArgumentProvenance::Place(_), ArgumentProvenance::Unknown)
                    | (ArgumentProvenance::Unknown, ArgumentProvenance::Unknown) => true,
                    _ => false,
                };
                if overlaps && (places[left].1 == 2 || places[right].1 == 2) {
                    return Err(TypeError {
                        message: "Conflicto de ownership: la misma raíz de recurso no puede moverse y prestarse, ni moverse dos veces, en una misma llamada.".into(),
                        span: span.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Resolves an expression to its stable storage identity and conservative projections.
    /// Computed values have no place; dynamic indices intentionally remain overlapping.
    pub(super) fn place_path(
        &self,
        expr: &Expr,
        env: &HashMap<String, VarBinding>,
    ) -> Option<PlacePath> {
        match expr {
            Expr::Variable(name) => env.get(name).map(|binding| PlacePath {
                root: binding.id,
                projections: Vec::new(),
            }),
            Expr::FieldAccess { base, field } => {
                let mut path = self.place_path(base, env)?;
                path.projections.push(PlaceProjection::Field(field.clone()));
                Some(path)
            }
            Expr::Index { base, .. } => {
                let mut path = self.place_path(base, env)?;
                path.projections.push(PlaceProjection::Index);
                Some(path)
            }
            _ => None,
        }
    }

    pub(super) fn infer_expr(
        &self,
        expr: &Expr,
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        match expr {
            Expr::Literal(Literal::Int(_)) => Ok(Self::simple_type("Int")),
            Expr::Literal(Literal::Float(_)) => Ok(Self::simple_type("Float")),
            Expr::Literal(Literal::Bool(_)) => Ok(Self::simple_type("Bool")),
            Expr::Literal(Literal::String(_)) => Ok(Self::simple_type("String")),

            Expr::Variable(name) => {
                let binding = env.get(name).ok_or_else(|| TypeError {
                    message: format!("Variable no declarada: '{}'", name),
                    span: span.clone(),
                })?;
                if binding.moved {
                    return Err(TypeError {
                        message: format!(
                            "Error de linealidad (use-after-move): la variable '{}' ya fue consumida y no puede volver a usarse.",
                            name
                        ),
                        span: span.clone(),
                    });
                }
                Ok(binding.ty.clone())
            }

            Expr::FieldAccess { base, field } => {
                let raw_base_type = self.infer_expr(base, env, fn_return_type, loop_depth, span)?;
                let base_type = self.resolve_base_type(&raw_base_type);
                match base_type {
                    TypeExpr::Simple {
                        name: struct_name,
                        generics: base_generics,
                        ..
                    } => {
                        if (struct_name == "Tensor"
                            || struct_name == "Matrix"
                            || struct_name == "String"
                            || struct_name == "List"
                            || struct_name == "Map")
                            && field == "length"
                        {
                            return Ok(Self::simple_type("Int"));
                        }

                        let fields = self.structs.get(&struct_name).ok_or_else(|| TypeError {
                            message: format!(
                                "El tipo '{}' no es un struct con campos conocidos",
                                struct_name
                            ),
                            span: span.clone(),
                        })?;
                        let field_decl =
                            fields
                                .iter()
                                .find(|f| &f.name == field)
                                .ok_or_else(|| TypeError {
                                    message: format!(
                                        "El campo '{}' no existe en el struct '{}'",
                                        field, struct_name
                                    ),
                                    span: span.clone(),
                                })?;
                        if let Some(gparams) = self.struct_generics.get(&struct_name)
                            && !base_generics.is_empty()
                            && gparams.len() == base_generics.len()
                        {
                            let subst: HashMap<String, TypeExpr> =
                                gparams.iter().cloned().zip(base_generics).collect();
                            return Ok(Self::substitute_type(&field_decl.type_expr, &subst));
                        }
                        Ok(field_decl.type_expr.clone())
                    }
                    _ => Err(TypeError {
                        message: format!(
                            "No se puede acceder al campo '{}' en el tipo {:?}",
                            field, base_type
                        ),
                        span: span.clone(),
                    }),
                }
            }

            Expr::ListLiteral(elements) => {
                if elements.is_empty() {
                    return Ok(TypeExpr::Simple {
                        qualifier: None,
                        name: "List".into(),
                        generics: vec![Self::simple_type("Unknown")],
                    });
                }

                let first_ty =
                    self.infer_expr(&elements[0], env, fn_return_type, loop_depth, span)?;
                for elem in &elements[1..] {
                    let elem_ty = self.infer_expr(elem, env, fn_return_type, loop_depth, span)?;
                    self.expect_type(&first_ty, &elem_ty, span)?;
                }

                Ok(TypeExpr::Simple {
                    qualifier: None,
                    name: "List".into(),
                    generics: vec![first_ty],
                })
            }

            Expr::Index { base, index } => {
                let raw_base = self.infer_expr(base, env, fn_return_type, loop_depth, span)?;
                let base_ty = self.resolve_base_type(&raw_base);
                let index_ty = self.infer_expr(index, env, fn_return_type, loop_depth, span)?;

                match base_ty {
                    TypeExpr::Simple { name, generics, .. } if name == "List" => {
                        self.expect_type(&Self::simple_type("Int"), &index_ty, span)?;
                        Ok(generics
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| Self::simple_type("Unknown")))
                    }
                    TypeExpr::Simple { name, generics, .. } if name == "Map" => {
                        self.expect_type(&Self::simple_type("String"), &index_ty, span)?;
                        Ok(generics
                            .into_iter()
                            .nth(1)
                            .unwrap_or_else(|| Self::simple_type("Unknown")))
                    }
                    other => Err(TypeError {
                        message: format!(
                            "Indexing is only supported on List[T] or Map[String, V], found {:?}",
                            other
                        ),
                        span: span.clone(),
                    }),
                }
            }

            Expr::Try(inner) => {
                let raw_inner = self.infer_expr(inner, env, fn_return_type, loop_depth, span)?;
                // '?' consumes a linear Result and transfers its success payload to the caller.
                if Self::is_unique_type(&raw_inner) {
                    self.consume_expr_if_unique(inner, env, span)?;
                }
                let inner_ty = self.resolve_base_type(&raw_inner);
                let (enum_name, inner_generics) = match &inner_ty {
                    TypeExpr::Simple { name, generics, .. } => (name.clone(), generics.clone()),
                    _ => {
                        return Err(TypeError {
                            message: "Operator '?' requires a supported Result-shaped sum type"
                                .into(),
                            span: span.clone(),
                        });
                    }
                };
                let variants = self.enums.get(&enum_name).ok_or_else(|| TypeError {
                    message: format!(
                        "Operator '?' requires a supported Result-shaped sum type, found '{}'",
                        enum_name
                    ),
                    span: span.clone(),
                })?;
                let input_protocol =
                    crate::semantic::try_protocol::resolve_try_protocol(&enum_name, variants)
                        .map_err(|reason| TypeError {
                            message: format!(
                                "Type '{}' cannot be used with '?': {}",
                                enum_name, reason
                            ),
                            span: span.clone(),
                        })?;

                let inner_subst: HashMap<String, TypeExpr> = self
                    .enum_generics
                    .get(&enum_name)
                    .into_iter()
                    .flatten()
                    .cloned()
                    .zip(inner_generics)
                    .collect();
                let input_success = variants
                    .iter()
                    .find(|v| v.name == input_protocol.success_variant)
                    .expect("resolved success variant");
                let input_error = variants
                    .iter()
                    .find(|v| v.name == input_protocol.error_variant)
                    .expect("resolved error variant");

                let ret_resolved = self.resolve_base_type(fn_return_type);
                let (ret_enum, ret_generics) = match &ret_resolved {
                    TypeExpr::Simple { name, generics, .. } => (name.clone(), generics.clone()),
                    _ => {
                        return Err(TypeError {
                            message: "Enclosing function must return a supported Result-shaped ADT to use '?'".into(),
                            span: span.clone(),
                        });
                    }
                };
                let ret_variants = self.enums.get(&ret_enum).ok_or_else(|| TypeError {
                    message: format!(
                        "Enclosing return type '{}' is not a supported Result-shaped ADT for '?'",
                        ret_enum
                    ),
                    span: span.clone(),
                })?;
                let output_protocol =
                    crate::semantic::try_protocol::resolve_try_protocol(&ret_enum, ret_variants)
                        .map_err(|reason| TypeError {
                            message: format!(
                                "Enclosing return type '{}' cannot be used with '?': {}",
                                ret_enum, reason
                            ),
                            span: span.clone(),
                        })?;

                let ret_subst: HashMap<String, TypeExpr> = self
                    .enum_generics
                    .get(&ret_enum)
                    .into_iter()
                    .flatten()
                    .cloned()
                    .zip(ret_generics)
                    .collect();
                let output_error = ret_variants
                    .iter()
                    .find(|v| v.name == output_protocol.error_variant)
                    .expect("resolved return error variant");

                let input_error_ty =
                    Self::substitute_type(&input_error.parameters[0], &inner_subst);
                let output_error_ty =
                    Self::substitute_type(&output_error.parameters[0], &ret_subst);
                self.expect_type(&output_error_ty, &input_error_ty, span)?;

                Ok(Self::substitute_type(
                    &input_success.parameters[0],
                    &inner_subst,
                ))
            }

            Expr::Path {
                type_name,
                member,
                args,
            } => {
                // 1. Si es una variante de un Tipo Suma (ADT) declarado
                if let Some(variants) = self.enums.get(type_name)
                    && let Some(variant) = variants.iter().find(|v| &v.name == member)
                {
                    let empty_args = Vec::new();
                    let provided = args.as_ref().unwrap_or(&empty_args);

                    if provided.len() != variant.parameters.len() {
                        return Err(TypeError {
                            message: format!(
                                "La variante '{}::{}' espera {} argumentos, pero se pasaron {}",
                                type_name,
                                member,
                                variant.parameters.len(),
                                provided.len()
                            ),
                            span: span.clone(),
                        });
                    }

                    let gparams = self
                        .enum_generics
                        .get(type_name)
                        .cloned()
                        .unwrap_or_default();
                    let mut subst: HashMap<String, TypeExpr> = HashMap::new();
                    for (arg_expr, expected_ty) in provided.iter().zip(&variant.parameters) {
                        let arg_ty =
                            self.infer_expr(arg_expr, env, fn_return_type, loop_depth, span)?;
                        Self::unify_generic_type(expected_ty, &arg_ty, &gparams, &mut subst);
                        let resolved_exp = Self::substitute_type(expected_ty, &subst);
                        self.expect_type(&resolved_exp, &arg_ty, span)?;
                        if Self::is_unique_type(&resolved_exp) {
                            self.consume_expr_if_unique(arg_expr, env, span)?;
                        }
                    }

                    if !gparams.is_empty() {
                        let resolved_generics = gparams
                            .iter()
                            .map(|gp| {
                                subst
                                    .get(gp)
                                    .cloned()
                                    .unwrap_or_else(|| Self::simple_type("Unknown"))
                            })
                            .collect();
                        return Ok(TypeExpr::Simple {
                            qualifier: None,
                            name: type_name.clone(),
                            generics: resolved_generics,
                        });
                    }

                    return Ok(Self::simple_type(type_name));
                }

                // 2. Si es una llamada a método asociado / implementación de interfaz `Tipo::metodo(...)`
                let mangled = mangle_method_name(type_name, member);
                if let (Some(provided), Some(signature)) =
                    (args.as_ref(), self.functions.get(&mangled).cloned())
                {
                    if provided.len() != signature.params.len() {
                        return Err(TypeError {
                            message: format!(
                                "El método '{}::{}' espera {} argumentos, pero se pasaron {}",
                                type_name,
                                member,
                                signature.params.len(),
                                provided.len()
                            ),
                            span: span.clone(),
                        });
                    }
                    self.validate_call_aliasing(
                        &provided.iter().collect::<Vec<_>>(),
                        &signature.params,
                        env,
                        span,
                    )?;
                    for (arg_expr, expected_ty) in provided.iter().zip(&signature.params) {
                        let arg_ty =
                            self.infer_expr(arg_expr, env, fn_return_type, loop_depth, span)?;
                        self.expect_type(expected_ty, &arg_ty, span)?;
                        if Self::is_unique_type(expected_ty) {
                            self.consume_expr_if_unique(arg_expr, env, span)?;
                        }
                    }
                    return Ok(signature.return_type);
                }

                if self.enums.contains_key(type_name) {
                    Err(TypeError {
                        message: format!(
                            "La variante o método '{}' no existe en el tipo '{}'",
                            member, type_name
                        ),
                        span: span.clone(),
                    })
                } else {
                    Err(TypeError {
                        message: format!(
                            "Tipo suma o método asociado '{}::{}' no declarado",
                            type_name, member
                        ),
                        span: span.clone(),
                    })
                }
            }

            Expr::Block(block) => {
                let mut block_env = env.clone();
                let ty = self.check_block(block, &mut block_env, fn_return_type, loop_depth)?;
                Self::merge_branch_moves(env, &[(&block_env, Self::block_diverges(block))]);
                Ok(ty)
            }

            Expr::Match { target, arms } => {
                self.check_match(target, arms, env, fn_return_type, loop_depth, span)
            }

            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let cond_type =
                    self.infer_expr(condition, env, fn_return_type, loop_depth, span)?;
                self.expect_type(&Self::simple_type("Bool"), &cond_type, span)?;

                let mut then_env = env.clone();
                let then_type =
                    self.check_block(then_branch, &mut then_env, fn_return_type, loop_depth)?;
                let then_div = Self::block_diverges(then_branch);

                if let Some(else_b) = else_branch {
                    let mut else_env = env.clone();
                    let else_type =
                        self.check_block(else_b, &mut else_env, fn_return_type, loop_depth)?;
                    let else_div = Self::block_diverges(else_b);

                    if !then_div && !else_div {
                        self.expect_type(&then_type, &else_type, span)?;
                    }

                    Self::merge_branch_moves(env, &[(&then_env, then_div), (&else_env, else_div)]);

                    if then_div && !else_div {
                        Ok(else_type)
                    } else {
                        Ok(then_type)
                    }
                } else {
                    Self::merge_branch_moves(env, &[(&then_env, then_div)]);
                    Ok(Self::simple_type("Unit"))
                }
            }

            Expr::Unary { op, operand } => {
                let raw_op_type =
                    self.infer_expr(operand, env, fn_return_type, loop_depth, span)?;
                let op_type = self.resolve_base_type(&raw_op_type);
                match op {
                    UnaryOp::Not => {
                        let bool_type = Self::simple_type("Bool");
                        self.expect_type(&bool_type, &op_type, span)?;
                        Ok(bool_type)
                    }
                    UnaryOp::Neg => match &op_type {
                        TypeExpr::Simple { name, .. } if name == "Int" || name == "Float" => {
                            Ok(op_type)
                        }
                        _ => Err(TypeError {
                            message: format!(
                                "El operador unario '-' solo aplica a Int o Float, encontrado {:?}",
                                op_type
                            ),
                            span: span.clone(),
                        }),
                    },
                }
            }

            Expr::Binary { op, left, right } => {
                let raw_left = self.infer_expr(left, env, fn_return_type, loop_depth, span)?;
                let raw_right = self.infer_expr(right, env, fn_return_type, loop_depth, span)?;
                let left_type = self.resolve_base_type(&raw_left);
                let right_type = self.resolve_base_type(&raw_right);
                self.expect_type(&left_type, &right_type, span)?;

                let type_name = match &left_type {
                    TypeExpr::Simple { name, .. } => name.as_str(),
                    _ => "Complex",
                };

                match op {
                    BinaryOp::Add => match type_name {
                        "Int" | "Float" | "String" => Ok(left_type),
                        _ => Err(TypeError {
                            message: format!(
                                "El operador '+' no está soportado para el tipo '{}'",
                                type_name
                            ),
                            span: span.clone(),
                        }),
                    },
                    BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => match type_name {
                        "Int" | "Float" => Ok(left_type),
                        _ => Err(TypeError {
                            message: format!(
                                "El operador aritmético {:?} solo aplica a Int o Float, encontrado '{}'",
                                op, type_name
                            ),
                            span: span.clone(),
                        }),
                    },
                    BinaryOp::Mod => match type_name {
                        "Int" => Ok(left_type),
                        _ => Err(TypeError {
                            message: format!(
                                "El operador módulo '%' solo aplica a Int, encontrado '{}'",
                                type_name
                            ),
                            span: span.clone(),
                        }),
                    },
                    BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte => {
                        match type_name {
                            "Int" | "Float" => Ok(Self::simple_type("Bool")),
                            _ => Err(TypeError {
                                message: format!(
                                    "El operador de orden {:?} solo aplica a Int o Float, encontrado '{}'",
                                    op, type_name
                                ),
                                span: span.clone(),
                            }),
                        }
                    }
                    BinaryOp::Eq | BinaryOp::Neq => match type_name {
                        "Int" | "Float" | "Bool" | "String" => Ok(Self::simple_type("Bool")),
                        _ => Err(TypeError {
                            message: format!(
                                "El operador de igualdad {:?} no está soportado para el tipo '{}'",
                                op, type_name
                            ),
                            span: span.clone(),
                        }),
                    },
                    BinaryOp::And | BinaryOp::Or => match type_name {
                        "Bool" => Ok(Self::simple_type("Bool")),
                        _ => Err(TypeError {
                            message: format!(
                                "El operador lógico {:?} solo aplica a Bool, encontrado '{}'",
                                op, type_name
                            ),
                            span: span.clone(),
                        }),
                    },
                }
            }

            Expr::StructInit { name, fields } => {
                let expected_fields = self.structs.get(name).ok_or_else(|| TypeError {
                    message: format!("Struct no declarado: '{}'", name),
                    span: span.clone(),
                })?;
                let gparams = self.struct_generics.get(name).cloned().unwrap_or_default();
                let mut subst: HashMap<String, TypeExpr> = HashMap::new();

                let mut seen_fields = HashMap::new();
                for (field_name, field_expr) in fields {
                    let expected_field = expected_fields
                        .iter()
                        .find(|f| &f.name == field_name)
                        .ok_or_else(|| TypeError {
                            message: format!(
                                "El campo '{}' no existe en el struct '{}'",
                                field_name, name
                            ),
                            span: span.clone(),
                        })?;

                    if seen_fields.contains_key(field_name) {
                        return Err(TypeError {
                            message: format!(
                                "Campo duplicado '{}' en inicialización de '{}'",
                                field_name, name
                            ),
                            span: span.clone(),
                        });
                    }

                    let actual_field_type =
                        self.infer_expr(field_expr, env, fn_return_type, loop_depth, span)?;
                    Self::unify_generic_type(
                        &expected_field.type_expr,
                        &actual_field_type,
                        &gparams,
                        &mut subst,
                    );
                    let resolved_field_ty =
                        Self::substitute_type(&expected_field.type_expr, &subst);
                    self.expect_type(&resolved_field_ty, &actual_field_type, span)?;
                    if Self::is_unique_type(&resolved_field_ty) {
                        self.consume_expr_if_unique(field_expr, env, span)?;
                    }
                    seen_fields.insert(field_name.clone(), true);
                }

                for expected_field in expected_fields {
                    if !seen_fields.contains_key(&expected_field.name) {
                        return Err(TypeError {
                            message: format!(
                                "Falta el campo obligatorio '{}' al inicializar '{}'",
                                expected_field.name, name
                            ),
                            span: span.clone(),
                        });
                    }
                }

                if !gparams.is_empty() {
                    let resolved_generics = gparams
                        .iter()
                        .map(|gp| {
                            subst
                                .get(gp)
                                .cloned()
                                .unwrap_or_else(|| Self::simple_type("Unknown"))
                        })
                        .collect();
                    return Ok(TypeExpr::Simple {
                        qualifier: None,
                        name: name.clone(),
                        generics: resolved_generics,
                    });
                }

                Ok(Self::simple_type(name))
            }

            Expr::Pipeline { left, right } => {
                if let Expr::Call { callee, args } = &**right
                    && let Expr::Variable(func_name) = &**callee
                {
                    let mut full_args = Vec::with_capacity(args.len() + 1);
                    full_args.push((**left).clone());
                    full_args.extend(args.iter().cloned());

                    if let Some(signature) = self.functions.get(func_name).cloned()
                        && signature.params.len() == full_args.len()
                    {
                        self.validate_call_aliasing(
                            &full_args.iter().collect::<Vec<_>>(),
                            &signature.params,
                            env,
                            span,
                        )?;
                    }

                    if let Some(res) = self.try_check_polymorphic_builtin(
                        func_name,
                        &full_args,
                        env,
                        fn_return_type,
                        loop_depth,
                        span,
                    ) {
                        return res;
                    }

                    if let Some(signature) = self.functions.get(func_name).cloned() {
                        let left_ty =
                            self.infer_expr(left, env, fn_return_type, loop_depth, span)?;
                        if args.len() + 1 != signature.params.len() {
                            return Err(TypeError {
                                message: format!(
                                    "La función '{}' espera {} argumentos, pero el pipeline pasó {}",
                                    func_name,
                                    signature.params.len(),
                                    args.len() + 1
                                ),
                                span: span.clone(),
                            });
                        }
                        let mut call_arguments = Vec::with_capacity(args.len() + 1);
                        call_arguments.push(left.as_ref());
                        call_arguments.extend(args.iter());
                        self.validate_call_aliasing(
                            &call_arguments,
                            &signature.params,
                            env,
                            span,
                        )?;

                        let mut subst: HashMap<String, TypeExpr> = HashMap::new();
                        Self::unify_generic_type(
                            &signature.params[0],
                            &left_ty,
                            &signature.generics,
                            &mut subst,
                        );
                        let exp0 = Self::substitute_type(&signature.params[0], &subst);
                        self.expect_type(&exp0, &left_ty, span)?;
                        if Self::is_unique_type(&exp0) {
                            self.consume_expr_if_unique(left, env, span)?;
                        }
                        for (arg_expr, expected_type) in
                            args.iter().zip(signature.params.iter().skip(1))
                        {
                            let arg_type =
                                self.infer_expr(arg_expr, env, fn_return_type, loop_depth, span)?;
                            Self::unify_generic_type(
                                expected_type,
                                &arg_type,
                                &signature.generics,
                                &mut subst,
                            );
                            let resolved_exp = Self::substitute_type(expected_type, &subst);
                            self.expect_type(&resolved_exp, &arg_type, span)?;
                            if Self::is_unique_type(&resolved_exp) {
                                self.consume_expr_if_unique(arg_expr, env, span)?;
                            }
                        }
                        return Ok(Self::substitute_type(&signature.return_type, &subst));
                    }

                    if let Some(binding) = env.get(func_name).cloned() {
                        let resolved = self.resolve_base_type(&binding.ty);
                        if let TypeExpr::Fn { params, ret } = resolved {
                            let total_args = 1 + args.len();
                            if params.len() != total_args {
                                return Err(TypeError {
                                    message: format!(
                                        "Número incorrecto de argumentos al invocar '{}' en pipeline: esperados {}, encontrados {}",
                                        func_name,
                                        params.len(),
                                        total_args
                                    ),
                                    span: span.clone(),
                                });
                            }
                            let mut call_arguments = Vec::with_capacity(args.len() + 1);
                            call_arguments.push(left.as_ref());
                            call_arguments.extend(args.iter());
                            self.validate_call_aliasing(
                                &call_arguments,
                                &params,
                                env,
                                span,
                            )?;
                            let left_ty =
                                self.infer_expr(left, env, fn_return_type, loop_depth, span)?;
                            self.expect_type(&params[0], &left_ty, span)?;
                            if Self::is_unique_type(&params[0]) {
                                self.consume_expr_if_unique(left, env, span)?;
                            }
                            for (arg_expr, expected_ty) in args.iter().zip(params.iter().skip(1)) {
                                let arg_ty = self.infer_expr(
                                    arg_expr,
                                    env,
                                    fn_return_type,
                                    loop_depth,
                                    span,
                                )?;
                                self.expect_type(expected_ty, &arg_ty, span)?;
                                if Self::is_unique_type(expected_ty) {
                                    self.consume_expr_if_unique(arg_expr, env, span)?;
                                }
                            }
                            return Ok(*ret);
                        }
                    }

                    return Err(TypeError {
                        message: format!("Función no declarada en pipeline: '{}'", func_name),
                        span: span.clone(),
                    });
                }

                Err(TypeError {
                    message: "El lado derecho de '|>' debe ser una llamada a función o método"
                        .into(),
                    span: span.clone(),
                })
            }

            Expr::Lambda { params, body } => {
                let bound_names: Vec<&str> = params.iter().map(|p| p.name.as_str()).collect();
                self.forbid_unique_captures_in_lambda(body, env, &bound_names, span)?;

                let mut lambda_env = env.clone();
                let mut param_tys = Vec::with_capacity(params.len());
                for p in params {
                    let mut ty = p.type_expr.clone();
                    if let Some(qual) = &p.qualifier
                        && let TypeExpr::Simple {
                            ref mut qualifier, ..
                        } = ty
                    {
                        *qualifier = Some(qual.clone());
                    }
                    param_tys.push(ty.clone());
                    lambda_env.insert(
                        p.name.clone(),
                        VarBinding {
                            id: self.fresh_binding_id(),
                            ty,
                            mutable: false,
                            moved: false,
                        },
                    );
                }
                let unknown_ret = Self::simple_type("Unknown");
                let ret_ty = self.infer_expr(body, &mut lambda_env, &unknown_ret, 0, span)?;
                Ok(TypeExpr::Fn {
                    params: param_tys,
                    ret: Box::new(ret_ty),
                })
            }

            Expr::Call { callee, args } => {
                // 1. Llamadas con receptor `base.metodo(...)` (incluyendo `lista.push(...)`)
                if let Expr::FieldAccess { base, field } = &**callee {
                    if field == "push" {
                        return self.check_list_push(
                            base,
                            args,
                            env,
                            fn_return_type,
                            loop_depth,
                            span,
                        );
                    }

                    let raw_base_ty =
                        self.infer_expr(base, env, fn_return_type, loop_depth, span)?;
                    let resolved_base_ty = self.resolve_base_type(&raw_base_ty);

                    let candidate_names: Vec<String> = match (&raw_base_ty, &resolved_base_ty) {
                        (
                            TypeExpr::Simple { name: raw_n, .. },
                            TypeExpr::Simple { name: res_n, .. },
                        ) if raw_n != res_n => vec![
                            mangle_method_name(raw_n, field),
                            mangle_method_name(res_n, field),
                        ],
                        (_, TypeExpr::Simple { name: res_n, .. }) => {
                            vec![mangle_method_name(res_n, field)]
                        }
                        _ => vec![],
                    };

                    let signature = candidate_names
                        .iter()
                        .find_map(|m| self.functions.get(m).cloned())
                        .ok_or_else(|| TypeError {
                            message: format!(
                                "El tipo {:?} no implementa el método '{}'",
                                raw_base_ty, field
                            ),
                            span: span.clone(),
                        })?;

                    if args.len() + 1 != signature.params.len() {
                        return Err(TypeError {
                            message: format!(
                                "El método '.{}()' espera {} argumentos adicionales, se pasaron {}",
                                field,
                                signature.params.len().saturating_sub(1),
                                args.len()
                            ),
                            span: span.clone(),
                        });
                    }

                    let mut call_arguments = Vec::with_capacity(args.len() + 1);
                    call_arguments.push(base.as_ref());
                    call_arguments.extend(args.iter());
                    self.validate_call_aliasing(
                        &call_arguments,
                        &signature.params,
                        env,
                        span,
                    )?;

                    self.expect_type(&signature.params[0], &raw_base_ty, span)?;
                    if Self::is_unique_type(&signature.params[0]) {
                        self.consume_expr_if_unique(base, env, span)?;
                    }

                    for (arg_expr, expected_type) in
                        args.iter().zip(signature.params.iter().skip(1))
                    {
                        let arg_type =
                            self.infer_expr(arg_expr, env, fn_return_type, loop_depth, span)?;
                        self.expect_type(expected_type, &arg_type, span)?;
                        if Self::is_unique_type(expected_type) {
                            self.consume_expr_if_unique(arg_expr, env, span)?;
                        }
                    }

                    return Ok(signature.return_type);
                }

                // 2. Llamadas directas `funcion(...)` (polimórficas, stdlib, genéricas o closures)
                if let Expr::Variable(func_name) = &**callee {
                    if let Some(signature) = self.functions.get(func_name).cloned()
                        && signature.params.len() == args.len()
                    {
                        self.validate_call_aliasing(
                            &args.iter().collect::<Vec<_>>(),
                            &signature.params,
                            env,
                            span,
                        )?;
                    }

                    if let Some(res) = self.try_check_polymorphic_builtin(
                        func_name,
                        args,
                        env,
                        fn_return_type,
                        loop_depth,
                        span,
                    ) {
                        return res;
                    }

                    if let Some(signature) = self.functions.get(func_name).cloned() {
                        if args.len() != signature.params.len() {
                            return Err(TypeError {
                                message: format!(
                                    "La función '{}' espera {} argumentos, pero se pasaron {}",
                                    func_name,
                                    signature.params.len(),
                                    args.len()
                                ),
                                span: span.clone(),
                            });
                        }
                        let mut subst: HashMap<String, TypeExpr> = HashMap::new();
                        for (arg_expr, expected_type) in args.iter().zip(&signature.params) {
                            let arg_type =
                                self.infer_expr(arg_expr, env, fn_return_type, loop_depth, span)?;
                            Self::unify_generic_type(
                                expected_type,
                                &arg_type,
                                &signature.generics,
                                &mut subst,
                            );
                            let resolved_exp = Self::substitute_type(expected_type, &subst);
                            self.expect_type(&resolved_exp, &arg_type, span)?;
                            if Self::is_unique_type(&resolved_exp) {
                                self.consume_expr_if_unique(arg_expr, env, span)?;
                            }
                        }
                        for gp in &signature.generics {
                            subst
                                .entry(gp.clone())
                                .or_insert_with(|| Self::simple_type("Unknown"));
                        }
                        return Ok(Self::substitute_type(&signature.return_type, &subst));
                    }

                    if let Some(binding) = env.get(func_name).cloned() {
                        if binding.moved {
                            return Err(TypeError {
                                message: format!(
                                    "Error de linealidad (use-after-move): la variable '{}' ya fue consumida.",
                                    func_name
                                ),
                                span: span.clone(),
                            });
                        }
                        let resolved = self.resolve_base_type(&binding.ty);
                        if let TypeExpr::Fn { params, ret } = resolved {
                            if params.len() != args.len() {
                                return Err(TypeError {
                                    message: format!(
                                        "Número incorrecto de argumentos al invocar '{}': esperados {}, encontrados {}",
                                        func_name,
                                        params.len(),
                                        args.len()
                                    ),
                                    span: span.clone(),
                                });
                            }
                            self.validate_call_aliasing(
                                &args.iter().collect::<Vec<_>>(),
                                &params,
                                env,
                                span,
                            )?;
                            for (arg_expr, expected_ty) in args.iter().zip(params.iter()) {
                                let arg_ty = self.infer_expr(
                                    arg_expr,
                                    env,
                                    fn_return_type,
                                    loop_depth,
                                    span,
                                )?;
                                self.expect_type(expected_ty, &arg_ty, span)?;
                                if Self::is_unique_type(expected_ty) {
                                    self.consume_expr_if_unique(arg_expr, env, span)?;
                                }
                            }
                            return Ok(*ret);
                        }
                    }

                    return Err(TypeError {
                        message: format!("Función no declarada: '{}'", func_name),
                        span: span.clone(),
                    });
                }

                Err(TypeError {
                    message: "Expresión invocable no soportada".into(),
                    span: span.clone(),
                })
            }
        }
    }

    fn check_list_push(
        &self,
        base: &Expr,
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        let var_name = match base {
            Expr::Variable(n) => n,
            _ => {
                return Err(TypeError {
                    message: "'.push()' solo puede invocarse sobre una variable List mutable."
                        .into(),
                    span: span.clone(),
                });
            }
        };
        let binding = env.get(var_name).cloned().ok_or_else(|| TypeError {
            message: format!("Variable no declarada: '{}'", var_name),
            span: span.clone(),
        })?;
        if binding.moved {
            return Err(TypeError {
                message: format!(
                    "Error de linealidad (use-after-move): la variable '{}' ya fue consumida.",
                    var_name
                ),
                span: span.clone(),
            });
        }
        if !binding.mutable {
            return Err(TypeError {
                message: format!(
                    "Error de inmutabilidad: no se puede invocar '.push()' sobre la lista inmutable '{}'. Declárala con 'let mut {}'.",
                    var_name, var_name
                ),
                span: span.clone(),
            });
        }
        let resolved_list = self.resolve_base_type(&binding.ty);
        let elem_ty = match resolved_list {
            TypeExpr::Simple { name, generics, .. } if name == "List" => generics
                .first()
                .cloned()
                .unwrap_or_else(|| Self::simple_type("Unknown")),
            other => {
                return Err(TypeError {
                    message: format!("'.push()' solo aplica a List[T], encontrado {:?}", other),
                    span: span.clone(),
                });
            }
        };
        if args.len() != 1 {
            return Err(TypeError {
                message: format!(
                    "'.push()' espera exactamente 1 argumento, se pasaron {}",
                    args.len()
                ),
                span: span.clone(),
            });
        }
        let arg_ty = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)?;
        self.expect_type(&elem_ty, &arg_ty, span)?;
        Ok(Self::simple_type("Unit"))
    }
}
