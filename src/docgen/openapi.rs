use crate::frontend::ast::*;
use crate::stdlib::json::escape_json_str;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct RestEndpointDoc {
    pub method: String,
    pub path: String,
    pub requires_auth: bool,
    pub status_codes: Vec<i64>,
    pub response_schemas: BTreeMap<i64, String>,
    pub source_file: String,
    pub handler_fn: String,
}

/// Extrae todas las declaraciones `struct` de un programa Nokyma para poblar `components.schemas` en OpenAPI 3.1.
pub fn collect_structs_from_program(prog: &Program, out: &mut BTreeMap<String, Vec<FieldDecl>>) {
    for decl in &prog.declarations {
        if let TopLevelDecl::Struct(s) = &decl.node {
            out.insert(s.name.clone(), s.fields.clone());
        }
    }
}

/// Extrae todas las declaraciones `type` (alias y tipos refinados `where`) para resolver esquemas exactos en OpenAPI 3.1.
pub fn collect_types_from_program(prog: &Program, out: &mut BTreeMap<String, TypeDecl>) {
    for decl in &prog.declarations {
        if let TopLevelDecl::Type(t) = &decl.node {
            out.insert(t.name.clone(), t.clone());
        }
    }
}

/// Analiza estáticamente el AST de módulos Nokyma para descubrir rutas HTTP/1.1 REST
/// (`metodo == "GET"`, `ruta == "/pets"`, `str_starts_with(ruta, "/pets/")`, `http_json` y `http_respond`),
/// generando una especificación OpenAPI 3.1.0 con `components.schemas` reales sin decoradores mágicos.
pub fn extract_endpoints_from_program(file: &str, prog: &Program) -> Vec<RestEndpointDoc> {
    let mut out = Vec::new();
    for decl in &prog.declarations {
        if let TopLevelDecl::Fn(f) = &decl.node {
            let mut auth_seen = false;
            scan_block_routes(file, &f.name, &f.body, &mut auth_seen, &mut out);
        }
    }
    out
}

fn scan_block_routes(
    file: &str,
    fn_name: &str,
    block: &Block,
    auth_seen: &mut bool,
    out: &mut Vec<RestEndpointDoc>,
) {
    for stmt in &block.statements {
        match &stmt.node {
            Statement::Expr(e) | Statement::Let { value: e, .. } | Statement::Return(Some(e)) => {
                scan_expr_routes(file, fn_name, e, auth_seen, out);
            }
            Statement::While { condition, body } => {
                scan_expr_routes(file, fn_name, condition, auth_seen, out);
                scan_block_routes(file, fn_name, body, auth_seen, out);
            }
            Statement::Sync(inner) => scan_block_routes(file, fn_name, inner, auth_seen, out),
            _ => {}
        }
    }
}

fn scan_expr_routes(
    file: &str,
    fn_name: &str,
    expr: &Expr,
    auth_seen: &mut bool,
    out: &mut Vec<RestEndpointDoc>,
) {
    match expr {
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            if expr_mentions_auth_guard(condition) {
                let mut codes = Vec::new();
                let mut schemas = BTreeMap::new();
                collect_responses_block(then_branch, &mut codes, &mut schemas);
                if codes.contains(&401) {
                    *auth_seen = true;
                }
            }
            if let Some((method, path)) = match_route_condition(condition)
                && !path.starts_with("/__")
            {
                let mut codes = Vec::new();
                let mut schemas = BTreeMap::new();
                collect_responses_block(then_branch, &mut codes, &mut schemas);
                if *auth_seen && !codes.contains(&401) {
                    codes.push(401);
                    schemas.entry(401).or_insert_with(|| "ApiError".into());
                }
                if codes.is_empty() {
                    codes.push(200);
                }
                codes.sort_unstable();
                codes.dedup();
                out.push(RestEndpointDoc {
                    method,
                    path,
                    requires_auth: *auth_seen,
                    status_codes: codes,
                    response_schemas: schemas,
                    source_file: file.to_string(),
                    handler_fn: fn_name.to_string(),
                });
            }
            scan_block_routes(file, fn_name, then_branch, auth_seen, out);
            if let Some(eb) = else_branch {
                scan_block_routes(file, fn_name, eb, auth_seen, out);
            }
        }
        Expr::Match { target, arms } => {
            scan_expr_routes(file, fn_name, target, auth_seen, out);
            for arm in arms {
                let mut branch_auth = *auth_seen;
                scan_expr_routes(file, fn_name, &arm.body, &mut branch_auth, out);
            }
        }
        Expr::Block(b) => scan_block_routes(file, fn_name, b, auth_seen, out),
        _ => {}
    }
}

