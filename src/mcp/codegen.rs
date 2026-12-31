//! Generación zero-boilerplate de servidores MCP (JSON-RPC 2.0) y A2A Agent Cards
//! (`/.well-known/agent.json`) directamente a partir de módulos `.nk` anotados.
//!
//! Convención de anotación en doc-comments `///`:
//! - `/// @mcp` o `/// @mcp_tool` o `/// @a2a`: expone explícitamente la función como herramienta MCP / skill A2A.
//! - Si ninguna función del módulo tiene anotación explícita, todas las funciones top-level
//!   (excepto `main` y las que empiezan por `_`) se exponen automáticamente.

use super::protocol::{McpServerInfo, McpToolBackend, dispatch_mcp_jsonrpc_line};
use crate::docgen::openapi::collect_structs_from_program;
use crate::frontend::ast::{
    BinaryOp, Expr, FieldDecl, FnDecl, Literal, Program, TopLevelDecl, TypeExpr, UnaryOp,
};
use crate::frontend::loader::load_program_raw_no_policy;
use crate::ir::{lower, perceus};
use crate::mcp::introspect::format_type_expr;
use crate::pkg::ast_hash::canonical_ast_sha256;
use crate::pkg::contract::{
    build_struct_defs_for_schema, collect_refined_type_aliases, is_capability_type,
    type_expr_to_json_schema_with_aliases,
};
use crate::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use crate::runtime::vm::{Value, VmLimits};
use crate::semantic::typecheck::TypeChecker;
use crate::stdlib::json::escape_json_str;
use nokyma_json::JsonVal;
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ExportedToolSpec {
    pub name: String,
    pub description: String,
    pub params: Vec<(String, TypeExpr)>,
    pub param_defaults: BTreeMap<String, Expr>,
    pub return_type: TypeExpr,
    pub required_capabilities: Vec<String>,
    pub input_schema: JsonVal,
    pub output_schema: JsonVal,
}

fn has_tool_annotation(docs: &[String]) -> bool {
    docs.iter().any(|line| {
        let t = line.trim();
        t.starts_with("@mcp") || t.starts_with("@a2a")
    })
}

fn clean_doc_description(docs: &[String], fallback_name: &str) -> String {
    let lines: Vec<String> = docs
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with("@mcp") && !l.starts_with("@a2a"))
        .map(|l| l.to_string())
        .collect();
    if lines.is_empty() {
        format!("Nokyma tool '{}'", fallback_name)
    } else {
        lines.join(" ")
    }
}

fn default_expr_to_json(expr: &Expr) -> Option<JsonVal> {
    match expr {
        Expr::Literal(Literal::Int(n)) => Some(JsonVal::Num(*n as f64)),
        Expr::Literal(Literal::Float(f)) => Some(JsonVal::Num(*f)),
        Expr::Literal(Literal::Bool(b)) => Some(JsonVal::Bool(*b)),
        Expr::Literal(Literal::String(s)) => Some(JsonVal::Str(s.clone())),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => match default_expr_to_json(operand) {
            Some(JsonVal::Num(n)) => Some(JsonVal::Num(-n)),
            _ => None,
        },
        Expr::ListLiteral(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(default_expr_to_json(item)?);
            }
            Some(JsonVal::Arr(out))
        }
        Expr::StructInit { fields, .. } => {
            let mut map = BTreeMap::new();
            for (k, v) in fields {
                map.insert(k.clone(), default_expr_to_json(v)?);
            }
            Some(JsonVal::Obj(map))
        }
        _ => None,
    }
}

