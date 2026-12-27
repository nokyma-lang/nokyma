//! Lowering of `json_decode[T](raw)` into the internal `__json_decode_schema(raw, schema)`
//! primitive plus synthesized, **non-aborting** refinement validators.
//!
//! The schema descriptor format matches `src/stdlib/json.rs`:
//! `{"k":"Int"|"Float"|"Bool"|"String"}`, `{"k":"Option"|"List"|"Map","inner":S}`,
//! `{"k":"Struct","name":N,"fields":[{"n":F,"t":S}]}` and
//! `{"k":"Enum","name":N,"variants":[{"n":V,"p":[S...]}]}`.
//!
//! Whenever the target type (or any nested field, element or variant payload) carries a
//! `where` refinement, a lifted validator `__nk_json_refine_<N>(v, path)` is generated. It
//! evaluates the lowered predicate with `IrExpr::If` (never `IrStmt::Assert`) and returns
//! `Result::Err(DecodeError { .. })` instead of aborting the process.

use super::{LoweringContext, contracts};
use crate::frontend::ast::*;
use crate::ir::*;
use std::collections::HashMap;

fn lit_str(s: &str) -> IrExpr {
    IrExpr::Literal(Literal::String(s.to_string()))
}

fn var(s: &str) -> IrExpr {
    IrExpr::Var(s.to_string())
}

fn call(name: &str, args: Vec<IrExpr>) -> IrExpr {
    IrExpr::Call {
        callee: Box::new(var(name)),
        args,
    }
}

fn concat(a: IrExpr, b: IrExpr) -> IrExpr {
    IrExpr::Binary {
        op: BinaryOp::Add,
        left: Box::new(a),
        right: Box::new(b),
    }
}

fn ok_unit() -> IrExpr {
    IrExpr::EnumInit {
        enum_name: "Result".into(),
        variant: "Ok".into(),
        args: vec![IrExpr::Literal(Literal::Int(0))],
    }
}

fn json_escape(s: &str) -> String {
    crate::stdlib::json::escape_json_str(s)
}

impl LoweringContext {
    fn json_subst(generic_names: &[String], args: &[TypeExpr]) -> HashMap<String, TypeExpr> {
        generic_names
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect()
    }

    fn json_apply(ty: &TypeExpr, subst: &HashMap<String, TypeExpr>) -> TypeExpr {
        match ty {
            TypeExpr::Simple {
                qualifier,
                name,
                generics,
            } => {
                if generics.is_empty()
                    && let Some(b) = subst.get(name)
                {
                    return b.clone();
                }
                TypeExpr::Simple {
                    qualifier: qualifier.clone(),
                    name: name.clone(),
                    generics: generics
                        .iter()
                        .map(|g| Self::json_apply(g, subst))
                        .collect(),
                }
            }
            other => other.clone(),
        }
    }

