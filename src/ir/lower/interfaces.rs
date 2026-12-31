use crate::frontend::ast::*;
use crate::semantic::typecheck::interfaces::{mangle_method_name, materialize_impl_method};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct MethodResolver {
    pub(super) interfaces: HashMap<String, InterfaceDecl>,
    enum_variants: HashMap<String, HashSet<String>>,
    enum_defs: HashMap<String, Vec<Variant>>,
    enum_generics: HashMap<String, Vec<String>>,
    struct_fields: HashMap<String, HashMap<String, String>>,
    struct_field_order: HashMap<String, Vec<String>>,
    type_aliases: HashMap<String, String>,
    fn_return_types: HashMap<String, String>,
    fn_return_type_exprs: HashMap<String, TypeExpr>,
    known_methods: HashSet<String>,
    method_owners: HashMap<String, Vec<String>>,
    var_types: HashMap<String, String>,
    var_type_exprs: HashMap<String, TypeExpr>,
}

impl MethodResolver {
    pub(super) fn new() -> Self {
        let mut res = Self::default();
        for sig in crate::stdlib::fixed_signatures() {
            if let Some(rt) = extract_type_name(&sig.return_type) {
                res.fn_return_types.insert(sig.name.to_string(), rt);
                res.fn_return_type_exprs
                    .insert(sig.name.to_string(), sig.return_type.clone());
            }
        }
        for (enum_name, variants) in crate::stdlib::builtin_enums() {
            let set: HashSet<String> = variants.iter().map(|v| v.name.clone()).collect();
            res.enum_variants.insert(enum_name.to_string(), set);
            res.enum_defs.insert(enum_name.to_string(), variants);
            res.enum_generics.insert(enum_name.to_string(), Vec::new());
        }
        for (enum_name, generics) in crate::stdlib::builtin_enum_generics() {
            res.enum_generics.insert(enum_name.to_string(), generics);
        }
        res.fn_return_types
            .insert("to_string".into(), "String".into());
        res.fn_return_types
            .insert("json_stringify".into(), "String".into());
        res.fn_return_types.insert("to_int".into(), "Int".into());
        res.fn_return_types
            .insert("to_float".into(), "Float".into());
        res
    }

    pub(super) fn struct_field_names(&self, struct_name: &str) -> Option<&[String]> {
        let resolved = self.resolve_alias(struct_name);
        self.struct_field_order.get(&resolved).map(|v| v.as_slice())
    }