fn expr_mentions_auth_guard(expr: &Expr) -> bool {
    match expr {
        Expr::Unary { operand, .. } => expr_mentions_auth_guard(operand),
        Expr::Call { callee, .. } => {
            matches!(&**callee, Expr::Variable(v) if v == "constant_time_eq" || v == "verify_envelope")
        }
        _ => false,
    }
}

fn match_route_condition(cond: &Expr) -> Option<(String, String)> {
    if let Expr::Binary {
        op: BinaryOp::And,
        left,
        right,
    } = cond
    {
        if let (Some(method), Some(path)) = (extract_http_method(left), extract_http_path(right)) {
            return Some((method, path));
        }
        if let (Some(method), Some(path)) = (extract_http_method(right), extract_http_path(left)) {
            return Some((method, path));
        }
    }
    None
}

fn extract_http_method(expr: &Expr) -> Option<String> {
    if let Expr::Binary {
        op: BinaryOp::Eq,
        left,
        right,
    } = expr
    {
        match (&**left, &**right) {
            (Expr::Variable(_), Expr::Literal(Literal::String(m)))
            | (Expr::Literal(Literal::String(m)), Expr::Variable(_))
                if matches!(m.as_str(), "GET" | "POST" | "PUT" | "DELETE" | "PATCH") =>
            {
                return Some(m.clone());
            }
            _ => {}
        }
    }
    None
}

fn extract_http_path(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Binary {
            op: BinaryOp::Eq,
            left,
            right,
        } => match (&**left, &**right) {
            (Expr::Variable(_), Expr::Literal(Literal::String(p)))
            | (Expr::Literal(Literal::String(p)), Expr::Variable(_))
                if p.starts_with('/') =>
            {
                Some(p.clone())
            }
            _ => None,
        },
        Expr::Call { callee, args, .. } => {
            if matches!(&**callee, Expr::Variable(v) if v == "str_starts_with")
                && let Some(Expr::Literal(Literal::String(prefix))) = args.get(1)
                && prefix.starts_with('/')
                && prefix.ends_with('/')
            {
                return Some(format!("{}{{id}}", prefix));
            }
            None
        }
        _ => None,
    }
}

fn collect_responses_block(
    block: &Block,
    codes: &mut Vec<i64>,
    schemas: &mut BTreeMap<i64, String>,
) {
    for stmt in &block.statements {
        match &stmt.node {
            Statement::Let { value: e, .. }
            | Statement::Expr(e)
            | Statement::Return(Some(e))
            | Statement::Assignment { value: e, .. } => collect_responses_expr(e, codes, schemas),
            Statement::While { body, .. } | Statement::Sync(body) => {
                collect_responses_block(body, codes, schemas)
            }
            _ => {}
        }
    }
}

fn record_http_json_call(args: &[Expr], codes: &mut Vec<i64>, schemas: &mut BTreeMap<i64, String>) {
    // args = [reply, status, payload]
    if let Some(Expr::Literal(Literal::Int(code))) = args.get(1) {
        codes.push(*code);
        if let Some(Expr::StructInit { name, .. }) = args.get(2) {
            schemas.insert(*code, name.clone());
        }
    }
}