    /// Builds the JSON schema descriptor for `ty`.
    pub(super) fn json_schema_for(&self, ty: &TypeExpr) -> String {
        match ty {
            TypeExpr::Simple { name, generics, .. } => match name.as_str() {
                "Int" | "Float" | "Bool" | "String" => format!("{{\"k\":\"{}\"}}", name),
                "Option" | "List" | "Map" => {
                    let inner = if name == "Map" {
                        generics.get(1)
                    } else {
                        generics.first()
                    };
                    let inner_schema = inner
                        .map(|t| self.json_schema_for(t))
                        .unwrap_or_else(|| "{\"k\":\"String\"}".into());
                    format!("{{\"inner\":{},\"k\":\"{}\"}}", inner_schema, name)
                }
                _ => {
                    if let Some(td) = self.json_type_decls.get(name) {
                        let subst = Self::json_subst(&td.generics, generics);
                        return match &td.type_expr {
                            TypeExpr::Sum(variants) => {
                                let vs: Vec<String> = variants
                                    .iter()
                                    .map(|v| {
                                        let ps: Vec<String> = v
                                            .parameters
                                            .iter()
                                            .map(|p| {
                                                self.json_schema_for(&Self::json_apply(p, &subst))
                                            })
                                            .collect();
                                        format!(
                                            "{{\"n\":{},\"p\":[{}]}}",
                                            json_escape(&v.name),
                                            ps.join(",")
                                        )
                                    })
                                    .collect();
                                format!(
                                    "{{\"k\":\"Enum\",\"name\":{},\"variants\":[{}]}}",
                                    json_escape(name),
                                    vs.join(",")
                                )
                            }
                            TypeExpr::Product(fields) => {
                                self.json_struct_schema(name, fields, &subst)
                            }
                            base => {
                                let inner = self.json_schema_for(&Self::json_apply(base, &subst));
                                // Keep the nominal label so errors mention the refined alias.
                                inner.replacen(
                                    '{',
                                    &format!("{{\"label\":{},", json_escape(name)),
                                    1,
                                )
                            }
                        };
                    }
                    if let Some(sd) = self.json_struct_decls.get(name) {
                        let subst = Self::json_subst(&sd.generics, generics);
                        return self.json_struct_schema(name, &sd.fields, &subst);
                    }
                    // Unknown at lowering time: the typechecker already rejected it.
                    "{\"k\":\"String\"}".into()
                }
            },
            TypeExpr::Product(fields) => self.json_struct_schema("Struct", fields, &HashMap::new()),
            _ => "{\"k\":\"String\"}".into(),
        }
    }

    fn json_struct_schema(
        &self,
        name: &str,
        fields: &[FieldDecl],
        subst: &HashMap<String, TypeExpr>,
    ) -> String {
        let fs: Vec<String> = fields
            .iter()
            .map(|f| {
                format!(
                    "{{\"n\":{},\"t\":{}}}",
                    json_escape(&f.name),
                    self.json_schema_for(&Self::json_apply(&f.type_expr, subst))
                )
            })
            .collect();
        format!(
            "{{\"fields\":[{}],\"k\":\"Struct\",\"name\":{}}}",
            fs.join(","),
            json_escape(name)
        )
    }

    /// Whether `ty` (transitively) carries any `where` refinement that must be validated.
    fn json_needs_refine(&self, ty: &TypeExpr, depth: usize) -> bool {
        if depth > 32 {
            return false;
        }
        match ty {
            TypeExpr::Simple { name, generics, .. } => match name.as_str() {
                "Int" | "Float" | "Bool" | "String" => false,
                "Option" | "List" | "Map" => generics
                    .iter()
                    .any(|g| self.json_needs_refine(g, depth + 1)),
                _ => {
                    if let Some(td) = self.json_type_decls.get(name) {
                        if td.refinement.is_some() {
                            return true;
                        }
                        let subst = Self::json_subst(&td.generics, generics);
                        return match &td.type_expr {
                            TypeExpr::Sum(vs) => vs.iter().any(|v| {
                                v.parameters.iter().any(|p| {
                                    self.json_needs_refine(&Self::json_apply(p, &subst), depth + 1)
                                })
                            }),
                            TypeExpr::Product(fs) => fs.iter().any(|f| {
                                f.constraint.is_some()
                                    || self.json_needs_refine(
                                        &Self::json_apply(&f.type_expr, &subst),
                                        depth + 1,
                                    )
                            }),
                            base => {
                                self.json_needs_refine(&Self::json_apply(base, &subst), depth + 1)
                            }
                        };
                    }
                    if let Some(sd) = self.json_struct_decls.get(name) {
                        let subst = Self::json_subst(&sd.generics, generics);
                        return sd.fields.iter().any(|f| {
                            f.constraint.is_some()
                                || self.json_needs_refine(
                                    &Self::json_apply(&f.type_expr, &subst),
                                    depth + 1,
                                )
                        });
                    }
                    false
                }
            },
            _ => false,
        }
    }

    fn json_fresh(&mut self, prefix: &str) -> String {
        self.json_counter += 1;
        format!("__nk_j{}_{}", prefix, self.json_counter)
    }

