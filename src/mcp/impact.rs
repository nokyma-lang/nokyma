//! Phase 37 (v1.5-a): Surgical Code Modification for Agents
//! - `#192`: `nokymac impact <file.nk> --symbol <name> --json` & MCP `nokyma_impact`
//! - `#193`: Atomic `nokyma_apply_edit` & CLI `nokymac patch` (`patch + check + test + contract diff` + rollback)

use crate::frontend::ast::{Block, Expr, Program, Statement, TopLevelDecl, TypeExpr};
use crate::frontend::loader::load_program_raw_no_policy;
use crate::mcp::introspect::inspect_program;
use crate::pkg::{diff_contracts, emit_contract_from_program};
use crate::semantic::typecheck::TypeChecker;
use crate::stdlib::json::escape_json_str;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ImpactReport {
    pub symbol: String,
    pub kind: String,
    pub direct_callers: Vec<String>,
    pub transitive_callers: Vec<String>,
    pub dependent_types: Vec<String>,
    pub affected_tests: Vec<String>,
    pub capabilities: Vec<String>,
    pub contract_surface: bool,
    pub blast_radius: usize,
}

impl ImpactReport {
    pub fn to_json(&self) -> String {
        let arr = |v: &[String]| {
            v.iter()
                .map(|s| escape_json_str(s))
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            "{{\"affected_tests\":[{}],\"blast_radius\":{},\"capabilities\":[{}],\"contract_surface\":{},\"dependent_types\":[{}],\"direct_callers\":[{}],\"kind\":{},\"symbol\":{},\"transitive_callers\":[{}]}}",
            arr(&self.affected_tests),
            self.blast_radius,
            arr(&self.capabilities),
            self.contract_surface,
            arr(&self.dependent_types),
            arr(&self.direct_callers),
            escape_json_str(&self.kind),
            escape_json_str(&self.symbol),
            arr(&self.transitive_callers),
        )
    }
}

fn collect_type_refs(ty: &TypeExpr, out: &mut BTreeSet<String>) {
    match ty {
        TypeExpr::Simple { name, generics, .. } => {
            out.insert(name.clone());
            for g in generics {
                collect_type_refs(g, out);
            }
        }
        TypeExpr::Sum(variants) => {
            for v in variants {
                for p in &v.parameters {
                    collect_type_refs(p, out);
                }
            }
        }
        TypeExpr::Product(fields) => {
            for f in fields {
                collect_type_refs(&f.type_expr, out);
            }
        }
        TypeExpr::Channel(inner) => collect_type_refs(inner, out),
        TypeExpr::Fn { params, ret } => {
            for p in params {
                collect_type_refs(p, out);
            }
            collect_type_refs(ret, out);
        }
    }
}

fn collect_expr_refs(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Variable(name) => {
            out.insert(name.clone());
        }
        Expr::Call {
            callee,
            type_args,
            args,
        } => {
            collect_expr_refs(callee, out);
            for t in type_args {
                collect_type_refs(t, out);
            }
            for a in args {
                collect_expr_refs(a, out);
            }
        }
        Expr::FieldAccess { base, .. } => collect_expr_refs(base, out),
        Expr::Pipeline { left, right } => {
            collect_expr_refs(left, out);
            collect_expr_refs(right, out);
        }
        Expr::Match { target, arms } => {
            collect_expr_refs(target, out);
            for arm in arms {
                collect_expr_refs(&arm.body, out);
            }
        }
        Expr::Binary { left, right, .. } => {
            collect_expr_refs(left, out);
            collect_expr_refs(right, out);
        }
        Expr::Unary { operand, .. } => collect_expr_refs(operand, out),
        Expr::Block(b) => collect_block_refs(b, out),
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr_refs(condition, out);
            collect_block_refs(then_branch, out);
            if let Some(eb) = else_branch {
                collect_block_refs(eb, out);
            }
        }
        Expr::Tuple(items) | Expr::ListLiteral(items) => {
            for it in items {
                collect_expr_refs(it, out);
            }
        }
        Expr::Index { base, index } => {
            collect_expr_refs(base, out);
            collect_expr_refs(index, out);
        }
        Expr::StructInit { name, fields } => {
            out.insert(name.clone());
            for (_, v) in fields {
                collect_expr_refs(v, out);
            }
        }
        Expr::StructUpdate { base, updates } => {
            collect_expr_refs(base, out);
            for (_, v) in updates {
                collect_expr_refs(v, out);
            }
        }
        Expr::Path {
            type_name, args, ..
        } => {
            out.insert(type_name.clone());
            if let Some(arg_list) = args {
                for a in arg_list {
                    collect_expr_refs(a, out);
                }
            }
        }
        Expr::Try(inner) => collect_expr_refs(inner, out),
        Expr::Lambda { params, body } => {
            for p in params {
                collect_type_refs(&p.type_expr, out);
            }
            collect_expr_refs(body, out);
        }
        Expr::NamedArg { value, .. } => collect_expr_refs(value, out),
        Expr::Literal(_) => {}
    }
}

