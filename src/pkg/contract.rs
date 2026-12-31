//! Contratos inter-agente verificables criptográficamente (`nokyma.contract.json`)
//! y detector de rupturas en CI (`nokymac contract diff`).
//!
//! Combina en un artefacto determinista:
//! 1. Firmas públicas, tipos (`struct`/`type`/sumas), interfaces y capacidades (`inspect_program`).
//! 2. JSON Schema 2020-12 por función/tipo y especificación OpenAPI 3.1.0 embebida.
//! 3. Hash canónico del AST (`canonical_ast_sha256`).
//! 4. Firma criptográfica opcional **Ed25519 (RFC 8032)** verificable fail-closed.

use super::ast_hash::canonical_ast_sha256;
use crate::docgen::openapi::{
    collect_structs_from_program, collect_types_from_program, extract_endpoints_from_program,
    render_openapi_json_with_meta_and_types,
};
use crate::frontend::ast::{
    BinaryOp, Expr, FieldDecl, FnDecl, LinearQualifier, Literal, Program, TopLevelDecl, TypeExpr,
    UnaryOp,
};
use crate::frontend::loader::load_program_raw_no_policy;
use crate::mcp::introspect::{format_type_expr, inspect_program};
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{JsonVal, parse_json_str};
use nokyma_sec::{
    bytes_to_hex, ed25519_public_from_seed, ed25519_sign_bytes, ed25519_verify_bytes, hex_to_bytes,
    sha256_bytes,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const CONTRACT_FILENAME: &str = "nokyma.contract.json";
pub const CONTRACT_SCHEMA_VERSION: &str = "nokyma-contract/1.0";

const CAPABILITY_TYPES: &[&str] = &[
    "FsCap",
    "NetCap",
    "EnvCap",
    "ConfigCap",
    "ClockCap",
    "RandCap",
    "StdioCap",
    "SignCap",
    "QueueCap",
    "QueueMsg",
    "SftpCap",
    "EmailCap",
    "KvStore",
    "KvTx",
    "HttpListener",
    "HttpReply",
    "PgCap",
    "PgTx",
    "MongoCap",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractParam {
    pub name: String,
    pub type_name: String,
    pub is_capability: bool,
    pub json_schema: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractFunction {
    pub name: String,
    pub is_task: bool,
    pub params: Vec<ContractParam>,
    pub return_type: String,
    pub capabilities: Vec<String>,
    pub requires: Vec<String>,
    pub ensures: Vec<String>,
    pub docs: Vec<String>,
    pub input_schema_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractType {
    pub name: String,
    pub kind: String,
    pub fields: BTreeMap<String, String>,
    pub variants: BTreeMap<String, Vec<String>>,
    pub alias_of: Option<String>,
    pub refinement: Option<String>,
    pub json_schema: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractSignature {
    pub scheme: String,
    pub pubkey: String,
    pub payload_sha256: String,
    pub sig_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractDocument {
    pub schema_version: String,
    pub module: String,
    pub ast_sha256: String,
    pub pure_computation: bool,
    pub capabilities_required: Vec<String>,
    pub capabilities_minted: Vec<String>,
    pub functions: BTreeMap<String, ContractFunction>,
    pub types: BTreeMap<String, ContractType>,
    pub interfaces: BTreeMap<String, BTreeMap<String, ContractFunction>>,
    pub openapi_3_1_json: String,
    pub signature: Option<ContractSignature>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractChange {
    pub kind: String,
    pub symbol: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractDiffReport {
    pub breaking: Vec<ContractChange>,
    pub non_breaking: Vec<ContractChange>,
    pub ast_changed: bool,
}

impl ContractDiffReport {
    pub fn is_compatible(&self) -> bool {
        self.breaking.is_empty()
    }

    pub fn to_json_string(&self) -> String {
        let mut root = BTreeMap::new();
        root.insert("compatible".into(), JsonVal::Bool(self.is_compatible()));
        root.insert("ast_changed".into(), JsonVal::Bool(self.ast_changed));
        root.insert(
            "breaking".into(),
            JsonVal::Arr(self.breaking.iter().map(change_to_json).collect()),
        );
        root.insert(
            "non_breaking".into(),
            JsonVal::Arr(self.non_breaking.iter().map(change_to_json).collect()),
        );
        JsonVal::Obj(root).to_canonical_string()
    }
}

fn change_to_json(c: &ContractChange) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert("detail".into(), JsonVal::Str(c.detail.clone()));
    m.insert("kind".into(), JsonVal::Str(c.kind.clone()));
    m.insert("symbol".into(), JsonVal::Str(c.symbol.clone()));
    JsonVal::Obj(m)
}

/// Pretty-prints a refinement `where` expression in clean Nokyma syntax (never Rust `Debug`).
fn format_refinement_expr(expr: &Expr) -> String {
    match expr {
        Expr::Literal(Literal::Int(n)) => n.to_string(),
        Expr::Literal(Literal::Float(f)) => f.to_string(),
        Expr::Literal(Literal::Bool(b)) => b.to_string(),
        Expr::Literal(Literal::String(s)) => format!("\"{}\"", s.replace('"', "\\\"")),
        Expr::Variable(v) => v.clone(),
        Expr::FieldAccess { base, field } => {
            format!("{}.{}", format_refinement_expr(base), field)
        }
        Expr::Unary { op, operand } => match op {
            UnaryOp::Not => format!("not {}", format_refinement_expr(operand)),
            UnaryOp::Neg => format!("-{}", format_refinement_expr(operand)),
        },
        Expr::Binary { op, left, right } => {
            let op_str = match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Mod => "%",
                BinaryOp::Eq => "==",
                BinaryOp::Neq => "!=",
                BinaryOp::Lt => "<",
                BinaryOp::Lte => "<=",
                BinaryOp::Gt => ">",
                BinaryOp::Gte => ">=",
                BinaryOp::And => "and",
                BinaryOp::Or => "or",
            };
            format!(
                "{} {} {}",
                format_refinement_expr(left),
                op_str,
                format_refinement_expr(right)
            )
        }
        Expr::Call { callee, args, .. } => {
            let arg_s: Vec<String> = args.iter().map(format_refinement_expr).collect();
            format!("{}({})", format_refinement_expr(callee), arg_s.join(", "))
        }
        _ => "<expr>".into(),
    }
}

fn expr_to_num(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Literal(Literal::Int(n)) => Some(*n as f64),
        Expr::Literal(Literal::Float(f)) => Some(*f),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => expr_to_num(operand).map(|n| -n),
        _ => None,
    }
}

/// Maps Nokyma `where` refinement predicates onto standard JSON Schema 2020-12 keywords
/// (`minimum`, `exclusiveMinimum`, `maximum`, `exclusiveMaximum`, `minLength`, `maxLength`).
pub fn apply_refinement_to_schema(expr: &Expr, obj: &mut BTreeMap<String, JsonVal>) {
    apply_refinement_to_schema_for_var(expr, None, obj);
}

pub fn apply_refinement_to_schema_for_var(
    expr: &Expr,
    var_name: Option<&str>,
    obj: &mut BTreeMap<String, JsonVal>,
) {
    if let Expr::Binary { op, left, right } = expr {
        if *op == BinaryOp::And {
            apply_refinement_to_schema_for_var(left, var_name, obj);
            apply_refinement_to_schema_for_var(right, var_name, obj);
            return;
        }
        let matches_var = |v: &str| {
            v == "value" || v == "it" || v == "self" || var_name.is_some_and(|vn| vn == v)
        };
        let is_value_var = matches!(left.as_ref(), Expr::Variable(v) if matches_var(v));
        let is_value_len = matches!(
            left.as_ref(),
            Expr::FieldAccess { base, field }
            if field == "length" && matches!(base.as_ref(), Expr::Variable(v) if matches_var(v))
        );
        if is_value_var && let Some(n) = expr_to_num(right) {
            match op {
                BinaryOp::Gte => {
                    obj.insert("minimum".into(), JsonVal::Num(n));
                }
                BinaryOp::Gt => {
                    obj.insert("exclusiveMinimum".into(), JsonVal::Num(n));
                }
                BinaryOp::Lte => {
                    obj.insert("maximum".into(), JsonVal::Num(n));
                }
                BinaryOp::Lt => {
                    obj.insert("exclusiveMaximum".into(), JsonVal::Num(n));
                }
                _ => {}
            }
        } else if is_value_len && let Some(n) = expr_to_num(right) {
            match op {
                BinaryOp::Gte => {
                    obj.insert("minLength".into(), JsonVal::Num(n));
                }
                BinaryOp::Gt => {
                    obj.insert("minLength".into(), JsonVal::Num(n + 1.0));
                }
                BinaryOp::Lte => {
                    obj.insert("maxLength".into(), JsonVal::Num(n));
                }
                BinaryOp::Lt => {
                    obj.insert("maxLength".into(), JsonVal::Num((n - 1.0).max(0.0)));
                }
                _ => {}
            }
        }
    }
}

/// Convierte una expresión de tipo Nokyma en un objeto JSON Schema 2020-12 canónico.
pub fn type_expr_to_json_schema(
    ty: &TypeExpr,
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
) -> JsonVal {
    type_expr_to_json_schema_with_aliases(ty, known_structs, &BTreeMap::new())
}

pub fn type_expr_to_json_schema_with_aliases(
    ty: &TypeExpr,
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_aliases: &BTreeMap<String, JsonVal>,
) -> JsonVal {
    let mut obj = BTreeMap::new();
    match ty {
        TypeExpr::Simple { name, generics, .. } => match name.as_str() {
            "Int" => {
                obj.insert("type".into(), JsonVal::Str("integer".into()));
            }
            "Float" => {
                obj.insert("type".into(), JsonVal::Str("number".into()));
            }
            "Bool" => {
                obj.insert("type".into(), JsonVal::Str("boolean".into()));
            }
            "String" | "Char" => {
                obj.insert("type".into(), JsonVal::Str("string".into()));
            }
            "Unit" => {
                obj.insert("type".into(), JsonVal::Str("null".into()));
            }
            "List" => {
                obj.insert("type".into(), JsonVal::Str("array".into()));
                if let Some(inner) = generics.first() {
                    obj.insert(
                        "items".into(),
                        type_expr_to_json_schema_with_aliases(inner, known_structs, known_aliases),
                    );
                }
            }
            "Map" => {
                obj.insert("type".into(), JsonVal::Str("object".into()));
                if let Some(val_ty) = generics.get(1) {
                    obj.insert(
                        "additionalProperties".into(),
                        type_expr_to_json_schema_with_aliases(val_ty, known_structs, known_aliases),
                    );
                }
            }
            "Option" => {
                if let Some(inner) = generics.first() {
                    let mut null_schema = BTreeMap::new();
                    null_schema.insert("type".into(), JsonVal::Str("null".into()));
                    obj.insert(
                        "anyOf".into(),
                        JsonVal::Arr(vec![
                            type_expr_to_json_schema_with_aliases(
                                inner,
                                known_structs,
                                known_aliases,
                            ),
                            JsonVal::Obj(null_schema),
                        ]),
                    );
                } else {
                    obj.insert("type".into(), JsonVal::Str("null".into()));
                }
            }
            other if known_aliases.contains_key(other) => {
                return known_aliases[other].clone();
            }
            other if known_structs.contains_key(other) => {
                obj.insert("$ref".into(), JsonVal::Str(format!("#/$defs/{}", other)));
            }
            other => {
                obj.insert("type".into(), JsonVal::Str("object".into()));
                obj.insert("x-nokyma-type".into(), JsonVal::Str(other.to_string()));
            }
        },
        TypeExpr::Sum(variants) => {
            let names: Vec<JsonVal> = variants
                .iter()
                .map(|v| JsonVal::Str(v.name.clone()))
                .collect();
            obj.insert("enum".into(), JsonVal::Arr(names));
        }
        TypeExpr::Product(fields) => {
            obj.insert("type".into(), JsonVal::Str("object".into()));
            let mut props = BTreeMap::new();
            let mut req = Vec::new();
            for f in fields {
                props.insert(
                    f.name.clone(),
                    type_expr_to_json_schema_with_aliases(
                        &f.type_expr,
                        known_structs,
                        known_aliases,
                    ),
                );
                req.push(JsonVal::Str(f.name.clone()));
            }
            obj.insert("properties".into(), JsonVal::Obj(props));
            obj.insert("required".into(), JsonVal::Arr(req));
            obj.insert("additionalProperties".into(), JsonVal::Bool(false));
        }
        TypeExpr::Channel(_) | TypeExpr::Fn { .. } => {
            obj.insert("type".into(), JsonVal::Str("object".into()));
            obj.insert("x-nokyma-type".into(), JsonVal::Str(format_type_expr(ty)));
        }
    }
    JsonVal::Obj(obj)
}

/// Pre-collects refined type aliases from a `Program` into JSON Schema 2020-12 objects.
pub fn collect_refined_type_aliases(
    prog: &Program,
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
) -> BTreeMap<String, JsonVal> {
    let mut known_aliases: BTreeMap<String, JsonVal> = BTreeMap::new();
    for decl in &prog.declarations {
        if let TopLevelDecl::Type(td) = &decl.node {
            let mut schema = type_expr_to_json_schema(&td.type_expr, known_structs);
            if let Some(ref ref_expr) = td.refinement
                && let JsonVal::Obj(ref mut obj) = schema
            {
                apply_refinement_to_schema(ref_expr, obj);
            }
            known_aliases.insert(td.name.clone(), schema);
        }
    }
    known_aliases
}

fn collect_defs_refs(val: &JsonVal, out: &mut Vec<String>) {
    match val {
        JsonVal::Obj(map) => {
            if let Some(JsonVal::Str(r)) = map.get("$ref")
                && let Some(name) = r.strip_prefix("#/$defs/")
            {
                out.push(name.to_string());
            }
            for v in map.values() {
                collect_defs_refs(v, out);
            }
        }
        JsonVal::Arr(items) => {
            for item in items {
                collect_defs_refs(item, out);
            }
        }
        _ => {}
    }
}

/// Resolves all transitive `#/$defs/<StructName>` references in `root_schema` into a complete
/// JSON Schema `$defs` map (including nested structs and field-level `where` refinements).
pub fn build_struct_defs_for_schema(
    root_schema: &JsonVal,
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_aliases: &BTreeMap<String, JsonVal>,
) -> BTreeMap<String, JsonVal> {
    let mut defs: BTreeMap<String, JsonVal> = BTreeMap::new();
    let mut worklist: Vec<String> = Vec::new();
    collect_defs_refs(root_schema, &mut worklist);

    while let Some(struct_name) = worklist.pop() {
        if defs.contains_key(&struct_name) {
            continue;
        }
        let Some(fields) = known_structs.get(&struct_name) else {
            continue;
        };
        let mut props = BTreeMap::new();
        let mut req = Vec::new();
        for f in fields {
            let mut fschema =
                type_expr_to_json_schema_with_aliases(&f.type_expr, known_structs, known_aliases);
            if let Some(ref constraint) = f.constraint
                && let JsonVal::Obj(ref mut fobj) = fschema
            {
                apply_refinement_to_schema_for_var(constraint, Some(&f.name), fobj);
            }
            collect_defs_refs(&fschema, &mut worklist);
            props.insert(f.name.clone(), fschema);
            if !matches!(&f.type_expr, TypeExpr::Simple { name, .. } if name == "Option") {
                req.push(JsonVal::Str(f.name.clone()));
            }
        }
        let mut sobj = BTreeMap::new();
        sobj.insert("type".into(), JsonVal::Str("object".into()));
        sobj.insert("properties".into(), JsonVal::Obj(props));
        sobj.insert("required".into(), JsonVal::Arr(req));
        sobj.insert("additionalProperties".into(), JsonVal::Bool(false));
        defs.insert(struct_name, JsonVal::Obj(sobj));
    }
    defs
}

pub fn is_capability_type(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Simple { name, generics, .. } => {
            CAPABILITY_TYPES.contains(&name.as_str()) || generics.iter().any(is_capability_type)
        }
        TypeExpr::Channel(inner) => is_capability_type(inner),
        _ => false,
    }
}

fn build_function_input_schema(
    params: &[ContractParam],
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_aliases: &BTreeMap<String, JsonVal>,
    ast_params: &[crate::frontend::ast::Param],
) -> String {
    let mut root = BTreeMap::new();
    root.insert("type".into(), JsonVal::Str("object".into()));
    let mut props = BTreeMap::new();
    let mut required = Vec::new();
    for (cp, ap) in params.iter().zip(ast_params.iter()) {
        if cp.is_capability {
            continue;
        }
        let is_option = matches!(
            &ap.type_expr,
            TypeExpr::Simple { name, .. } if name == "Option"
        );
        props.insert(
            cp.name.clone(),
            type_expr_to_json_schema_with_aliases(&ap.type_expr, known_structs, known_aliases),
        );
        if !is_option {
            required.push(JsonVal::Str(cp.name.clone()));
        }
    }
    root.insert("properties".into(), JsonVal::Obj(props));
    root.insert("required".into(), JsonVal::Arr(required));
    root.insert("additionalProperties".into(), JsonVal::Bool(false));
    JsonVal::Obj(root).to_canonical_string()
}

fn build_contract_function(
    f: &FnDecl,
    summary_caps: &[String],
    summary_req: &[String],
    summary_ens: &[String],
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_aliases: &BTreeMap<String, JsonVal>,
) -> ContractFunction {
    let params: Vec<ContractParam> = f
        .params
        .iter()
        .map(|p| ContractParam {
            name: p.name.clone(),
            type_name: format_type_expr(&p.type_expr),
            is_capability: is_capability_type(&p.type_expr),
            json_schema: type_expr_to_json_schema_with_aliases(
                &p.type_expr,
                known_structs,
                known_aliases,
            )
            .to_canonical_string(),
        })
        .collect();
    let input_schema_json =
        build_function_input_schema(&params, known_structs, known_aliases, &f.params);
    let return_type = f
        .return_type
        .as_ref()
        .map(format_type_expr)
        .unwrap_or_else(|| "Unit".into());
    ContractFunction {
        name: f.name.clone(),
        is_task: false,
        params,
        return_type,
        capabilities: summary_caps.to_vec(),
        requires: summary_req.to_vec(),
        ensures: summary_ens.to_vec(),
        docs: f.docs.clone(),
        input_schema_json,
    }
}

/// Genera un `ContractDocument` completo desde un archivo `.nk` (opcionalmente firmado con Ed25519).
pub fn emit_contract_from_file(
    entry_file: &Path,
    privkey_seed_hex: Option<&str>,
) -> Result<ContractDocument, String> {
    let (prog, _src) = load_program_raw_no_policy(entry_file).map_err(|e| e.message)?;
    let mut checker = TypeChecker::new();
    if let Err(err) = checker.check_program(&prog) {
        return Err(format!(
            "Error semántico al emitir contrato: {}",
            err.message
        ));
    }
    let module_name = entry_file
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("module.nk")
        .to_string();
    emit_contract_from_program(&module_name, &prog, privkey_seed_hex)
}

/// Genera un `ContractDocument` a partir de un `Program` ya cargado y verificado.
pub fn emit_contract_from_program(
    module_name: &str,
    prog: &Program,
    privkey_seed_hex: Option<&str>,
) -> Result<ContractDocument, String> {
    let manifest = inspect_program(module_name, prog);
    let ast_sha256 = canonical_ast_sha256(prog);

    let mut known_structs: BTreeMap<String, Vec<FieldDecl>> = BTreeMap::new();
    collect_structs_from_program(prog, &mut known_structs);
    let mut known_types = BTreeMap::new();
    collect_types_from_program(prog, &mut known_types);
    let endpoints = extract_endpoints_from_program(module_name, prog);
    let openapi_3_1_json = render_openapi_json_with_meta_and_types(
        &endpoints,
        &known_structs,
        &known_types,
        module_name,
        env!("CARGO_PKG_VERSION"),
    );

    // Pre-collect refined type aliases into JSON Schema so all structs/functions share a single coherent schema.
    let mut known_aliases: BTreeMap<String, JsonVal> = BTreeMap::new();
    for decl in &prog.declarations {
        if let TopLevelDecl::Type(td) = &decl.node {
            let mut schema = type_expr_to_json_schema(&td.type_expr, &known_structs);
            if let Some(ref ref_expr) = td.refinement
                && let JsonVal::Obj(ref mut obj) = schema
            {
                apply_refinement_to_schema(ref_expr, obj);
            }
            known_aliases.insert(td.name.clone(), schema);
        }
    }

    let summary_by_fn: BTreeMap<&str, &crate::mcp::introspect::FunctionSummary> = manifest
        .functions
        .iter()
        .map(|fs| (fs.name.as_str(), fs))
        .collect();

    let mut functions = BTreeMap::new();
    let mut types = BTreeMap::new();
    let mut interfaces = BTreeMap::new();

    for decl in &prog.declarations {
        match &decl.node {
            TopLevelDecl::Fn(f) => {
                let (caps, req, ens) = summary_by_fn
                    .get(f.name.as_str())
                    .map(|s| {
                        (
                            s.capabilities.as_slice(),
                            s.requires.as_slice(),
                            s.ensures.as_slice(),
                        )
                    })
                    .unwrap_or((&[], &[], &[]));
                let cf = build_contract_function(f, caps, req, ens, &known_structs, &known_aliases);
                functions.insert(f.name.clone(), cf);
            }
            TopLevelDecl::Struct(sd) => {
                let mut fields = BTreeMap::new();
                let mut props = BTreeMap::new();
                let mut req = Vec::new();
                for f in &sd.fields {
                    fields.insert(f.name.clone(), format_type_expr(&f.type_expr));
                    props.insert(
                        f.name.clone(),
                        type_expr_to_json_schema_with_aliases(
                            &f.type_expr,
                            &known_structs,
                            &known_aliases,
                        ),
                    );
                    if !matches!(&f.type_expr, TypeExpr::Simple { name, .. } if name == "Option") {
                        req.push(JsonVal::Str(f.name.clone()));
                    }
                }
                let mut schema = BTreeMap::new();
                schema.insert("type".into(), JsonVal::Str("object".into()));
                schema.insert("properties".into(), JsonVal::Obj(props));
                schema.insert("required".into(), JsonVal::Arr(req));
                schema.insert("additionalProperties".into(), JsonVal::Bool(false));
                types.insert(
                    sd.name.clone(),
                    ContractType {
                        name: sd.name.clone(),
                        kind: "struct".into(),
                        fields,
                        variants: BTreeMap::new(),
                        alias_of: None,
                        refinement: None,
                        json_schema: JsonVal::Obj(schema).to_canonical_string(),
                    },
                );
            }
            TopLevelDecl::Type(td) => {
                let (kind, variants, alias_of) = match &td.type_expr {
                    TypeExpr::Sum(vs) => {
                        let mut vmap = BTreeMap::new();
                        for v in vs {
                            vmap.insert(
                                v.name.clone(),
                                v.parameters.iter().map(format_type_expr).collect(),
                            );
                        }
                        ("enum".to_string(), vmap, None)
                    }
                    other => (
                        "alias".to_string(),
                        BTreeMap::new(),
                        Some(format_type_expr(other)),
                    ),
                };
                let refinement = td.refinement.as_ref().map(format_refinement_expr);
                let json_schema = known_aliases
                    .get(&td.name)
                    .cloned()
                    .unwrap_or_else(|| type_expr_to_json_schema(&td.type_expr, &known_structs))
                    .to_canonical_string();
                types.insert(
                    td.name.clone(),
                    ContractType {
                        name: td.name.clone(),
                        kind,
                        fields: BTreeMap::new(),
                        variants,
                        alias_of,
                        refinement,
                        json_schema,
                    },
                );
            }
            TopLevelDecl::Interface(id) => {
                let mut methods = BTreeMap::new();
                for m in &id.methods {
                    let params: Vec<ContractParam> = m
                        .params
                        .iter()
                        .map(|p| ContractParam {
                            name: p.name.clone(),
                            type_name: format_type_expr(&p.type_expr),
                            is_capability: is_capability_type(&p.type_expr),
                            json_schema: type_expr_to_json_schema_with_aliases(
                                &p.type_expr,
                                &known_structs,
                                &known_aliases,
                            )
                            .to_canonical_string(),
                        })
                        .collect();
                    let input_schema_json = build_function_input_schema(
                        &params,
                        &known_structs,
                        &known_aliases,
                        &m.params,
                    );
                    let mut caps: Vec<String> = params
                        .iter()
                        .filter(|p| p.is_capability)
                        .map(|p| strip_qualifier(&p.type_name))
                        .collect();
                    caps.sort();
                    caps.dedup();
                    methods.insert(
                        m.name.clone(),
                        ContractFunction {
                            name: m.name.clone(),
                            is_task: false,
                            params,
                            return_type: m
                                .return_type
                                .as_ref()
                                .map(format_type_expr)
                                .unwrap_or_else(|| "Unit".into()),
                            capabilities: caps,
                            requires: Vec::new(),
                            ensures: Vec::new(),
                            docs: m.docs.clone(),
                            input_schema_json,
                        },
                    );
                }
                interfaces.insert(id.name.clone(), methods);
            }
            _ => {}
        }
    }

    let mut doc = ContractDocument {
        schema_version: CONTRACT_SCHEMA_VERSION.into(),
        module: module_name.to_string(),
        ast_sha256,
        pure_computation: manifest.pure_computation,
        capabilities_required: manifest.capabilities_required,
        capabilities_minted: manifest.capabilities_minted,
        functions,
        types,
        interfaces,
        openapi_3_1_json,
        signature: None,
    };

    if let Some(seed_hex) = privkey_seed_hex {
        let seed_bytes = hex_to_bytes(seed_hex.trim())?;
        let seed: [u8; 32] = seed_bytes.try_into().map_err(|_| {
            "La semilla Ed25519 debe tener exactamente 32 bytes (64 hex chars)".to_string()
        })?;
        let pubkey = bytes_to_hex(&ed25519_public_from_seed(&seed));
        let payload_bytes = doc.canonical_unsigned_payload();
        let payload_sha256 = bytes_to_hex(&sha256_bytes(payload_bytes.as_bytes()));
        let sig_input = format!("NOKYMA-CONTRACT-V1|{}", payload_sha256);
        let sig_hex = bytes_to_hex(&ed25519_sign_bytes(&seed, sig_input.as_bytes()));
        doc.signature = Some(ContractSignature {
            scheme: "ed25519".into(),
            pubkey,
            payload_sha256,
            sig_hex,
        });
    }

    Ok(doc)
}

fn strip_qualifier(type_name: &str) -> String {
    type_name
        .trim_start_matches("unique ")
        .trim_start_matches("borrow mut ")
        .trim_start_matches("borrow ")
        .to_string()
}

impl ContractDocument {
    pub fn canonical_unsigned_payload(&self) -> String {
        JsonVal::Obj(self.to_unsigned_json_map()).to_canonical_string()
    }

    fn to_unsigned_json_map(&self) -> BTreeMap<String, JsonVal> {
        let mut root = BTreeMap::new();
        root.insert("ast_sha256".into(), JsonVal::Str(self.ast_sha256.clone()));
        root.insert(
            "capabilities_minted".into(),
            JsonVal::Arr(
                self.capabilities_minted
                    .iter()
                    .cloned()
                    .map(JsonVal::Str)
                    .collect(),
            ),
        );
        root.insert(
            "capabilities_required".into(),
            JsonVal::Arr(
                self.capabilities_required
                    .iter()
                    .cloned()
                    .map(JsonVal::Str)
                    .collect(),
            ),
        );
        let mut fns_map = BTreeMap::new();
        for (name, f) in &self.functions {
            fns_map.insert(name.clone(), fn_to_json(f));
        }
        root.insert("functions".into(), JsonVal::Obj(fns_map));

        let mut ifaces_map = BTreeMap::new();
        for (iname, methods) in &self.interfaces {
            let mut mm = BTreeMap::new();
            for (mname, mf) in methods {
                mm.insert(mname.clone(), fn_to_json(mf));
            }
            ifaces_map.insert(iname.clone(), JsonVal::Obj(mm));
        }
        root.insert("interfaces".into(), JsonVal::Obj(ifaces_map));
        root.insert("module".into(), JsonVal::Str(self.module.clone()));
        root.insert(
            "openapi_3_1_json".into(),
            JsonVal::Str(self.openapi_3_1_json.clone()),
        );
        root.insert(
            "pure_computation".into(),
            JsonVal::Bool(self.pure_computation),
        );
        root.insert(
            "schema_version".into(),
            JsonVal::Str(self.schema_version.clone()),
        );

        let mut types_map = BTreeMap::new();
        for (tname, t) in &self.types {
            types_map.insert(tname.clone(), type_to_json(t));
        }
        root.insert("types".into(), JsonVal::Obj(types_map));
        root
    }

    pub fn to_json_string(&self) -> String {
        let mut root = self.to_unsigned_json_map();
        if let Some(ref sig) = self.signature {
            let mut sm = BTreeMap::new();
            sm.insert(
                "payload_sha256".into(),
                JsonVal::Str(sig.payload_sha256.clone()),
            );
            sm.insert("pubkey".into(), JsonVal::Str(sig.pubkey.clone()));
            sm.insert("scheme".into(), JsonVal::Str(sig.scheme.clone()));
            sm.insert("sig_hex".into(), JsonVal::Str(sig.sig_hex.clone()));
            root.insert("signature".into(), JsonVal::Obj(sm));
        }
        JsonVal::Obj(root).to_canonical_string()
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let JsonVal::Obj(map) = parse_json_str(raw)? else {
            return Err("nokyma.contract.json debe ser un objeto JSON".into());
        };
        let get_s = |k: &str| -> Result<String, String> {
            match map.get(k) {
                Some(JsonVal::Str(s)) => Ok(s.clone()),
                _ => Err(format!("nokyma.contract.json: falta campo String '{}'", k)),
            }
        };
        let get_str_arr = |k: &str| -> Result<Vec<String>, String> {
            match map.get(k) {
                Some(JsonVal::Arr(arr)) => arr
                    .iter()
                    .map(|v| match v {
                        JsonVal::Str(s) => Ok(s.clone()),
                        _ => Err(format!(
                            "nokyma.contract.json: '{}' debe contener Strings",
                            k
                        )),
                    })
                    .collect(),
                _ => Err(format!("nokyma.contract.json: falta array '{}'", k)),
            }
        };
        let pure_computation = match map.get("pure_computation") {
            Some(JsonVal::Bool(b)) => *b,
            _ => return Err("nokyma.contract.json: falta Bool 'pure_computation'".into()),
        };

        let mut functions = BTreeMap::new();
        if let Some(JsonVal::Obj(fmap)) = map.get("functions") {
            for (name, val) in fmap {
                functions.insert(name.clone(), fn_from_json(name, val)?);
            }
        }
        let mut types = BTreeMap::new();
        if let Some(JsonVal::Obj(tmap)) = map.get("types") {
            for (name, val) in tmap {
                types.insert(name.clone(), type_from_json(name, val)?);
            }
        }
        let mut interfaces = BTreeMap::new();
        if let Some(JsonVal::Obj(imap)) = map.get("interfaces") {
            for (iname, val) in imap {
                let JsonVal::Obj(mmap) = val else {
                    return Err(format!("interface '{}' debe ser un objeto", iname));
                };
                let mut methods = BTreeMap::new();
                for (mname, mval) in mmap {
                    methods.insert(mname.clone(), fn_from_json(mname, mval)?);
                }
                interfaces.insert(iname.clone(), methods);
            }
        }
        let signature = match map.get("signature") {
            Some(JsonVal::Obj(sm)) => {
                let gs = |k: &str| match sm.get(k) {
                    Some(JsonVal::Str(s)) => Ok(s.clone()),
                    _ => Err(format!("signature: falta campo '{}'", k)),
                };
                Some(ContractSignature {
                    scheme: gs("scheme")?,
                    pubkey: gs("pubkey")?,
                    payload_sha256: gs("payload_sha256")?,
                    sig_hex: gs("sig_hex")?,
                })
            }
            Some(JsonVal::Null) | None => None,
            _ => return Err("signature debe ser un objeto JSON".into()),
        };

        Ok(Self {
            schema_version: get_s("schema_version")?,
            module: get_s("module")?,
            ast_sha256: get_s("ast_sha256")?,
            pure_computation,
            capabilities_required: get_str_arr("capabilities_required")?,
            capabilities_minted: get_str_arr("capabilities_minted")?,
            functions,
            types,
            interfaces,
            openapi_3_1_json: get_s("openapi_3_1_json")?,
            signature,
        })
    }
}

/// Verifica la firma criptográfica Ed25519 y la integridad SHA-256 del contrato (fail-closed).
pub fn verify_contract_signature(
    doc: &ContractDocument,
    expected_pubkey: Option<&str>,
) -> Result<(), String> {
    let sig = doc
        .signature
        .as_ref()
        .ok_or_else(|| "El contrato no contiene firma criptográfica Ed25519".to_string())?;
    if sig.scheme != "ed25519" {
        return Err(format!("Esquema de firma no soportado: {}", sig.scheme));
    }
    if let Some(exp_pk) = expected_pubkey
        && !sig.pubkey.eq_ignore_ascii_case(exp_pk.trim())
    {
        return Err(format!(
            "Clave pública del contrato ({}) no coincide con la esperada ({})",
            sig.pubkey, exp_pk
        ));
    }
    let payload_bytes = doc.canonical_unsigned_payload();
    let actual_sha = bytes_to_hex(&sha256_bytes(payload_bytes.as_bytes()));
    if actual_sha != sig.payload_sha256 {
        return Err(format!(
            "Integridad del contrato rota: payload_sha256 esperado {}, calculado {}",
            sig.payload_sha256, actual_sha
        ));
    }
    let pub_bytes = hex_to_bytes(&sig.pubkey)?;
    let pub_arr: [u8; 32] = pub_bytes
        .try_into()
        .map_err(|_| "Clave pública Ed25519 debe tener 32 bytes".to_string())?;
    let sig_bytes = hex_to_bytes(&sig.sig_hex)?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "Firma Ed25519 debe tener 64 bytes".to_string())?;
    let sig_input = format!("NOKYMA-CONTRACT-V1|{}", actual_sha);
    if !ed25519_verify_bytes(&pub_arr, sig_input.as_bytes(), &sig_arr) {
        return Err("Firma criptográfica Ed25519 inválida".into());
    }
    Ok(())
}

/// Compara dos contratos y clasifica cambios en `breaking` (bloquean CI) y `non_breaking`.
pub fn diff_contracts(old: &ContractDocument, new: &ContractDocument) -> ContractDiffReport {
    let mut breaking = Vec::new();
    let mut non_breaking = Vec::new();

    // 1. Capacidades requeridas a nivel de módulo
    let old_caps: BTreeSet<&str> = old
        .capabilities_required
        .iter()
        .map(|s| s.as_str())
        .collect();
    let new_caps: BTreeSet<&str> = new
        .capabilities_required
        .iter()
        .map(|s| s.as_str())
        .collect();
    for added in new_caps.difference(&old_caps) {
        breaking.push(ContractChange {
            kind: "module_capability_added".into(),
            symbol: new.module.clone(),
            detail: format!("Nueva capacidad requerida a nivel de módulo: {}", added),
        });
    }
    for removed in old_caps.difference(&new_caps) {
        non_breaking.push(ContractChange {
            kind: "module_capability_removed".into(),
            symbol: new.module.clone(),
            detail: format!("Capacidad requerida eliminada del módulo: {}", removed),
        });
    }

    // 2. Funciones públicas
    for (name, old_fn) in &old.functions {
        match new.functions.get(name) {
            None => breaking.push(ContractChange {
                kind: "function_removed".into(),
                symbol: name.clone(),
                detail: format!("Función pública '{}' eliminada", name),
            }),
            Some(new_fn) => {
                diff_function(name, old_fn, new_fn, &mut breaking, &mut non_breaking);
            }
        }
    }
    for name in new.functions.keys() {
        if !old.functions.contains_key(name) {
            non_breaking.push(ContractChange {
                kind: "function_added".into(),
                symbol: name.clone(),
                detail: format!("Nueva función pública '{}'", name),
            });
        }
    }

    // 3. Tipos (structs / enums / aliases)
    for (tname, old_ty) in &old.types {
        match new.types.get(tname) {
            None => breaking.push(ContractChange {
                kind: "type_removed".into(),
                symbol: tname.clone(),
                detail: format!("Tipo '{}' eliminado", tname),
            }),
            Some(new_ty) => {
                if old_ty.kind != new_ty.kind {
                    breaking.push(ContractChange {
                        kind: "type_kind_changed".into(),
                        symbol: tname.clone(),
                        detail: format!(
                            "Tipo '{}' cambió de {} a {}",
                            tname, old_ty.kind, new_ty.kind
                        ),
                    });
                    continue;
                }
                if old_ty.alias_of != new_ty.alias_of {
                    breaking.push(ContractChange {
                        kind: "type_alias_changed".into(),
                        symbol: tname.clone(),
                        detail: format!(
                            "Alias '{}' cambió de {:?} a {:?}",
                            tname, old_ty.alias_of, new_ty.alias_of
                        ),
                    });
                }
                if old_ty.refinement != new_ty.refinement {
                    breaking.push(ContractChange {
                        kind: "type_refinement_changed".into(),
                        symbol: tname.clone(),
                        detail: format!("Refinamiento 'where' de '{}' modificado", tname),
                    });
                }
                for (fname, ftype) in &old_ty.fields {
                    match new_ty.fields.get(fname) {
                        None => breaking.push(ContractChange {
                            kind: "struct_field_removed".into(),
                            symbol: format!("{}.{}", tname, fname),
                            detail: format!("Campo '{}.{}' eliminado", tname, fname),
                        }),
                        Some(new_ftype) if new_ftype != ftype => breaking.push(ContractChange {
                            kind: "struct_field_type_changed".into(),
                            symbol: format!("{}.{}", tname, fname),
                            detail: format!(
                                "Campo '{}.{}' cambió de {} a {}",
                                tname, fname, ftype, new_ftype
                            ),
                        }),
                        _ => {}
                    }
                }
                for (fname, new_ftype) in &new_ty.fields {
                    if !old_ty.fields.contains_key(fname) {
                        if new_ftype.starts_with("Option[") {
                            non_breaking.push(ContractChange {
                                kind: "struct_optional_field_added".into(),
                                symbol: format!("{}.{}", tname, fname),
                                detail: format!("Campo opcional '{}.{}' añadido", tname, fname),
                            });
                        } else {
                            breaking.push(ContractChange {
                                kind: "struct_required_field_added".into(),
                                symbol: format!("{}.{}", tname, fname),
                                detail: format!(
                                    "Nuevo campo requerido '{}.{}: {}' rompe clientes existentes",
                                    tname, fname, new_ftype
                                ),
                            });
                        }
                    }
                }
                for (vname, vargs) in &old_ty.variants {
                    match new_ty.variants.get(vname) {
                        None => breaking.push(ContractChange {
                            kind: "enum_variant_removed".into(),
                            symbol: format!("{}::{}", tname, vname),
                            detail: format!("Variante '{}::{}' eliminada", tname, vname),
                        }),
                        Some(new_vargs) if new_vargs != vargs => breaking.push(ContractChange {
                            kind: "enum_variant_changed".into(),
                            symbol: format!("{}::{}", tname, vname),
                            detail: format!(
                                "Variante '{}::{}' cambió de {:?} a {:?}",
                                tname, vname, vargs, new_vargs
                            ),
                        }),
                        _ => {}
                    }
                }
                for vname in new_ty.variants.keys() {
                    if !old_ty.variants.contains_key(vname) {
                        non_breaking.push(ContractChange {
                            kind: "enum_variant_added".into(),
                            symbol: format!("{}::{}", tname, vname),
                            detail: format!("Nueva variante '{}::{}' añadida", tname, vname),
                        });
                    }
                }
            }
        }
    }
    for tname in new.types.keys() {
        if !old.types.contains_key(tname) {
            non_breaking.push(ContractChange {
                kind: "type_added".into(),
                symbol: tname.clone(),
                detail: format!("Nuevo tipo '{}'", tname),
            });
        }
    }

    // 4. Interfaces
    for (iname, old_methods) in &old.interfaces {
        match new.interfaces.get(iname) {
            None => breaking.push(ContractChange {
                kind: "interface_removed".into(),
                symbol: iname.clone(),
                detail: format!("Interface '{}' eliminada", iname),
            }),
            Some(new_methods) => {
                for (mname, old_m) in old_methods {
                    let sym = format!("{}.{}", iname, mname);
                    match new_methods.get(mname) {
                        None => breaking.push(ContractChange {
                            kind: "interface_method_removed".into(),
                            symbol: sym,
                            detail: format!(
                                "Método '{}' eliminado de interface '{}'",
                                mname, iname
                            ),
                        }),
                        Some(new_m) => {
                            diff_function(&sym, old_m, new_m, &mut breaking, &mut non_breaking);
                        }
                    }
                }
                for mname in new_methods.keys() {
                    if !old_methods.contains_key(mname) {
                        breaking.push(ContractChange {
                            kind: "interface_method_added".into(),
                            symbol: format!("{}.{}", iname, mname),
                            detail: format!(
                                "Nuevo método obligatorio '{}' en interface '{}'",
                                mname, iname
                            ),
                        });
                    }
                }
            }
        }
    }
    for iname in new.interfaces.keys() {
        if !old.interfaces.contains_key(iname) {
            non_breaking.push(ContractChange {
                kind: "interface_added".into(),
                symbol: iname.clone(),
                detail: format!("Nueva interface '{}'", iname),
            });
        }
    }

    let ast_changed = old.ast_sha256 != new.ast_sha256;
    if ast_changed && breaking.is_empty() && non_breaking.is_empty() {
        non_breaking.push(ContractChange {
            kind: "implementation_changed".into(),
            symbol: new.module.clone(),
            detail: "Cambió el AST de implementación preservando el contrato público".into(),
        });
    }

    ContractDiffReport {
        breaking,
        non_breaking,
        ast_changed,
    }
}

fn diff_function(
    sym: &str,
    old_fn: &ContractFunction,
    new_fn: &ContractFunction,
    breaking: &mut Vec<ContractChange>,
    non_breaking: &mut Vec<ContractChange>,
) {
    if old_fn.params.len() != new_fn.params.len() {
        breaking.push(ContractChange {
            kind: "param_count_changed".into(),
            symbol: sym.to_string(),
            detail: format!(
                "Aridad de '{}' cambió de {} a {} parámetros",
                sym,
                old_fn.params.len(),
                new_fn.params.len()
            ),
        });
    } else {
        for (i, (op, np)) in old_fn.params.iter().zip(new_fn.params.iter()).enumerate() {
            if op.type_name != np.type_name {
                breaking.push(ContractChange {
                    kind: "param_type_changed".into(),
                    symbol: format!("{}#{}", sym, i),
                    detail: format!(
                        "Parámetro '{}' en '{}' cambió de {} a {}",
                        op.name, sym, op.type_name, np.type_name
                    ),
                });
            }
        }
    }
    if old_fn.return_type != new_fn.return_type {
        breaking.push(ContractChange {
            kind: "return_type_changed".into(),
            symbol: sym.to_string(),
            detail: format!(
                "Tipo de retorno de '{}' cambió de {} a {}",
                sym, old_fn.return_type, new_fn.return_type
            ),
        });
    }
    let old_c: BTreeSet<&str> = old_fn.capabilities.iter().map(|s| s.as_str()).collect();
    let new_c: BTreeSet<&str> = new_fn.capabilities.iter().map(|s| s.as_str()).collect();
    for added in new_c.difference(&old_c) {
        breaking.push(ContractChange {
            kind: "function_capability_added".into(),
            symbol: sym.to_string(),
            detail: format!("Función '{}' ahora requiere capacidad {}", sym, added),
        });
    }
    for removed in old_c.difference(&new_c) {
        non_breaking.push(ContractChange {
            kind: "function_capability_removed".into(),
            symbol: sym.to_string(),
            detail: format!("Función '{}' ya no requiere capacidad {}", sym, removed),
        });
    }
    // Preconditions (`requires`) are contravariant: adding or tightening a precondition is breaking,
    // while relaxing an existing bound (e.g. `x >= 10` -> `x >= 3`) is non-breaking.
    let old_req: BTreeSet<&str> = old_fn.requires.iter().map(|s| s.as_str()).collect();
    let new_req: BTreeSet<&str> = new_fn.requires.iter().map(|s| s.as_str()).collect();
    for added in new_req.difference(&old_req) {
        if is_requires_relaxed_from_old(added, &old_req) {
            non_breaking.push(ContractChange {
                kind: "function_requires_relaxed".into(),
                symbol: sym.to_string(),
                detail: format!("Precondición 'requires' relajada en '{}': {}", sym, added),
            });
        } else {
            breaking.push(ContractChange {
                kind: "function_requires_tightened".into(),
                symbol: sym.to_string(),
                detail: format!(
                    "Precondición 'requires' añadida o endurecida en '{}': {}",
                    sym, added
                ),
            });
        }
    }
    for removed in old_req.difference(&new_req) {
        non_breaking.push(ContractChange {
            kind: "function_requires_relaxed".into(),
            symbol: sym.to_string(),
            detail: format!("Precondición 'requires' relajada en '{}': {}", sym, removed),
        });
    }
    // Postconditions (`ensures`) are covariant: removing or weakening a guarantee is breaking,
    // while strengthening an existing bound (e.g. `result >= 3` -> `result >= 10`) is non-breaking.
    let old_ens: BTreeSet<&str> = old_fn.ensures.iter().map(|s| s.as_str()).collect();
    let new_ens: BTreeSet<&str> = new_fn.ensures.iter().map(|s| s.as_str()).collect();
    for removed in old_ens.difference(&new_ens) {
        if is_requires_relaxed_from_old(removed, &new_ens) {
            non_breaking.push(ContractChange {
                kind: "function_ensures_strengthened".into(),
                symbol: sym.to_string(),
                detail: format!(
                    "Postcondición 'ensures' reforzada en '{}' (reemplaza '{}')",
                    sym, removed
                ),
            });
        } else {
            breaking.push(ContractChange {
                kind: "function_ensures_weakened".into(),
                symbol: sym.to_string(),
                detail: format!(
                    "Postcondición 'ensures' eliminada o debilitada en '{}': {}",
                    sym, removed
                ),
            });
        }
    }
    for added in new_ens.difference(&old_ens) {
        non_breaking.push(ContractChange {
            kind: "function_ensures_strengthened".into(),
            symbol: sym.to_string(),
            detail: format!("Postcondición 'ensures' reforzada en '{}': {}", sym, added),
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoundOp {
    Gte,
    Gt,
    Lte,
    Lt,
    Eq,
}

fn strip_outer_parens(s: &str) -> &str {
    let mut cur = s.trim();
    while cur.starts_with('(') && cur.ends_with(')') {
        let inner = &cur[1..cur.len() - 1];
        let mut depth = 0i32;
        let mut balanced = true;
        for ch in inner.chars() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        balanced = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if balanced && depth == 0 {
            cur = inner.trim();
        } else {
            break;
        }
    }
    cur
}

fn split_conjuncts(clause: &str) -> Vec<String> {
    strip_outer_parens(clause)
        .split(" and ")
        .map(|part| strip_outer_parens(part).to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

fn parse_simple_bound(clause: &str) -> Option<(String, BoundOp, f64)> {
    let trimmed = strip_outer_parens(clause);
    let ops = [
        (">=", BoundOp::Gte),
        ("<=", BoundOp::Lte),
        ("==", BoundOp::Eq),
        (">", BoundOp::Gt),
        ("<", BoundOp::Lt),
    ];
    for (tok, op) in ops {
        if let Some(pos) = trimmed.find(tok) {
            let lhs = trimmed[..pos].trim();
            let rhs = trimmed[pos + tok.len()..].trim();
            if lhs.is_empty() || rhs.is_empty() {
                continue;
            }
            if let Ok(val) = rhs.parse::<f64>() {
                return Some((lhs.to_string(), op, val));
            }
        }
    }
    None
}

fn bound_implies(old_clause: &str, new_clause: &str) -> bool {
    if old_clause == new_clause {
        return true;
    }
    let Some((old_lhs, old_op, a)) = parse_simple_bound(old_clause) else {
        return false;
    };
    let Some((new_lhs, new_op, b)) = parse_simple_bound(new_clause) else {
        return false;
    };
    if old_lhs != new_lhs {
        return false;
    }
    match (old_op, new_op) {
        (BoundOp::Gte, BoundOp::Gte) => a >= b,
        (BoundOp::Gte, BoundOp::Gt) => a > b,
        (BoundOp::Gt, BoundOp::Gte) => a >= b,
        (BoundOp::Gt, BoundOp::Gt) => a >= b,
        (BoundOp::Lte, BoundOp::Lte) => a <= b,
        (BoundOp::Lte, BoundOp::Lt) => a < b,
        (BoundOp::Lt, BoundOp::Lte) => a <= b,
        (BoundOp::Lt, BoundOp::Lt) => a <= b,
        (BoundOp::Eq, BoundOp::Gte) => a >= b,
        (BoundOp::Eq, BoundOp::Gt) => a > b,
        (BoundOp::Eq, BoundOp::Lte) => a <= b,
        (BoundOp::Eq, BoundOp::Lt) => a < b,
        (BoundOp::Eq, BoundOp::Eq) => (a - b).abs() < f64::EPSILON,
        _ => false,
    }
}

/// Returns `true` when `new_clause` is logically implied by `old_clauses`
/// (e.g., old `x >= 10` implies new `x >= 3`, so the precondition was relaxed, not tightened).
fn is_requires_relaxed_from_old(new_clause: &str, old_clauses: &BTreeSet<&str>) -> bool {
    let new_conjuncts = split_conjuncts(new_clause);
    if new_conjuncts.is_empty() {
        return false;
    }
    let old_conjuncts: Vec<String> = old_clauses
        .iter()
        .flat_map(|c| split_conjuncts(c))
        .collect();
    if old_conjuncts.is_empty() {
        return false;
    }
    new_conjuncts
        .iter()
        .all(|nc| old_conjuncts.iter().any(|oc| bound_implies(oc, nc)))
}

fn fn_to_json(f: &ContractFunction) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert(
        "capabilities".into(),
        JsonVal::Arr(f.capabilities.iter().cloned().map(JsonVal::Str).collect()),
    );
    m.insert(
        "docs".into(),
        JsonVal::Arr(f.docs.iter().cloned().map(JsonVal::Str).collect()),
    );
    m.insert(
        "ensures".into(),
        JsonVal::Arr(f.ensures.iter().cloned().map(JsonVal::Str).collect()),
    );
    m.insert(
        "input_schema_json".into(),
        JsonVal::Str(f.input_schema_json.clone()),
    );
    m.insert("is_task".into(), JsonVal::Bool(f.is_task));
    m.insert("name".into(), JsonVal::Str(f.name.clone()));
    m.insert(
        "params".into(),
        JsonVal::Arr(
            f.params
                .iter()
                .map(|p| {
                    let mut pm = BTreeMap::new();
                    pm.insert("is_capability".into(), JsonVal::Bool(p.is_capability));
                    pm.insert("json_schema".into(), JsonVal::Str(p.json_schema.clone()));
                    pm.insert("name".into(), JsonVal::Str(p.name.clone()));
                    pm.insert("type_name".into(), JsonVal::Str(p.type_name.clone()));
                    JsonVal::Obj(pm)
                })
                .collect(),
        ),
    );
    m.insert(
        "requires".into(),
        JsonVal::Arr(f.requires.iter().cloned().map(JsonVal::Str).collect()),
    );
    m.insert("return_type".into(), JsonVal::Str(f.return_type.clone()));
    JsonVal::Obj(m)
}

fn fn_from_json(name: &str, val: &JsonVal) -> Result<ContractFunction, String> {
    let JsonVal::Obj(m) = val else {
        return Err(format!("función '{}' debe ser un objeto JSON", name));
    };
    let gs = |k: &str| match m.get(k) {
        Some(JsonVal::Str(s)) => Ok(s.clone()),
        _ => Err(format!("función '{}': falta campo '{}'", name, k)),
    };
    let ga = |k: &str| -> Result<Vec<String>, String> {
        match m.get(k) {
            Some(JsonVal::Arr(arr)) => arr
                .iter()
                .map(|v| match v {
                    JsonVal::Str(s) => Ok(s.clone()),
                    _ => Err(format!("función '{}': '{}' debe contener Strings", name, k)),
                })
                .collect(),
            None => Ok(Vec::new()),
            _ => Err(format!("función '{}': '{}' debe ser Array", name, k)),
        }
    };
    let mut params = Vec::new();
    if let Some(JsonVal::Arr(parr)) = m.get("params") {
        for pv in parr {
            let JsonVal::Obj(pm) = pv else {
                return Err(format!("función '{}': parámetro inválido", name));
            };
            let p_name = match pm.get("name") {
                Some(JsonVal::Str(s)) => s.clone(),
                _ => return Err("param: falta name".into()),
            };
            let p_type = match pm.get("type_name") {
                Some(JsonVal::Str(s)) => s.clone(),
                _ => return Err("param: falta type_name".into()),
            };
            let p_cap = matches!(pm.get("is_capability"), Some(JsonVal::Bool(true)));
            let p_schema = match pm.get("json_schema") {
                Some(JsonVal::Str(s)) => s.clone(),
                _ => "{}".into(),
            };
            params.push(ContractParam {
                name: p_name,
                type_name: p_type,
                is_capability: p_cap,
                json_schema: p_schema,
            });
        }
    }
    Ok(ContractFunction {
        name: name.to_string(),
        is_task: matches!(m.get("is_task"), Some(JsonVal::Bool(true))),
        params,
        return_type: gs("return_type")?,
        capabilities: ga("capabilities")?,
        requires: ga("requires")?,
        ensures: ga("ensures")?,
        docs: ga("docs")?,
        input_schema_json: gs("input_schema_json").unwrap_or_else(|_| "{}".into()),
    })
}

fn type_to_json(t: &ContractType) -> JsonVal {
    let mut m = BTreeMap::new();
    if let Some(ref a) = t.alias_of {
        m.insert("alias_of".into(), JsonVal::Str(a.clone()));
    }
    let mut fm = BTreeMap::new();
    for (k, v) in &t.fields {
        fm.insert(k.clone(), JsonVal::Str(v.clone()));
    }
    m.insert("fields".into(), JsonVal::Obj(fm));
    m.insert("json_schema".into(), JsonVal::Str(t.json_schema.clone()));
    m.insert("kind".into(), JsonVal::Str(t.kind.clone()));
    m.insert("name".into(), JsonVal::Str(t.name.clone()));
    if let Some(ref r) = t.refinement {
        m.insert("refinement".into(), JsonVal::Str(r.clone()));
    }
    let mut vm = BTreeMap::new();
    for (vk, vargs) in &t.variants {
        vm.insert(
            vk.clone(),
            JsonVal::Arr(vargs.iter().cloned().map(JsonVal::Str).collect()),
        );
    }
    m.insert("variants".into(), JsonVal::Obj(vm));
    JsonVal::Obj(m)
}

fn type_from_json(name: &str, val: &JsonVal) -> Result<ContractType, String> {
    let JsonVal::Obj(m) = val else {
        return Err(format!("tipo '{}' debe ser un objeto JSON", name));
    };
    let kind = match m.get("kind") {
        Some(JsonVal::Str(s)) => s.clone(),
        _ => return Err(format!("tipo '{}': falta 'kind'", name)),
    };
    let mut fields = BTreeMap::new();
    if let Some(JsonVal::Obj(fm)) = m.get("fields") {
        for (k, v) in fm {
            if let JsonVal::Str(s) = v {
                fields.insert(k.clone(), s.clone());
            }
        }
    }
    let mut variants = BTreeMap::new();
    if let Some(JsonVal::Obj(vm)) = m.get("variants") {
        for (vk, vv) in vm {
            if let JsonVal::Arr(arr) = vv {
                let mut vs = Vec::new();
                for item in arr {
                    if let JsonVal::Str(s) = item {
                        vs.push(s.clone());
                    }
                }
                variants.insert(vk.clone(), vs);
            }
        }
    }
    let alias_of = match m.get("alias_of") {
        Some(JsonVal::Str(s)) => Some(s.clone()),
        _ => None,
    };
    let refinement = match m.get("refinement") {
        Some(JsonVal::Str(s)) => Some(s.clone()),
        _ => None,
    };
    let json_schema = match m.get("json_schema") {
        Some(JsonVal::Str(s)) => s.clone(),
        _ => "{}".into(),
    };
    Ok(ContractType {
        name: name.to_string(),
        kind,
        fields,
        variants,
        alias_of,
        refinement,
        json_schema,
    })
}

/// Helper: indica si un `LinearQualifier` es `Unique`.
#[allow(dead_code)]
fn _qualifier_check(q: &Option<LinearQualifier>) -> bool {
    matches!(q, Some(LinearQualifier::Unique))
}