/// Descubre las funciones exportables como herramientas MCP / skills A2A en un `Program`.
pub fn discover_exported_tools(prog: &Program) -> Vec<ExportedToolSpec> {
    let mut known_structs: BTreeMap<String, Vec<FieldDecl>> = BTreeMap::new();
    collect_structs_from_program(prog, &mut known_structs);
    let known_aliases = collect_refined_type_aliases(prog, &known_structs);

    let fns: Vec<&FnDecl> = prog
        .declarations
        .iter()
        .filter_map(|d| match &d.node {
            TopLevelDecl::Fn(f) => Some(f),
            _ => None,
        })
        .collect();

    let any_explicit = fns.iter().any(|f| has_tool_annotation(&f.docs));

    let mut out = Vec::new();
    for f in fns {
        if any_explicit {
            if !has_tool_annotation(&f.docs) {
                continue;
            }
        } else if f.name == "main" || f.name.starts_with('_') {
            continue;
        }

        let mut data_params = Vec::new();
        let mut param_defaults = BTreeMap::new();
        let mut caps = Vec::new();
        let mut props = BTreeMap::new();
        let mut required = Vec::new();

        for p in &f.params {
            if is_capability_type(&p.type_expr) {
                caps.push(format_type_expr(&p.type_expr));
                continue;
            }
            data_params.push((p.name.clone(), p.type_expr.clone()));
            let mut prop_schema =
                type_expr_to_json_schema_with_aliases(&p.type_expr, &known_structs, &known_aliases);
            if let Some(ref def_expr) = p.default_value {
                param_defaults.insert(p.name.clone(), def_expr.clone());
                if let Some(def_json) = default_expr_to_json(def_expr)
                    && let JsonVal::Obj(ref mut pobj) = prop_schema
                {
                    pobj.insert("default".into(), def_json);
                }
            } else if !matches!(&p.type_expr, TypeExpr::Simple { name, .. } if name == "Option") {
                required.push(JsonVal::Str(p.name.clone()));
            }
            props.insert(p.name.clone(), prop_schema);
        }

        let mut input_obj = BTreeMap::new();
        input_obj.insert("type".into(), JsonVal::Str("object".into()));
        input_obj.insert("properties".into(), JsonVal::Obj(props));
        input_obj.insert("required".into(), JsonVal::Arr(required));
        input_obj.insert("additionalProperties".into(), JsonVal::Bool(false));
        let input_probe = JsonVal::Obj(input_obj.clone());
        let input_defs = build_struct_defs_for_schema(&input_probe, &known_structs, &known_aliases);
        if !input_defs.is_empty() {
            input_obj.insert("$defs".into(), JsonVal::Obj(input_defs));
        }

        let ret_ty = f.return_type.clone().unwrap_or(TypeExpr::Simple {
            qualifier: None,
            name: "Unit".into(),
            generics: Vec::new(),
        });
        let mut output_schema =
            type_expr_to_json_schema_with_aliases(&ret_ty, &known_structs, &known_aliases);
        let output_defs =
            build_struct_defs_for_schema(&output_schema, &known_structs, &known_aliases);
        if !output_defs.is_empty()
            && let JsonVal::Obj(ref mut oobj) = output_schema
        {
            oobj.insert("$defs".into(), JsonVal::Obj(output_defs));
        }

        out.push(ExportedToolSpec {
            name: f.name.clone(),
            description: clean_doc_description(&f.docs, &f.name),
            params: data_params,
            param_defaults,
            return_type: ret_ty,
            required_capabilities: caps,
            input_schema: JsonVal::Obj(input_obj),
            output_schema,
        });
    }
    out
}

