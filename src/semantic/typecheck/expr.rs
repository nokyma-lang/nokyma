use super::interfaces::mangle_method_name;
use super::{PlacePath, PlaceProjection, ReturnProvenance, TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::HashMap;

pub(super) enum ArgumentProvenance {
    Place(PlacePath),
    Fresh,
    Unknown,
    Consumed,
    None,
}

struct CallContext<'a> {
    func_name: &'a str,
    arguments: &'a [&'a Expr],
    expected_types: &'a [TypeExpr],
    generic_params: &'a [String],
    explicit_type_args: &'a [TypeExpr],
    precomputed_first: Option<&'a TypeExpr>,
    fn_return_type: &'a TypeExpr,
    loop_depth: usize,
    span: &'a Span,
}

impl TypeChecker {
    fn is_borrow_type(ty: &TypeExpr) -> bool {
        matches!(
            ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                ..
            }
        )
    }

    fn is_mutable_borrow_type(ty: &TypeExpr) -> bool {
        matches!(
            ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::MutableBorrow),
                ..
            }
        )
    }

    fn known_return_provenance(name: &str) -> ReturnProvenance {
        match name {
            // In-place Matrix operations return the same resource as their first argument.
            "matrix_scale" | "matrix_add" | "matrix_sub" | "matrix_hadamard" | "matrix_relu"
            | "matrix_set" => ReturnProvenance::FromParam(0),
            // Constructors and allocating transforms produce a distinct resource.
            "http_accept_req"
            | "http_accept_req_try"
            | "pg_connect"
            | "pg_connect_try"
            | "pg_begin"
            | "pg_begin_try"
            | "kv_open"
            | "kv_begin"
            | "kv_begin_try"
            | "kv_load_snapshot"
            | "kv_load_snapshot_try"
            | "queue_open"
            | "queue_open_durable"
            | "queue_open_pg"
            | "queue_open_try"
            | "queue_lease"
            | "queue_lease_try"
            | "mongo_connect"
            | "mongo_connect_try"
            | "tcp_connect"
            | "tcp_connect_try"
            | "http_listen"
            | "http_listen_try"
            | "sftp_connect"
            | "sftp_connect_try"
            | "email_sandbox"
            | "email_sandbox_try"
            | "rand_system"
            | "rand_seeded"
            | "stdio_cap"
            | "matrix_zeros"
            | "matrix_fill"
            | "matrix_identity"
            | "matrix_from_list"
            | "matrix_matmul"
            | "matrix_transpose" => ReturnProvenance::Fresh,
            "matrix_sum" | "matrix_dot" => ReturnProvenance::Value,
            _ => ReturnProvenance::Unknown,
        }
    }

    pub(super) fn argument_provenance(
        &self,
        expr: &Expr,
        expected: &TypeExpr,
        env: &HashMap<String, VarBinding>,
        allow_moved_source: bool,
    ) -> ArgumentProvenance {
        if let Some(path) = self.place_path(expr, env) {
            let root_binding = env.values().find(|binding| binding.id == path.root);
            if !allow_moved_source && root_binding.is_some_and(|binding| binding.moved) {
                return ArgumentProvenance::Consumed;
            }
            return match root_binding {
                Some(binding)
                    if Self::is_mutable_borrow_type(expected)
                        || self.identity_class(&binding.ty).may_alias() =>
                {
                    ArgumentProvenance::Place(path)
                }
                _ => ArgumentProvenance::None,
            };
        }

        if !self.identity_class(expected).may_alias() {
            return ArgumentProvenance::None;
        }

        match expr {
            Expr::Try(inner) => self.argument_provenance(inner, expected, env, allow_moved_source),
            Expr::Call { callee, args, .. } => {
                if let Expr::Variable(name) = &**callee {
                    match self
                        .return_provenance
                        .get(name)
                        .copied()
                        .unwrap_or_else(|| Self::known_return_provenance(name))
                    {
                        ReturnProvenance::Fresh => ArgumentProvenance::Fresh,
                        ReturnProvenance::Value => ArgumentProvenance::None,
                        ReturnProvenance::FromParam(index) => args
                            .get(index)
                            .map(|arg| self.argument_provenance(arg, expected, env, true))
                            .unwrap_or(ArgumentProvenance::Unknown),
                        ReturnProvenance::Unknown => ArgumentProvenance::Unknown,
                    }
                } else {
                    ArgumentProvenance::Unknown
                }
            }
            Expr::Pipeline { left, right } => {
                if let Expr::Call { callee, args, .. } = &**right
                    && let Expr::Variable(name) = &**callee
                {
                    match self
                        .return_provenance
                        .get(name)
                        .copied()
                        .unwrap_or_else(|| Self::known_return_provenance(name))
                    {
                        ReturnProvenance::Fresh => ArgumentProvenance::Fresh,
                        ReturnProvenance::Value => ArgumentProvenance::None,
                        ReturnProvenance::FromParam(0) => {
                            self.argument_provenance(left, expected, env, true)
                        }
                        ReturnProvenance::FromParam(index) => args
                            .get(index - 1)
                            .map(|arg| self.argument_provenance(arg, expected, env, true))
                            .unwrap_or(ArgumentProvenance::Unknown),
                        ReturnProvenance::Unknown => ArgumentProvenance::Unknown,
                    }
                } else {
                    ArgumentProvenance::Unknown
                }
            }
            Expr::Path { args: None, .. } => ArgumentProvenance::Fresh,
            Expr::Literal(_) => ArgumentProvenance::None,
            _ => ArgumentProvenance::Unknown,
        }
    }

    /// Infers and validates a complete call argument set before consuming any unique value.
    /// Generic substitutions are resolved first so inferred unique payloads participate in alias checks.
    fn check_call_arguments(
        &self,
        call: CallContext<'_>,
        env: &mut HashMap<String, VarBinding>,
    ) -> Result<HashMap<String, TypeExpr>, TypeError> {
        let CallContext {
            func_name,
            arguments,
            expected_types,
            generic_params,
            explicit_type_args,
            precomputed_first,
            fn_return_type,
            loop_depth,
            span,
        } = call;
        if arguments.len() != expected_types.len() {
            return Err(TypeError {
                message: format!(
                    "La función '{}' espera {} argumentos, pero se pasaron {}",
                    func_name,
                    expected_types.len(),
                    arguments.len()
                ),
                span: span.clone(),
            });
        }

        let mut substitutions = HashMap::new();
        if !explicit_type_args.is_empty() {
            if explicit_type_args.len() != generic_params.len() {
                return Err(TypeError {
                    message: format!(
                        "La función '{}' espera {} argumentos de tipo, pero se pasaron {}",
                        func_name,
                        generic_params.len(),
                        explicit_type_args.len()
                    ),
                    span: span.clone(),
                });
            }
            for (gp, ta) in generic_params.iter().zip(explicit_type_args) {
                substitutions.insert(gp.clone(), ta.clone());
            }
        }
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

        if let Some(sig) = self.functions.get(func_name)
            && !sig.generic_bounds.is_empty()
        {
            self.verify_generic_bounds(func_name, &sig.generic_bounds, &substitutions, span)?;
        }

        let resolved_expected: Vec<TypeExpr> = expected_types
            .iter()
            .map(|ty| Self::substitute_type(ty, &substitutions))
            .collect();
        self.validate_call_aliasing(arguments, &resolved_expected, env, span)?;

        for (expected, actual) in resolved_expected.iter().zip(&actual_types) {
            self.expect_type(expected, actual, span)?;
        }
        for ((argument, expected), actual) in
            arguments.iter().zip(&resolved_expected).zip(&actual_types)
        {
            if Self::is_unique_type(expected) {
                self.consume_expr_if_unique_typed(argument, actual, env, span)?;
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
            let mode = if Self::is_mutable_borrow_type(expected) {
                3_u8 // exclusive mutable loan
            } else if Self::is_borrow_type(expected) {
                1_u8 // shared loan
            } else if Self::is_unique_type(expected) {
                2_u8 // ownership move
            } else {
                0_u8
            };
            let expected_is_loan = matches!(
                expected,
                TypeExpr::Simple {
                    qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                    ..
                }
            );
            let is_direct_borrow = matches!(
                argument,
                Expr::Variable(name)
                    if env.get(name).is_some_and(|binding| Self::contains_borrow_type(&binding.ty))
            );
            if !expected_is_loan
                && !is_direct_borrow
                && self.expression_is_borrowed_identity(argument, expected, env)
            {
                return Err(TypeError {
                    message: "Error de ownership: un recurso derivado de un préstamo no puede promocionarse a un argumento propietario; usa borrow/borrow mut o una operación Fresh.".into(),
                    span: span.clone(),
                });
            }
            let provenance = if mode == 0 {
                ArgumentProvenance::None
            } else {
                self.argument_provenance(argument, expected, env, false)
            };
            places.push((provenance, mode));
        }

        for left in 0..places.len() {
            for right in (left + 1)..places.len() {
                let overlaps = match (&places[left].0, &places[right].0) {
                    (ArgumentProvenance::Place(a), ArgumentProvenance::Place(b)) => a.overlaps(b),
                    (ArgumentProvenance::Unknown, ArgumentProvenance::Place(_))
                    | (ArgumentProvenance::Place(_), ArgumentProvenance::Unknown)
                    | (ArgumentProvenance::Unknown, ArgumentProvenance::Unknown)
                    | (ArgumentProvenance::Consumed, ArgumentProvenance::Place(_))
                    | (ArgumentProvenance::Place(_), ArgumentProvenance::Consumed)
                    | (ArgumentProvenance::Consumed, ArgumentProvenance::Unknown)
                    | (ArgumentProvenance::Unknown, ArgumentProvenance::Consumed)
                    | (ArgumentProvenance::Consumed, ArgumentProvenance::Consumed) => true,
                    _ => false,
                };
                let invalidated_during_evaluation =
                    matches!(&places[left].0, ArgumentProvenance::Consumed)
                        || matches!(&places[right].0, ArgumentProvenance::Consumed);
                if overlaps
                    && (invalidated_during_evaluation
                        || matches!(places[left].1, 2 | 3)
                        || matches!(places[right].1, 2 | 3))
                {
                    let root_id = match (&places[left].0, &places[right].0) {
                        (ArgumentProvenance::Place(p), _) | (_, ArgumentProvenance::Place(p)) => {
                            Some(p.root)
                        }
                        _ => None,
                    };
                    let root_name = root_id
                        .and_then(|id| {
                            env.iter()
                                .filter(|(_, b)| b.id == id)
                                .map(|(n, _)| n.clone())
                                .min()
                        })
                        .unwrap_or_else(|| "?".to_string());
                    return Err(TypeError {
                        message: format!(
                            "Conflicto de ownership en '{}': un préstamo mutable o un movimiento requiere acceso exclusivo y no puede solaparse con otro préstamo o movimiento de la misma raíz.",
                            root_name
                        ),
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
            Expr::NamedArg { value, .. } => {
                self.infer_expr(value, env, fn_return_type, loop_depth, span)
            }

            Expr::Variable(name) => {
                if !env.contains_key(name) && name == "None" {
                    return Ok(TypeExpr::Simple {
                        qualifier: None,
                        name: "Option".to_string(),
                        generics: vec![Self::simple_type("Unknown")],
                    });
                }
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

                        if struct_name == "Tuple"
                            && let Ok(idx) = field.parse::<usize>()
                        {
                            if let Some(elem_ty) = base_generics.get(idx) {
                                return Ok(elem_ty.clone());
                            }
                            return Err(TypeError {
                                message: format!(
                                    "Tuple index '{}' out of bounds for {}-element tuple",
                                    idx,
                                    base_generics.len()
                                ),
                                span: span.clone(),
                            });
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

            Expr::Tuple(elements) => {
                let mut elem_types = Vec::with_capacity(elements.len());
                for elem in elements {
                    let elem_ty = self.infer_expr(elem, env, fn_return_type, loop_depth, span)?;
                    if self.expression_is_borrowed_identity(elem, &elem_ty, env) {
                        return Err(TypeError {
                            message: "Error de ownership: no se puede almacenar en una tupla un recurso derivado de un préstamo.".into(),
                            span: span.clone(),
                        });
                    }
                    elem_types.push(elem_ty);
                }
                Ok(TypeExpr::Simple {
                    qualifier: None,
                    name: "Tuple".into(),
                    generics: elem_types,
                })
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
                if self.expression_is_borrowed_identity(&elements[0], &first_ty, env) {
                    return Err(TypeError {
                        message: "Error de ownership: no se puede almacenar en una colección un recurso derivado de un préstamo.".into(),
                        span: span.clone(),
                    });
                }
                for elem in &elements[1..] {
                    let elem_ty = self.infer_expr(elem, env, fn_return_type, loop_depth, span)?;
                    if self.expression_is_borrowed_identity(elem, &elem_ty, env) {
                        return Err(TypeError {
                            message: "Error de ownership: no se puede almacenar en una colección un recurso derivado de un préstamo.".into(),
                            span: span.clone(),
                        });
                    }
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
                        let expected_k = generics
                            .first()
                            .cloned()
                            .unwrap_or_else(|| Self::simple_type("String"));
                        self.expect_type(&expected_k, &index_ty, span)?;
                        Ok(generics
                            .into_iter()
                            .nth(1)
                            .unwrap_or_else(|| Self::simple_type("Unknown")))
                    }
                    other => Err(TypeError {
                        message: format!(
                            "Indexing is only supported on List[T] or Map[K, V], found '{}'",
                            crate::mcp::introspect::format_type_expr(&other)
                        ),
                        span: span.clone(),
                    }),
                }
            }

            Expr::Try(inner) => {
                let raw_inner = self.infer_expr(inner, env, fn_return_type, loop_depth, span)?;
                // '?' consumes a linear Result and transfers its success payload to the caller.
                if Self::is_unique_type(&raw_inner) {
                    self.consume_expr_if_unique_typed(inner, &raw_inner, env, span)?;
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

                if input_protocol.error_has_payload != output_protocol.error_has_payload {
                    return Err(TypeError {
                        message: format!(
                            "Operator '?' cannot propagate '{}' (error variant '{}') inside a function returning '{}' (error variant '{}')",
                            enum_name,
                            input_protocol.error_variant,
                            ret_enum,
                            output_protocol.error_variant
                        ),
                        span: span.clone(),
                    });
                }

                if input_protocol.error_has_payload {
                    let input_error_ty =
                        Self::substitute_type(&input_error.parameters[0], &inner_subst);
                    let output_error_ty =
                        Self::substitute_type(&output_error.parameters[0], &ret_subst);
                    self.expect_type(&output_error_ty, &input_error_ty, span)?;
                }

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
                        if self.expression_is_borrowed_identity(arg_expr, &arg_ty, env) {
                            return Err(TypeError {
                                message: "Error de ownership: no se puede almacenar en un ADT un recurso derivado de un préstamo.".into(),
                                span: span.clone(),
                            });
                        }
                        Self::unify_generic_type(expected_ty, &arg_ty, &gparams, &mut subst);
                        let resolved_exp = Self::substitute_type(expected_ty, &subst);
                        self.expect_type(&resolved_exp, &arg_ty, span)?;
                        if Self::is_unique_type(&resolved_exp) {
                            self.consume_expr_if_unique_typed(arg_expr, &arg_ty, env, span)?;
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
                    let provided_refs = provided.iter().collect::<Vec<_>>();
                    let substitutions = self.check_call_arguments(
                        CallContext {
                            func_name: member,
                            explicit_type_args: &[],
                            arguments: &provided_refs,
                            expected_types: &signature.params,
                            generic_params: &signature.generics,
                            precomputed_first: None,
                            fn_return_type,
                            loop_depth,
                            span,
                        },
                        env,
                    )?;
                    return Ok(Self::substitute_type(
                        &signature.return_type,
                        &substitutions,
                    ));
                }

                if self.enums.contains_key(type_name) {
                    Err(TypeError {
                        message: format!(
                            "Variant or associated method '{}' does not exist on type '{}'",
                            member, type_name
                        ),
                        span: span.clone(),
                    })
                } else if self.functions.contains_key(member)
                    || crate::stdlib::all_builtin_names().contains(&member.as_str())
                {
                    Err(TypeError {
                        message: format!(
                            "Undeclared type or namespace '{}::{}': imported functions in Nokyma are called directly as '{}(...)' without a module prefix",
                            type_name, member, member
                        ),
                        span: span.clone(),
                    })
                } else {
                    Err(TypeError {
                        message: format!(
                            "Undeclared enum type or associated method '{}::{}'",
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
                            "Int" | "Float" | "String" | "Bool" => Ok(Self::simple_type("Bool")),
                            other if self.active_param_has_bound(other, "Ord") => {
                                Ok(Self::simple_type("Bool"))
                            }
                            _ => Err(TypeError {
                                message: format!(
                                    "El operador de orden {:?} requiere Int, Float, String, Bool o un parámetro genérico con restricción ': Ord', encontrado '{}'",
                                    op, type_name
                                ),
                                span: span.clone(),
                            }),
                        }
                    }
                    BinaryOp::Eq | BinaryOp::Neq => match type_name {
                        "Int" | "Float" | "Bool" | "String" => Ok(Self::simple_type("Bool")),
                        other
                            if self.active_param_has_bound(other, "Eq")
                                || self.active_param_has_bound(other, "Ord") =>
                        {
                            Ok(Self::simple_type("Bool"))
                        }
                        _ => Err(TypeError {
                            message: format!(
                                "El operador de igualdad {:?} no está soportado para el tipo '{}' (declara ': Eq' si es genérico)",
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
                    if self.expression_is_borrowed_identity(field_expr, &actual_field_type, env) {
                        return Err(TypeError {
                            message: "Error de ownership: no se puede almacenar en un struct un recurso derivado de un préstamo.".into(),
                            span: span.clone(),
                        });
                    }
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
                        self.consume_expr_if_unique_typed(
                            field_expr,
                            &actual_field_type,
                            env,
                            span,
                        )?;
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

            Expr::StructUpdate { base, updates } => {
                let base_ty = self.infer_expr(base, env, fn_return_type, loop_depth, span)?;
                let resolved_base = self.resolve_base_type(&base_ty);
                let (struct_name, base_generics) = match &resolved_base {
                    TypeExpr::Simple { name, generics, .. } => (name.clone(), generics.clone()),
                    _ => {
                        return Err(TypeError {
                            message:
                                "Functional struct update (`with { ... }`) requires a struct value"
                                    .into(),
                            span: span.clone(),
                        });
                    }
                };
                let expected_fields = self
                    .structs
                    .get(&struct_name)
                    .cloned()
                    .ok_or_else(|| TypeError {
                        message: format!(
                            "Functional struct update (`with {{ ... }}`) requires a declared struct type, found '{}'",
                            struct_name
                        ),
                        span: span.clone(),
                    })?;
                let gparams = self
                    .struct_generics
                    .get(&struct_name)
                    .cloned()
                    .unwrap_or_default();
                let mut subst: HashMap<String, TypeExpr> = HashMap::new();
                for (gp, concrete) in gparams.iter().zip(base_generics.iter()) {
                    subst.insert(gp.clone(), concrete.clone());
                }

                let mut seen_fields = HashMap::new();
                for (field_name, field_expr) in updates {
                    let expected_field = expected_fields
                        .iter()
                        .find(|f| &f.name == field_name)
                        .ok_or_else(|| TypeError {
                            message: format!(
                                "El campo '{}' no existe en el struct '{}'",
                                field_name, struct_name
                            ),
                            span: span.clone(),
                        })?;

                    if seen_fields.contains_key(field_name) {
                        return Err(TypeError {
                            message: format!(
                                "Campo duplicado '{}' en actualización de '{}'",
                                field_name, struct_name
                            ),
                            span: span.clone(),
                        });
                    }

                    let actual_field_type =
                        self.infer_expr(field_expr, env, fn_return_type, loop_depth, span)?;
                    if self.expression_is_borrowed_identity(field_expr, &actual_field_type, env) {
                        return Err(TypeError {
                            message: "Error de ownership: no se puede almacenar en un struct un recurso derivado de un préstamo.".into(),
                            span: span.clone(),
                        });
                    }
                    let resolved_field_ty =
                        Self::substitute_type(&expected_field.type_expr, &subst);
                    self.expect_type(&resolved_field_ty, &actual_field_type, span)?;
                    if Self::is_unique_type(&resolved_field_ty) {
                        self.consume_expr_if_unique_typed(
                            field_expr,
                            &actual_field_type,
                            env,
                            span,
                        )?;
                    }
                    seen_fields.insert(field_name.clone(), true);
                }

                // Consume base if it is unique (moving remaining fields into the new struct)
                if Self::is_unique_type(&base_ty) {
                    self.consume_expr_if_unique_typed(base, &base_ty, env, span)?;
                }

                Ok(base_ty)
            }

            Expr::Pipeline { left, right } => {
                if let Expr::Call {
                    callee,
                    type_args,
                    args,
                } = &**right
                    && let Expr::Variable(func_name) = &**callee
                {
                    self.reject_ambient_capability_constructor(func_name, env, span)?;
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
                        type_args,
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
                        let substitutions = self.check_call_arguments(
                            CallContext {
                                func_name,
                                explicit_type_args: type_args,
                                arguments: &call_arguments,
                                expected_types: &signature.params,
                                generic_params: &signature.generics,
                                precomputed_first: Some(&left_ty),
                                fn_return_type,
                                loop_depth,
                                span,
                            },
                            env,
                        )?;
                        return Ok(Self::substitute_type(
                            &signature.return_type,
                            &substitutions,
                        ));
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
                            let left_ty =
                                self.infer_expr(left, env, fn_return_type, loop_depth, span)?;
                            let mut call_arguments = Vec::with_capacity(args.len() + 1);
                            call_arguments.push(left.as_ref());
                            call_arguments.extend(args.iter());
                            self.check_call_arguments(
                                CallContext {
                                    func_name,
                                    explicit_type_args: &[],
                                    arguments: &call_arguments,
                                    expected_types: &params,
                                    generic_params: &[],
                                    precomputed_first: Some(&left_ty),
                                    fn_return_type,
                                    loop_depth,
                                    span,
                                },
                                env,
                            )?;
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

            Expr::Call {
                callee,
                type_args,
                args,
            } => {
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
                    if matches!(&resolved_base_ty, TypeExpr::Simple { name, .. } if name == "Unknown")
                    {
                        return Err(TypeError {
                            message: format!(
                                "Cannot call method '.{}()' on value of unknown type; add an explicit type annotation",
                                field
                            ),
                            span: span.clone(),
                        });
                    }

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

                    let resolved_sig = candidate_names
                        .iter()
                        .find_map(|m| self.functions.get(m).cloned());

                    if resolved_sig.is_none()
                        && let TypeExpr::Simple { name: res_n, .. } = &resolved_base_ty
                    {
                        if field == "len"
                            && args.is_empty()
                            && matches!(res_n.as_str(), "String" | "List")
                        {
                            return Ok(Self::simple_type("Int"));
                        }
                        if let Some(ufcs_name) = super::ufcs_stdlib_candidate(res_n, field) {
                            let mut ufcs_args = Vec::with_capacity(args.len() + 1);
                            ufcs_args.push((**base).clone());
                            ufcs_args.extend(args.iter().cloned());
                            if let Some(res) = self.try_check_polymorphic_builtin(
                                &ufcs_name,
                                &[],
                                &ufcs_args,
                                env,
                                fn_return_type,
                                loop_depth,
                                span,
                            ) {
                                return res;
                            }
                            if self.functions.contains_key(&ufcs_name) {
                                return self.infer_expr(
                                    &Expr::Call {
                                        callee: Box::new(Expr::Variable(ufcs_name)),
                                        type_args: Vec::new(),
                                        args: ufcs_args,
                                    },
                                    env,
                                    fn_return_type,
                                    loop_depth,
                                    span,
                                );
                            }
                        }
                    }

                    let signature = resolved_sig.ok_or_else(|| TypeError {
                        message: format!(
                            "Type '{}' does not implement method '{}'",
                            crate::mcp::introspect::format_type_expr(&raw_base_ty),
                            field
                        ),
                        span: span.clone(),
                    })?;

                    if args.len() + 1 != signature.params.len() {
                        return Err(TypeError {
                            message: format!(
                                "Method '.{}()' expects {} additional argument(s), got {}",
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
                    let substitutions = self.check_call_arguments(
                        CallContext {
                            func_name: field,
                            explicit_type_args: &[],
                            arguments: &call_arguments,
                            expected_types: &signature.params,
                            generic_params: &signature.generics,
                            precomputed_first: Some(&raw_base_ty),
                            fn_return_type,
                            loop_depth,
                            span,
                        },
                        env,
                    )?;
                    return Ok(Self::substitute_type(
                        &signature.return_type,
                        &substitutions,
                    ));
                }

                // 2. Llamadas directas `funcion(...)` (newtype, variantes predeclaradas, polimórficas, stdlib, genéricas o closures)
                if let Expr::Variable(func_name) = &**callee {
                    self.reject_ambient_capability_constructor(func_name, env, span)?;
                    if !env.contains_key(func_name)
                        && !self.functions.contains_key(func_name)
                        && matches!(func_name.as_str(), "Ok" | "Err" | "Some")
                    {
                        let enum_name = if func_name == "Some" {
                            "Option"
                        } else {
                            "Result"
                        };
                        return self.infer_expr(
                            &Expr::Path {
                                type_name: enum_name.to_string(),
                                member: func_name.clone(),
                                args: Some(args.clone()),
                            },
                            env,
                            fn_return_type,
                            loop_depth,
                            span,
                        );
                    }
                    if let Some(inner_ty) = self.newtypes.get(func_name).cloned() {
                        if args.len() != 1 {
                            return Err(TypeError {
                                message: format!(
                                    "Newtype constructor '{}' expects 1 argument, got {}",
                                    func_name,
                                    args.len()
                                ),
                                span: span.clone(),
                            });
                        }
                        let val_expr = match &args[0] {
                            Expr::NamedArg { name, value } if name == "value" => value.as_ref(),
                            Expr::NamedArg { name, .. } => {
                                return Err(TypeError {
                                    message: format!(
                                        "Newtype constructor '{}' only accepts field 'value', got '{}'",
                                        func_name, name
                                    ),
                                    span: span.clone(),
                                });
                            }
                            other => other,
                        };
                        let val_ty =
                            self.infer_expr(val_expr, env, fn_return_type, loop_depth, span)?;
                        self.expect_type(&inner_ty, &val_ty, span)?;
                        return Ok(Self::simple_type(func_name));
                    }

                    if let Some(signature) = self.functions.get(func_name).cloned()
                        && signature.params.len() == args.len()
                        && !args.iter().any(|a| matches!(a, Expr::NamedArg { .. }))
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
                        type_args,
                        args,
                        env,
                        fn_return_type,
                        loop_depth,
                        span,
                    ) {
                        return res;
                    }

                    if let Some(signature) = self.functions.get(func_name).cloned() {
                        let has_named = args.iter().any(|a| matches!(a, Expr::NamedArg { .. }));
                        let resolved_owned: Option<Vec<Expr>> =
                            if has_named || args.len() < signature.params.len() {
                                if let Some(meta) = self.fn_param_meta.get(func_name).cloned() {
                                    Some(super::resolve_call_args(func_name, &meta, args).map_err(
                                        |message| TypeError {
                                            message,
                                            span: span.clone(),
                                        },
                                    )?)
                                } else {
                                    None
                                }
                            } else {
                                None
                            };
                        let effective_args: &[Expr] = resolved_owned.as_deref().unwrap_or(args);
                        if effective_args.len() != signature.params.len() {
                            return Err(TypeError {
                                message: format!(
                                    "Function '{}' expects {} argument(s), got {}",
                                    func_name,
                                    signature.params.len(),
                                    effective_args.len()
                                ),
                                span: span.clone(),
                            });
                        }
                        if resolved_owned.is_some() {
                            self.validate_call_aliasing(
                                &effective_args.iter().collect::<Vec<_>>(),
                                &signature.params,
                                env,
                                span,
                            )?;
                        }
                        let args_refs = effective_args.iter().collect::<Vec<_>>();
                        let substitutions = self.check_call_arguments(
                            CallContext {
                                func_name,
                                explicit_type_args: type_args,
                                arguments: &args_refs,
                                expected_types: &signature.params,
                                generic_params: &signature.generics,
                                precomputed_first: None,
                                fn_return_type,
                                loop_depth,
                                span,
                            },
                            env,
                        )?;
                        return Ok(Self::substitute_type(
                            &signature.return_type,
                            &substitutions,
                        ));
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
                            let args_refs = args.iter().collect::<Vec<_>>();
                            self.check_call_arguments(
                                CallContext {
                                    func_name,
                                    explicit_type_args: &[],
                                    arguments: &args_refs,
                                    expected_types: &params,
                                    generic_params: &[],
                                    precomputed_first: None,
                                    fn_return_type,
                                    loop_depth,
                                    span,
                                },
                                env,
                            )?;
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
