use crate::frontend::ast::*;
use crate::semantic::typecheck::interfaces::{mangle_method_name, materialize_impl_method};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct MethodResolver {
    pub(super) interfaces: HashMap<String, InterfaceDecl>,
    enum_variants: HashMap<String, HashSet<String>>,
    enum_defs: HashMap<String, Vec<Variant>>,
    struct_fields: HashMap<String, HashMap<String, String>>,
    type_aliases: HashMap<String, String>,
    fn_return_types: HashMap<String, String>,
    known_methods: HashSet<String>,
    method_owners: HashMap<String, Vec<String>>,
    var_types: HashMap<String, String>,
}

impl MethodResolver {
    pub(super) fn new() -> Self {
        let mut res = Self::default();
        for sig in crate::stdlib::fixed_signatures() {
            if let Some(rt) = extract_type_name(&sig.return_type) {
                res.fn_return_types.insert(sig.name.to_string(), rt);
            }
        }
        for (enum_name, variants) in crate::stdlib::builtin_enums() {
            let set: HashSet<String> = variants.iter().map(|v| v.name.clone()).collect();
            res.enum_variants.insert(enum_name.to_string(), set);
            res.enum_defs.insert(enum_name.to_string(), variants);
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

    pub(super) fn index_program(&mut self, prog: &Program) {
        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Interface(iface) => {
                    self.interfaces.insert(iface.name.clone(), iface.clone());
                }
                TopLevelDecl::Struct(s) => {
                    let mut fmap = HashMap::new();
                    for f in &s.fields {
                        if let Some(tn) = extract_type_name(&f.type_expr) {
                            fmap.insert(f.name.clone(), tn);
                        }
                    }
                    self.struct_fields.insert(s.name.clone(), fmap);
                }
                TopLevelDecl::Type(t) => match &t.type_expr {
                    TypeExpr::Sum(variants) => {
                        let set: HashSet<String> =
                            variants.iter().map(|v| v.name.clone()).collect();
                        self.enum_variants.insert(t.name.clone(), set);
                        self.enum_defs.insert(t.name.clone(), variants.clone());
                    }
                    other => {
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
        for p in params {
            if let Some(tn) = extract_type_name(&p.type_expr) {
                self.var_types.insert(p.name.clone(), tn);
            }
        }
    }

    pub(super) fn record_let(&mut self, name: &str, type_expr: Option<&TypeExpr>, value: &Expr) {
        let inferred = type_expr
            .and_then(extract_type_name)
            .or_else(|| self.infer_expr_type_name(value));
        if let Some(tn) = inferred {
            self.var_types.insert(name.to_string(), tn);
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

    fn resolve_alias(&self, name: &str) -> String {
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

    pub(super) fn infer_expr_type_name(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Literal(Literal::Int(_)) => Some("Int".into()),
            Expr::Literal(Literal::Float(_)) => Some("Float".into()),
            Expr::Literal(Literal::Bool(_)) => Some("Bool".into()),
            Expr::Literal(Literal::String(_)) => Some("String".into()),
            Expr::ListLiteral(_) => Some("List".into()),
            Expr::Variable(name) => self.var_types.get(name).cloned(),
            Expr::StructInit { name, .. } => Some(name.clone()),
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
            Expr::Try(inner) => self.infer_expr_type_name(inner),
            Expr::FieldAccess { base, field } => {
                if field == "length" {
                    return Some("Int".into());
                }
                let base_ty = self.resolve_alias(&self.infer_expr_type_name(base)?);
                self.struct_fields.get(&base_ty)?.get(field).cloned()
            }
            Expr::Call { callee, args } => match &**callee {
                Expr::Variable(fn_name) if fn_name == "err_context" && !args.is_empty() => {
                    self.infer_expr_type_name(&args[0])
                }
                Expr::Variable(fn_name) if fn_name == "json_parse" => {
                    Some("JsonParseResult".into())
                }
                Expr::Variable(fn_name) => self.fn_return_types.get(fn_name).cloned(),
                Expr::FieldAccess { base, field } => {
                    let recv = self.resolve_receiver_type(base, field);
                    self.fn_return_types
                        .get(&mangle_method_name(&recv, field))
                        .cloned()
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