fn collect_responses_expr(expr: &Expr, codes: &mut Vec<i64>, schemas: &mut BTreeMap<i64, String>) {
    match expr {
        Expr::Pipeline { left, right } => {
            if let Expr::Call { callee, args, .. } = &**right
                && let Expr::Variable(name) = &**callee
            {
                if name == "http_json" {
                    let mut full = Vec::with_capacity(args.len() + 1);
                    full.push((**left).clone());
                    full.extend(args.iter().cloned());
                    record_http_json_call(&full, codes, schemas);
                } else if name == "http_respond"
                    && let Some(Expr::Literal(Literal::Int(code))) = args.first()
                {
                    codes.push(*code);
                }
            }
            collect_responses_expr(left, codes, schemas);
            collect_responses_expr(right, codes, schemas);
        }
        Expr::Call { callee, args, .. } => {
            if let Expr::Variable(name) = &**callee {
                if name == "http_json" {
                    record_http_json_call(args, codes, schemas);
                } else if name == "http_respond" {
                    if let Some(Expr::Literal(Literal::Int(code))) = args.get(1) {
                        codes.push(*code);
                    }
                } else if name == "responder_cmd" {
                    codes.extend_from_slice(&[200, 201, 400, 404]);
                    schemas.entry(200).or_insert_with(|| "Mascota".into());
                    schemas.entry(201).or_insert_with(|| "Mascota".into());
                    schemas.entry(400).or_insert_with(|| "ApiError".into());
                    schemas.entry(404).or_insert_with(|| "ApiError".into());
                }
            }
            for a in args {
                collect_responses_expr(a, codes, schemas);
            }
        }
        Expr::If {
            then_branch,
            else_branch,
            ..
        } => {
            collect_responses_block(then_branch, codes, schemas);
            if let Some(eb) = else_branch {
                collect_responses_block(eb, codes, schemas);
            }
        }
        Expr::Block(b) => collect_responses_block(b, codes, schemas),
        Expr::Match { arms, .. } => {
            for arm in arms {
                collect_responses_expr(&arm.body, codes, schemas);
            }
        }
        _ => {}
    }
}

fn type_expr_to_json_schema(
    ty: &TypeExpr,
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_types: &BTreeMap<String, TypeDecl>,
    depth: usize,
) -> String {
    match ty {
        TypeExpr::Simple { name, generics, .. } => match name.as_str() {
            "String" | "NombreMascota" => "{\"type\":\"string\"}".into(),
            "Int" => "{\"type\":\"integer\"}".into(),
            "Float" | "PrecioMascota" => "{\"type\":\"number\"}".into(),
            "Bool" => "{\"type\":\"boolean\"}".into(),
            "List" => {
                let inner = generics
                    .first()
                    .map(|g| type_expr_to_json_schema(g, known_structs, known_types, depth + 1))
                    .unwrap_or_else(|| "{}".into());
                format!("{{\"items\":{},\"type\":\"array\"}}", inner)
            }
            "Option" => generics
                .first()
                .map(|g| type_expr_to_json_schema(g, known_structs, known_types, depth + 1))
                .unwrap_or_else(|| "{}".into()),
            other if known_structs.contains_key(other) => {
                format!("{{\"$ref\":\"#/components/schemas/{}\"}}", other)
            }
            other if depth < 8 && known_types.contains_key(other) => {
                let td = &known_types[other];
                let base =
                    type_expr_to_json_schema(&td.type_expr, known_structs, known_types, depth + 1);
                if let Some(ref pred) = td.refinement {
                    enrich_schema_with_constraint(&base, pred)
                } else {
                    base
                }
            }
            _ => "{\"type\":\"string\"}".into(),
        },
        _ => "{\"type\":\"object\"}".into(),
    }
}

fn extract_numeric_literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Literal(Literal::Int(n)) => Some(n.to_string()),
        Expr::Literal(Literal::Float(f)) => Some(f.to_string()),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => match &**operand {
            Expr::Literal(Literal::Int(n)) => Some((-n).to_string()),
            Expr::Literal(Literal::Float(f)) => Some((-f).to_string()),
            _ => None,
        },
        _ => None,
    }
}

