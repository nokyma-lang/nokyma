//! Verificador semántico estático ([`TypeChecker`]): tipos, interfaces Liskov, propiedad lineal y *Share-Nothing*.
//!
//! Garantiza en compilación:
//! - Ningún recurso `unique` (`PgTx`, `KvTx`, `HttpReply`, `QueueMsg`, `Matrix`) sufre *use-after-move* ni descarte silencioso con `let _ =`.
//! - Todo bloque `impl Interfaz for Tipo` satisface las firmas y hereda las cláusulas `requires`/`ensures`.
//! - Ningún `spawn` ni `Channel` captura referencias prestadas (`borrow`).
//!
//! ```rust
//! use nokymac::frontend::{lexer, parser};
//! use nokymac::semantic::typecheck::TypeChecker;
//!
//! let bad = "fn leak(pg: PgCap) -> PgCommitResult { let tx = pg_begin(pg)\n let a = pg_commit(tx)\n return pg_commit(tx) }";
//! let ast = parser::Parser::new(lexer::tokenize(bad).unwrap()).parse_program().unwrap();
//! let err = TypeChecker::new().check_program(&ast).expect_err("debe detectar use-after-move en tx");
//! assert!(err.message.contains("tx"));
//! ```

#![allow(dead_code)]
#![allow(unused_variables)]

mod builtins_check;
mod builtins_v12;
mod captures;
mod expr;
pub(crate) mod interfaces;
mod linearity;
mod match_check;
mod stmt;

use crate::frontend::ast::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// Error estático con rango exacto de bytes (`Span`) en el archivo fuente.
#[derive(Debug, Clone)]
pub struct TypeError {
    pub message: String,
    pub span: Span,
}

/// Maps built-in value types (`String`, `List`, `Map`) to their canonical stdlib UFCS function prefix.
pub(crate) fn ufcs_stdlib_candidate(type_name: &str, method: &str) -> Option<String> {
    let prefix = match type_name {
        "String" => "str_",
        "List" => "list_",
        "Map" => "map_",
        _ => return None,
    };
    Some(format!("{}{}", prefix, method))
}

/// Resolves positional, named (`name: expr`), and default parameter arguments into a flat positional
/// argument vector matching `param_meta` order.
pub(crate) fn resolve_call_args(
    fn_name: &str,
    param_meta: &[(String, Option<Expr>)],
    args: &[Expr],
) -> Result<Vec<Expr>, String> {
    let mut slots: Vec<Option<Expr>> = vec![None; param_meta.len()];
    let mut pos = 0usize;
    let mut seen_named = false;

    for arg in args {
        if let Expr::NamedArg { name, value } = arg {
            seen_named = true;
            let idx = param_meta
                .iter()
                .position(|(pname, _)| pname == name)
                .ok_or_else(|| {
                    format!("Unknown named argument '{}' in call to '{}'", name, fn_name)
                })?;
            if slots[idx].is_some() {
                return Err(format!(
                    "Duplicate argument for parameter '{}' in call to '{}'",
                    name, fn_name
                ));
            }
            slots[idx] = Some((**value).clone());
        } else {
            if seen_named {
                return Err(format!(
                    "Positional argument cannot follow a named argument in call to '{}'",
                    fn_name
                ));
            }
            if pos >= param_meta.len() {
                return Err(format!(
                    "Function '{}' expects at most {} argument(s), got {}",
                    fn_name,
                    param_meta.len(),
                    args.len()
                ));
            }
            slots[pos] = Some(arg.clone());
            pos += 1;
        }
    }

    let mut out = Vec::with_capacity(param_meta.len());
    for (idx, slot) in slots.into_iter().enumerate() {
        if let Some(expr) = slot {
            out.push(expr);
        } else if let Some(default_expr) = &param_meta[idx].1 {
            out.push(default_expr.clone());
        } else {
            return Err(format!(
                "Missing required argument '{}' in call to '{}'",
                param_meta[idx].0, fn_name
            ));
        }
    }
    Ok(out)
}

/// Analizador semántico principal del lenguaje Nokyma.
/// Root ambient capability constructors forbidden in user code (P0-1).
/// Root capabilities must be injected into `main` by host policy and narrowed via `*_narrow`.
pub const AMBIENT_CAP_CONSTRUCTORS: &[&str] = &[
    "fs_sandbox",
    "net_sandbox",
    "env_sandbox",
    "clock_system",
    "rand_system",
    "stdio_cap",
];

pub struct TypeChecker {
    pub(super) functions: HashMap<String, FnSignature>,
    pub(super) structs: HashMap<String, Vec<FieldDecl>>,
    pub(super) struct_generics: HashMap<String, Vec<String>>,
    pub(super) enums: HashMap<String, Vec<Variant>>,
    pub(super) enum_generics: HashMap<String, Vec<String>>,
    pub(super) refined_types: HashMap<String, RefinedTypeInfo>,
    pub(super) interfaces: HashMap<String, InterfaceDecl>,
    pub(super) implemented_interfaces: HashSet<(String, String)>,
    pub(super) active_generic_bounds: std::cell::RefCell<HashMap<String, Vec<String>>>,
    pub(super) newtypes: HashMap<String, TypeExpr>,
    pub(super) fn_param_meta: HashMap<String, Vec<(String, Option<Expr>)>>,
    return_provenance: HashMap<String, ReturnProvenance>,
    next_binding_id: AtomicU64,
    pub(super) allow_ambient_caps: bool,
}

#[derive(Clone)]
pub(super) struct FnSignature {
    pub(super) generics: Vec<String>,
    pub(super) generic_bounds: Vec<(String, Vec<String>)>,
    pub(super) params: Vec<TypeExpr>,
    pub(super) return_type: TypeExpr,
}