/// Genera un A2A 1.0 Agent Card (`/.well-known/agent-card.json`) conforme a la especificación A2A 1.0.
pub fn generate_agent_card_from_program(
    prog: &Program,
    agent_name: &str,
    version: &str,
    base_url: &str,
) -> String {
    let tools = discover_exported_tools(prog);
    let ast_sha256 = canonical_ast_sha256(prog);

    let skills: Vec<JsonVal> = tools
        .iter()
        .map(|t| {
            let mut sm = BTreeMap::new();
            sm.insert("description".into(), JsonVal::Str(t.description.clone()));
            sm.insert("id".into(), JsonVal::Str(t.name.clone()));
            sm.insert("inputSchema".into(), t.input_schema.clone());
            sm.insert("name".into(), JsonVal::Str(t.name.clone()));
            sm.insert("outputSchema".into(), t.output_schema.clone());
            sm.insert(
                "requiredCapabilities".into(),
                JsonVal::Arr(
                    t.required_capabilities
                        .iter()
                        .cloned()
                        .map(JsonVal::Str)
                        .collect(),
                ),
            );
            sm.insert(
                "tags".into(),
                JsonVal::Arr(vec![
                    JsonVal::Str("nokyma".into()),
                    JsonVal::Str("mcp".into()),
                ]),
            );
            JsonVal::Obj(sm)
        })
        .collect();

    let mut caps_obj = BTreeMap::new();
    caps_obj.insert("pushNotifications".into(), JsonVal::Bool(false));
    caps_obj.insert("stateTransitionHistory".into(), JsonVal::Bool(true));
    caps_obj.insert("streaming".into(), JsonVal::Bool(true));

    let clean_url = base_url.trim_end_matches('/');
    let mut iface = BTreeMap::new();
    iface.insert("protocolBinding".into(), JsonVal::Str("JSONRPC".into()));
    iface.insert("protocolVersion".into(), JsonVal::Str("1.0".into()));
    iface.insert("url".into(), JsonVal::Str(format!("{}/a2a", clean_url)));

    let mut root = BTreeMap::new();
    root.insert("astSha256".into(), JsonVal::Str(ast_sha256));
    root.insert("capabilities".into(), JsonVal::Obj(caps_obj));
    root.insert(
        "defaultInputModes".into(),
        JsonVal::Arr(vec![
            JsonVal::Str("application/json".into()),
            JsonVal::Str("text/plain".into()),
        ]),
    );
    root.insert(
        "defaultOutputModes".into(),
        JsonVal::Arr(vec![
            JsonVal::Str("application/json".into()),
            JsonVal::Str("text/plain".into()),
        ]),
    );
    root.insert(
        "description".into(),
        JsonVal::Str(format!(
            "Auto-generated Nokyma A2A 1.0 Agent Card for '{}' ({} skills)",
            agent_name,
            skills.len()
        )),
    );
    root.insert(
        "mcpEndpoint".into(),
        JsonVal::Str(format!("{}/mcp", clean_url)),
    );
    root.insert("name".into(), JsonVal::Str(agent_name.to_string()));
    root.insert("protocolVersion".into(), JsonVal::Str("1.0".into()));
    root.insert("skills".into(), JsonVal::Arr(skills));
    root.insert(
        "supportedInterfaces".into(),
        JsonVal::Arr(vec![JsonVal::Obj(iface)]),
    );
    root.insert("url".into(), JsonVal::Str(clean_url.to_string()));
    root.insert("version".into(), JsonVal::Str(version.to_string()));
    JsonVal::Obj(root).to_canonical_string()
}

pub fn generate_agent_card_from_file(
    entry_file: &Path,
    agent_name: Option<&str>,
    version: &str,
    base_url: &str,
) -> Result<String, String> {
    let (prog, _src) = load_program_raw_no_policy(entry_file).map_err(|e| e.message)?;
    let mut checker = TypeChecker::new();
    if let Err(err) = checker.check_program(&prog) {
        return Err(err.message);
    }
    let name = agent_name.unwrap_or_else(|| {
        entry_file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("nokyma-agent")
    });
    Ok(generate_agent_card_from_program(
        &prog, name, version, base_url,
    ))
}