fn collect_stmt_refs(stmt: &Statement, out: &mut BTreeSet<String>) {
    match stmt {
        Statement::Let {
            type_expr, value, ..
        }
        | Statement::LetTuple {
            type_expr, value, ..
        } => {
            if let Some(t) = type_expr {
                collect_type_refs(t, out);
            }
            collect_expr_refs(value, out);
        }
        Statement::Assignment { value, .. } => collect_expr_refs(value, out),
        Statement::IndexAssignment { index, value, .. } => {
            collect_expr_refs(index, out);
            collect_expr_refs(value, out);
        }
        Statement::Expr(e) => collect_expr_refs(e, out),
        Statement::Return(opt) => {
            if let Some(e) = opt {
                collect_expr_refs(e, out);
            }
        }
        Statement::While { condition, body } => {
            collect_expr_refs(condition, out);
            collect_block_refs(body, out);
        }
        Statement::For { iter, body, .. } => {
            match iter {
                crate::frontend::ast::ForIter::Expr(e) => collect_expr_refs(e, out),
                crate::frontend::ast::ForIter::Range { start, end, .. } => {
                    collect_expr_refs(start, out);
                    collect_expr_refs(end, out);
                }
            }
            collect_block_refs(body, out);
        }
        Statement::Spawn(e) => collect_expr_refs(e, out),
        Statement::Sync(b) => collect_block_refs(b, out),
        Statement::Break | Statement::Continue => {}
    }
}

fn collect_block_refs(block: &Block, out: &mut BTreeSet<String>) {
    for s in &block.statements {
        collect_stmt_refs(&s.node, out);
    }
}