    fn json_fail(path: IrExpr, expected: &str, found: IrExpr, message: IrExpr) -> IrStmt {
        IrStmt::Return(Some(IrExpr::EnumInit {
            enum_name: "Result".into(),
            variant: "Err".into(),
            args: vec![IrExpr::StructInit {
                name: "DecodeError".into(),
                fields: vec![
                    ("path".into(), path),
                    ("expected".into(), lit_str(expected)),
                    ("found".into(), found),
                    ("message".into(), message),
                ],
            }],
        }))
    }

    /// Emits `match <check> { Err(e) => return Err(e), _ => {} }`.
    fn json_propagate(check: IrExpr) -> IrStmt {
        IrStmt::Expr(IrExpr::Match {
            target: Box::new(check),
            arms: vec![
                IrMatchArm {
                    pattern: IrPattern::Variant {
                        enum_name: Some("Result".into()),
                        variant: "Err".into(),
                        subpatterns: vec![IrPattern::Variable("__nk_jerr".into())],
                    },
                    body: vec![IrStmt::Return(Some(IrExpr::EnumInit {
                        enum_name: "Result".into(),
                        variant: "Err".into(),
                        args: vec![var("__nk_jerr")],
                    }))],
                },
                IrMatchArm {
                    pattern: IrPattern::Wildcard,
                    body: vec![IrStmt::Expr(IrExpr::Literal(Literal::Int(0)))],
                },
            ],
        })
    }