/// Genera código fuente `.nk` listo para compilar con los descriptores `McpTool` y el
/// despachador `mcp_dispatch_jsonrpc` + `agent_card_json()` sin esquemas JSON manuales.
pub fn generate_mcp_wrapper_nk(
    module_import_path: &str,
    prog: &Program,
    server_name: &str,
    server_version: &str,
    base_url: &str,
) -> String {
    let tools = discover_exported_tools(prog);
    let agent_card = generate_agent_card_from_program(prog, server_name, server_version, base_url);

    let mut out = String::new();
    out.push_str(
        "/// Auto-generated by `nokymac mcp-codegen` (zero-boilerplate MCP & A2A server).\n",
    );
    out.push_str("import \"std/mcp\"\n");
    out.push_str(&format!("import \"{}\"\n\n", module_import_path));

    out.push_str("fn generated_agent_card_json() -> String {\n");
    out.push_str(&format!("    return {}\n", escape_json_str(&agent_card)));
    out.push_str("}\n\n");

    out.push_str("fn generated_mcp_tools() -> List[McpTool] {\n");
    out.push_str("    return [\n");
    for (idx, t) in tools.iter().enumerate() {
        let comma = if idx + 1 < tools.len() { "," } else { "" };
        out.push_str(&format!(
            "        McpTool {{ name: {}, description: {}, input_schema_json: {} }}{}\n",
            escape_json_str(&t.name),
            escape_json_str(&t.description),
            escape_json_str(&t.input_schema.to_canonical_string()),
            comma
        ));
    }
    out.push_str("    ]\n");
    out.push_str("}\n\n");

    out.push_str("fn generated_mcp_dispatch(raw_request: String) -> String {\n");
    out.push_str("    let tools = generated_mcp_tools()\n");
    out.push_str("    let handler = (tool_name: String, args_json: String) => {\n");
    for t in &tools {
        if !t.required_capabilities.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "        if tool_name == {} {{\n",
            escape_json_str(&t.name)
        ));
        let mut call_args = Vec::new();
        for (pname, pty) in &t.params {
            let var = format!("arg_{}", pname);
            match pty {
                TypeExpr::Simple { name, .. } if name == "Int" => {
                    out.push_str(&format!(
                        "            let {} = to_int(json_get_str(args_json, {}))\n",
                        var,
                        escape_json_str(pname)
                    ));
                }
                TypeExpr::Simple { name, .. } if name == "Float" => {
                    out.push_str(&format!(
                        "            let {} = to_float(json_get_str(args_json, {}))\n",
                        var,
                        escape_json_str(pname)
                    ));
                }
                TypeExpr::Simple { name, .. } if name == "Bool" => {
                    out.push_str(&format!(
                        "            let {} = json_get_str(args_json, {}) == \"true\"\n",
                        var,
                        escape_json_str(pname)
                    ));
                }
                TypeExpr::Simple { name, .. } if name == "String" => {
                    out.push_str(&format!(
                        "            let {} = json_get_str(args_json, {})\n",
                        var,
                        escape_json_str(pname)
                    ));
                }
                TypeExpr::Simple { name, .. } => {
                    out.push_str(&format!(
                        "            let {}_raw = json_get_str(args_json, {})\n",
                        var,
                        escape_json_str(pname)
                    ));
                    out.push_str(&format!(
                        "            let {} = match json_decode[{}]({}_raw) {{\n                Result::Ok(v) => v,\n                Result::Err(err) => {{ return Result::Err(err.message) }}\n            }}\n",
                        var, name, var
                    ));
                }
                _ => {
                    out.push_str(&format!(
                        "            let {} = json_get_str(args_json, {})\n",
                        var,
                        escape_json_str(pname)
                    ));
                }
            }
            call_args.push(var);
        }
        out.push_str(&format!(
            "            let res = {}({})\n",
            t.name,
            call_args.join(", ")
        ));
        out.push_str("            return Result::Ok(json_encode(res))\n");
        out.push_str("        }\n");
    }
    out.push_str(
        "        return Result::Err(\"unknown_or_capability_gated_tool: \" + tool_name)\n",
    );
    out.push_str("    }\n");
    out.push_str(&format!(
        "    return mcp_dispatch_jsonrpc({}, {}, tools, raw_request, handler)\n",
        escape_json_str(server_name),
        escape_json_str(server_version)
    ));
    out.push_str("}\n");
    out
}

fn eval_default_expr(expr: &Expr) -> Result<Value, String> {
    match expr {
        Expr::Literal(Literal::Int(n)) => Ok(Value::Int(*n)),
        Expr::Literal(Literal::Float(f)) => Ok(Value::Float(*f)),
        Expr::Literal(Literal::Bool(b)) => Ok(Value::Bool(*b)),
        Expr::Literal(Literal::String(s)) => Ok(Value::str(s)),
        Expr::Unary { op, operand } => {
            let v = eval_default_expr(operand)?;
            match (op, v) {
                (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                (UnaryOp::Neg, Value::Int(n)) => Ok(Value::Int(-n)),
                (UnaryOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
                _ => Err("unsupported unary op in default parameter expression".into()),
            }
        }
        Expr::Binary { op, left, right } => {
            let lv = eval_default_expr(left)?;
            let rv = eval_default_expr(right)?;
            match (op, lv, rv) {
                (BinaryOp::Add, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a + b)),
                (BinaryOp::Sub, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a - b)),
                (BinaryOp::Mul, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a * b)),
                (BinaryOp::Div, Value::Int(a), Value::Int(b)) if b != 0 => Ok(Value::Int(a / b)),
                (BinaryOp::Add, Value::Float(a), Value::Float(b)) => Ok(Value::Float(a + b)),
                (BinaryOp::Add, Value::String(a), Value::String(b)) => {
                    Ok(Value::str(format!("{}{}", a, b)))
                }
                _ => Err("unsupported binary op in default parameter expression".into()),
            }
        }
        Expr::ListLiteral(items) => {
            let mut vals = Vec::with_capacity(items.len());
            for item in items {
                vals.push(eval_default_expr(item)?);
            }
            Ok(Value::list(vals))
        }
        Expr::StructInit { name, fields } => {
            let mut map = crate::runtime::vm::NkFastMap::default();
            for (k, v) in fields {
                map.insert(k.clone(), eval_default_expr(v)?);
            }
            Ok(Value::struct_val(name.clone(), map))
        }
        Expr::Path {
            type_name,
            member,
            args,
        } => {
            let mut vals = Vec::new();
            if let Some(arg_exprs) = args {
                for a in arg_exprs {
                    vals.push(eval_default_expr(a)?);
                }
            }
            Ok(Value::enum_val(type_name, member, vals))
        }
        _ => Err("unsupported default parameter expression in MCP tool".into()),
    }
}

