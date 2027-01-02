mod contracts;
mod interfaces;
mod json_decode;

use crate::frontend::ast::*;
use crate::ir::*;
use crate::semantic::typecheck::interfaces::mangle_method_name;
use interfaces::MethodResolver;
use std::collections::{HashMap, HashSet};

pub struct LoweringContext {
    unit_variants: HashSet<String>,
    refined_predicates: HashMap<String, IrExpr>,
    var_refinements: HashMap<String, String>,
    resolver: MethodResolver,
    current_fn_return_enum: Option<(String, crate::semantic::try_protocol::TryProtocol)>,
    top_level_names: HashSet<String>,
    lifted_lambdas: Vec<IrFunction>,
    lambda_counter: usize,
    json_struct_decls: HashMap<String, StructDecl>,
    json_type_decls: HashMap<String, TypeDecl>,
    json_refine_cache: HashMap<String, String>,
    json_counter: usize,
    newtypes: HashSet<String>,
    fn_param_meta: HashMap<String, Vec<(String, Option<Expr>)>>,
    for_counter: usize,
}

impl LoweringContext {
    pub fn new() -> Self {
        let mut unit_variants = HashSet::new();
        for (_ename, variants) in crate::stdlib::builtin_enums() {
            for v in variants {
                if v.parameters.is_empty() {
                    unit_variants.insert(v.name);
                }
            }
        }
        let mut top_level_names: HashSet<String> = crate::stdlib::all_builtin_names()
            .into_iter()
            .map(String::from)
            .collect();
        for (ename, _) in crate::stdlib::builtin_enums() {
            top_level_names.insert(ename.to_string());
        }
        Self {
            unit_variants,
            refined_predicates: HashMap::new(),
            var_refinements: HashMap::new(),
            resolver: MethodResolver::new(),
            current_fn_return_enum: None,
            top_level_names,
            lifted_lambdas: Vec::new(),
            lambda_counter: 0,
            json_struct_decls: HashMap::new(),
            json_type_decls: HashMap::new(),
            json_refine_cache: HashMap::new(),
            json_counter: 0,
            newtypes: HashSet::new(),
            fn_param_meta: HashMap::new(),
            for_counter: 0,
        }
    }

    pub fn lower_program(&mut self, prog: &Program) -> IrModule {
        self.lower_with_origins(prog, None)
    }