    /// Emits a predicate check `if !(pred) { return Err(DecodeError{..}) }`.
    fn json_pred_check(pred: IrExpr, value: IrExpr, path: IrExpr, label: &str) -> IrStmt {
        let message = concat(
            lit_str(&format!("Refinement '{}' violated at ", label)),
            path.clone(),
        );
        IrStmt::Expr(IrExpr::If {
            condition: Box::new(IrExpr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(pred),
            }),
            then_branch: vec![Self::json_fail(
                path,
                label,
                call("to_string", vec![value]),
                message,
            )],
            else_branch: None,
        })
    }

    /// Returns statements validating `value` (already decoded) against `ty`'s refinements.
    fn json_refine_stmts(&mut self, ty: &TypeExpr, value: IrExpr, path: IrExpr) -> Vec<IrStmt> {
        if !self.json_needs_refine(ty, 0) {
            return vec![];
        }
        let fn_name = self.json_refine_fn(ty);
        vec![Self::json_propagate(call(&fn_name, vec![value, path]))]
    }

    /// Generates (memoized) the lifted validator function for `ty` and returns its name.
    fn json_refine_fn(&mut self, ty: &TypeExpr) -> String {
        let key = crate::i18n::type_to_string(ty);
        if let Some(n) = self.json_refine_cache.get(&key) {
            return n.clone();
        }
        let fn_name = format!("__nk_json_refine_{}", self.json_refine_cache.len());
        self.json_refine_cache.insert(key, fn_name.clone());

        let v = var("v");
        let path = var("path");
        let mut body: Vec<IrStmt> = Vec::new();

        if let TypeExpr::Simple { name, generics, .. } = ty {
            match name.as_str() {
                "Option" => {
                    let inner = generics[0].clone();
                    let x = self.json_fresh("x");
                    let inner_stmts = self.json_refine_stmts(&inner, var(&x), path.clone());
                    body.push(IrStmt::Expr(IrExpr::Match {
                        target: Box::new(v.clone()),
                        arms: vec![
                            IrMatchArm {
                                pattern: IrPattern::Variant {
                                    enum_name: Some("Option".into()),
                                    variant: "Some".into(),
                                    subpatterns: vec![IrPattern::Variable(x.clone())],
                                },
                                body: {
                                    let mut b = inner_stmts;
                                    b.push(IrStmt::Expr(IrExpr::Literal(Literal::Int(0))));
                                    b
                                },
                            },
                            IrMatchArm {
                                pattern: IrPattern::Wildcard,
                                body: vec![IrStmt::Expr(IrExpr::Literal(Literal::Int(0)))],
                            },
                        ],
                    }));
                }
                "List" | "Map" => {
                    let inner = if name == "Map" {
                        generics[1].clone()
                    } else {
                        generics[0].clone()
                    };
                    let items = self.json_fresh("items");
                    let i = self.json_fresh("i");
                    let source = if name == "Map" {
                        call("map_values", vec![v.clone()])
                    } else {
                        v.clone()
                    };
                    body.push(IrStmt::Let {
                        name: items.clone(),
                        value: source,
                    });
                    body.push(IrStmt::Let {
                        name: i.clone(),
                        value: IrExpr::Literal(Literal::Int(0)),
                    });
                    let elem = IrExpr::Index {
                        base: Box::new(var(&items)),
                        index: Box::new(var(&i)),
                    };
                    let elem_path = concat(
                        concat(path.clone(), lit_str("[")),
                        concat(call("to_string", vec![var(&i)]), lit_str("]")),
                    );
                    let mut loop_body = self.json_refine_stmts(&inner, elem, elem_path);
                    loop_body.push(IrStmt::Assign {
                        target: i.clone(),
                        value: IrExpr::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(var(&i)),
                            right: Box::new(IrExpr::Literal(Literal::Int(1))),
                        },
                    });
                    body.push(IrStmt::While {
                        condition: IrExpr::Binary {
                            op: BinaryOp::Lt,
                            left: Box::new(var(&i)),
                            right: Box::new(IrExpr::FieldAccess {
                                base: Box::new(var(&items)),
                                field: "length".into(),
                            }),
                        },
                        body: loop_body,
                    });
                }
                _ => {
                    if let Some(td) = self.json_type_decls.get(name).cloned() {
                        let subst = Self::json_subst(&td.generics, generics);
                        match &td.type_expr {
                            TypeExpr::Sum(variants) => {
                                let mut arms = Vec::new();
                                for variant in variants {
                                    let binders: Vec<String> = variant
                                        .parameters
                                        .iter()
                                        .map(|_| self.json_fresh("a"))
                                        .collect();
                                    let mut arm_body = Vec::new();
                                    for (idx, (p, b)) in
                                        variant.parameters.iter().zip(&binders).enumerate()
                                    {
                                        let ppath = concat(
                                            path.clone(),
                                            lit_str(&format!(".args[{}]", idx)),
                                        );
                                        arm_body.extend(self.json_refine_stmts(
                                            &Self::json_apply(p, &subst),
                                            var(b),
                                            ppath,
                                        ));
                                    }
                                    arm_body.push(IrStmt::Expr(IrExpr::Literal(Literal::Int(0))));
                                    arms.push(IrMatchArm {
                                        pattern: IrPattern::Variant {
                                            enum_name: Some(name.clone()),
                                            variant: variant.name.clone(),
                                            subpatterns: binders
                                                .iter()
                                                .map(|b| IrPattern::Variable(b.clone()))
                                                .collect(),
                                        },
                                        body: arm_body,
                                    });
                                }
                                body.push(IrStmt::Expr(IrExpr::Match {
                                    target: Box::new(v.clone()),
                                    arms,
                                }));
                            }
                            TypeExpr::Product(fields) => {
                                body.extend(self.json_fields_stmts(&fields.clone(), &subst));
                            }
                            base => {
                                let base_ty = Self::json_apply(base, &subst);
                                body.extend(self.json_refine_stmts(
                                    &base_ty,
                                    v.clone(),
                                    path.clone(),
                                ));
                                if let Some(pred) = &td.refinement {
                                    let lowered = self.lower_expr(pred);
                                    let cond = contracts::substitute_var(&lowered, "value", &v);
                                    body.push(Self::json_pred_check(
                                        cond,
                                        v.clone(),
                                        path.clone(),
                                        name,
                                    ));
                                }
                            }
                        }
                    } else if let Some(sd) = self.json_struct_decls.get(name).cloned() {
                        let subst = Self::json_subst(&sd.generics, generics);
                        body.extend(self.json_fields_stmts(&sd.fields, &subst));
                    }
                }
            }
        }

        body.push(IrStmt::Return(Some(ok_unit())));
        self.lifted_lambdas.push(IrFunction {
            name: fn_name.clone(),
            params: vec![
                IrParam {
                    name: "v".into(),
                    ty: IrType::Named("Unknown".into()),
                    qualifier: None,
                },
                IrParam {
                    name: "path".into(),
                    ty: IrType::Named("String".into()),
                    qualifier: None,
                },
            ],
            return_type: IrType::Named("Result[...]".into()),
            is_task: false,
            body,
        });
        fn_name
    }

    fn json_fields_stmts(
        &mut self,
        fields: &[FieldDecl],
        subst: &HashMap<String, TypeExpr>,
    ) -> Vec<IrStmt> {
        let mut out = Vec::new();
        for f in fields {
            let fval = IrExpr::FieldAccess {
                base: Box::new(var("v")),
                field: f.name.clone(),
            };
            let fpath = concat(var("path"), lit_str(&format!(".{}", f.name)));
            let fty = Self::json_apply(&f.type_expr, subst);
            out.extend(self.json_refine_stmts(&fty, fval.clone(), fpath.clone()));
            if let Some(constraint) = &f.constraint {
                let lowered = self.lower_expr(constraint);
                let cond = contracts::substitute_var(&lowered, "value", &fval);
                let cond = contracts::substitute_var(&cond, &f.name, &fval);
                out.push(Self::json_pred_check(
                    cond,
                    fval,
                    fpath,
                    &format!("{}.where", f.name),
                ));
            }
        }
        out
    }

    /// Lowers `json_decode[T](raw)`.
    pub(super) fn lower_json_decode(&mut self, target: &TypeExpr, raw: IrExpr) -> IrExpr {
        let schema = self.json_schema_for(target);
        if !self.json_needs_refine(target, 0) {
            return call("__json_decode_schema", vec![raw, lit_str(&schema)]);
        }
        // Wrap in a lifted helper so the early `return Err(..)` inside validators never
        // escapes the caller's function.
        let refine_fn = self.json_refine_fn(target);
        let wrapper = self.json_fresh("decode");
        let tmp = "__nk_jdecoded".to_string();
        let body = vec![
            IrStmt::Let {
                name: tmp.clone(),
                value: call("__json_decode_schema", vec![var("raw"), lit_str(&schema)]),
            },
            IrStmt::Expr(IrExpr::Match {
                target: Box::new(var(&tmp)),
                arms: vec![
                    IrMatchArm {
                        pattern: IrPattern::Variant {
                            enum_name: Some("Result".into()),
                            variant: "Ok".into(),
                            subpatterns: vec![IrPattern::Variable("__nk_jval".into())],
                        },
                        body: vec![
                            Self::json_propagate(call(
                                &refine_fn,
                                vec![var("__nk_jval"), lit_str("$")],
                            )),
                            IrStmt::Return(Some(IrExpr::EnumInit {
                                enum_name: "Result".into(),
                                variant: "Ok".into(),
                                args: vec![var("__nk_jval")],
                            })),
                        ],
                    },
                    IrMatchArm {
                        pattern: IrPattern::Wildcard,
                        body: vec![IrStmt::Return(Some(var(&tmp)))],
                    },
                ],
            }),
            IrStmt::Return(Some(var(&tmp))),
        ];
        self.lifted_lambdas.push(IrFunction {
            name: wrapper.clone(),
            params: vec![IrParam {
                name: "raw".into(),
                ty: IrType::Named("String".into()),
                qualifier: None,
            }],
            return_type: IrType::Named("Result[...]".into()),
            is_task: false,
            body,
        });
        call(&wrapper, vec![raw])
    }
}