struct ModuleMcpBackend<'a> {
    prog: &'a Program,
    tools: Vec<ExportedToolSpec>,
    limits: VmLimits,
}

impl McpToolBackend for ModuleMcpBackend<'_> {
    fn tools_array_json(&self) -> String {
        let items: Vec<JsonVal> = self
            .tools
            .iter()
            .map(|t| {
                let mut m = BTreeMap::new();
                m.insert("description".into(), JsonVal::Str(t.description.clone()));
                m.insert("inputSchema".into(), t.input_schema.clone());
                m.insert("name".into(), JsonVal::Str(t.name.clone()));
                JsonVal::Obj(m)
            })
            .collect();
        JsonVal::Arr(items).to_canonical_string()
    }

    fn call_tool(&self, id_json: &str, params: &BTreeMap<String, JsonVal>) -> String {
        let tool_name = match params.get("name") {
            Some(JsonVal::Str(s)) => s.as_str(),
            _ => {
                return format!(
                    r#"{{"jsonrpc":"2.0","id":{},"error":{{"code":-32602,"message":"Missing tool name"}}}}"#,
                    id_json
                );
            }
        };
        let Some(spec) = self.tools.iter().find(|t| t.name == tool_name) else {
            let msg = format!("Unknown tool: {}", tool_name);
            return format!(
                r#"{{"jsonrpc":"2.0","id":{},"result":{{"content":[{{"type":"text","text":{}}}],"isError":true}}}}"#,
                id_json,
                escape_json_str(&msg)
            );
        };
        if !spec.required_capabilities.is_empty() {
            let msg = format!(
                "Tool '{}' requires explicit capabilities: {}",
                tool_name,
                spec.required_capabilities.join(", ")
            );
            return format!(
                r#"{{"jsonrpc":"2.0","id":{},"result":{{"content":[{{"type":"text","text":{}}}],"isError":true}}}}"#,
                id_json,
                escape_json_str(&msg)
            );
        }
        let args_map = match params.get("arguments") {
            Some(JsonVal::Obj(m)) => m.clone(),
            _ => BTreeMap::new(),
        };
        let mut vm_args = Vec::with_capacity(spec.params.len());
        for (pname, pty) in &spec.params {
            let resolved = match args_map.get(pname) {
                Some(provided) => json_to_vm_value(self.prog, Some(provided), pty),
                None => {
                    if let Some(def_expr) = spec.param_defaults.get(pname) {
                        eval_default_expr(def_expr)
                    } else {
                        json_to_vm_value(self.prog, None, pty)
                    }
                }
            };
            match resolved {
                Ok(v) => vm_args.push(v),
                Err(e) => {
                    let msg = format!("Invalid argument '{}': {}", pname, e);
                    return format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":{{"content":[{{"type":"text","text":{}}}],"isError":true}}}}"#,
                        id_json,
                        escape_json_str(&msg)
                    );
                }
            }
        }
        let mut lowerer = lower::LoweringContext::new();
        let mut ir = lowerer.lower_program(self.prog);
        perceus::PerceusPass::transform_module(&mut ir);
        let compiled = match BytecodeCompiler::compile_module(&ir) {
            Ok(c) => c,
            Err(e) => {
                let msg = format!("Compile error: {}", e);
                return format!(
                    r#"{{"jsonrpc":"2.0","id":{},"result":{{"content":[{{"type":"text","text":{}}}],"isError":true}}}}"#,
                    id_json,
                    escape_json_str(&msg)
                );
            }
        };
        let mut vm = BytecodeVm::new(compiled).with_limits(self.limits);
        match vm.execute_function(&spec.name, vm_args) {
            Ok(val) => {
                let text = vm_value_to_json(&val).to_canonical_string();
                format!(
                    r#"{{"jsonrpc":"2.0","id":{},"result":{{"content":[{{"type":"text","text":{}}}],"isError":false}}}}"#,
                    id_json,
                    escape_json_str(&text)
                )
            }
            Err(e) => {
                let msg = format!("Runtime error: {}", e);
                format!(
                    r#"{{"jsonrpc":"2.0","id":{},"result":{{"content":[{{"type":"text","text":{}}}],"isError":true}}}}"#,
                    id_json,
                    escape_json_str(&msg)
                )
            }
        }
    }
}