/// Computes the deterministic blast radius (callers, dependent types, affected tests,
/// capabilities, and contract surface) of modifying `symbol` across a loaded `Program`.
pub fn analyze_symbol_impact(prog: &Program, module_name: &str, symbol: &str) -> ImpactReport {
    let manifest = inspect_program(module_name, prog);
    let mut kind = "unknown".to_string();
    let mut fn_refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut test_refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut dependent_types: BTreeSet<String> = BTreeSet::new();

    for decl in &prog.declarations {
        match &decl.node {
            TopLevelDecl::Fn(f) => {
                if f.name == symbol {
                    kind = "fn".into();
                }
                let mut refs = BTreeSet::new();
                for p in &f.params {
                    collect_type_refs(&p.type_expr, &mut refs);
                }
                if let Some(rt) = &f.return_type {
                    collect_type_refs(rt, &mut refs);
                }
                for clause in &f.contracts {
                    match clause {
                        crate::frontend::ast::ContractClause::Requires(e)
                        | crate::frontend::ast::ContractClause::Ensures(e) => {
                            collect_expr_refs(e, &mut refs);
                        }
                    }
                }
                collect_block_refs(&f.body, &mut refs);
                refs.remove(&f.name);
                fn_refs.insert(f.name.clone(), refs);
            }
            TopLevelDecl::Task(t) => {
                if t.name == symbol {
                    kind = "task".into();
                }
                let mut refs = BTreeSet::new();
                for p in &t.params {
                    collect_type_refs(&p.type_expr, &mut refs);
                }
                collect_block_refs(&t.body, &mut refs);
                refs.remove(&t.name);
                fn_refs.insert(t.name.clone(), refs);
            }
            TopLevelDecl::Struct(s) => {
                if s.name == symbol {
                    kind = "struct".into();
                }
                let mut refs = BTreeSet::new();
                for f in &s.fields {
                    collect_type_refs(&f.type_expr, &mut refs);
                }
                if refs.contains(symbol) && s.name != symbol {
                    dependent_types.insert(s.name.clone());
                }
            }
            TopLevelDecl::Type(td) => {
                if td.name == symbol {
                    kind = "type".into();
                }
                let mut refs = BTreeSet::new();
                collect_type_refs(&td.type_expr, &mut refs);
                if let Some(r) = &td.refinement {
                    collect_expr_refs(r, &mut refs);
                }
                if refs.contains(symbol) && td.name != symbol {
                    dependent_types.insert(td.name.clone());
                }
            }
            TopLevelDecl::Interface(id) => {
                if id.name == symbol {
                    kind = "interface".into();
                }
                let mut refs = BTreeSet::new();
                for m in &id.methods {
                    for p in &m.params {
                        collect_type_refs(&p.type_expr, &mut refs);
                    }
                    if let Some(rt) = &m.return_type {
                        collect_type_refs(rt, &mut refs);
                    }
                }
                if refs.contains(symbol) && id.name != symbol {
                    dependent_types.insert(id.name.clone());
                }
            }
            TopLevelDecl::Test(td) => {
                let mut refs = BTreeSet::new();
                collect_block_refs(&td.body, &mut refs);
                test_refs.insert(td.name.clone(), refs);
            }
            TopLevelDecl::Impl(imp) => {
                let mut refs = BTreeSet::new();
                for m in &imp.methods {
                    collect_block_refs(&m.body, &mut refs);
                }
                let iface_match = imp
                    .interface_name
                    .as_deref()
                    .map(|s| s == symbol)
                    .unwrap_or(false);
                if refs.contains(symbol) || iface_match || imp.target_type == symbol {
                    let label = match &imp.interface_name {
                        Some(iface) => format!("impl {} for {}", iface, imp.target_type),
                        None => format!("impl {}", imp.target_type),
                    };
                    dependent_types.insert(label);
                }
            }
            TopLevelDecl::Import(_) => {}
        }
    }

    // Reverse graph: callee -> callers
    let mut rev_callers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (caller, callees) in &fn_refs {
        for callee in callees {
            rev_callers
                .entry(callee.clone())
                .or_default()
                .insert(caller.clone());
        }
    }

    let direct_set: BTreeSet<String> = rev_callers.get(symbol).cloned().unwrap_or_default();

    // BFS for transitive callers
    let mut transitive_set: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = direct_set.iter().cloned().collect();
    while let Some(cur) = queue.pop_front() {
        if let Some(nexts) = rev_callers.get(&cur) {
            for n in nexts {
                if n != symbol && !direct_set.contains(n) && transitive_set.insert(n.clone()) {
                    queue.push_back(n.clone());
                }
            }
        }
    }

    // Affected tests: reference symbol, any direct/transitive caller, or any dependent type
    let mut impacted_syms: BTreeSet<String> = BTreeSet::new();
    impacted_syms.insert(symbol.to_string());
    impacted_syms.extend(direct_set.iter().cloned());
    impacted_syms.extend(transitive_set.iter().cloned());
    impacted_syms.extend(dependent_types.iter().cloned());

    let mut affected_tests: Vec<String> = Vec::new();
    for (tname, trefs) in &test_refs {
        if trefs.iter().any(|r| impacted_syms.contains(r)) {
            affected_tests.push(tname.clone());
        }
    }

    // Capabilities touched by symbol or its callers
    let mut caps: BTreeSet<String> = BTreeSet::new();
    for fs in &manifest.functions {
        if impacted_syms.contains(&fs.name) {
            for c in &fs.capabilities {
                caps.insert(c.clone());
            }
        }
    }

    let contract_surface = kind != "unknown" && !symbol.starts_with('_');
    let blast_radius = direct_set.len() + transitive_set.len() + dependent_types.len();

    ImpactReport {
        symbol: symbol.to_string(),
        kind,
        direct_callers: direct_set.into_iter().collect(),
        transitive_callers: transitive_set.into_iter().collect(),
        dependent_types: dependent_types.into_iter().collect(),
        affected_tests,
        capabilities: caps.into_iter().collect(),
        contract_surface,
        blast_radius,
    }
}

