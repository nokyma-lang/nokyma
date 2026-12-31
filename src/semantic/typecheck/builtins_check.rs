use super::{TypeChecker, TypeError, VarBinding};
use crate::frontend::ast::*;
use std::collections::HashMap;

impl TypeChecker {
    /// Verifica llamadas a primitivas polimórficas de stdlib (`channel`, `send`, `recv`,
    /// `print`, `to_string`, `to_int`, `to_float`). Devuelve `Some(Result)` si `func_name`
    /// es una primitiva polimórfica, o `None` para continuar con resolución normal de `self.functions`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_check_polymorphic_builtin(
        &self,
        func_name: &str,
        type_args: &[TypeExpr],
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Option<Result<TypeExpr, TypeError>> {
        if let Some(res) = self.try_check_v12_builtin(
            func_name,
            type_args,
            args,
            env,
            fn_return_type,
            loop_depth,
            span,
        ) {
            return Some(res);
        }
        match func_name {
            "host_log" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'host_log' espera 1 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let msg_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&Self::simple_type("String"), &msg_ty, span) {
                    return Some(Err(e));
                }
                Some(Ok(Self::simple_type("Unit")))
            }
            "host_call" => {
                if args.len() != 2 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'host_call' espera 2 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let op_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span) {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&Self::simple_type("String"), &op_ty, span) {
                    return Some(Err(e));
                }
                let arg_ty = match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&Self::simple_type("String"), &arg_ty, span) {
                    return Some(Err(e));
                }
                Some(Ok(Self::simple_type("String")))
            }
            "channel" => {
                if !args.is_empty() {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'channel' espera 0 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                Some(Ok(TypeExpr::Channel(Box::new(Self::simple_type(
                    "Unknown",
                )))))
            }
            "channel_bounded" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'channel_bounded' espera 1 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let cap_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&Self::simple_type("Int"), &cap_ty, span) {
                    return Some(Err(e));
                }
                Some(Ok(TypeExpr::Channel(Box::new(Self::simple_type(
                    "Unknown",
                )))))
            }
            "send" => Some(self.check_builtin_send(args, env, fn_return_type, loop_depth, span)),
            "recv" => Some(self.check_builtin_recv(args, env, fn_return_type, loop_depth, span)),
            "recv_timeout_or" => {
                if args.len() != 3 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'recv_timeout_or' espera 3 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let ch_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span) {
                    Ok(t) => self.resolve_base_type(&t),
                    Err(e) => return Some(Err(e)),
                };
                let inner_ty = match ch_ty {
                    TypeExpr::Channel(inner) => *inner,
                    other => {
                        return Some(Err(TypeError {
                            message: format!(
                                "'recv_timeout_or' requires Channel[T] as 1st argument, found {:?}",
                                other
                            ),
                            span: span.clone(),
                        }));
                    }
                };
                let ms_ty = match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span) {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&Self::simple_type("Int"), &ms_ty, span) {
                    return Some(Err(e));
                }
                let def_ty = match self.infer_expr(&args[2], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&inner_ty, &def_ty, span) {
                    return Some(Err(e));
                }
                Some(Ok(def_ty))
            }
            "send_cancelable" => Some(self.check_builtin_send_cancelable(
                args,
                env,
                fn_return_type,
                loop_depth,
                span,
            )),
            "recv_cancelable" => Some(self.check_builtin_recv_cancelable(
                args,
                false,
                env,
                fn_return_type,
                loop_depth,
                span,
            )),
            "recv_timeout_cancelable" => Some(self.check_builtin_recv_cancelable(
                args,
                true,
                env,
                fn_return_type,
                loop_depth,
                span,
            )),
            "map_new" => {
                if !args.is_empty() {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'map_new' espera 0 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                Some(Ok(TypeExpr::Simple {
                    qualifier: None,
                    name: "Map".into(),
                    generics: vec![Self::simple_type("Unknown"), Self::simple_type("Unknown")],
                }))
            }
            "map_set" => {
                if args.len() != 3 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'map_set' espera 3 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let map_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let key_ty = match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let resolved_k = if let TypeExpr::Simple { name, generics, .. } = &map_ty
                    && name == "Map"
                    && let Some(k) = generics.first()
                    && !matches!(k, TypeExpr::Simple { name: kn, .. } if kn == "Unknown")
                {
                    if let Err(e) = self.expect_type(k, &key_ty, span) {
                        return Some(Err(e));
                    }
                    k.clone()
                } else {
                    key_ty.clone()
                };
                let val_ty = match self.infer_expr(&args[2], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                Some(Ok(TypeExpr::Simple {
                    qualifier: None,
                    name: "Map".into(),
                    generics: vec![resolved_k, val_ty],
                }))
            }
            "map_get" | "map_get_or" => {
                if args.len() != 3 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'map_get' espera 3 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let map_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let key_ty = match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let TypeExpr::Simple { name, generics, .. } = &map_ty
                    && name == "Map"
                    && let Some(k) = generics.first()
                    && !matches!(k, TypeExpr::Simple { name: kn, .. } if kn == "Unknown")
                    && let Err(e) = self.expect_type(k, &key_ty, span)
                {
                    return Some(Err(e));
                }
                Some(self.infer_expr(&args[2], env, fn_return_type, loop_depth, span))
            }
            "map_has" => {
                if args.len() != 2 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'map_has' espera 2 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let map_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let key_ty = match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let TypeExpr::Simple { name, generics, .. } = &map_ty
                    && name == "Map"
                    && let Some(k) = generics.first()
                    && !matches!(k, TypeExpr::Simple { name: kn, .. } if kn == "Unknown")
                    && let Err(e) = self.expect_type(k, &key_ty, span)
                {
                    return Some(Err(e));
                }
                Some(Ok(Self::simple_type("Bool")))
            }
            "map_remove" => {
                if args.len() != 2 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'map_remove' espera 2 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let map_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let key_ty = match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let TypeExpr::Simple { name, generics, .. } = &map_ty
                    && name == "Map"
                    && let Some(k) = generics.first()
                    && !matches!(k, TypeExpr::Simple { name: kn, .. } if kn == "Unknown")
                    && let Err(e) = self.expect_type(k, &key_ty, span)
                {
                    return Some(Err(e));
                }
                Some(Ok(map_ty))
            }
            "map_keys" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'map_keys' espera 1 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                if let Err(e) = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span) {
                    return Some(Err(e));
                }
                Some(Ok(TypeExpr::Simple {
                    qualifier: None,
                    name: "List".into(),
                    generics: vec![Self::simple_type("String")],
                }))
            }
            "map_len" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'map_len' espera 1 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                if let Err(e) = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span) {
                    return Some(Err(e));
                }
                Some(Ok(Self::simple_type("Int")))
            }
            "err_context" => {
                if args.len() != 2 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'err_context' espera 2 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let res_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let msg_ty = match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&Self::simple_type("String"), &msg_ty, span) {
                    return Some(Err(e));
                }
                Some(Ok(res_ty))
            }
            "assert" => {
                if args.is_empty() || args.len() > 2 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'assert' espera 1 o 2 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let cond_ty = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                if let Err(e) = self.expect_type(&cond_ty, &Self::simple_type("Bool"), span) {
                    return Some(Err(e));
                }
                if args.len() == 2 {
                    let msg_ty =
                        match self.infer_expr(&args[1], env, fn_return_type, loop_depth, span) {
                            Ok(t) => t,
                            Err(e) => return Some(Err(e)),
                        };
                    if let Err(e) = self.expect_type(&msg_ty, &Self::simple_type("String"), span) {
                        return Some(Err(e));
                    }
                }
                Some(Ok(Self::simple_type("Unit")))
            }
            "print" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'print' espera 1 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                Some(
                    self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                        .map(|_| Self::simple_type("Unit")),
                )
            }
            "to_string" | "json_stringify" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función '{}' espera 1 argumentos, pero se pasaron {}",
                            func_name,
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                Some(
                    self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)
                        .map(|_| Self::simple_type("String")),
                )
            }
            "to_int" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'to_int' espera 1 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let raw = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span) {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let resolved = self.resolve_base_type(&raw);
                match resolved {
                    TypeExpr::Simple { ref name, .. }
                        if matches!(name.as_str(), "Int" | "Float" | "Bool" | "String") =>
                    {
                        Some(Ok(Self::simple_type("Int")))
                    }
                    other => Some(Err(TypeError {
                        message: format!("'to_int' no soporta conversión desde {:?}", other),
                        span: span.clone(),
                    })),
                }
            }
            "to_float" => {
                if args.len() != 1 {
                    return Some(Err(TypeError {
                        message: format!(
                            "La función 'to_float' espera 1 argumentos, pero se pasaron {}",
                            args.len()
                        ),
                        span: span.clone(),
                    }));
                }
                let raw = match self.infer_expr(&args[0], env, fn_return_type, loop_depth, span) {
                    Ok(t) => t,
                    Err(e) => return Some(Err(e)),
                };
                let resolved = self.resolve_base_type(&raw);
                match resolved {
                    TypeExpr::Simple { ref name, .. }
                        if matches!(name.as_str(), "Int" | "Float" | "String") =>
                    {
                        Some(Ok(Self::simple_type("Float")))
                    }
                    other => Some(Err(TypeError {
                        message: format!("'to_float' no soporta conversión desde {:?}", other),
                        span: span.clone(),
                    })),
                }
            }
            "http_json" => {
                Some(self.check_builtin_http_json(args, env, fn_return_type, loop_depth, span))
            }
            _ => None,
        }
    }

    fn check_builtin_http_json(
        &self,
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        if args.len() != 3 {
            return Err(TypeError {
                message: format!(
                    "La función 'http_json' espera 3 argumentos, pero se pasaron {}",
                    args.len()
                ),
                span: span.clone(),
            });
        }
        let reply_ty = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)?;
        let expected_reply = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Unique),
            name: "HttpReply".into(),
            generics: vec![],
        };
        self.expect_type(&expected_reply, &reply_ty, span)?;
        self.consume_expr_if_unique_typed(&args[0], &reply_ty, env, span)?;

        let status_ty = self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)?;
        self.expect_type(&Self::simple_type("Int"), &status_ty, span)?;

        let raw_payload_ty = self.infer_expr(&args[2], env, fn_return_type, loop_depth, span)?;
        let payload_ty = self.resolve_base_type(&raw_payload_ty);
        let is_valid_schema_type = match &payload_ty {
            TypeExpr::Simple { name, generics, .. } if generics.is_empty() => {
                self.structs.contains_key(name)
            }
            TypeExpr::Simple { name, generics, .. } if name == "List" => match generics.first() {
                Some(TypeExpr::Simple { name: inner, .. }) => self.structs.contains_key(inner),
                _ => false,
            },
            _ => false,
        };

        if !is_valid_schema_type {
            return Err(TypeError {
                message: format!(
                    "'http_json' exige un 'struct' explícito o 'List[Struct]' como payload para garantizar esquema OpenAPI 3.1 determinista; encontrado {:?}",
                    payload_ty
                ),
                span: span.clone(),
            });
        }

        Ok(Self::simple_type("Unit"))
    }

    fn check_builtin_send(
        &self,
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        if args.len() != 2 {
            return Err(TypeError {
                message: format!(
                    "La función 'send' espera 2 argumentos, pero se pasaron {}",
                    args.len()
                ),
                span: span.clone(),
            });
        }
        let raw_ch = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)?;
        let ch_ty = self.resolve_base_type(&raw_ch);
        let elem_ty = match ch_ty {
            TypeExpr::Channel(inner) => *inner,
            other => {
                return Err(TypeError {
                    message: format!(
                        "El primer argumento de 'send' debe ser Channel[T], encontrado {:?}",
                        other
                    ),
                    span: span.clone(),
                });
            }
        };

        let val_ty = self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)?;
        if matches!(
            val_ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                ..
            }
        ) {
            return Err(TypeError {
                message: "Concurrencia Share-Nothing violada: no se puede enviar una referencia prestada ('borrow') a través de un Channel.".into(),
                span: span.clone(),
            });
        }
        self.expect_type(&elem_ty, &val_ty, span)?;
        self.consume_expr_if_unique_typed(&args[1], &val_ty, env, span)?;
        Ok(Self::simple_type("Unit"))
    }

    fn check_builtin_recv(
        &self,
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        if args.len() != 1 {
            return Err(TypeError {
                message: format!(
                    "La función 'recv' espera 1 argumentos, pero se pasaron {}",
                    args.len()
                ),
                span: span.clone(),
            });
        }
        let raw_ch = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)?;
        let ch_ty = self.resolve_base_type(&raw_ch);
        match ch_ty {
            TypeExpr::Channel(inner) => Ok(*inner),
            other => Err(TypeError {
                message: format!("'recv' espera un Channel[T], encontrado {:?}", other),
                span: span.clone(),
            }),
        }
    }

    fn check_builtin_send_cancelable(
        &self,
        args: &[Expr],
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        if args.len() != 3 {
            return Err(TypeError {
                message: format!(
                    "La función 'send_cancelable' espera 3 argumentos, pero se pasaron {}",
                    args.len()
                ),
                span: span.clone(),
            });
        }
        let channel_ty = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)?;
        let inner_ty = match self.resolve_base_type(&channel_ty) {
            TypeExpr::Channel(inner) => *inner,
            other => {
                return Err(TypeError {
                    message: format!(
                        "'send_cancelable' requires Channel[T] as 1st argument, found {:?}",
                        other
                    ),
                    span: span.clone(),
                });
            }
        };
        let value_ty = self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)?;
        if matches!(
            value_ty,
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                ..
            }
        ) {
            return Err(TypeError {
                message: "Concurrencia Share-Nothing violada: no se puede enviar una referencia prestada ('borrow') a través de send_cancelable."
                    .into(),
                span: span.clone(),
            });
        }
        self.expect_type(&inner_ty, &value_ty, span)?;
        self.consume_expr_if_unique_typed(&args[1], &value_ty, env, span)?;
        let token_ty = self.infer_expr(&args[2], env, fn_return_type, loop_depth, span)?;
        self.expect_type(&Self::simple_type("CancellationToken"), &token_ty, span)?;
        Ok(TypeExpr::Simple {
            qualifier: None,
            name: "Result".into(),
            generics: vec![
                Self::simple_type("ChannelSendOutcome"),
                Self::simple_type("String"),
            ],
        })
    }

    fn check_builtin_recv_cancelable(
        &self,
        args: &[Expr],
        timed: bool,
        env: &mut HashMap<String, VarBinding>,
        fn_return_type: &TypeExpr,
        loop_depth: usize,
        span: &Span,
    ) -> Result<TypeExpr, TypeError> {
        let expected = if timed { 3 } else { 2 };
        if args.len() != expected {
            return Err(TypeError {
                message: format!(
                    "La función '{}' espera {} argumentos, pero se pasaron {}",
                    if timed {
                        "recv_timeout_cancelable"
                    } else {
                        "recv_cancelable"
                    },
                    expected,
                    args.len()
                ),
                span: span.clone(),
            });
        }
        let channel_ty = self.infer_expr(&args[0], env, fn_return_type, loop_depth, span)?;
        let inner_ty = match self.resolve_base_type(&channel_ty) {
            TypeExpr::Channel(inner) => *inner,
            other => {
                return Err(TypeError {
                    message: format!(
                        "cancelable receive requires Channel[T] as 1st argument, found {:?}",
                        other
                    ),
                    span: span.clone(),
                });
            }
        };
        let token_index = if timed {
            let timeout_ty = self.infer_expr(&args[1], env, fn_return_type, loop_depth, span)?;
            self.expect_type(&Self::simple_type("Int"), &timeout_ty, span)?;
            2
        } else {
            1
        };
        let token_ty =
            self.infer_expr(&args[token_index], env, fn_return_type, loop_depth, span)?;
        self.expect_type(&Self::simple_type("CancellationToken"), &token_ty, span)?;
        let outcome = TypeExpr::Simple {
            qualifier: None,
            name: "ChannelRecvOutcome".into(),
            generics: vec![inner_ty],
        };
        Ok(TypeExpr::Simple {
            qualifier: None,
            name: "Result".into(),
            generics: vec![outcome, Self::simple_type("String")],
        })
    }
}