/// Despacha una petición JSON-RPC 2.0 MCP directamente contra un `Program` Nokyma compilado
/// usando el motor unificado MCP `2026-07-28`.
pub fn dispatch_module_mcp_jsonrpc(
    prog: &Program,
    server_name: &str,
    server_version: &str,
    raw_line: &str,
    limits: VmLimits,
) -> Option<String> {
    let backend = ModuleMcpBackend {
        prog,
        tools: discover_exported_tools(prog),
        limits,
    };
    let info = McpServerInfo {
        name: server_name,
        version: server_version,
    };
    dispatch_mcp_jsonrpc_line(&info, &backend, raw_line)
}

fn json_to_vm_value(prog: &Program, val: Option<&JsonVal>, ty: &TypeExpr) -> Result<Value, String> {
    match ty {
        TypeExpr::Simple { name, generics, .. } => match name.as_str() {
            "Int" => match val {
                Some(JsonVal::Num(n)) => Ok(Value::Int(*n as i64)),
                _ => Err("expected integer".into()),
            },
            "Float" => match val {
                Some(JsonVal::Num(f)) => Ok(Value::Float(*f)),
                _ => Err("expected number".into()),
            },
            "Bool" => match val {
                Some(JsonVal::Bool(b)) => Ok(Value::Bool(*b)),
                _ => Err("expected boolean".into()),
            },
            "String" => match val {
                Some(JsonVal::Str(s)) => Ok(Value::str(s)),
                _ => Err("expected string".into()),
            },
            "Option" => match val {
                None | Some(JsonVal::Null) => Ok(Value::enum_val("Option", "None", Vec::new())),
                Some(inner) => {
                    let inner_ty = generics.first().ok_or("Option missing inner type")?;
                    let v = json_to_vm_value(prog, Some(inner), inner_ty)?;
                    Ok(Value::enum_val("Option", "Some", vec![v]))
                }
            },
            "List" => match val {
                Some(JsonVal::Arr(arr)) => {
                    let inner_ty = generics.first().ok_or("List missing inner type")?;
                    let mut items = Vec::with_capacity(arr.len());
                    for item in arr {
                        items.push(json_to_vm_value(prog, Some(item), inner_ty)?);
                    }
                    Ok(Value::list(items))
                }
                _ => Err("expected array".into()),
            },
            "Map" => match val {
                Some(JsonVal::Obj(obj)) => {
                    let val_ty = generics.get(1).ok_or("Map missing value type")?;
                    let mut out = crate::runtime::vm::NkFastMap::default();
                    for (k, v) in obj {
                        out.insert(k.clone(), json_to_vm_value(prog, Some(v), val_ty)?);
                    }
                    Ok(Value::map(out))
                }
                _ => Err("expected object".into()),
            },
            other => {
                for decl in &prog.declarations {
                    if let TopLevelDecl::Struct(s) = &decl.node
                        && s.name == other
                    {
                        let Some(JsonVal::Obj(obj)) = val else {
                            return Err(format!("expected JSON object for struct '{}'", other));
                        };
                        let mut fields = crate::runtime::vm::NkFastMap::default();
                        for f in &s.fields {
                            let fv = json_to_vm_value(prog, obj.get(&f.name), &f.type_expr)
                                .map_err(|e| format!("field '{}.{}': {}", other, f.name, e))?;
                            if let Some(ref pred) = f.constraint
                                && !eval_refinement_predicate(pred, &f.name, &fv)?
                            {
                                return Err(format!(
                                    "Refinement constraint violated at field '{}.{}'",
                                    other, f.name
                                ));
                            }
                            fields.insert(f.name.clone(), fv);
                        }
                        return Ok(Value::struct_val(s.name.clone(), fields));
                    }
                    if let TopLevelDecl::Type(td) = &decl.node
                        && td.name == other
                    {
                        let v = json_to_vm_value(prog, val, &td.type_expr)?;
                        if let Some(ref pred) = td.refinement
                            && !eval_refinement_predicate(pred, "self", &v)?
                        {
                            return Err(format!("Refinement '{}' violated", td.name));
                        }
                        return Ok(v);
                    }
                }
                Err(format!("unsupported direct MCP argument type '{}'", other))
            }
        },
        _ => Err("unsupported complex argument type".into()),
    }
}