    /// Keep source indices outside the serializable IR and off the normal compilation path.
    pub fn lower_with_origins(
        &mut self,
        prog: &Program,
        mut origins: Option<&mut HashMap<String, usize>>,
    ) -> IrModule {
        self.resolver.index_program(prog);

        // Pre-pasada: recolectar variantes unitarias, nombres globales y predicados de tipos refinados
        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Struct(sd) => {
                    self.json_struct_decls.insert(sd.name.clone(), sd.clone());
                    if sd.is_newtype {
                        self.newtypes.insert(sd.name.clone());
                        self.top_level_names.insert(sd.name.clone());
                    }
                }
                TopLevelDecl::Type(td) => {
                    self.json_type_decls.insert(td.name.clone(), td.clone());
                }
                _ => {}
            }
        }
        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Fn(f) => {
                    self.top_level_names.insert(f.name.clone());
                    self.fn_param_meta.insert(
                        f.name.clone(),
                        f.params
                            .iter()
                            .map(|p| (p.name.clone(), p.default_value.clone()))
                            .collect(),
                    );
                }
                TopLevelDecl::Task(t) => {
                    self.top_level_names.insert(t.name.clone());
                }
                TopLevelDecl::Type(t) => {
                    self.top_level_names.insert(t.name.clone());
                    if let TypeExpr::Sum(variants) = &t.type_expr {
                        for v in variants {
                            if v.parameters.is_empty() {
                                self.unit_variants.insert(v.name.clone());
                            }
                        }
                    }
                    if let Some(ref pred) = t.refinement {
                        let lowered_pred = self.lower_expr(pred);
                        self.refined_predicates.insert(t.name.clone(), lowered_pred);
                    }
                }
                _ => {}
            }
        }

        let mut functions = Vec::new();
        let mut types = Vec::new();

        let mut test_idx = 0usize;
        for (index, decl) in prog.declarations.iter().enumerate() {
            let start = functions.len();
            let lifted = self.lifted_lambdas.len();
            match &decl.node {
                TopLevelDecl::Import(_) | TopLevelDecl::Interface(_) | TopLevelDecl::Struct(_) => {}
                TopLevelDecl::Fn(f) => functions.push(self.lower_fn(f, false)),
                TopLevelDecl::Task(t) => functions.push(self.lower_task(t)),
                TopLevelDecl::Test(t) => {
                    let synth = crate::frontend::ast::FnDecl {
                        docs: t.docs.clone(),
                        name: format!("__nokyma_test_{}", test_idx),
                        generics: Vec::new(),
                        generic_bounds: Vec::new(),
                        params: Vec::new(),
                        return_type: None,
                        contracts: Vec::new(),
                        body: t.body.clone(),
                    };
                    test_idx += 1;
                    functions.push(self.lower_fn(&synth, false));
                }
                TopLevelDecl::Type(t) => types.push(self.lower_type_decl(t)),
                TopLevelDecl::Impl(imp) => {
                    for mat_fn in self.resolver.materialize_impl(imp) {
                        functions.push(self.lower_fn(&mat_fn, false));
                    }
                }
            }
            if let Some(map) = &mut origins {
                for f in functions[start..]
                    .iter()
                    .chain(&self.lifted_lambdas[lifted..])
                {
                    map.insert(f.name.clone(), index);
                }
            }
        }

        functions.append(&mut self.lifted_lambdas);
        IrModule { functions, types }
    }

    fn refinement_for_type(&self, ty: &TypeExpr) -> Option<(String, IrExpr)> {
        if let TypeExpr::Simple { name, .. } = ty {
            self.refined_predicates
                .get(name)
                .map(|pred| (name.clone(), pred.clone()))
        } else {
            None
        }
    }

    fn lower_type_expr(ty: &TypeExpr) -> IrType {
        match ty {
            TypeExpr::Simple {
                qualifier,
                name,
                generics,
            } => {
                let base = if name == "Unit" && generics.is_empty() {
                    IrType::Unit
                } else if generics.is_empty() {
                    IrType::Named(name.clone())
                } else {
                    IrType::Named(format!("{}[...]", name))
                };
                match qualifier {
                    Some(LinearQualifier::Unique) => IrType::Unique(Box::new(base)),
                    Some(LinearQualifier::Borrow) => IrType::Borrow(Box::new(base)),
                    Some(LinearQualifier::MutableBorrow) => IrType::BorrowMut(Box::new(base)),
                    None => base,
                }
            }
            TypeExpr::Sum(_) => IrType::Named("Sum".into()),
            TypeExpr::Product(_) => IrType::Named("Product".into()),
            TypeExpr::Channel(_) => IrType::Named("Channel".into()),
            TypeExpr::Fn { .. } => IrType::Named("Fn".into()),
        }
    }

    fn lower_fn(&mut self, f: &FnDecl, is_task: bool) -> IrFunction {
        self.var_refinements.clear();
        self.resolver.reset_fn_scope(&f.params);

        let params = f
            .params
            .iter()
            .map(|p| IrParam {
                name: p.name.clone(),
                ty: Self::lower_type_expr(&p.type_expr),
                qualifier: p.qualifier.clone(),
            })
            .collect();

        // Registrar parámetros que usan tipos refinados
        let mut param_refinement_asserts = Vec::new();
        for p in &f.params {
            if let Some((type_name, pred)) = self.refinement_for_type(&p.type_expr) {
                self.var_refinements
                    .insert(p.name.clone(), type_name.clone());
                let cond = contracts::substitute_var(&pred, "value", &IrExpr::Var(p.name.clone()));
                param_refinement_asserts.push(IrStmt::Assert {
                    condition: cond,
                    message: format!(
                        "Refinamiento de tipo '{}' violado en parámetro '{}' al invocar '{}'",
                        type_name, p.name, f.name
                    ),
                });
            }
        }

        self.current_fn_return_enum = f.return_type.as_ref().and_then(|rt| {
            if let TypeExpr::Simple { name, .. } = rt {
                self.resolver
                    .try_protocol(name)
                    .ok()
                    .map(|protocol| (name.clone(), protocol))
            } else {
                None
            }
        });

        let mut ir_body = self.lower_block(&f.body);

        // Construir lista de postcondiciones: cláusulas `ensures` + refinamiento del tipo de retorno
        let mut ensures_checks: Vec<(IrExpr, String)> = f
            .contracts
            .iter()
            .filter_map(|c| match c {
                ContractClause::Ensures(expr) => Some((
                    self.lower_expr(expr),
                    format!("Postcondición 'ensures' fallida al salir de '{}'", f.name),
                )),
                ContractClause::Requires(_) => None,
            })
            .collect();

        if let Some(ref ret_ty) = f.return_type
            && let Some((type_name, pred)) = self.refinement_for_type(ret_ty)
        {
            let cond = contracts::substitute_var(&pred, "value", &IrExpr::Var("result".into()));
            ensures_checks.push((
                cond,
                format!(
                    "Refinamiento de tipo de retorno '{}' violado al salir de '{}'",
                    type_name, f.name
                ),
            ));
        }

        if !ensures_checks.is_empty() {
            ir_body = contracts::inject_ensures_block(ir_body, &ensures_checks);

            if !matches!(ir_body.last(), Some(IrStmt::Return(_))) {
                let trailing = match ir_body.last() {
                    Some(IrStmt::Expr(_)) => match ir_body.pop() {
                        Some(IrStmt::Expr(e)) => Some(e),
                        _ => None,
                    },
                    _ => None,
                };
                ir_body.extend(contracts::wrap_return_with_ensures(
                    trailing,
                    &ensures_checks,
                ));
            }
        }

        // Precondiciones: `requires` + refinamientos de parámetros al inicio del cuerpo
        let mut preamble = param_refinement_asserts;
        for contract in &f.contracts {
            if let ContractClause::Requires(expr) = contract {
                let cond = self.lower_expr(expr);
                preamble.push(IrStmt::Assert {
                    condition: cond,
                    message: format!("Precondición 'requires' fallida al invocar '{}'", f.name),
                });
            }
        }
        if !preamble.is_empty() {
            preamble.extend(ir_body);
            ir_body = preamble;
        }

        let return_type = f
            .return_type
            .as_ref()
            .map(Self::lower_type_expr)
            .unwrap_or(IrType::Unit);

        IrFunction {
            name: f.name.clone(),
            params,
            return_type,
            is_task,
            body: ir_body,
        }
    }

    fn lower_task(&mut self, t: &TaskDecl) -> IrFunction {
        self.var_refinements.clear();
        self.resolver.reset_fn_scope(&t.params);

        let params = t
            .params
            .iter()
            .map(|p| IrParam {
                name: p.name.clone(),
                ty: Self::lower_type_expr(&p.type_expr),
                qualifier: p.qualifier.clone(),
            })
            .collect();

        IrFunction {
            name: t.name.clone(),
            params,
            return_type: IrType::Unit,
            is_task: true,
            body: self.lower_block(&t.body),
        }
    }

    fn lower_type_decl(&mut self, t: &TypeDecl) -> IrTypeDef {
        IrTypeDef {
            name: t.name.clone(),
            base_type: Self::lower_type_expr(&t.type_expr),
            refinement: t.refinement.as_ref().map(|r| self.lower_expr(r)),
        }
    }

    fn lower_block(&mut self, block: &Block) -> Vec<IrStmt> {
        let mut out = Vec::new();
        for s in &block.statements {
            self.lower_statement_into(&s.node, &mut out);
        }
        out
    }

    fn lower_statement_into(&mut self, stmt: &Statement, out: &mut Vec<IrStmt>) {
        match stmt {
            Statement::Let {
                name,
                type_expr,
                value,
                ..
            } => {
                if name == "_" {
                    let lowered_val = self.lower_expr(value);
                    out.push(IrStmt::Expr(lowered_val));
                    return;
                }
                self.resolver.record_let(name, type_expr.as_ref(), value);
                let lowered_val = self.lower_expr(value);
                out.push(IrStmt::Let {
                    name: name.clone(),
                    value: lowered_val,
                });

                if let Some(ty) = type_expr {
                    if let Some((type_name, pred)) = self.refinement_for_type(ty) {
                        self.var_refinements.insert(name.clone(), type_name.clone());
                        let cond =
                            contracts::substitute_var(&pred, "value", &IrExpr::Var(name.clone()));
                        out.push(IrStmt::Assert {
                            condition: cond,
                            message: format!(
                                "Refinamiento de tipo '{}' violado en variable '{}'",
                                type_name, name
                            ),
                        });
                    } else {
                        self.var_refinements.remove(name);
                    }
                } else {
                    self.var_refinements.remove(name);
                }
            }
            Statement::LetTuple { names, value, .. } => {
                let tmp = format!("__tuple_{}", self.for_counter);
                self.for_counter += 1;
                let lowered_val = self.lower_expr(value);
                out.push(IrStmt::Let {
                    name: tmp.clone(),
                    value: lowered_val,
                });
                for (i, n) in names.iter().enumerate() {
                    if n != "_" {
                        out.push(IrStmt::Let {
                            name: n.clone(),
                            value: IrExpr::Index {
                                base: Box::new(IrExpr::Var(tmp.clone())),
                                index: Box::new(IrExpr::Literal(Literal::Int(i as i64))),
                            },
                        });
                    }
                }
            }
            Statement::Assignment { target, value } => {
                let lowered_val = self.lower_expr(value);
                out.push(IrStmt::Assign {
                    target: target.clone(),
                    value: lowered_val,
                });

                if let Some(type_name) = self.var_refinements.get(target).cloned()
                    && let Some(pred) = self.refined_predicates.get(&type_name).cloned()
                {
                    let cond =
                        contracts::substitute_var(&pred, "value", &IrExpr::Var(target.clone()));
                    out.push(IrStmt::Assert {
                        condition: cond,
                        message: format!(
                            "Refinamiento de tipo '{}' violado al reasignar '{}'",
                            type_name, target
                        ),
                    });
                }
            }
            Statement::IndexAssignment {
                target,
                index,
                value,
            } => {
                let lowered_idx = self.lower_expr(index);
                let lowered_val = self.lower_expr(value);
                out.push(IrStmt::Assign {
                    target: target.clone(),
                    value: IrExpr::Call {
                        callee: Box::new(IrExpr::Var("__index_set".into())),
                        args: vec![IrExpr::Var(target.clone()), lowered_idx, lowered_val],
                    },
                });
            }
            Statement::While { condition, body } => out.push(IrStmt::While {
                condition: self.lower_expr(condition),
                body: self.lower_block(body),
            }),
            Statement::For {
                pattern,
                iter,
                body,
            } => {
                self.for_counter += 1;
                let id = self.for_counter;
                let idx_var = format!("__nk_for_idx_{}", id);
                match iter {
                    ForIter::Range {
                        start,
                        end,
                        inclusive,
                    } => {
                        let start_var = format!("__nk_for_start_{}", id);
                        let end_var = format!("__nk_for_end_{}", id);
                        out.push(IrStmt::Let {
                            name: start_var.clone(),
                            value: self.lower_expr(start),
                        });
                        out.push(IrStmt::Let {
                            name: end_var.clone(),
                            value: self.lower_expr(end),
                        });
                        out.push(IrStmt::Let {
                            name: idx_var.clone(),
                            value: IrExpr::Literal(Literal::Int(0)),
                        });
                        let cur_expr = IrExpr::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(IrExpr::Var(start_var)),
                            right: Box::new(IrExpr::Var(idx_var.clone())),
                        };
                        let cmp_op = if *inclusive {
                            BinaryOp::Lte
                        } else {
                            BinaryOp::Lt
                        };
                        let cond = IrExpr::Binary {
                            op: cmp_op,
                            left: Box::new(cur_expr.clone()),
                            right: Box::new(IrExpr::Var(end_var)),
                        };
                        let mut while_body = Vec::new();
                        if let ForPattern::Ident(var_name) = pattern {
                            self.resolver.record_var_type(var_name, "Int");
                            while_body.push(IrStmt::Let {
                                name: var_name.clone(),
                                value: cur_expr,
                            });
                        }
                        while_body.push(IrStmt::Assign {
                            target: idx_var.clone(),
                            value: IrExpr::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(IrExpr::Var(idx_var)),
                                right: Box::new(IrExpr::Literal(Literal::Int(1))),
                            },
                        });
                        while_body.extend(self.lower_block(body));
                        out.push(IrStmt::While {
                            condition: cond,
                            body: while_body,
                        });
                    }
                    ForIter::Expr(iter_expr) => match pattern {
                        ForPattern::Ident(var_name) => {
                            self.resolver.record_for_list_var(var_name, iter_expr);
                            let list_var = format!("__nk_for_list_{}", id);
                            out.push(IrStmt::Let {
                                name: list_var.clone(),
                                value: self.lower_expr(iter_expr),
                            });
                            out.push(IrStmt::Let {
                                name: idx_var.clone(),
                                value: IrExpr::Literal(Literal::Int(0)),
                            });
                            let cond = IrExpr::Binary {
                                op: BinaryOp::Lt,
                                left: Box::new(IrExpr::Var(idx_var.clone())),
                                right: Box::new(IrExpr::FieldAccess {
                                    base: Box::new(IrExpr::Var(list_var.clone())),
                                    field: "length".into(),
                                }),
                            };
                            let mut while_body = Vec::new();
                            while_body.push(IrStmt::Let {
                                name: var_name.clone(),
                                value: IrExpr::Index {
                                    base: Box::new(IrExpr::Var(list_var)),
                                    index: Box::new(IrExpr::Var(idx_var.clone())),
                                },
                            });
                            while_body.push(IrStmt::Assign {
                                target: idx_var.clone(),
                                value: IrExpr::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(IrExpr::Var(idx_var)),
                                    right: Box::new(IrExpr::Literal(Literal::Int(1))),
                                },
                            });
                            while_body.extend(self.lower_block(body));
                            out.push(IrStmt::While {
                                condition: cond,
                                body: while_body,
                            });
                        }
                        ForPattern::Tuple(k_name, v_name) => {
                            self.resolver.record_var_type(k_name, "String");
                            let map_var = format!("__nk_for_map_{}", id);
                            let keys_var = format!("__nk_for_keys_{}", id);
                            let vals_var = format!("__nk_for_vals_{}", id);
                            out.push(IrStmt::Let {
                                name: map_var.clone(),
                                value: self.lower_expr(iter_expr),
                            });
                            out.push(IrStmt::Let {
                                name: keys_var.clone(),
                                value: IrExpr::Call {
                                    callee: Box::new(IrExpr::Var("map_keys".into())),
                                    args: vec![IrExpr::Var(map_var.clone())],
                                },
                            });
                            out.push(IrStmt::Let {
                                name: vals_var.clone(),
                                value: IrExpr::Call {
                                    callee: Box::new(IrExpr::Var("map_values".into())),
                                    args: vec![IrExpr::Var(map_var)],
                                },
                            });
                            out.push(IrStmt::Let {
                                name: idx_var.clone(),
                                value: IrExpr::Literal(Literal::Int(0)),
                            });
                            let cond = IrExpr::Binary {
                                op: BinaryOp::Lt,
                                left: Box::new(IrExpr::Var(idx_var.clone())),
                                right: Box::new(IrExpr::FieldAccess {
                                    base: Box::new(IrExpr::Var(keys_var.clone())),
                                    field: "length".into(),
                                }),
                            };
                            let mut while_body = Vec::new();
                            while_body.push(IrStmt::Let {
                                name: k_name.clone(),
                                value: IrExpr::Index {
                                    base: Box::new(IrExpr::Var(keys_var)),
                                    index: Box::new(IrExpr::Var(idx_var.clone())),
                                },
                            });
                            while_body.push(IrStmt::Let {
                                name: v_name.clone(),
                                value: IrExpr::Index {
                                    base: Box::new(IrExpr::Var(vals_var)),
                                    index: Box::new(IrExpr::Var(idx_var.clone())),
                                },
                            });
                            while_body.push(IrStmt::Assign {
                                target: idx_var.clone(),
                                value: IrExpr::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(IrExpr::Var(idx_var)),
                                    right: Box::new(IrExpr::Literal(Literal::Int(1))),
                                },
                            });
                            while_body.extend(self.lower_block(body));
                            out.push(IrStmt::While {
                                condition: cond,
                                body: while_body,
                            });
                        }
                    },
                }
            }
            Statement::Break => out.push(IrStmt::Break),
            Statement::Continue => out.push(IrStmt::Continue),
            Statement::Expr(Expr::Call {
                callee,
                type_args,
                args,
            }) => {
                if let Expr::FieldAccess { base, field } = &**callee
                    && field == "push"
                    && args.len() == 1
                    && !self.resolver.has_custom_method(base, "push")
                    && let Expr::Variable(target) = &**base
                {
                    out.push(IrStmt::ListPush {
                        target: target.clone(),
                        value: self.lower_expr(&args[0]),
                    });
                    return;
                }
                out.push(IrStmt::Expr(self.lower_expr(&Expr::Call {
                    callee: callee.clone(),
                    type_args: type_args.clone(),
                    args: args.clone(),
                })));
            }
            Statement::Expr(e) => out.push(IrStmt::Expr(self.lower_expr(e))),
            Statement::Sync(b) => out.push(IrStmt::Sync(self.lower_block(b))),
            Statement::Return(opt_e) => {
                out.push(IrStmt::Return(opt_e.as_ref().map(|e| self.lower_expr(e))))
            }
            Statement::Spawn(e) => out.push(IrStmt::Spawn(self.lower_expr(e))),
        }
    }

    fn lower_pattern(&self, pattern: &Pattern) -> IrPattern {
        match pattern {
            Pattern::Wildcard => IrPattern::Wildcard,
            Pattern::Literal(lit) => IrPattern::Literal(lit.clone()),
            Pattern::Variable(name) => {
                if self.unit_variants.contains(name) {
                    IrPattern::Variant {
                        enum_name: None,
                        variant: name.clone(),
                        subpatterns: vec![],
                    }
                } else {
                    IrPattern::Variable(name.clone())
                }
            }
            Pattern::Variant {
                enum_name,
                name,
                subpatterns,
            } => IrPattern::Variant {
                enum_name: enum_name.clone(),
                variant: name.clone(),
                subpatterns: subpatterns.iter().map(|p| self.lower_pattern(p)).collect(),
            },
        }
    }

    pub fn lower_expr(&mut self, expr: &Expr) -> IrExpr {
        match expr {
            Expr::Literal(lit) => IrExpr::Literal(lit.clone()),
            Expr::Variable(var) => {
                if var == "None" {
                    return IrExpr::EnumInit {
                        enum_name: "Option".to_string(),
                        variant: "None".to_string(),
                        args: vec![],
                    };
                }
                IrExpr::Var(var.clone())
            }
            Expr::NamedArg { value, .. } => self.lower_expr(value),
            Expr::FieldAccess { base, field } => {
                if let Ok(idx) = field.parse::<i64>() {
                    IrExpr::Index {
                        base: Box::new(self.lower_expr(base)),
                        index: Box::new(IrExpr::Literal(Literal::Int(idx))),
                    }
                } else {
                    IrExpr::FieldAccess {
                        base: Box::new(self.lower_expr(base)),
                        field: field.clone(),
                    }
                }
            }
            Expr::Call {
                callee,
                type_args,
                args,
            } => {
                if let Expr::Variable(fname) = &**callee {
                    if fname == "assert" && args.len() == 1 {
                        return IrExpr::Call {
                            callee: Box::new(IrExpr::Var("assert".to_string())),
                            args: vec![
                                self.lower_expr(&args[0]),
                                IrExpr::Literal(Literal::String("assertion failed".to_string())),
                            ],
                        };
                    }
                    if matches!(fname.as_str(), "Ok" | "Err" | "Some")
                        && !self.fn_param_meta.contains_key(fname)
                    {
                        let enum_name = if fname == "Some" { "Option" } else { "Result" };
                        return IrExpr::EnumInit {
                            enum_name: enum_name.to_string(),
                            variant: fname.clone(),
                            args: args.iter().map(|a| self.lower_expr(a)).collect(),
                        };
                    }
                    if fname == "json_decode" && type_args.len() == 1 && args.len() == 1 {
                        let raw = self.lower_expr(&args[0]);
                        return self.lower_json_decode(&type_args[0], raw);
                    }
                    if self.newtypes.contains(fname) && args.len() == 1 {
                        let val = match &args[0] {
                            Expr::NamedArg { value, .. } => self.lower_expr(value),
                            other => self.lower_expr(other),
                        };
                        return IrExpr::StructInit {
                            name: fname.clone(),
                            fields: vec![("value".to_string(), val)],
                        };
                    }
                    if let Some(meta) = self.fn_param_meta.get(fname).cloned()
                        && (args.iter().any(|a| matches!(a, Expr::NamedArg { .. }))
                            || args.len() < meta.len())
                        && let Ok(resolved) =
                            crate::semantic::typecheck::resolve_call_args(fname, &meta, args)
                    {
                        return IrExpr::Call {
                            callee: Box::new(IrExpr::Var(fname.clone())),
                            args: resolved.iter().map(|a| self.lower_expr(a)).collect(),
                        };
                    }
                }
                if let Expr::FieldAccess { base, field } = &**callee {
                    let recv_type = self.resolver.resolve_receiver_type(base, field);
                    let has_custom = self.resolver.has_custom_method(base, field);
                    if !has_custom
                        && field == "len"
                        && args.is_empty()
                        && matches!(recv_type.as_str(), "String" | "List")
                    {
                        return IrExpr::FieldAccess {
                            base: Box::new(self.lower_expr(base)),
                            field: "length".into(),
                        };
                    }
                    let target_fn = if !has_custom {
                        crate::semantic::typecheck::ufcs_stdlib_candidate(&recv_type, field)
                            .unwrap_or_else(|| mangle_method_name(&recv_type, field))
                    } else {
                        mangle_method_name(&recv_type, field)
                    };
                    let mut full_args = Vec::with_capacity(args.len() + 1);
                    full_args.push(self.lower_expr(base));
                    for a in args {
                        full_args.push(self.lower_expr(a));
                    }
                    return IrExpr::Call {
                        callee: Box::new(IrExpr::Var(target_fn)),
                        args: full_args,
                    };
                }

                IrExpr::Call {
                    callee: Box::new(self.lower_expr(callee)),
                    args: args.iter().map(|a| self.lower_expr(a)).collect(),
                }
            }
            Expr::Pipeline { left, right } => {
                if let Expr::Call {
                    callee,
                    type_args,
                    args,
                } = &**right
                    && let Expr::Variable(fname) = &**callee
                    && fname == "json_decode"
                    && type_args.len() == 1
                    && args.is_empty()
                {
                    let raw = self.lower_expr(left);
                    return self.lower_json_decode(&type_args[0], raw);
                }
                let lower_left = self.lower_expr(left);
                match self.lower_expr(right) {
                    IrExpr::Call { callee, mut args } => {
                        args.insert(0, lower_left);
                        IrExpr::Call { callee, args }
                    }
                    other => IrExpr::Call {
                        callee: Box::new(other),
                        args: vec![lower_left],
                    },
                }
            }
            Expr::Binary { op, left, right } => IrExpr::Binary {
                op: op.clone(),
                left: Box::new(self.lower_expr(left)),
                right: Box::new(self.lower_expr(right)),
            },
            Expr::Unary { op, operand } => IrExpr::Unary {
                op: op.clone(),
                operand: Box::new(self.lower_expr(operand)),
            },
            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => IrExpr::If {
                condition: Box::new(self.lower_expr(condition)),
                then_branch: self.lower_block(then_branch),
                else_branch: else_branch.as_ref().map(|b| self.lower_block(b)),
            },
            Expr::StructInit { name, fields } => IrExpr::StructInit {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|(k, v)| (k.clone(), self.lower_expr(v)))
                    .collect(),
            },
            Expr::StructUpdate { base, updates } => {
                let raw_name = self.resolver.infer_expr_type_name(base).unwrap_or_default();
                let struct_name = self.resolver.resolve_alias(&raw_name);
                let ordered_fields: Vec<String> = self
                    .resolver
                    .struct_field_names(&struct_name)
                    .map(|s| s.to_vec())
                    .unwrap_or_else(|| updates.iter().map(|(k, _)| k.clone()).collect());
                let mut update_map: HashMap<String, IrExpr> = HashMap::with_capacity(updates.len());
                for (k, v) in updates {
                    update_map.insert(k.clone(), self.lower_expr(v));
                }
                if let Expr::Variable(var_name) = base.as_ref() {
                    let fields = ordered_fields
                        .into_iter()
                        .map(|fname| {
                            if let Some(val) = update_map.remove(&fname) {
                                (fname, val)
                            } else {
                                (
                                    fname.clone(),
                                    IrExpr::FieldAccess {
                                        base: Box::new(IrExpr::Var(var_name.clone())),
                                        field: fname,
                                    },
                                )
                            }
                        })
                        .collect();
                    IrExpr::StructInit {
                        name: struct_name,
                        fields,
                    }
                } else {
                    let id = self.for_counter;
                    self.for_counter += 1;
                    let tmp = format!("__nk_with_base_{}", id);
                    let lowered_base = self.lower_expr(base);
                    let fields = ordered_fields
                        .into_iter()
                        .map(|fname| {
                            if let Some(val) = update_map.remove(&fname) {
                                (fname, val)
                            } else {
                                (
                                    fname.clone(),
                                    IrExpr::FieldAccess {
                                        base: Box::new(IrExpr::Var(tmp.clone())),
                                        field: fname,
                                    },
                                )
                            }
                        })
                        .collect();
                    IrExpr::Block(vec![
                        IrStmt::Let {
                            name: tmp,
                            value: lowered_base,
                        },
                        IrStmt::Expr(IrExpr::StructInit {
                            name: struct_name,
                            fields,
                        }),
                    ])
                }
            }
            Expr::Tuple(elements) | Expr::ListLiteral(elements) => {
                IrExpr::ListLiteral(elements.iter().map(|e| self.lower_expr(e)).collect())
            }
            Expr::Index { base, index } => IrExpr::Index {
                base: Box::new(self.lower_expr(base)),
                index: Box::new(self.lower_expr(index)),
            },
            Expr::Path {
                type_name,
                member,
                args,
            } => {
                if self.resolver.is_enum_variant(type_name, member) {
                    IrExpr::EnumInit {
                        enum_name: type_name.clone(),
                        variant: member.clone(),
                        args: args
                            .as_ref()
                            .map(|a| a.iter().map(|e| self.lower_expr(e)).collect())
                            .unwrap_or_default(),
                    }
                } else {
                    let mangled = mangle_method_name(type_name, member);
                    let lowered_args = args
                        .as_ref()
                        .map(|a| a.iter().map(|e| self.lower_expr(e)).collect())
                        .unwrap_or_default();
                    IrExpr::Call {
                        callee: Box::new(IrExpr::Var(mangled)),
                        args: lowered_args,
                    }
                }
            }
            Expr::Block(b) => IrExpr::Block(self.lower_block(b)),
            Expr::Try(inner) => {
                let input_enum = self
                    .resolver
                    .infer_expr_type_name(inner)
                    .expect("typechecker must resolve the operand type before lowering '?'");
                let input_protocol = self.resolver.try_protocol(&input_enum).expect(
                    "typechecker must validate the operand TryProtocol before lowering '?'",
                );
                let (ret_enum, ret_protocol) = self
                    .current_fn_return_enum
                    .clone()
                    .expect("typechecker must validate the enclosing return TryProtocol before lowering '?'");

                let (err_subpatterns, early_err_args) = if input_protocol.error_has_payload {
                    (
                        vec![IrPattern::Variable("__try_err".to_string())],
                        vec![IrExpr::Var("__try_err".to_string())],
                    )
                } else {
                    (vec![], vec![])
                };
                let early_err = IrStmt::Return(Some(IrExpr::EnumInit {
                    enum_name: ret_enum,
                    variant: ret_protocol.error_variant,
                    args: early_err_args,
                }));
                IrExpr::Match {
                    target: Box::new(self.lower_expr(inner)),
                    arms: vec![
                        IrMatchArm {
                            pattern: IrPattern::Variant {
                                enum_name: Some(input_enum.clone()),
                                variant: input_protocol.success_variant,
                                subpatterns: vec![IrPattern::Variable("__try_ok".to_string())],
                            },
                            body: vec![IrStmt::Expr(IrExpr::Var("__try_ok".to_string()))],
                        },
                        IrMatchArm {
                            pattern: IrPattern::Variant {
                                enum_name: Some(input_enum),
                                variant: input_protocol.error_variant,
                                subpatterns: err_subpatterns,
                            },
                            body: vec![early_err],
                        },
                    ],
                }
            }
            Expr::Match { target, arms } => IrExpr::Match {
                target: Box::new(self.lower_expr(target)),
                arms: arms
                    .iter()
                    .map(|arm| {
                        let body = match &arm.body {
                            Expr::Block(b) => self.lower_block(b),
                            other => vec![IrStmt::Expr(self.lower_expr(other))],
                        };
                        IrMatchArm {
                            pattern: self.lower_pattern(&arm.pattern),
                            body,
                        }
                    })
                    .collect(),
            },
            Expr::Lambda { params, body } => {
                let mut bound: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
                let mut free_set: HashSet<String> = HashSet::new();
                self.collect_free_vars_expr(body, &mut bound, &mut free_set);
                let mut captures: Vec<String> = free_set.into_iter().collect();
                captures.sort();

                let fn_name = format!("__lambda_{}", self.lambda_counter);
                self.lambda_counter += 1;

                let mut ir_params: Vec<IrParam> = captures
                    .iter()
                    .map(|cap| IrParam {
                        name: cap.clone(),
                        ty: IrType::Named("Unknown".into()),
                        qualifier: None,
                    })
                    .collect();
                for p in params {
                    ir_params.push(IrParam {
                        name: p.name.clone(),
                        ty: Self::lower_type_expr(&p.type_expr),
                        qualifier: p.qualifier.clone(),
                    });
                }

                let ir_body = match &**body {
                    Expr::Block(b) => self.lower_block(b),
                    other => vec![IrStmt::Return(Some(self.lower_expr(other)))],
                };

                self.lifted_lambdas.push(IrFunction {
                    name: fn_name.clone(),
                    params: ir_params,
                    return_type: IrType::Named("Unknown".into()),
                    is_task: false,
                    body: ir_body,
                });

                IrExpr::Closure { fn_name, captures }
            }
        }
    }

    fn collect_free_vars_expr(
        &self,
        expr: &Expr,
        bound: &mut HashSet<String>,
        free: &mut HashSet<String>,
    ) {
        match expr {
            Expr::Literal(_) => {}
            Expr::Variable(name) => {
                if !bound.contains(name)
                    && !self.top_level_names.contains(name)
                    && !self.unit_variants.contains(name)
                {
                    free.insert(name.clone());
                }
            }
            Expr::Call { callee, args, .. } => {
                if let Expr::Variable(fname) = &**callee {
                    if !self.top_level_names.contains(fname) && !bound.contains(fname) {
                        free.insert(fname.clone());
                    }
                } else {
                    self.collect_free_vars_expr(callee, bound, free);
                }
                for a in args {
                    self.collect_free_vars_expr(a, bound, free);
                }
            }
            Expr::FieldAccess { base, .. } => self.collect_free_vars_expr(base, bound, free),
            Expr::Pipeline { left, right } => {
                self.collect_free_vars_expr(left, bound, free);
                self.collect_free_vars_expr(right, bound, free);
            }
            Expr::Binary { left, right, .. } => {
                self.collect_free_vars_expr(left, bound, free);
                self.collect_free_vars_expr(right, bound, free);
            }
            Expr::Unary { operand, .. } => self.collect_free_vars_expr(operand, bound, free),
            Expr::Try(inner) => self.collect_free_vars_expr(inner, bound, free),
            Expr::Tuple(items) | Expr::ListLiteral(items) => {
                for it in items {
                    self.collect_free_vars_expr(it, bound, free);
                }
            }
            Expr::Index { base, index } => {
                self.collect_free_vars_expr(base, bound, free);
                self.collect_free_vars_expr(index, bound, free);
            }
            Expr::StructInit { fields, .. } => {
                for (_, v) in fields {
                    self.collect_free_vars_expr(v, bound, free);
                }
            }
            Expr::StructUpdate { base, updates } => {
                self.collect_free_vars_expr(base, bound, free);
                for (_, v) in updates {
                    self.collect_free_vars_expr(v, bound, free);
                }
            }
            Expr::Path { args, .. } => {
                if let Some(arg_list) = args {
                    for a in arg_list {
                        self.collect_free_vars_expr(a, bound, free);
                    }
                }
            }
            Expr::Block(b) => self.collect_free_vars_block(b, bound, free),
            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.collect_free_vars_expr(condition, bound, free);
                self.collect_free_vars_block(then_branch, bound, free);
                if let Some(eb) = else_branch {
                    self.collect_free_vars_block(eb, bound, free);
                }
            }
            Expr::Match { target, arms } => {
                self.collect_free_vars_expr(target, bound, free);
                for arm in arms {
                    let mut arm_bound = bound.clone();
                    Self::collect_pattern_bindings(&arm.pattern, &mut arm_bound);
                    self.collect_free_vars_expr(&arm.body, &mut arm_bound, free);
                }
            }
            Expr::NamedArg { value, .. } => self.collect_free_vars_expr(value, bound, free),
            Expr::Lambda { params, body } => {
                let mut inner_bound = bound.clone();
                for p in params {
                    inner_bound.insert(p.name.clone());
                }
                self.collect_free_vars_expr(body, &mut inner_bound, free);
            }
        }
    }

    fn collect_free_vars_block(
        &self,
        block: &Block,
        bound: &mut HashSet<String>,
        free: &mut HashSet<String>,
    ) {
        let mut local_bound = bound.clone();
        for st in &block.statements {
            match &st.node {
                Statement::Let { name, value, .. } => {
                    self.collect_free_vars_expr(value, &mut local_bound, free);
                    local_bound.insert(name.clone());
                }
                Statement::LetTuple { names, value, .. } => {
                    self.collect_free_vars_expr(value, &mut local_bound, free);
                    for n in names {
                        if n != "_" {
                            local_bound.insert(n.clone());
                        }
                    }
                }
                Statement::Assignment { target, value } => {
                    if !local_bound.contains(target) && !self.top_level_names.contains(target) {
                        free.insert(target.clone());
                    }
                    self.collect_free_vars_expr(value, &mut local_bound, free);
                }
                Statement::IndexAssignment {
                    target,
                    index,
                    value,
                } => {
                    if !local_bound.contains(target) && !self.top_level_names.contains(target) {
                        free.insert(target.clone());
                    }
                    self.collect_free_vars_expr(index, &mut local_bound, free);
                    self.collect_free_vars_expr(value, &mut local_bound, free);
                }
                Statement::While { condition, body } => {
                    self.collect_free_vars_expr(condition, &mut local_bound, free);
                    self.collect_free_vars_block(body, &mut local_bound, free);
                }
                Statement::For {
                    pattern,
                    iter,
                    body,
                } => {
                    match iter {
                        ForIter::Expr(e) => self.collect_free_vars_expr(e, &mut local_bound, free),
                        ForIter::Range { start, end, .. } => {
                            self.collect_free_vars_expr(start, &mut local_bound, free);
                            self.collect_free_vars_expr(end, &mut local_bound, free);
                        }
                    }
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
                    self.collect_free_vars_block(body, &mut for_bound, free);
                }
                Statement::Expr(e) | Statement::Spawn(e) => {
                    self.collect_free_vars_expr(e, &mut local_bound, free);
                }
                Statement::Return(Some(e)) => {
                    self.collect_free_vars_expr(e, &mut local_bound, free);
                }
                Statement::Sync(b) => self.collect_free_vars_block(b, &mut local_bound, free),
                Statement::Return(None) | Statement::Break | Statement::Continue => {}
            }
        }
    }

    fn collect_pattern_bindings(pat: &Pattern, bound: &mut HashSet<String>) {
        match pat {
            Pattern::Wildcard | Pattern::Literal(_) => {}
            Pattern::Variable(v) => {
                bound.insert(v.clone());
            }
            Pattern::Variant { subpatterns, .. } => {
                for sp in subpatterns {
                    Self::collect_pattern_bindings(sp, bound);
                }
            }
        }
    }
}

impl Default for LoweringContext {
    fn default() -> Self {
        Self::new()
    }
}