    pub(super) fn index_program(&mut self, prog: &Program) {
        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Interface(iface) => {
                    self.interfaces.insert(iface.name.clone(), iface.clone());
                }
                TopLevelDecl::Struct(s) => {
                    let mut fmap = HashMap::new();
                    let mut order = Vec::with_capacity(s.fields.len());
                    for f in &s.fields {
                        order.push(f.name.clone());
                        if let Some(tn) = extract_type_name(&f.type_expr) {
                            fmap.insert(f.name.clone(), tn);
                        }
                    }
                    self.struct_fields.insert(s.name.clone(), fmap);
                    self.struct_field_order.insert(s.name.clone(), order);
                }
                TopLevelDecl::Type(t) => match &t.type_expr {
                    TypeExpr::Sum(variants) => {
                        let set: HashSet<String> =
                            variants.iter().map(|v| v.name.clone()).collect();
                        self.enum_variants.insert(t.name.clone(), set);
                        self.enum_defs.insert(t.name.clone(), variants.clone());
                        self.enum_generics
                            .insert(t.name.clone(), t.generics.clone());
                    }
                    other => {
                        self.enum_variants.remove(&t.name);
                        self.enum_defs.remove(&t.name);
                        self.enum_generics.remove(&t.name);
                        if let Some(base_n) = extract_type_name(other) {
                            self.type_aliases.insert(t.name.clone(), base_n);
                        }
                    }
                },
                TopLevelDecl::Fn(f) => {
                    if let Some(ref rt) = f.return_type
                        && let Some(tn) = extract_type_name(rt)
                    {
                        self.fn_return_types.insert(f.name.clone(), tn);
                        self.fn_return_type_exprs.insert(f.name.clone(), rt.clone());
                    }
                }
                _ => {}
            }
        }

        for decl in &prog.declarations {
            if let TopLevelDecl::Impl(imp) = &decl.node {
                let iface_decl = imp
                    .interface_name
                    .as_ref()
                    .and_then(|n| self.interfaces.get(n))
                    .cloned();

                for m in &imp.methods {
                    let iface_m = iface_decl
                        .as_ref()
                        .and_then(|i| i.methods.iter().find(|im| im.name == m.name));
                    let mat_fn = materialize_impl_method(imp, m, iface_m);

                    self.known_methods.insert(mat_fn.name.clone());
                    self.method_owners
                        .entry(m.name.clone())
                        .or_default()
                        .push(imp.target_type.clone());

                    if let Some(ref rt) = mat_fn.return_type
                        && let Some(tn) = extract_type_name(rt)
                    {
                        self.fn_return_types.insert(mat_fn.name.clone(), tn);
                    }
                }
            }
        }
    }

    pub(super) fn materialize_impl(&self, imp: &ImplDecl) -> Vec<FnDecl> {
        let iface_decl = imp
            .interface_name
            .as_ref()
            .and_then(|n| self.interfaces.get(n));

        imp.methods
            .iter()
            .map(|m| {
                let iface_m =
                    iface_decl.and_then(|i| i.methods.iter().find(|im| im.name == m.name));
                materialize_impl_method(imp, m, iface_m)
            })
            .collect()
    }

    pub(super) fn reset_fn_scope(&mut self, params: &[Param]) {
        self.var_types.clear();
        self.var_type_exprs.clear();
        for p in params {
            if let Some(tn) = extract_type_name(&p.type_expr) {
                self.var_types.insert(p.name.clone(), tn);
                self.var_type_exprs
                    .insert(p.name.clone(), p.type_expr.clone());
            }
        }
    }

    pub(super) fn record_let(&mut self, name: &str, type_expr: Option<&TypeExpr>, value: &Expr) {
        let inferred_expr = type_expr
            .cloned()
            .or_else(|| self.infer_expr_type_expr(value));
        if let Some(expr) = inferred_expr {
            if let Some(tn) = extract_type_name(&expr) {
                self.var_types.insert(name.to_string(), tn);
            }
            self.var_type_exprs.insert(name.to_string(), expr);
        }
    }

    pub(super) fn record_var_type(&mut self, name: &str, type_name: &str) {
        self.var_types
            .insert(name.to_string(), type_name.to_string());
    }

    pub(super) fn record_for_list_var(&mut self, name: &str, list_expr: &Expr) {
        if let Some(TypeExpr::Simple { generics, .. }) = self.infer_expr_type_expr(list_expr)
            && let Some(elem_ty) = generics.first()
            && let Some(tn) = extract_type_name(elem_ty)
        {
            self.var_types.insert(name.to_string(), tn);
            self.var_type_exprs
                .insert(name.to_string(), elem_ty.clone());
        }
    }

    pub(super) fn try_protocol(
        &self,
        type_name: &str,
    ) -> Result<crate::semantic::try_protocol::TryProtocol, String> {
        let resolved_name = self.resolve_alias(type_name);
        let variants = self
            .enum_defs
            .get(&resolved_name)
            .ok_or_else(|| format!("'{}' is not a known sum type", resolved_name))?;
        crate::semantic::try_protocol::resolve_try_protocol(&resolved_name, variants)
    }

    pub(super) fn is_enum_variant(&self, type_name: &str, member: &str) -> bool {
        self.enum_variants
            .get(type_name)
            .map(|set| set.contains(member))
            .unwrap_or(false)
    }

    pub(super) fn has_custom_method(&self, base: &Expr, method: &str) -> bool {
        if let Some(raw_ty) = self.infer_expr_type_name(base) {
            if self
                .known_methods
                .contains(&mangle_method_name(&raw_ty, method))
            {
                return true;
            }
            let base_ty = self.resolve_alias(&raw_ty);
            return self
                .known_methods
                .contains(&mangle_method_name(&base_ty, method));
        }
        false
    }

    pub(super) fn resolve_receiver_type(&self, base: &Expr, method: &str) -> String {
        if let Some(raw_ty) = self.infer_expr_type_name(base) {
            let raw_mangled = mangle_method_name(&raw_ty, method);
            if self.known_methods.contains(&raw_mangled) {
                return raw_ty;
            }
            let resolved = self.resolve_alias(&raw_ty);
            let res_mangled = mangle_method_name(&resolved, method);
            if self.known_methods.contains(&res_mangled) {
                return resolved;
            }
            return raw_ty;
        }

        if let Some(owners) = self.method_owners.get(method)
            && let Some(first) = owners.first()
        {
            return first.clone();
        }
        "Unknown".into()
    }

    pub(super) fn resolve_alias(&self, name: &str) -> String {
        let mut curr = name.to_string();
        let mut depth = 0;
        while depth < 16 {
            if let Some(next) = self.type_aliases.get(&curr) {
                curr = next.clone();
                depth += 1;
            } else {
                break;
            }
        }
        curr
    }

    fn substitute_type_expr(ty: &TypeExpr, subst: &HashMap<String, TypeExpr>) -> TypeExpr {
        match ty {
            TypeExpr::Simple {
                qualifier,
                name,
                generics,
            } => {
                if generics.is_empty()
                    && let Some(replacement) = subst.get(name)
                {
                    return replacement.clone();
                }
                TypeExpr::Simple {
                    qualifier: qualifier.clone(),
                    name: name.clone(),
                    generics: generics
                        .iter()
                        .map(|g| Self::substitute_type_expr(g, subst))
                        .collect(),
                }
            }
            TypeExpr::Channel(inner) => {
                TypeExpr::Channel(Box::new(Self::substitute_type_expr(inner, subst)))
            }
            TypeExpr::Fn { params, ret } => TypeExpr::Fn {
                params: params
                    .iter()
                    .map(|p| Self::substitute_type_expr(p, subst))
                    .collect(),
                ret: Box::new(Self::substitute_type_expr(ret, subst)),
            },
            other => other.clone(),
        }
    }

    fn infer_expr_type_expr(&self, expr: &Expr) -> Option<TypeExpr> {
        match expr {
            Expr::Variable(name) => self.var_type_exprs.get(name).cloned(),
            Expr::Call {
                callee,
                type_args,
                args,
            } => match &**callee {
                Expr::Variable(name) if name == "json_parse" => Some(TypeExpr::Simple {
                    qualifier: None,
                    name: "JsonParseResult".into(),
                    generics: vec![],
                }),
                Expr::Variable(name) if name == "json_decode" => Some(TypeExpr::Simple {
                    qualifier: None,
                    name: "Result".into(),
                    generics: vec![
                        type_args.first().cloned().unwrap_or(TypeExpr::Simple {
                            qualifier: None,
                            name: "Unknown".into(),
                            generics: vec![],
                        }),
                        TypeExpr::Simple {
                            qualifier: None,
                            name: "DecodeError".into(),
                            generics: vec![],
                        },
                    ],
                }),
                Expr::Variable(name)
                    if (name == "list_get" || name == "map_get_opt") && !args.is_empty() =>
                {
                    let container = self.infer_expr_type_expr(&args[0]);
                    let idx = if name == "list_get" { 0 } else { 1 };
                    let inner = match container {
                        Some(TypeExpr::Simple { generics, .. }) => generics.get(idx).cloned(),
                        _ => None,
                    }
                    .unwrap_or(TypeExpr::Simple {
                        qualifier: None,
                        name: "Unknown".into(),
                        generics: vec![],
                    });
                    Some(TypeExpr::Simple {
                        qualifier: None,
                        name: "Option".into(),
                        generics: vec![inner],
                    })
                }
                Expr::Variable(name) => self.fn_return_type_exprs.get(name).cloned(),
                _ => self
                    .infer_expr_type_name(expr)
                    .map(|name| TypeExpr::Simple {
                        qualifier: None,
                        name,
                        generics: vec![],
                    }),
            },
            Expr::Try(inner) => {
                let input_ty = self.infer_expr_type_expr(inner).or_else(|| {
                    self.infer_expr_type_name(inner)
                        .map(|name| TypeExpr::Simple {
                            qualifier: None,
                            name,
                            generics: vec![],
                        })
                })?;
                let TypeExpr::Simple { name, generics, .. } = input_ty else {
                    return None;
                };
                let resolved_name = self.resolve_alias(&name);
                let variants = self.enum_defs.get(&resolved_name)?;
                let protocol =
                    crate::semantic::try_protocol::resolve_try_protocol(&resolved_name, variants)
                        .ok()?;
                let generic_names = self.enum_generics.get(&resolved_name)?;
                let subst: HashMap<String, TypeExpr> =
                    generic_names.iter().cloned().zip(generics).collect();
                let success = variants
                    .iter()
                    .find(|v| v.name == protocol.success_variant)?;
                Some(Self::substitute_type_expr(
                    success.parameters.first()?,
                    &subst,
                ))
            }
            Expr::Path {
                type_name, member, ..
            } if self.is_enum_variant(type_name, member) => Some(TypeExpr::Simple {
                qualifier: None,
                name: type_name.clone(),
                generics: vec![],
            }),
            Expr::Path {
                type_name, member, ..
            } => self
                .fn_return_type_exprs
                .get(&mangle_method_name(type_name, member))
                .cloned(),
            Expr::Literal(Literal::Int(_)) => Some(TypeExpr::Simple {
                qualifier: None,
                name: "Int".into(),
                generics: vec![],
            }),
            Expr::Literal(Literal::Float(_)) => Some(TypeExpr::Simple {
                qualifier: None,
                name: "Float".into(),
                generics: vec![],
            }),
            Expr::Literal(Literal::Bool(_)) => Some(TypeExpr::Simple {
                qualifier: None,
                name: "Bool".into(),
                generics: vec![],
            }),
            Expr::Literal(Literal::String(_)) => Some(TypeExpr::Simple {
                qualifier: None,
                name: "String".into(),
                generics: vec![],
            }),
            Expr::StructInit { name, .. } => Some(TypeExpr::Simple {
                qualifier: None,
                name: name.clone(),
                generics: vec![],
            }),
            Expr::StructUpdate { base, .. } => self.infer_expr_type_expr(base),
            _ => self
                .infer_expr_type_name(expr)
                .map(|name| TypeExpr::Simple {
                    qualifier: None,
                    name,
                    generics: vec![],
                }),
        }
    }

    fn infer_block_type_name(&self, block: &Block) -> Option<String> {
        let last = block.statements.last()?;
        match &last.node {
            Statement::Expr(e) => self.infer_expr_type_name(e),
            Statement::Return(Some(e)) => self.infer_expr_type_name(e),
            _ => None,
        }
    }

    pub(super) fn infer_expr_type_name(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Literal(Literal::Int(_)) => Some("Int".into()),
            Expr::Literal(Literal::Float(_)) => Some("Float".into()),
            Expr::Literal(Literal::Bool(_)) => Some("Bool".into()),
            Expr::Literal(Literal::String(_)) => Some("String".into()),
            Expr::ListLiteral(_) => Some("List".into()),
            Expr::Variable(name) => self.var_types.get(name).cloned(),
            Expr::StructInit { name, .. } => Some(name.clone()),
            Expr::StructUpdate { base, .. } => self.infer_expr_type_name(base),
            Expr::Path {
                type_name, member, ..
            } => {
                if self.is_enum_variant(type_name, member) {
                    Some(type_name.clone())
                } else {
                    self.fn_return_types
                        .get(&mangle_method_name(type_name, member))
                        .cloned()
                }
            }
            Expr::Try(inner) => self
                .infer_expr_type_expr(&Expr::Try(Box::new((**inner).clone())))
                .as_ref()
                .and_then(extract_type_name),
            Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                let then_ty = self.infer_block_type_name(then_branch);
                if then_ty.is_some() {
                    then_ty
                } else {
                    else_branch
                        .as_ref()
                        .and_then(|eb| self.infer_block_type_name(eb))
                }
            }
            Expr::Match { arms, .. } => arms
                .iter()
                .find_map(|arm| self.infer_expr_type_name(&arm.body)),
            Expr::Block(block) => self.infer_block_type_name(block),
            Expr::Binary { op, left, .. } => match op {
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                    self.infer_expr_type_name(left)
                }
                _ => Some("Bool".into()),
            },
            Expr::Unary { op, operand } => match op {
                UnaryOp::Not => Some("Bool".into()),
                UnaryOp::Neg => self.infer_expr_type_name(operand),
            },
            Expr::Index { base, .. } => {
                if let Some(TypeExpr::Simple { name, generics, .. }) =
                    self.infer_expr_type_expr(base)
                {
                    if name == "List" {
                        generics.first().and_then(extract_type_name)
                    } else if name == "Map" {
                        generics.get(1).and_then(extract_type_name)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            Expr::FieldAccess { base, field } => {
                if field == "length" {
                    return Some("Int".into());
                }
                let base_ty = self.resolve_alias(&self.infer_expr_type_name(base)?);
                self.struct_fields.get(&base_ty)?.get(field).cloned()
            }
            Expr::Call { callee, args, .. } => match &**callee {
                Expr::Variable(fn_name) if fn_name == "err_context" && !args.is_empty() => {
                    self.infer_expr_type_name(&args[0])
                }
                Expr::Variable(fn_name) if fn_name == "json_decode" => Some("Result".into()),
                Expr::Variable(fn_name) if fn_name == "list_get" || fn_name == "map_get_opt" => {
                    Some("Option".into())
                }
                Expr::Variable(fn_name)
                    if matches!(fn_name.as_str(), "abs" | "min" | "max" | "clamp")
                        && !args.is_empty() =>
                {
                    self.infer_expr_type_name(&args[0])
                }
                Expr::Variable(fn_name)
                    if matches!(
                        fn_name.as_str(),
                        "list_slice"
                            | "list_concat"
                            | "list_reverse"
                            | "list_sort"
                            | "list_dedup"
                            | "map_values"
                            | "map_keys"
                            | "str_split"
                            | "str_chars"
                    ) =>
                {
                    Some("List".into())
                }
                Expr::Variable(fn_name)
                    if matches!(
                        fn_name.as_str(),
                        "map_new" | "map_set" | "map_remove" | "map_merge"
                    ) =>
                {
                    Some("Map".into())
                }
                Expr::Variable(fn_name)
                    if matches!(
                        fn_name.as_str(),
                        "json_encode"
                            | "str_trim"
                            | "str_to_upper"
                            | "str_to_lower"
                            | "str_replace"
                            | "str_slice"
                            | "to_string"
                    ) =>
                {
                    Some("String".into())
                }
                Expr::Variable(fn_name)
                    if matches!(
                        fn_name.as_str(),
                        "list_contains"
                            | "map_has"
                            | "str_contains"
                            | "str_starts_with"
                            | "str_ends_with"
                    ) =>
                {
                    Some("Bool".into())
                }
                Expr::Variable(fn_name)
                    if matches!(fn_name.as_str(), "list_index_of" | "map_len") =>
                {
                    Some("Int".into())
                }
                Expr::Variable(fn_name) if fn_name == "json_parse" => {
                    Some("JsonParseResult".into())
                }
                Expr::Variable(fn_name) => {
                    if self.struct_fields.contains_key(fn_name) {
                        Some(fn_name.clone())
                    } else {
                        self.fn_return_types.get(fn_name).cloned()
                    }
                }
                Expr::FieldAccess { base, field } => {
                    let recv = self.resolve_receiver_type(base, field);
                    if let Some(rt) = self.fn_return_types.get(&mangle_method_name(&recv, field)) {
                        return Some(rt.clone());
                    }
                    if field == "len" && matches!(recv.as_str(), "String" | "List" | "Map") {
                        return Some("Int".into());
                    }
                    if let Some(ufcs) =
                        crate::semantic::typecheck::ufcs_stdlib_candidate(&recv, field)
                    {
                        return self.infer_expr_type_name(&Expr::Call {
                            callee: Box::new(Expr::Variable(ufcs)),
                            type_args: Vec::new(),
                            args: Vec::new(),
                        });
                    }
                    None
                }
                _ => None,
            },
            Expr::Pipeline { right, .. } => self.infer_expr_type_name(right),
            _ => None,
        }
    }
}

pub(super) fn extract_type_name(ty: &TypeExpr) -> Option<String> {
    match ty {
        TypeExpr::Simple { name, .. } => Some(name.clone()),
        TypeExpr::Channel(_) => Some("Channel".into()),
        TypeExpr::Fn { .. } => Some("Fn".into()),
        _ => None,
    }
}