#[derive(Clone)]
pub(super) struct RefinedTypeInfo {
    pub(super) base_type: TypeExpr,
    pub(super) refinement: Option<Expr>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct BindingId(u64);

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) enum PlaceProjection {
    Field(String),
    Index,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct PlacePath {
    pub(super) root: BindingId,
    pub(super) projections: Vec<PlaceProjection>,
}

impl PlacePath {
    /// V1 is deliberately conservative: every projection of one identity-bearing
    /// root overlaps until field-sensitive aliasing can be proven sound.
    pub(super) fn overlaps(&self, other: &Self) -> bool {
        self.root == other.root
    }
}

#[derive(Clone)]
pub(super) struct VarBinding {
    pub(super) id: BindingId,
    pub(super) ty: TypeExpr,
    pub(super) mutable: bool,
    pub(super) moved: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ReturnProvenance {
    Fresh,
    FromParam(usize),
    Value,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum IdentityClass {
    Value,
    IdentityBearing,
    Unknown,
}

impl IdentityClass {
    pub(super) fn may_alias(self) -> bool {
        !matches!(self, Self::Value)
    }
}

impl TypeChecker {
    /// Classifies storage identity independently from opacity and representation.
    /// Unknown external types stay conservative; user ADTs inherit their payload identity.
    pub(super) fn identity_class(&self, ty: &TypeExpr) -> IdentityClass {
        fn combine(classes: Vec<IdentityClass>) -> IdentityClass {
            let mut result = IdentityClass::Value;
            for class in classes {
                match class {
                    IdentityClass::IdentityBearing => return IdentityClass::IdentityBearing,
                    IdentityClass::Unknown => result = IdentityClass::Unknown,
                    IdentityClass::Value => {}
                }
            }
            result
        }

        fn classify(
            checker: &TypeChecker,
            ty: &TypeExpr,
            substitutions: &HashMap<String, TypeExpr>,
            visiting: &mut HashSet<String>,
        ) -> IdentityClass {
            match ty {
                TypeExpr::Channel(_) | TypeExpr::Fn { .. } => IdentityClass::IdentityBearing,
                TypeExpr::Sum(variants) => {
                    let mut classes = Vec::new();
                    for variant in variants {
                        for payload in &variant.parameters {
                            classes.push(classify(checker, payload, substitutions, visiting));
                        }
                    }
                    combine(classes)
                }
                TypeExpr::Product(fields) => {
                    let mut classes = Vec::new();
                    for field in fields {
                        classes.push(classify(checker, &field.type_expr, substitutions, visiting));
                    }
                    combine(classes)
                }
                TypeExpr::Simple {
                    qualifier,
                    name,
                    generics,
                } => {
                    if matches!(qualifier, Some(LinearQualifier::Unique)) {
                        return IdentityClass::IdentityBearing;
                    }
                    if let Some(actual) = substitutions.get(name) {
                        return classify(checker, actual, substitutions, visiting);
                    }
                    if visiting.len() >= 64 {
                        return IdentityClass::Unknown;
                    }
                    let visit_key = format!("{name}<{generics:?}>");

                    // User declarations shadow prelude names.
                    if let Some(fields) = checker.structs.get(name) {
                        if !visiting.insert(visit_key.clone()) {
                            return IdentityClass::Value;
                        }
                        let generic_names = checker
                            .struct_generics
                            .get(name)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        let mut nested_substitutions = substitutions.clone();
                        for (generic, actual) in generic_names.iter().zip(generics) {
                            nested_substitutions.insert(generic.clone(), actual.clone());
                        }
                        let mut classes = Vec::new();
                        for field in fields {
                            classes.push(classify(
                                checker,
                                &field.type_expr,
                                &nested_substitutions,
                                visiting,
                            ));
                        }
                        visiting.remove(&visit_key);
                        return combine(classes);
                    }

                    if let Some(variants) = checker.enums.get(name) {
                        if !visiting.insert(visit_key.clone()) {
                            return IdentityClass::Value;
                        }
                        let generic_names = checker
                            .enum_generics
                            .get(name)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        let mut nested_substitutions = substitutions.clone();
                        for (generic, actual) in generic_names.iter().zip(generics) {
                            nested_substitutions.insert(generic.clone(), actual.clone());
                        }
                        let mut classes = Vec::new();
                        for variant in variants {
                            for payload in &variant.parameters {
                                classes.push(classify(
                                    checker,
                                    payload,
                                    &nested_substitutions,
                                    visiting,
                                ));
                            }
                        }
                        visiting.remove(&visit_key);
                        return combine(classes);
                    }

                    if let Some(refined) = checker.refined_types.get(name) {
                        if !visiting.insert(visit_key.clone()) {
                            return IdentityClass::Unknown;
                        }
                        let result = classify(checker, &refined.base_type, substitutions, visiting);
                        visiting.remove(&visit_key);
                        return result;
                    }

                    if matches!(
                        name.as_str(),
                        "Int" | "Float" | "Bool" | "String" | "Unit" | "Money" | "JsonDoc"
                    ) {
                        let mut classes = Vec::new();
                        for arg in generics {
                            classes.push(classify(checker, arg, substitutions, visiting));
                        }
                        return combine(classes);
                    }

                    if matches!(
                        name.as_str(),
                        "FsCap"
                            | "NetCap"
                            | "EnvCap"
                            | "ConfigCap"
                            | "ClockCap"
                            | "RandCap"
                            | "StdioCap"
                            | "SignCap"
                            | "Matrix"
                            | "KvStore"
                            | "KvTx"
                            | "HttpListener"
                            | "HttpReply"
                            | "QueueCap"
                            | "QueueMsg"
                            | "SftpCap"
                            | "EmailCap"
                            | "PgCap"
                            | "PgTx"
                            | "MongoCap"
                            | "TcpConn"
                            | "CancellationToken"
                            | "Fn"
                    ) {
                        return IdentityClass::IdentityBearing;
                    }

                    if name == "List" || name == "Map" {
                        let expected_arity = if name == "List" { 1 } else { 2 };
                        if generics.len() != expected_arity {
                            return IdentityClass::Unknown;
                        }
                        let mut classes = Vec::new();
                        for arg in generics {
                            classes.push(classify(checker, arg, substitutions, visiting));
                        }
                        return combine(classes);
                    }

                    IdentityClass::Unknown
                }
            }
        }

        classify(self, ty, &HashMap::new(), &mut HashSet::new())
    }

    pub(super) fn fresh_binding_id(&self) -> BindingId {
        BindingId(self.next_binding_id.fetch_add(1, Ordering::Relaxed))
    }

    pub fn new() -> Self {
        let mut functions = HashMap::new();
        for sig in crate::stdlib::fixed_signatures() {
            functions.insert(
                sig.name.to_string(),
                FnSignature {
                    generics: Vec::new(),
                    generic_bounds: Vec::new(),
                    params: sig.params,
                    return_type: sig.return_type,
                },
            );
        }

        let mut structs = HashMap::new();
        for (name, fields) in crate::stdlib::builtin_structs() {
            structs.insert(name.to_string(), fields);
        }

        let mut enums = HashMap::new();
        for (name, variants) in crate::stdlib::builtin_enums() {
            enums.insert(name.to_string(), variants);
        }
        let mut enum_generics = HashMap::new();
        for (name, generics) in crate::stdlib::builtin_enum_generics() {
            enum_generics.insert(name.to_string(), generics);
        }

        Self {
            functions,
            structs,
            struct_generics: HashMap::new(),
            enums,
            enum_generics,
            refined_types: HashMap::new(),
            interfaces: HashMap::new(),
            implemented_interfaces: HashSet::new(),
            active_generic_bounds: std::cell::RefCell::new(HashMap::new()),
            newtypes: HashMap::new(),
            fn_param_meta: HashMap::new(),
            return_provenance: HashMap::new(),
            next_binding_id: AtomicU64::new(1),
            allow_ambient_caps: false,
        }
    }

    /// Rejects calls to root ambient capability constructors (P0-1).
    /// Root capabilities must be passed explicitly as parameters to `main` by host policy
    /// and attenuated via `fs_narrow`/`net_narrow`/`env_narrow`.
    pub(super) fn reject_ambient_capability_constructor(
        &self,
        func_name: &str,
        _env: &HashMap<String, VarBinding>,
        span: &Span,
    ) -> Result<(), TypeError> {
        if !self.allow_ambient_caps && AMBIENT_CAP_CONSTRUCTORS.contains(&func_name) {
            return Err(TypeError {
                message: format!(
                    "Security error (P0-1): ambient capability constructor '{}' is forbidden. Root capabilities must be passed explicitly as parameters to 'main' (granted by host policy) and narrowed via 'fs_narrow'/'net_narrow'/'env_narrow'.",
                    func_name
                ),
                span: span.clone(),
            });
        }
        Ok(())
    }

    pub(super) fn simple_type(name: &str) -> TypeExpr {
        TypeExpr::Simple {
            qualifier: None,
            name: name.into(),
            generics: vec![],
        }
    }

    /// Rejects borrow-qualified types in positions whose values can outlive a call.
    fn validate_no_borrow_storage_type(
        ty: &TypeExpr,
        context: &str,
        span: &Span,
    ) -> Result<(), TypeError> {
        match ty {
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                name,
                ..
            } => Err(TypeError {
                message: format!(
                    "Error de ownership: no se puede almacenar un tipo prestado ('borrow {name}') en {context}."
                ),
                span: span.clone(),
            }),
            TypeExpr::Simple { generics, .. } => {
                for generic in generics {
                    Self::validate_no_borrow_storage_type(generic, context, span)?;
                }
                Ok(())
            }
            TypeExpr::Sum(variants) => {
                for variant in variants {
                    for parameter in &variant.parameters {
                        Self::validate_no_borrow_storage_type(parameter, context, span)?;
                    }
                }
                Ok(())
            }
            TypeExpr::Product(fields) => {
                for field in fields {
                    Self::validate_no_borrow_storage_type(&field.type_expr, context, span)?;
                }
                Ok(())
            }
            TypeExpr::Channel(inner) => Self::validate_no_borrow_storage_type(inner, context, span),
            TypeExpr::Fn { ret, .. } => {
                // Borrow parameters are valid call contracts; a borrow return has no
                // lifetime relationship available in the current type system.
                Self::validate_no_borrow_storage_type(ret, context, span)
            }
        }
    }

    fn validate_param_qualifiers(params: &[Param], span: &Span) -> Result<(), TypeError> {
        for param in params {
            if param.qualifier.is_some()
                && matches!(
                    param.type_expr,
                    TypeExpr::Simple {
                        qualifier: Some(_),
                        ..
                    }
                )
            {
                return Err(TypeError {
                    message: format!(
                        "Error de ownership: el parámetro '{}' declara dos calificadores; especifica el modo de préstamo una sola vez.",
                        param.name
                    ),
                    span: span.clone(),
                });
            }

            // A direct borrow parameter is a valid call-scoped loan. A borrow nested
            // inside a container/type argument would make that parameter a carrier
            // for stored references, which the current type system cannot track.
            let mut ty = param.type_expr.clone();
            if let Some(qualifier) = &param.qualifier
                && let TypeExpr::Simple {
                    qualifier: ref mut type_qualifier,
                    ..
                } = ty
            {
                *type_qualifier = Some(qualifier.clone());
            }
            match &ty {
                TypeExpr::Simple {
                    qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                    generics,
                    ..
                } => {
                    for generic in generics {
                        Self::validate_no_borrow_storage_type(
                            generic,
                            "un argumento genérico de un parámetro",
                            span,
                        )?;
                    }
                }
                _ => Self::validate_no_borrow_storage_type(&ty, "el tipo de un parámetro", span)?,
            }
        }
        Ok(())
    }

    fn contains_borrow_type(ty: &TypeExpr) -> bool {
        match ty {
            TypeExpr::Simple {
                qualifier: Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow),
                ..
            } => true,
            TypeExpr::Simple { generics, .. } => generics.iter().any(Self::contains_borrow_type),
            TypeExpr::Sum(variants) => variants
                .iter()
                .flat_map(|variant| &variant.parameters)
                .any(Self::contains_borrow_type),
            TypeExpr::Product(fields) => fields
                .iter()
                .any(|field| Self::contains_borrow_type(&field.type_expr)),
            TypeExpr::Channel(inner) => Self::contains_borrow_type(inner),
            TypeExpr::Fn { ret, .. } => Self::contains_borrow_type(ret),
        }
    }

    /// Resuelve alias o tipos refinados hacia su tipo base subyacente preservando calificadores lineales.
    pub(super) fn resolve_base_type(&self, ty: &TypeExpr) -> TypeExpr {
        let mut current = ty.clone();
        let mut depth = 0;
        while depth < 16 {
            if let TypeExpr::Simple {
                qualifier, name, ..
            } = &current
                && let Some(info) = self.refined_types.get(name)
            {
                let mut next = info.base_type.clone();
                if let (
                    Some(q),
                    TypeExpr::Simple {
                        qualifier: next_q, ..
                    },
                ) = (qualifier, &mut next)
                    && next_q.is_none()
                {
                    *next_q = Some(q.clone());
                }
                current = next;
                depth += 1;
                continue;
            }
            break;
        }
        current
    }

    fn summarize_fn_return_provenance(function: &FnDecl) -> ReturnProvenance {
        let mut summary = None;
        for statement in &function.body.statements {
            let Statement::Return(value) = &statement.node else {
                // Nested or effectful control flow needs a richer CFG summary.
                return ReturnProvenance::Unknown;
            };
            let current = match value {
                Some(Expr::Variable(name)) => function
                    .params
                    .iter()
                    .position(|param| &param.name == name)
                    .map(ReturnProvenance::FromParam)
                    .unwrap_or(ReturnProvenance::Unknown),
                Some(Expr::Path { args: None, .. }) => ReturnProvenance::Fresh,
                Some(Expr::Literal(_)) | None => ReturnProvenance::Value,
                _ => ReturnProvenance::Unknown,
            };
            match summary {
                None => summary = Some(current),
                Some(previous) if previous == current => {}
                Some(_) => return ReturnProvenance::Unknown,
            }
        }
        summary.unwrap_or(ReturnProvenance::Unknown)
    }

    pub fn check_program(&mut self, prog: &Program) -> Result<(), TypeError> {
        let mut seen_fns: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut seen_structs: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut seen_types: std::collections::HashSet<String> = std::collections::HashSet::new();

        // Pasada 1a: Registrar structs, tipos suma, tipos refinados, interfaces, funciones y tasks
        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Fn(f) => {
                    Self::validate_param_qualifiers(&f.params, &decl.span)?;
                    if !seen_fns.insert(f.name.clone()) {
                        return Err(TypeError {
                            message: format!(
                                "Colisión de símbolo duplicado: la función '{}' ya fue declarada (use `import \"...\" as alias` para aislar namespaces).",
                                f.name
                            ),
                            span: decl.span.clone(),
                        });
                    }
                    let params = Self::collect_param_types(&f.params);
                    let return_type = f
                        .return_type
                        .clone()
                        .unwrap_or_else(|| Self::simple_type("Unit"));

                    self.functions.insert(
                        f.name.clone(),
                        FnSignature {
                            generics: f.generics.clone(),
                            generic_bounds: f.generic_bounds.clone(),
                            params,
                            return_type,
                        },
                    );
                    self.fn_param_meta.insert(
                        f.name.clone(),
                        f.params
                            .iter()
                            .map(|p| (p.name.clone(), p.default_value.clone()))
                            .collect(),
                    );
                    self.return_provenance
                        .insert(f.name.clone(), Self::summarize_fn_return_provenance(f));
                }
                TopLevelDecl::Task(t) => {
                    Self::validate_param_qualifiers(&t.params, &decl.span)?;
                    if !seen_fns.insert(t.name.clone()) {
                        return Err(TypeError {
                            message: format!(
                                "Colisión de símbolo duplicado: la task '{}' ya fue declarada (use `import \"...\" as alias` para aislar namespaces).",
                                t.name
                            ),
                            span: decl.span.clone(),
                        });
                    }
                    for p in &t.params {
                        let is_borrow = matches!(
                            p.qualifier,
                            Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow)
                        ) || Self::contains_borrow_type(&p.type_expr);
                        if is_borrow {
                            return Err(TypeError {
                                message: format!(
                                    "Concurrencia Share-Nothing violada: la task '{}' no puede recibir el parámetro prestado ('borrow' o 'borrow mut') '{}'.",
                                    t.name, p.name
                                ),
                                span: decl.span.clone(),
                            });
                        }
                    }

                    let params = Self::collect_param_types(&t.params);
                    self.functions.insert(
                        t.name.clone(),
                        FnSignature {
                            generics: Vec::new(),
                            generic_bounds: Vec::new(),
                            params,
                            return_type: Self::simple_type("Unit"),
                        },
                    );
                }
                TopLevelDecl::Struct(s) => {
                    for field in &s.fields {
                        Self::validate_no_borrow_storage_type(
                            &field.type_expr,
                            "un campo de struct",
                            &decl.span,
                        )?;
                    }
                    if !seen_structs.insert(s.name.clone()) {
                        return Err(TypeError {
                            message: format!(
                                "Colisión de símbolo duplicado: el struct '{}' ya fue declarado.",
                                s.name
                            ),
                            span: decl.span.clone(),
                        });
                    }
                    self.structs.insert(s.name.clone(), s.fields.clone());
                    if s.is_newtype
                        && let Some(inner) = s.fields.first()
                    {
                        self.newtypes
                            .insert(s.name.clone(), inner.type_expr.clone());
                    }
                    if !s.generics.is_empty() {
                        self.struct_generics
                            .insert(s.name.clone(), s.generics.clone());
                    }
                }
                TopLevelDecl::Interface(iface) => {
                    self.register_interface(iface, &decl.span)?;
                }
                TopLevelDecl::Type(t) => {
                    Self::validate_no_borrow_storage_type(
                        &t.type_expr,
                        "la definición de un tipo",
                        &decl.span,
                    )?;
                    if !seen_types.insert(t.name.clone()) {
                        return Err(TypeError {
                            message: format!(
                                "Colisión de símbolo duplicado: el tipo '{}' ya fue declarado.",
                                t.name
                            ),
                            span: decl.span.clone(),
                        });
                    }
                    match &t.type_expr {
                        TypeExpr::Sum(variants) => {
                            self.enums.insert(t.name.clone(), variants.clone());
                            // La declaración de usuario ensombrece por completo a la
                            // predeclarada homónima (p. ej. `Result`), genéricos incluidos.
                            if t.generics.is_empty() {
                                self.enum_generics.remove(&t.name);
                            } else {
                                self.enum_generics
                                    .insert(t.name.clone(), t.generics.clone());
                            }
                        }
                        other => {
                            self.enums.remove(&t.name);
                            self.enum_generics.remove(&t.name);
                            self.refined_types.insert(
                                t.name.clone(),
                                RefinedTypeInfo {
                                    base_type: other.clone(),
                                    refinement: t.refinement.clone(),
                                },
                            );
                        }
                    }
                }
                TopLevelDecl::Impl(_) | TopLevelDecl::Import(_) | TopLevelDecl::Test(_) => {}
            }
        }

        // Pasada 1b: Validar firmas de bloques `impl` (con todos los tipos e interfaces ya registrados)
        let mut materialized_impls: Vec<(FnDecl, Span)> = Vec::new();
        for decl in &prog.declarations {
            if let TopLevelDecl::Impl(imp) = &decl.node {
                let methods = self.register_and_validate_impl(imp, &decl.span)?;
                for m in methods {
                    materialized_impls.push((m, decl.span.clone()));
                }
            }
        }

        // Pasada 2a: Validar predicados `where` de tipos refinados y contratos de `interface`
        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Type(t) => {
                    if let Some(ref pred) = t.refinement {
                        let mut ref_env = self.build_base_env(&[]);
                        ref_env.insert(
                            "value".into(),
                            VarBinding {
                                id: self.fresh_binding_id(),
                                ty: t.type_expr.clone(),
                                mutable: false,
                                moved: false,
                            },
                        );
                        let bool_ty = Self::simple_type("Bool");
                        let pred_ty =
                            self.infer_expr(pred, &mut ref_env, &bool_ty, 0, &decl.span)?;
                        self.expect_type(&bool_ty, &pred_ty, &decl.span)?;
                    }
                }
                TopLevelDecl::Interface(iface) => {
                    for m in &iface.methods {
                        Self::validate_param_qualifiers(&m.params, &decl.span)?;
                        let param_env = self.build_base_env(&m.params);
                        let expected_ret = m
                            .return_type
                            .clone()
                            .unwrap_or_else(|| Self::simple_type("Unit"));
                        if Self::contains_borrow_type(&expected_ret) {
                            return Err(TypeError {
                                message: format!(
                                    "Error de ownership: el método de interfaz '{}' no puede devolver un tipo prestado ('borrow').",
                                    m.name
                                ),
                                span: decl.span.clone(),
                            });
                        }
                        self.check_contract_clauses(
                            &m.contracts,
                            &param_env,
                            &expected_ret,
                            &decl.span,
                        )?;
                    }
                }
                _ => {}
            }
        }

        // Pasada 2b: Chequear contratos y cuerpo de funciones, tasks y métodos `impl`
        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Fn(f) => self.check_fn(f, &decl.span)?,
                TopLevelDecl::Task(t) => self.check_task(t)?,
                TopLevelDecl::Test(t) => {
                    let synth = FnDecl {
                        docs: t.docs.clone(),
                        name: format!("__test_{}", t.name),
                        generics: Vec::new(),
                        generic_bounds: Vec::new(),
                        params: Vec::new(),
                        return_type: None,
                        contracts: Vec::new(),
                        body: t.body.clone(),
                    };
                    self.check_fn(&synth, &decl.span)?;
                }
                _ => {}
            }
        }

        for (mat_fn, span) in &materialized_impls {
            self.check_fn(mat_fn, span)?;
        }

        Ok(())
    }

    pub(super) fn collect_param_types(params: &[Param]) -> Vec<TypeExpr> {
        params
            .iter()
            .map(|p| {
                let mut ty = p.type_expr.clone();
                if let Some(qual) = &p.qualifier
                    && let TypeExpr::Simple {
                        ref mut qualifier, ..
                    } = ty
                {
                    *qualifier = Some(qual.clone());
                }
                ty
            })
            .collect()
    }

    pub(super) fn build_base_env(&self, params: &[Param]) -> HashMap<String, VarBinding> {
        let mut local_env: HashMap<String, VarBinding> = HashMap::new();

        for param in params {
            let mut ty = param.type_expr.clone();

            if let Some(qual) = &param.qualifier
                && let TypeExpr::Simple {
                    ref mut qualifier, ..
                } = ty
            {
                *qualifier = Some(qual.clone());
            }

            local_env.insert(
                param.name.clone(),
                VarBinding {
                    id: self.fresh_binding_id(),
                    ty,
                    mutable: false,
                    moved: false,
                },
            );
        }

        let fn_ty = Self::simple_type("Fn");
        for builtin in crate::stdlib::all_builtin_names() {
            local_env.insert(
                builtin.into(),
                VarBinding {
                    id: self.fresh_binding_id(),
                    ty: fn_ty.clone(),
                    mutable: false,
                    moved: false,
                },
            );
        }

        local_env
    }

    pub(super) fn active_param_has_bound(&self, type_name: &str, bound: &str) -> bool {
        let map = self.active_generic_bounds.borrow();
        let Some(bounds) = map.get(type_name) else {
            return false;
        };
        bounds
            .iter()
            .any(|b| b == bound || (bound == "Eq" && b == "Ord"))
    }

    pub(super) fn type_satisfies_bound(&self, ty: &TypeExpr, bound: &str) -> bool {
        let resolved = match ty {
            TypeExpr::Simple { name, .. } => self
                .refined_types
                .get(name)
                .map(|r| r.base_type.clone())
                .unwrap_or_else(|| ty.clone()),
            _ => ty.clone(),
        };
        match resolved {
            TypeExpr::Simple { name, generics, .. } => {
                if self.active_param_has_bound(&name, bound) {
                    return true;
                }
                if name == "Unknown" {
                    return true;
                }
                match bound {
                    "Eq" => match name.as_str() {
                        "Int" | "Float" | "Bool" | "String" | "Char" => true,
                        "List" | "Option" => generics
                            .first()
                            .map(|inner| self.type_satisfies_bound(inner, "Eq"))
                            .unwrap_or(true),
                        other => {
                            self.implemented_interfaces
                                .contains(&(other.to_string(), "Eq".to_string()))
                                || self
                                    .implemented_interfaces
                                    .contains(&(other.to_string(), "Ord".to_string()))
                        }
                    },
                    "Ord" => match name.as_str() {
                        "Int" | "Float" | "Bool" | "String" | "Char" => true,
                        other => self
                            .implemented_interfaces
                            .contains(&(other.to_string(), "Ord".to_string())),
                    },
                    "Hash" => match name.as_str() {
                        "Int" | "Bool" | "String" | "Char" => true,
                        "List" | "Option" => generics
                            .first()
                            .map(|inner| self.type_satisfies_bound(inner, "Hash"))
                            .unwrap_or(true),
                        other => self
                            .implemented_interfaces
                            .contains(&(other.to_string(), "Hash".to_string())),
                    },
                    iface => self
                        .implemented_interfaces
                        .contains(&(name, iface.to_string())),
                }
            }
            _ => false,
        }
    }

    pub(super) fn verify_generic_bounds(
        &self,
        func_name: &str,
        bounds: &[(String, Vec<String>)],
        substitutions: &HashMap<String, TypeExpr>,
        span: &Span,
    ) -> Result<(), TypeError> {
        for (gp, req_bounds) in bounds {
            if let Some(concrete) = substitutions.get(gp) {
                for b in req_bounds {
                    if !self.type_satisfies_bound(concrete, b) {
                        return Err(TypeError {
                            message: format!(
                                "Restricción de trait no satisfecha en '{}': el tipo concreto '{}' para '{}' no implementa '{}'",
                                func_name,
                                crate::mcp::introspect::format_type_expr(concrete),
                                gp,
                                b
                            ),
                            span: span.clone(),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    fn check_fn(&self, f: &FnDecl, fn_span: &Span) -> Result<(), TypeError> {
        Self::validate_param_qualifiers(&f.params, fn_span)?;
        let mut local_env = self.build_base_env(&f.params);

        let prev_bounds = self.active_generic_bounds.borrow().clone();
        {
            let mut active = self.active_generic_bounds.borrow_mut();
            active.clear();
            for (gp, bs) in &f.generic_bounds {
                active.insert(gp.clone(), bs.clone());
            }
        }

        let expected_ret = f
            .return_type
            .clone()
            .unwrap_or_else(|| Self::simple_type("Unit"));
        if Self::contains_borrow_type(&expected_ret) {
            *self.active_generic_bounds.borrow_mut() = prev_bounds;
            return Err(TypeError {
                message: format!(
                    "Error de ownership: la función '{}' no puede devolver un tipo prestado ('borrow').",
                    f.name
                ),
                span: fn_span.clone(),
            });
        }

        let res = self
            .check_contract_clauses(&f.contracts, &local_env, &expected_ret, fn_span)
            .and_then(|()| self.check_block(&f.body, &mut local_env, &expected_ret, 0))
            .and_then(|body_ty| {
                let resolved_expected = self.resolve_base_type(&expected_ret);
                let expects_unit =
                    matches!(resolved_expected, TypeExpr::Simple { ref name, .. } if name == "Unit");
                if !expects_unit && !Self::block_definitely_returns(&f.body) {
                    let resolved_body = self.resolve_base_type(&body_ty);
                    let body_is_unit = matches!(
                        resolved_body,
                        TypeExpr::Simple { ref name, .. } if name == "Unit"
                    );
                    if body_is_unit {
                        return Err(TypeError {
                            message: format!(
                                "Not all control-flow paths in function '{}' return a value of type '{}' (implicit fallthrough returns 'Unit').",
                                f.name,
                                crate::i18n::type_to_string(&expected_ret)
                            ),
                            span: fn_span.clone(),
                        });
                    }
                    self.expect_type(&expected_ret, &body_ty, fn_span)?;
                }
                Ok(())
            });
        *self.active_generic_bounds.borrow_mut() = prev_bounds;
        res
    }

    fn check_task(&self, t: &TaskDecl) -> Result<(), TypeError> {
        let mut local_env = self.build_base_env(&t.params);
        let unit_ty = Self::simple_type("Unit");
        self.check_block(&t.body, &mut local_env, &unit_ty, 0)?;
        Ok(())
    }

    pub(super) fn check_contract_clauses(
        &self,
        contracts: &[ContractClause],
        param_env: &HashMap<String, VarBinding>,
        expected_ret: &TypeExpr,
        fn_span: &Span,
    ) -> Result<(), TypeError> {
        let bool_type = Self::simple_type("Bool");

        for contract in contracts {
            match contract {
                ContractClause::Requires(expr) => {
                    let mut req_env = param_env.clone();
                    let cond_ty = self.infer_expr(expr, &mut req_env, expected_ret, 0, fn_span)?;
                    self.expect_type(&bool_type, &cond_ty, fn_span)?;
                }
                ContractClause::Ensures(expr) => {
                    let mut ensures_env = param_env.clone();
                    ensures_env.insert(
                        "result".into(),
                        VarBinding {
                            id: self.fresh_binding_id(),
                            ty: expected_ret.clone(),
                            mutable: false,
                            moved: false,
                        },
                    );
                    let cond_ty =
                        self.infer_expr(expr, &mut ensures_env, expected_ret, 0, fn_span)?;
                    self.expect_type(&bool_type, &cond_ty, fn_span)?;
                }
            }
        }

        Ok(())
    }

    pub(super) fn expect_type(
        &self,
        expected: &TypeExpr,
        actual: &TypeExpr,
        span: &Span,
    ) -> Result<(), TypeError> {
        let resolved_exp = self.resolve_base_type(expected);
        let resolved_act = self.resolve_base_type(actual);

        if let (TypeExpr::Channel(exp_inner), TypeExpr::Channel(act_inner)) =
            (&resolved_exp, &resolved_act)
        {
            return self.expect_type(exp_inner, act_inner, span);
        }

        if let (
            TypeExpr::Fn {
                params: exp_params,
                ret: exp_ret,
            },
            TypeExpr::Fn {
                params: act_params,
                ret: act_ret,
            },
        ) = (&resolved_exp, &resolved_act)
        {
            if exp_params.len() != act_params.len() {
                return Err(TypeError {
                    message: format!(
                        "Incompatibilidad de tipos de función: se esperaban {} parámetros ({}), pero se recibieron {} ({})",
                        exp_params.len(),
                        crate::i18n::type_to_string(expected),
                        act_params.len(),
                        crate::i18n::type_to_string(actual),
                    ),
                    span: span.clone(),
                });
            }
            for (ep, ap) in exp_params.iter().zip(act_params.iter()) {
                self.expect_type(ep, ap, span)?;
            }
            return self.expect_type(exp_ret, act_ret, span);
        }

        if let (
            TypeExpr::Simple {
                qualifier: exp_qual,
                name: exp_name,
                generics: exp_gen,
            },
            TypeExpr::Simple {
                qualifier: act_qual,
                name: act_name,
                generics: act_gen,
            },
        ) = (&resolved_exp, &resolved_act)
        {
            let expected_loan = matches!(
                exp_qual,
                Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow)
            );
            let actual_loan = matches!(
                act_qual,
                Some(LinearQualifier::Borrow | LinearQualifier::MutableBorrow)
            );
            if matches!(exp_qual, Some(LinearQualifier::Unique)) && actual_loan {
                return Err(TypeError {
                    message: "Error de linealidad: no se puede usar una referencia prestada ('borrow') donde se exige propiedad exclusiva ('unique').".into(),
                    span: span.clone(),
                });
            }
            if actual_loan && !expected_loan {
                return Err(TypeError {
                    message: "Error de ownership: no se puede promover una referencia prestada ('borrow') a un valor propio.".into(),
                    span: span.clone(),
                });
            }

            if matches!(exp_qual, Some(LinearQualifier::MutableBorrow))
                && matches!(act_qual, Some(LinearQualifier::Borrow))
            {
                return Err(TypeError {
                    message: "Error de ownership: no se puede convertir un préstamo compartido ('borrow') en un préstamo mutable exclusivo ('borrow mut').".into(),
                    span: span.clone(),
                });
            }
            if act_name == "Unknown" || exp_name == "Unknown" {
                return Ok(());
            }
            if exp_name == "Map" && act_name == "Map" && (exp_gen.is_empty() || act_gen.is_empty())
            {
                return Ok(());
            }
            if exp_name == act_name && exp_gen.len() == act_gen.len() {
                for (eg, ag) in exp_gen.iter().zip(act_gen.iter()) {
                    self.expect_type(eg, ag, span)?;
                }
                return Ok(());
            }
        }

        if resolved_exp != resolved_act {
            return Err(TypeError {
                message: format!(
                    "Incompatibilidad de tipos. Esperado: {}, Encontrado: {}",
                    crate::i18n::type_to_string(expected),
                    crate::i18n::type_to_string(actual)
                ),
                span: span.clone(),
            });
        }
        Ok(())
    }

    pub(super) fn substitute_type(ty: &TypeExpr, subst: &HashMap<String, TypeExpr>) -> TypeExpr {
        if subst.is_empty() {
            return ty.clone();
        }
        match ty {
            TypeExpr::Simple {
                qualifier,
                name,
                generics,
            } => {
                if generics.is_empty()
                    && let Some(bound) = subst.get(name)
                {
                    let mut out = bound.clone();
                    if let (Some(q), TypeExpr::Simple { qualifier: oq, .. }) = (qualifier, &mut out)
                    {
                        match q {
                            LinearQualifier::Borrow => *oq = Some(LinearQualifier::Borrow),
                            LinearQualifier::MutableBorrow => {
                                *oq = Some(LinearQualifier::MutableBorrow);
                            }
                            LinearQualifier::Unique if oq.is_none() => {
                                *oq = Some(LinearQualifier::Unique);
                            }
                            LinearQualifier::Unique => {}
                        }
                    }
                    return out;
                }
                TypeExpr::Simple {
                    qualifier: qualifier.clone(),
                    name: name.clone(),
                    generics: generics
                        .iter()
                        .map(|g| Self::substitute_type(g, subst))
                        .collect(),
                }
            }
            TypeExpr::Channel(inner) => {
                TypeExpr::Channel(Box::new(Self::substitute_type(inner, subst)))
            }
            TypeExpr::Fn { params, ret } => TypeExpr::Fn {
                params: params
                    .iter()
                    .map(|p| Self::substitute_type(p, subst))
                    .collect(),
                ret: Box::new(Self::substitute_type(ret, subst)),
            },
            other => other.clone(),
        }
    }

    pub(super) fn unify_generic_type(
        pattern: &TypeExpr,
        actual: &TypeExpr,
        type_params: &[String],
        subst: &mut HashMap<String, TypeExpr>,
    ) {
        if type_params.is_empty() {
            return;
        }
        match (pattern, actual) {
            (
                TypeExpr::Simple {
                    name: p_name,
                    generics: p_gen,
                    ..
                },
                act,
            ) if p_gen.is_empty() && type_params.iter().any(|tp| tp == p_name) => {
                if !matches!(act, TypeExpr::Simple { name, .. } if name == "Unknown") {
                    subst.entry(p_name.clone()).or_insert_with(|| act.clone());
                }
            }
            (
                TypeExpr::Simple {
                    name: p_name,
                    generics: p_gen,
                    ..
                },
                TypeExpr::Simple {
                    name: a_name,
                    generics: a_gen,
                    ..
                },
            ) if p_name == a_name && p_gen.len() == a_gen.len() => {
                for (pg, ag) in p_gen.iter().zip(a_gen.iter()) {
                    Self::unify_generic_type(pg, ag, type_params, subst);
                }
            }
            (TypeExpr::Channel(pi), TypeExpr::Channel(ai)) => {
                Self::unify_generic_type(pi, ai, type_params, subst);
            }
            (
                TypeExpr::Fn {
                    params: pp,
                    ret: pr,
                },
                TypeExpr::Fn {
                    params: ap,
                    ret: ar,
                },
            ) if pp.len() == ap.len() => {
                for (p, a) in pp.iter().zip(ap.iter()) {
                    Self::unify_generic_type(p, a, type_params, subst);
                }
                Self::unify_generic_type(pr, ar, type_params, subst);
            }
            _ => {}
        }
    }
}

impl Default for TypeChecker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod binding_identity_tests {
    use super::*;

    #[test]
    fn call_sites_reject_move_aliasing_but_allow_multiple_shared_borrows() {
        let conflicting = r#"
fn use_both(borrow view: Matrix, unique owned: Matrix) {}
fn bad(unique matrix: Matrix) {
    use_both(matrix, matrix)
}
"#;
        let conflicting_ast = crate::frontend::parser::Parser::new(
            crate::frontend::lexer::tokenize(conflicting).unwrap(),
        )
        .parse_program()
        .unwrap();
        let error = TypeChecker::new()
            .check_program(&conflicting_ast)
            .expect_err("a move must not overlap a shared borrow of the same resource");
        assert!(error.message.contains("ownership"));

        let shared = r#"
fn read_both(borrow first: Matrix, borrow second: Matrix) {}
fn good(borrow matrix: Matrix) {
    read_both(matrix, matrix)
}
"#;
        let shared_ast =
            crate::frontend::parser::Parser::new(crate::frontend::lexer::tokenize(shared).unwrap())
                .parse_program()
                .unwrap();
        TypeChecker::new()
            .check_program(&shared_ast)
            .expect("multiple shared borrows of one resource are valid");
    }

    #[test]
    fn moving_a_value_index_does_not_consume_the_value_container() {
        let checker = TypeChecker::new();
        let id = checker.fresh_binding_id();
        let mut env = HashMap::new();
        env.insert(
            "inputs".to_string(),
            VarBinding {
                id,
                ty: TypeExpr::Simple {
                    qualifier: None,
                    name: "List".into(),
                    generics: vec![TypeChecker::simple_type("Int")],
                },
                mutable: false,
                moved: false,
            },
        );
        let index = Expr::Index {
            base: Box::new(Expr::Variable("inputs".into())),
            index: Box::new(Expr::Literal(Literal::Int(0))),
        };
        let unique_int = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Unique),
            name: "Int".into(),
            generics: vec![],
        };

        checker
            .consume_expr_if_unique_typed(&index, &unique_int, &mut env, &(0..0))
            .unwrap();
        assert!(!env["inputs"].moved);
    }

    #[test]
    fn field_projection_aliasing_is_conservative_by_root() {
        let source = r#"
struct Holder {
    left: Matrix,
    right: Matrix,
}
fn borrow_move(borrow view: Matrix, unique owned: Matrix) {}
fn bad(unique holder: Holder) {
    borrow_move(holder.left, holder.right)
}
"#;
        let ast =
            crate::frontend::parser::Parser::new(crate::frontend::lexer::tokenize(source).unwrap())
                .parse_program()
                .unwrap();
        let error = TypeChecker::new()
            .check_program(&ast)
            .expect_err("distinct fields of one resource root overlap in v1");
        assert!(error.message.contains("ownership"));
    }

    #[test]
    fn projected_value_borrow_overlaps_resource_move_at_the_same_root() {
        let source = r#"
struct Mixed {
    scalar: Int,
    resource: Matrix,
}
fn borrow_and_move(borrow scalar: Int, unique resource: Matrix) {}
fn bad(unique mixed: Mixed) {
    borrow_and_move(mixed.scalar, mixed.resource)
}
"#;
        let ast =
            crate::frontend::parser::Parser::new(crate::frontend::lexer::tokenize(source).unwrap())
                .parse_program()
                .unwrap();
        let error = TypeChecker::new()
            .check_program(&ast)
            .expect_err("projections of one identity-bearing root overlap in v1");
        assert!(error.message.contains("ownership"));
    }

    #[test]
    fn user_function_returning_its_parameter_preserves_place_provenance() {
        let source = r#"
fn passthrough(unique value: Matrix) -> unique Matrix {
    return value
}
fn consume_pair(unique owned: Matrix, borrow view: Matrix) {}
fn good(unique first: Matrix, borrow second: Matrix) {
    consume_pair(passthrough(first), second)
}
"#;
        let ast =
            crate::frontend::parser::Parser::new(crate::frontend::lexer::tokenize(source).unwrap())
                .parse_program()
                .unwrap();
        TypeChecker::new()
            .check_program(&ast)
            .expect("distinct resources remain non-aliasing through a pass-through function");
    }

    #[test]
    fn generic_borrow_does_not_consume_unique_argument_and_aliases_are_rejected() {
        let source = r#"
fn inspect[T](borrow value: T) {}
fn bad[T](borrow view: T, unique owned: T) {}
fn good(unique matrix: Matrix) {
    inspect(matrix)
    let rows = matrix.length
}
fn conflict(unique matrix: Matrix) {
    bad(matrix, matrix)
}
"#;
        let ast =
            crate::frontend::parser::Parser::new(crate::frontend::lexer::tokenize(source).unwrap())
                .parse_program()
                .unwrap();
        let error = TypeChecker::new()
            .check_program(&ast)
            .expect_err("generic borrow and move of the same identity must conflict");
        assert!(error.message.contains("ownership"));
    }

    #[test]
    fn branch_and_loop_move_merging_ignore_shadowed_bindings() {
        let checker = TypeChecker::new();
        let original_id = checker.fresh_binding_id();
        let mut before = HashMap::new();
        before.insert(
            "resource".to_string(),
            VarBinding {
                id: original_id,
                ty: TypeChecker::simple_type("Matrix"),
                mutable: false,
                moved: false,
            },
        );

        let mut shadowed = before.clone();
        shadowed.insert(
            "resource".to_string(),
            VarBinding {
                id: checker.fresh_binding_id(),
                ty: TypeChecker::simple_type("Matrix"),
                mutable: false,
                moved: true,
            },
        );

        let mut parent = before.clone();
        TypeChecker::merge_branch_moves(&mut parent, &[(&shadowed, false)]);
        assert!(!parent["resource"].moved);
        assert!(TypeChecker::check_loop_moves(&before, &shadowed, &(0..0)).is_ok());

        let mut moved_same_binding = before.clone();
        moved_same_binding.get_mut("resource").unwrap().moved = true;
        let mut parent = before.clone();
        TypeChecker::merge_branch_moves(&mut parent, &[(&moved_same_binding, false)]);
        assert!(parent["resource"].moved);
        assert!(TypeChecker::check_loop_moves(&before, &moved_same_binding, &(0..0)).is_err());
    }

    #[test]
    fn shadowing_gets_a_new_identity_while_environment_clones_preserve_it() {
        let checker = TypeChecker::new();
        let original_id = checker.fresh_binding_id();
        let mut env = HashMap::new();
        env.insert(
            "resource".to_string(),
            VarBinding {
                id: original_id,
                ty: TypeChecker::simple_type("Matrix"),
                mutable: false,
                moved: false,
            },
        );

        let branch_env = env.clone();
        assert_eq!(branch_env["resource"].id, original_id);

        let shadow_id = checker.fresh_binding_id();
        env.insert(
            "resource".to_string(),
            VarBinding {
                id: shadow_id,
                ty: TypeChecker::simple_type("Matrix"),
                mutable: false,
                moved: false,
            },
        );
        assert_ne!(env["resource"].id, branch_env["resource"].id);
    }

    #[test]
    fn identity_class_is_not_derived_from_opacity() {
        let checker = TypeChecker::new();
        assert_eq!(
            checker.identity_class(&TypeChecker::simple_type("Money")),
            IdentityClass::Value
        );
        assert_eq!(
            checker.identity_class(&TypeChecker::simple_type("JsonDoc")),
            IdentityClass::Value
        );
        assert_eq!(
            checker.identity_class(&TypeChecker::simple_type("Matrix")),
            IdentityClass::IdentityBearing
        );
        assert_eq!(
            checker.identity_class(&TypeChecker::simple_type("ExternalHandle")),
            IdentityClass::Unknown
        );
        assert_eq!(
            checker.identity_class(&TypeChecker::simple_type("QueueLease")),
            IdentityClass::IdentityBearing
        );
        assert_eq!(
            checker.identity_class(&TypeChecker::simple_type("Map")),
            IdentityClass::Unknown
        );
        assert_eq!(
            checker.identity_class(&TypeExpr::Simple {
                qualifier: None,
                name: "List".into(),
                generics: vec![TypeChecker::simple_type("QueueMsg")],
            }),
            IdentityClass::IdentityBearing
        );

        let mut shadowing_checker = TypeChecker::new();
        shadowing_checker.structs.insert(
            "Money".into(),
            vec![FieldDecl {
                name: "resource".into(),
                type_expr: TypeChecker::simple_type("Matrix"),
                constraint: None,
            }],
        );
        assert_eq!(
            shadowing_checker.identity_class(&TypeChecker::simple_type("Money")),
            IdentityClass::IdentityBearing
        );
        shadowing_checker.structs.insert(
            "LinearBox".into(),
            vec![FieldDecl {
                name: "value".into(),
                type_expr: TypeExpr::Simple {
                    qualifier: Some(LinearQualifier::Unique),
                    name: "Int".into(),
                    generics: vec![],
                },
                constraint: None,
            }],
        );
        assert_eq!(
            shadowing_checker.identity_class(&TypeChecker::simple_type("LinearBox")),
            IdentityClass::IdentityBearing
        );
    }

    #[test]
    fn generic_substitution_preserves_borrow_and_unique_parameter_intent() {
        let unique_matrix = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Unique),
            name: "Matrix".into(),
            generics: vec![],
        };
        let borrowed_matrix = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Borrow),
            name: "Matrix".into(),
            generics: vec![],
        };
        let substitutions = HashMap::from([("T".to_string(), unique_matrix)]);
        let borrow_t = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Borrow),
            name: "T".into(),
            generics: vec![],
        };
        let unique_t = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Unique),
            name: "T".into(),
            generics: vec![],
        };

        assert_eq!(
            TypeChecker::substitute_type(&borrow_t, &substitutions),
            borrowed_matrix
        );

        let borrowed_substitutions = HashMap::from([("T".to_string(), borrowed_matrix.clone())]);
        assert_eq!(
            TypeChecker::substitute_type(&unique_t, &borrowed_substitutions),
            borrowed_matrix
        );
    }

    #[test]
    fn identity_class_propagates_through_user_adts_and_generic_payloads() {
        let mut checker = TypeChecker::new();
        checker
            .struct_generics
            .insert("Envelope".into(), vec!["T".into()]);
        checker.structs.insert(
            "Envelope".into(),
            vec![FieldDecl {
                name: "payload".into(),
                type_expr: TypeExpr::Simple {
                    qualifier: None,
                    name: "T".into(),
                    generics: vec![],
                },
                constraint: None,
            }],
        );
        let envelope = TypeExpr::Simple {
            qualifier: None,
            name: "Envelope".into(),
            generics: vec![TypeChecker::simple_type("QueueMsg")],
        };
        assert_eq!(
            checker.identity_class(&envelope),
            IdentityClass::IdentityBearing
        );
    }

    #[test]
    fn field_and_index_places_keep_their_root_binding_identity() {
        let checker = TypeChecker::new();
        let id = checker.fresh_binding_id();
        let mut env = HashMap::new();
        env.insert(
            "matrix".to_string(),
            VarBinding {
                id,
                ty: TypeChecker::simple_type("Matrix"),
                mutable: false,
                moved: false,
            },
        );

        let variable = Expr::Variable("matrix".into());
        let field = Expr::FieldAccess {
            base: Box::new(variable.clone()),
            field: "rows".into(),
        };
        let index = Expr::Index {
            base: Box::new(variable),
            index: Box::new(Expr::Literal(Literal::Int(0))),
        };
        let field_path = checker.place_path(&field, &env).unwrap();
        let index_path = checker.place_path(&index, &env).unwrap();

        assert_eq!(field_path.root, id);
        assert_eq!(index_path.root, id);
        assert!(field_path.overlaps(&index_path));
    }

    #[test]
    fn projected_unique_move_consumes_identity_root_and_rejects_borrowed_root() {
        let mut checker = TypeChecker::new();
        let unique_matrix = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Unique),
            name: "Matrix".into(),
            generics: vec![],
        };
        checker.structs.insert(
            "Holder".into(),
            vec![FieldDecl {
                name: "resource".into(),
                type_expr: unique_matrix.clone(),
                constraint: None,
            }],
        );
        let holder_id = checker.fresh_binding_id();
        let mut env = HashMap::new();
        env.insert(
            "holder".to_string(),
            VarBinding {
                id: holder_id,
                ty: TypeChecker::simple_type("Holder"),
                mutable: false,
                moved: false,
            },
        );
        let field = Expr::FieldAccess {
            base: Box::new(Expr::Variable("holder".into())),
            field: "resource".into(),
        };
        checker
            .consume_expr_if_unique_typed(&field, &unique_matrix, &mut env, &(0..0))
            .unwrap();
        assert!(env["holder"].moved);

        let borrowed_id = checker.fresh_binding_id();
        env.insert(
            "borrowed".to_string(),
            VarBinding {
                id: borrowed_id,
                ty: TypeExpr::Simple {
                    qualifier: Some(LinearQualifier::Borrow),
                    name: "Holder".into(),
                    generics: vec![],
                },
                mutable: false,
                moved: false,
            },
        );
        let borrowed_field = Expr::FieldAccess {
            base: Box::new(Expr::Variable("borrowed".into())),
            field: "resource".into(),
        };
        assert!(
            checker
                .consume_expr_if_unique_typed(&borrowed_field, &unique_matrix, &mut env, &(0..0),)
                .is_err()
        );
    }

    #[test]
    fn complete_call_analysis_allows_shared_borrows_but_rejects_move_aliases() {
        let checker = TypeChecker::new();
        let mut env = HashMap::new();
        let resource_id = checker.fresh_binding_id();
        env.insert(
            "resource".to_string(),
            VarBinding {
                id: resource_id,
                ty: TypeChecker::simple_type("PgCap"),
                mutable: false,
                moved: false,
            },
        );
        let resource = Expr::Variable("resource".into());
        let shared = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Borrow),
            name: "PgCap".into(),
            generics: vec![],
        };
        let unique_cap = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Unique),
            name: "PgCap".into(),
            generics: vec![],
        };
        let unique_tx = TypeExpr::Simple {
            qualifier: Some(LinearQualifier::Unique),
            name: "PgTx".into(),
            generics: vec![],
        };
        let span = 0..0;

        assert!(
            checker
                .validate_call_aliasing(
                    &[&resource, &resource],
                    &[shared.clone(), shared.clone()],
                    &env,
                    &span,
                )
                .is_ok()
        );
        let mut consumed_env = env.clone();
        consumed_env.get_mut("resource").unwrap().moved = true;
        assert!(
            checker
                .validate_call_aliasing(
                    &[&resource, &resource],
                    &[shared.clone(), shared.clone()],
                    &consumed_env,
                    &span,
                )
                .is_err()
        );
        assert!(
            checker
                .validate_call_aliasing(
                    &[&resource, &resource],
                    &[unique_cap.clone(), shared.clone()],
                    &env,
                    &span,
                )
                .is_err()
        );
        assert!(
            checker
                .validate_call_aliasing(
                    &[&resource, &resource],
                    &[unique_cap.clone(), unique_cap.clone()],
                    &env,
                    &span,
                )
                .is_err()
        );

        let unknown_result = Expr::Call {
            callee: Box::new(Expr::Variable("external_factory".into())),
            type_args: vec![],
            args: vec![],
        };
        assert!(
            checker
                .validate_call_aliasing(
                    &[&unknown_result, &resource],
                    &[unique_tx.clone(), shared.clone()],
                    &env,
                    &span,
                )
                .is_err()
        );

        let fresh_result = Expr::Call {
            callee: Box::new(Expr::Variable("pg_begin".into())),
            type_args: vec![],
            args: vec![resource.clone()],
        };
        assert!(
            checker
                .validate_call_aliasing(
                    &[&fresh_result, &resource],
                    &[unique_tx, shared],
                    &env,
                    &span,
                )
                .is_ok()
        );
    }

    #[test]
    fn place_paths_conservatively_overlap_by_root_identity() {
        let checker = TypeChecker::new();
        let root = checker.fresh_binding_id();
        let other_root = checker.fresh_binding_id();
        let left_field = PlacePath {
            root,
            projections: vec![PlaceProjection::Field("left".into())],
        };
        let right_field = PlacePath {
            root,
            projections: vec![PlaceProjection::Field("right".into())],
        };
        let indexed = PlacePath {
            root,
            projections: vec![PlaceProjection::Index],
        };
        let unrelated = PlacePath {
            root: other_root,
            projections: Vec::new(),
        };

        assert!(left_field.overlaps(&right_field));
        assert!(left_field.overlaps(&indexed));
        assert!(!left_field.overlaps(&unrelated));
    }
}