fn eval_refinement_predicate(expr: &Expr, var_name: &str, val: &Value) -> Result<bool, String> {
    match eval_refinement_expr(expr, var_name, val)? {
        Value::Bool(b) => Ok(b),
        _ => Err("refinement predicate did not evaluate to Bool".into()),
    }
}

fn eval_refinement_expr(expr: &Expr, var_name: &str, val: &Value) -> Result<Value, String> {
    match expr {
        Expr::Literal(Literal::Int(n)) => Ok(Value::Int(*n)),
        Expr::Literal(Literal::Float(f)) => Ok(Value::Float(*f)),
        Expr::Literal(Literal::Bool(b)) => Ok(Value::Bool(*b)),
        Expr::Literal(Literal::String(s)) => Ok(Value::str(s)),
        Expr::Variable(n) if n == "value" || n == "self" || n == var_name => Ok(val.clone()),
        Expr::FieldAccess { base, field } if field == "length" => {
            match eval_refinement_expr(base, var_name, val)? {
                Value::String(s) => Ok(Value::Int(s.chars().count() as i64)),
                Value::List(items) => Ok(Value::Int(items.len() as i64)),
                _ => Err("cannot read .length on refinement value".into()),
            }
        }
        Expr::Call { callee, args, .. } => {
            if let Expr::Variable(fname) = &**callee
                && args.len() == 1
            {
                let arg_v = eval_refinement_expr(&args[0], var_name, val)?;
                match fname.as_str() {
                    "str_len" | "len" => match arg_v {
                        Value::String(s) => return Ok(Value::Int(s.chars().count() as i64)),
                        Value::List(items) => return Ok(Value::Int(items.len() as i64)),
                        _ => {}
                    },
                    "str_is_email" => {
                        if let Value::String(s) = arg_v {
                            let ok = s.contains('@')
                                && s.split('@').nth(1).is_some_and(|d| d.contains('.'));
                            return Ok(Value::Bool(ok));
                        }
                    }
                    _ => {}
                }
            }
            Err("unsupported function call in MCP refinement predicate".into())
        }
        Expr::Unary { op, operand } => {
            let v = eval_refinement_expr(operand, var_name, val)?;
            match (op, v) {
                (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                (UnaryOp::Neg, Value::Int(n)) => Ok(Value::Int(-n)),
                (UnaryOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
                _ => Err("invalid unary op in refinement predicate".into()),
            }
        }
        Expr::Binary { op, left, right } => {
            if matches!(op, BinaryOp::And) {
                let lv = eval_refinement_predicate(left, var_name, val)?;
                if !lv {
                    return Ok(Value::Bool(false));
                }
                return Ok(Value::Bool(eval_refinement_predicate(
                    right, var_name, val,
                )?));
            }
            if matches!(op, BinaryOp::Or) {
                let lv = eval_refinement_predicate(left, var_name, val)?;
                if lv {
                    return Ok(Value::Bool(true));
                }
                return Ok(Value::Bool(eval_refinement_predicate(
                    right, var_name, val,
                )?));
            }
            let lv = eval_refinement_expr(left, var_name, val)?;
            let rv = eval_refinement_expr(right, var_name, val)?;
            match (op, lv, rv) {
                (BinaryOp::Eq, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a == b)),
                (BinaryOp::Neq, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a != b)),
                (BinaryOp::Lt, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a < b)),
                (BinaryOp::Gt, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a > b)),
                (BinaryOp::Lte, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a <= b)),
                (BinaryOp::Gte, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a >= b)),
                (BinaryOp::Add, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a + b)),
                (BinaryOp::Sub, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a - b)),
                (BinaryOp::Mul, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a * b)),
                (BinaryOp::Div, Value::Int(a), Value::Int(b)) if b != 0 => Ok(Value::Int(a / b)),
                (BinaryOp::Mod, Value::Int(a), Value::Int(b)) if b != 0 => Ok(Value::Int(a % b)),
                (BinaryOp::Eq, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a == b)),
                (BinaryOp::Neq, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a != b)),
                (BinaryOp::Lt, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a < b)),
                (BinaryOp::Gt, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a > b)),
                (BinaryOp::Lte, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a <= b)),
                (BinaryOp::Gte, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a >= b)),
                (BinaryOp::Eq, Value::String(a), Value::String(b)) => Ok(Value::Bool(a == b)),
                (BinaryOp::Neq, Value::String(a), Value::String(b)) => Ok(Value::Bool(a != b)),
                (BinaryOp::Eq, Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a == b)),
                (BinaryOp::Neq, Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a != b)),
                _ => Err("unsupported binary operation in refinement predicate".into()),
            }
        }
        _ => Err("unsupported expression in refinement predicate".into()),
    }
}