#[derive(Debug, Clone)]
pub struct AtomicEditSpec {
    pub old_text: Option<String>,
    pub new_text: String,
    pub start_line: Option<usize>,
    pub end_line: Option<usize>,
    pub allow_breaking: bool,
    pub rollback_on_error: bool,
}

#[derive(Debug, Clone)]
pub struct AtomicEditReport {
    pub ok: bool,
    pub rolled_back: bool,
    pub phase: String,
    pub message: String,
    pub breaking_changes: Vec<String>,
    pub tests_passed: usize,
    pub tests_failed: usize,
}

impl AtomicEditReport {
    pub fn to_json(&self) -> String {
        let br: Vec<String> = self
            .breaking_changes
            .iter()
            .map(|s| escape_json_str(s))
            .collect();
        format!(
            "{{\"breaking_changes\":[{}],\"message\":{},\"ok\":{},\"phase\":{},\"rolled_back\":{},\"tests_failed\":{},\"tests_passed\":{}}}",
            br.join(","),
            escape_json_str(&self.message),
            self.ok,
            escape_json_str(&self.phase),
            self.rolled_back,
            self.tests_failed,
            self.tests_passed
        )
    }
}

/// Applies a surgical edit to `path`, verifies `parse + typecheck + contract diff + tests`
/// atomically in one turn, and rolls back the file if any gate fails (unless disabled).
pub fn apply_atomic_edit(path: &Path, spec: &AtomicEditSpec) -> AtomicEditReport {
    let original = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            return AtomicEditReport {
                ok: false,
                rolled_back: false,
                phase: "read".into(),
                message: format!("Failed to read '{}': {}", path.display(), e),
                breaking_changes: Vec::new(),
                tests_passed: 0,
                tests_failed: 0,
            };
        }
    };

    let module_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("module.nk");

    // Capture baseline contract if the original file currently compiles cleanly
    let old_contract = load_program_raw_no_policy(path)
        .ok()
        .and_then(|(p, _)| emit_contract_from_program(module_name, &p, None).ok());

    // Compute patched source
    let patched = if let Some(ref old_sub) = spec.old_text {
        let count = original.matches(old_sub.as_str()).count();
        if count == 0 {
            return AtomicEditReport {
                ok: false,
                rolled_back: false,
                phase: "patch".into(),
                message: "old_text not found in target file".into(),
                breaking_changes: Vec::new(),
                tests_passed: 0,
                tests_failed: 0,
            };
        }
        if count > 1 {
            return AtomicEditReport {
                ok: false,
                rolled_back: false,
                phase: "patch".into(),
                message: format!("old_text matched {} times (must be unique)", count),
                breaking_changes: Vec::new(),
                tests_passed: 0,
                tests_failed: 0,
            };
        }
        original.replacen(old_sub.as_str(), &spec.new_text, 1)
    } else if let (Some(s_line), Some(e_line)) = (spec.start_line, spec.end_line) {
        let lines: Vec<&str> = original.lines().collect();
        if s_line == 0 || e_line < s_line || e_line > lines.len() {
            return AtomicEditReport {
                ok: false,
                rolled_back: false,
                phase: "patch".into(),
                message: format!(
                    "Invalid line range {}..={} (file has {} lines)",
                    s_line,
                    e_line,
                    lines.len()
                ),
                breaking_changes: Vec::new(),
                tests_passed: 0,
                tests_failed: 0,
            };
        }
        let mut out_lines: Vec<String> = Vec::new();
        for l in &lines[..s_line - 1] {
            out_lines.push((*l).to_string());
        }
        out_lines.push(spec.new_text.clone());
        for l in &lines[e_line..] {
            out_lines.push((*l).to_string());
        }
        let mut joined = out_lines.join("\n");
        if original.ends_with('\n') && !joined.ends_with('\n') {
            joined.push('\n');
        }
        joined
    } else {
        return AtomicEditReport {
            ok: false,
            rolled_back: false,
            phase: "patch".into(),
            message: "Provide either old_text or start_line+end_line".into(),
            breaking_changes: Vec::new(),
            tests_passed: 0,
            tests_failed: 0,
        };
    };

    if let Err(e) = std::fs::write(path, &patched) {
        return AtomicEditReport {
            ok: false,
            rolled_back: false,
            phase: "write".into(),
            message: format!("Failed to write '{}': {}", path.display(), e),
            breaking_changes: Vec::new(),
            tests_passed: 0,
            tests_failed: 0,
        };
    }

    let rollback = |phase: &str,
                    msg: String,
                    breaking: Vec<String>,
                    passed: usize,
                    failed: usize|
     -> AtomicEditReport {
        let mut rolled_back = false;
        if spec.rollback_on_error && std::fs::write(path, &original).is_ok() {
            rolled_back = true;
        }
        AtomicEditReport {
            ok: false,
            rolled_back,
            phase: phase.into(),
            message: msg,
            breaking_changes: breaking,
            tests_passed: passed,
            tests_failed: failed,
        }
    };

    // 1. Parse + Load
    let (new_prog, _) = match load_program_raw_no_policy(path) {
        Ok(p) => p,
        Err(e) => return rollback("parse", e.message, Vec::new(), 0, 0),
    };

    // 2. Typecheck
    let mut checker = TypeChecker::new();
    if let Err(e) = checker.check_program(&new_prog) {
        return rollback("typecheck", e.message, Vec::new(), 0, 0);
    }

    // 3. Contract diff check
    if let Some(ref old_c) = old_contract
        && let Ok(new_c) = emit_contract_from_program(module_name, &new_prog, None)
    {
        let diff = diff_contracts(old_c, &new_c);
        if !spec.allow_breaking && !diff.breaking.is_empty() {
            let br: Vec<String> = diff
                .breaking
                .iter()
                .map(|c| format!("{}: {} ({})", c.kind, c.symbol, c.detail))
                .collect();
            return rollback(
                "contract_diff",
                format!(
                    "Rejected {} breaking contract change(s); set allow_breaking=true to override",
                    br.len()
                ),
                br,
                0,
                0,
            );
        }
    }

    // 4. Execute native test blocks
    let test_report = match crate::test_runner::run_tests(&[path.to_path_buf()], None) {
        Ok(r) => r,
        Err(e) => return rollback("test", e, Vec::new(), 0, 1),
    };
    let passed = test_report.passed;
    let failed = test_report.failed;
    if failed > 0 {
        let first_err = test_report
            .cases
            .iter()
            .find(|c| !c.passed)
            .and_then(|c| c.error.clone())
            .unwrap_or_else(|| "test failed".into());
        return rollback("test", first_err, Vec::new(), passed, failed);
    }

    AtomicEditReport {
        ok: true,
        rolled_back: false,
        phase: "verified".into(),
        message: format!(
            "Edit applied and verified (check ok, contract compatible, {} test(s) passed)",
            passed
        ),
        breaking_changes: Vec::new(),
        tests_passed: passed,
        tests_failed: 0,
    }
}