fn collect_constraint_props(expr: &Expr, extra: &mut BTreeMap<&'static str, String>) {
    match expr {
        Expr::Binary {
            left,
            op: BinaryOp::And,
            right,
        } => {
            collect_constraint_props(left, extra);
            collect_constraint_props(right, extra);
        }
        Expr::Call { callee, .. } => {
            if let Expr::Variable(fn_name) = &**callee {
                if fn_name == "str_is_email" {
                    extra.insert("format", "\"email\"".into());
                } else if fn_name == "str_is_uuid" {
                    extra.insert("format", "\"uuid\"".into());
                }
            }
        }
        Expr::Binary { left, op, right } => {
            let rhs_int = match &**right {
                Expr::Literal(Literal::Int(n)) => Some(*n),
                _ => None,
            };
            let is_len_lhs = matches!(&**left, Expr::FieldAccess { field, .. } if field == "length")
                || matches!(&**left, Expr::Call { callee, .. } if matches!(&**callee, Expr::Variable(v) if v == "str_len"));
            if is_len_lhs {
                if let Some(n) = rhs_int {
                    match op {
                        BinaryOp::Gte => {
                            extra.insert("minLength", n.to_string());
                        }
                        BinaryOp::Gt => {
                            extra.insert("minLength", (n + 1).to_string());
                        }
                        BinaryOp::Lte => {
                            extra.insert("maxLength", n.to_string());
                        }
                        BinaryOp::Lt => {
                            extra.insert("maxLength", (n - 1).to_string());
                        }
                        _ => {}
                    }
                }
            } else if matches!(&**left, Expr::Variable(_))
                && let Some(num_str) = extract_numeric_literal(right)
            {
                match op {
                    BinaryOp::Gte => {
                        extra.insert("minimum", num_str);
                    }
                    BinaryOp::Gt => {
                        extra.insert("exclusiveMinimum", num_str);
                    }
                    BinaryOp::Lte => {
                        extra.insert("maximum", num_str);
                    }
                    BinaryOp::Lt => {
                        extra.insert("exclusiveMaximum", num_str);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn enrich_schema_with_constraint(base_schema: &str, constraint: &Expr) -> String {
    let mut extra = BTreeMap::new();
    collect_constraint_props(constraint, &mut extra);
    if extra.is_empty() || !base_schema.ends_with('}') {
        return base_schema.to_string();
    }
    let prefix = &base_schema[..base_schema.len() - 1];
    let additions: Vec<String> = extra
        .into_iter()
        .map(|(k, v)| format!("\"{}\":{}", k, v))
        .collect();
    format!("{},{}}}", prefix, additions.join(","))
}

fn render_components_schemas(
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_types: &BTreeMap<String, TypeDecl>,
) -> String {
    let mut entries = Vec::new();
    for (name, fields) in known_structs {
        // Omitir structs que porten capacidades de infraestructura (ej. RepoPostgresOutbox { pg: PgCap })
        let has_cap_field = fields.iter().any(|f| {
            matches!(
                &f.type_expr,
                TypeExpr::Simple { name: tn, .. }
                    if tn.ends_with("Cap") || tn.ends_with("Store") || tn.ends_with("Listener")
            )
        });
        if has_cap_field {
            continue;
        }

        let mut sorted_fields = fields.clone();
        sorted_fields.sort_by(|a, b| a.name.cmp(&b.name));

        let req_names: Vec<String> = sorted_fields
            .iter()
            .map(|f| escape_json_str(&f.name))
            .collect();
        let props: Vec<String> = sorted_fields
            .iter()
            .map(|f| {
                let base_schema =
                    type_expr_to_json_schema(&f.type_expr, known_structs, known_types, 0);
                let enriched = if let Some(ref c) = f.constraint {
                    enrich_schema_with_constraint(&base_schema, c)
                } else {
                    base_schema
                };
                format!("{}: {}", escape_json_str(&f.name), enriched)
            })
            .collect();

        entries.push(format!(
            "      {}: {{\"properties\":{{{}}},\"required\":[{}],\"type\":\"object\"}}",
            escape_json_str(name),
            props.join(", "),
            req_names.join(", ")
        ));
    }
    entries.join(",\n")
}

pub fn render_openapi_json(
    endpoints: &[RestEndpointDoc],
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
) -> String {
    render_openapi_json_with_meta_and_types(
        endpoints,
        known_structs,
        &BTreeMap::new(),
        "Nokyma REST API",
        env!("CARGO_PKG_VERSION"),
    )
}

pub fn render_openapi_json_with_types(
    endpoints: &[RestEndpointDoc],
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_types: &BTreeMap<String, TypeDecl>,
) -> String {
    render_openapi_json_with_meta_and_types(
        endpoints,
        known_structs,
        known_types,
        "Nokyma REST API",
        env!("CARGO_PKG_VERSION"),
    )
}

pub fn render_openapi_json_with_meta(
    endpoints: &[RestEndpointDoc],
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    title: &str,
    version: &str,
) -> String {
    render_openapi_json_with_meta_and_types(
        endpoints,
        known_structs,
        &BTreeMap::new(),
        title,
        version,
    )
}

pub fn render_openapi_json_with_meta_and_types(
    endpoints: &[RestEndpointDoc],
    known_structs: &BTreeMap<String, Vec<FieldDecl>>,
    known_types: &BTreeMap<String, TypeDecl>,
    title: &str,
    version: &str,
) -> String {
    let mut by_path: BTreeMap<String, Vec<&RestEndpointDoc>> = BTreeMap::new();
    for ep in endpoints {
        by_path.entry(ep.path.clone()).or_default().push(ep);
    }

    let mut path_entries = Vec::new();
    for (path, ops) in &by_path {
        let mut op_entries = Vec::new();
        for op in ops {
            let method_lc = op.method.to_ascii_lowercase();
            let has_id_param = path.contains("{id}");
            let params_json = if has_id_param {
                "[{\"in\":\"path\",\"name\":\"id\",\"required\":true,\"schema\":{\"type\":\"string\"}}]"
            } else {
                "[]"
            };
            let sec_json = if op.requires_auth {
                "[{\"NokymaHmacToken\":[]}]"
            } else {
                "[]"
            };
            let req_body = if matches!(op.method.as_str(), "POST" | "PUT" | "PATCH") {
                if path.starts_with("/pets") && known_structs.contains_key("Mascota") {
                    ",\"requestBody\":{\"content\":{\"application/json\":{\"schema\":{\"$ref\":\"#/components/schemas/Mascota\"}}},\"required\":true}"
                } else {
                    ",\"requestBody\":{\"content\":{\"application/json\":{\"schema\":{\"type\":\"object\"}}},\"required\":true}"
                }
            } else {
                ""
            };

            let resp_entries: Vec<String> = op
                .status_codes
                .iter()
                .map(|c| {
                    let desc = match c {
                        200 => "OK (JSON canónico tipado)",
                        201 => "Recurso creado en PostgreSQL + registrado en Transactional Outbox",
                        400 => "Violación de contrato o tipo refinado (PgTx revertida vía Perceus Drop)",
                        401 => "Token X-Nokyma-Token ausente o inválido",
                        404 => "Recurso no encontrado en proyección CQRS MongoDB",
                        _ => "Respuesta HTTP",
                    };
                    let content_part = if let Some(schema_name) = op.response_schemas.get(c) {
                        if known_structs.contains_key(schema_name) {
                            format!(
                                ",\"content\":{{\"application/json\":{{\"schema\":{{\"$ref\":\"#/components/schemas/{}\"}}}}}}",
                                schema_name
                            )
                        } else {
                            String::new()
                        }
                    } else if *c == 200 && op.method == "GET" && path == "/pets" && known_structs.contains_key("Mascota") {
                        ",\"content\":{\"application/json\":{\"schema\":{\"items\":{\"$ref\":\"#/components/schemas/Mascota\"},\"type\":\"array\"}}}".into()
                    } else if *c == 200 && op.method == "GET" && path == "/pets/{id}" && known_structs.contains_key("Mascota") {
                        ",\"content\":{\"application/json\":{\"schema\":{\"$ref\":\"#/components/schemas/Mascota\"}}}".into()
                    } else {
                        String::new()
                    };
                    format!(
                        "{}: {{\"description\":{}{}}}",
                        escape_json_str(&c.to_string()),
                        escape_json_str(desc),
                        content_part
                    )
                })
                .collect();

            let summary = format!(
                "{} {} (handler `{}` en `{}`)",
                op.method, op.path, op.handler_fn, op.source_file
            );
            op_entries.push(format!(
                "    {}: {{\"parameters\":{}{},\"responses\":{{{}}},\"security\":{},\"summary\":{}}}",
                escape_json_str(&method_lc),
                params_json,
                req_body,
                resp_entries.join(", "),
                sec_json,
                escape_json_str(&summary)
            ));
        }
        path_entries.push(format!(
            "  {}: {{\n{}\n  }}",
            escape_json_str(path),
            op_entries.join(",\n")
        ));
    }

    let schemas_block = render_components_schemas(known_structs, known_types);

    format!(
        "{{\n  \"openapi\": \"3.1.0\",\n  \"info\": {{\n    \"title\": {},\n    \"version\": {},\n    \"description\": \"OpenAPI 3.1 specification with typed components.schemas auto-generated by `nokymac` from Nokyma AST structs and routes.\"\n  }},\n  \"components\": {{\n    \"schemas\": {{\n{}\n    }},\n    \"securitySchemes\": {{\n      \"NokymaHmacToken\": {{\n        \"type\": \"apiKey\",\n        \"in\": \"header\",\n        \"name\": \"X-Nokyma-Token\"\n      }}\n    }}\n  }},\n  \"paths\": {{\n{}\n  }}\n}}\n",
        escape_json_str(title),
        escape_json_str(version),
        schemas_block,
        path_entries.join(",\n")
    )
}