fn vm_value_to_json(val: &Value) -> JsonVal {
    match val {
        Value::Unit => JsonVal::Null,
        Value::Int(n) => JsonVal::Num(*n as f64),
        Value::Float(f) => JsonVal::Num(*f),
        Value::Bool(b) => JsonVal::Bool(*b),
        Value::String(s) => JsonVal::Str(s.as_ref().clone()),
        Value::List(items) => JsonVal::Arr(items.iter().map(vm_value_to_json).collect()),
        Value::Map(m) => {
            let mut obj = BTreeMap::new();
            for (k, v) in m.iter() {
                obj.insert(k.clone(), vm_value_to_json(v));
            }
            JsonVal::Obj(obj)
        }
        Value::Struct(s) => {
            let mut obj = BTreeMap::new();
            for (k, v) in &s.fields {
                obj.insert(k.clone(), vm_value_to_json(v));
            }
            JsonVal::Obj(obj)
        }
        Value::Enum(e) => {
            if e.args.is_empty() {
                JsonVal::Str(e.variant.clone())
            } else {
                let mut obj = BTreeMap::new();
                obj.insert("variant".into(), JsonVal::Str(e.variant.clone()));
                obj.insert(
                    "args".into(),
                    JsonVal::Arr(e.args.iter().map(vm_value_to_json).collect()),
                );
                JsonVal::Obj(obj)
            }
        }
        other => JsonVal::Str(format!("{:?}", other)),
    }
}

/// Inicia un servidor MCP JSON-RPC 2.0 sobre `stdio` exponiendo un módulo `.nk` anotado.
pub fn run_module_mcp_stdio(
    entry_file: &Path,
    server_name: Option<&str>,
    server_version: &str,
    limits: VmLimits,
) -> Result<(), String> {
    let (prog, _src) = load_program_raw_no_policy(entry_file).map_err(|e| e.message)?;
    let mut checker = TypeChecker::new();
    if let Err(err) = checker.check_program(&prog) {
        return Err(err.message);
    }
    let name = server_name.unwrap_or_else(|| {
        entry_file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("nokyma-mcp")
    });
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("Error leyendo stdin: {}", e))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) =
            dispatch_module_mcp_jsonrpc(&prog, name, server_version, trimmed, limits)
        {
            writeln!(out, "{}", resp).map_err(|e| format!("Error escribiendo stdout: {}", e))?;
            out.flush()
                .map_err(|e| format!("Error vaciando stdout: {}", e))?;
        }
    }
    Ok(())
}
