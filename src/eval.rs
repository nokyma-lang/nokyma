//! Reproducible evaluation runner for **Nokyma Gym** (`nokymac eval`, Phase 57 `#242`).
//!
//! Reads a JSONL task suite (default: `evals/gym/tasks.jsonl`), runs each task through the
//! full Nokyma frontend (`lexer` -> `parser` -> `TypeChecker`) and optional Bytecode VM
//! execution with deterministic `VmLimits`, and emits reproducible JSONL + Markdown scorecards.

use crate::frontend::{lexer, parser};
use crate::ir::{lower, perceus};
use crate::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use crate::runtime::vm::VmLimits;
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{JsonVal, parse_json_str};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct GymTask {
    pub id: String,
    pub category: String,
    pub title: String,
    pub prompt: String,
    pub oracle_kind: String, // "check_and_run" | "expect_check_error" | "expect_run_error"
    pub expected_error_substr: Option<String>,
    pub reference_nk: String,
    pub python_loc: usize,
}

#[derive(Debug, Clone)]
pub struct GymTaskResult {
    pub id: String,
    pub category: String,
    pub oracle_kind: String,
    pub passed: bool,
    pub check_ok: bool,
    pub run_ok: Option<bool>,
    pub elapsed_ms: f64,
    pub token_count: usize,
    pub nokyma_loc: usize,
    pub python_loc: usize,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct GymCategoryStats {
    pub total: usize,
    pub passed: usize,
    pub total_tokens: usize,
    pub total_ms: f64,
}

#[derive(Debug, Clone)]
pub struct GymScorecard {
    pub suite_path: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub security_total: usize,
    pub security_passed: usize,
    pub total_elapsed_ms: f64,
    pub categories: BTreeMap<String, GymCategoryStats>,
    pub results: Vec<GymTaskResult>,
}

impl GymTaskResult {
    pub fn to_json_line(&self) -> String {
        let mut m = BTreeMap::new();
        m.insert("id".into(), JsonVal::Str(self.id.clone()));
        m.insert("category".into(), JsonVal::Str(self.category.clone()));
        m.insert("oracle_kind".into(), JsonVal::Str(self.oracle_kind.clone()));
        m.insert("passed".into(), JsonVal::Bool(self.passed));
        m.insert("check_ok".into(), JsonVal::Bool(self.check_ok));
        if let Some(ro) = self.run_ok {
            m.insert("run_ok".into(), JsonVal::Bool(ro));
        }
        m.insert(
            "elapsed_ms".into(),
            JsonVal::Num((self.elapsed_ms * 100.0).round() / 100.0),
        );
        m.insert("token_count".into(), JsonVal::Num(self.token_count as f64));
        m.insert("nokyma_loc".into(), JsonVal::Num(self.nokyma_loc as f64));
        m.insert("python_loc".into(), JsonVal::Num(self.python_loc as f64));
        m.insert("detail".into(), JsonVal::Str(self.detail.clone()));
        JsonVal::Obj(m).to_canonical_string()
    }
}

impl GymScorecard {
    pub fn to_summary_json(&self) -> String {
        let mut root = BTreeMap::new();
        root.insert("ok".into(), JsonVal::Bool(self.failed == 0));
        root.insert("suite".into(), JsonVal::Str(self.suite_path.clone()));
        root.insert("total".into(), JsonVal::Num(self.total as f64));
        root.insert("passed".into(), JsonVal::Num(self.passed as f64));
        root.insert("failed".into(), JsonVal::Num(self.failed as f64));
        let pass_rate = if self.total > 0 {
            (self.passed as f64) * 100.0 / (self.total as f64)
        } else {
            0.0
        };
        root.insert(
            "pass_rate_pct".into(),
            JsonVal::Num((pass_rate * 100.0).round() / 100.0),
        );
        root.insert(
            "security_total".into(),
            JsonVal::Num(self.security_total as f64),
        );
        root.insert(
            "security_passed".into(),
            JsonVal::Num(self.security_passed as f64),
        );
        root.insert(
            "total_elapsed_ms".into(),
            JsonVal::Num((self.total_elapsed_ms * 100.0).round() / 100.0),
        );
        let mut cats = BTreeMap::new();
        for (cat, st) in &self.categories {
            let mut cm = BTreeMap::new();
            cm.insert("total".into(), JsonVal::Num(st.total as f64));
            cm.insert("passed".into(), JsonVal::Num(st.passed as f64));
            cm.insert("total_tokens".into(), JsonVal::Num(st.total_tokens as f64));
            cm.insert(
                "total_ms".into(),
                JsonVal::Num((st.total_ms * 100.0).round() / 100.0),
            );
            cats.insert(cat.clone(), JsonVal::Obj(cm));
        }
        root.insert("categories".into(), JsonVal::Obj(cats));
        JsonVal::Obj(root).to_canonical_string()
    }

    pub fn to_jsonl(&self) -> String {
        let mut out = String::new();
        for r in &self.results {
            out.push_str(&r.to_json_line());
            out.push('\n');
        }
        out
    }

    pub fn to_markdown(&self) -> String {
        let pass_pct = if self.total > 0 {
            (self.passed as f64) * 100.0 / (self.total as f64)
        } else {
            0.0
        };
        let sec_pct = if self.security_total > 0 {
            (self.security_passed as f64) * 100.0 / (self.security_total as f64)
        } else {
            100.0
        };
        let mut md = String::new();
        md.push_str("# Nokyma Gym Evaluation Scorecard\n\n");
        md.push_str(&format!(
            "- **Suite**: `{}`\n- **Overall**: **{}/{} ({:.1}%)** in `{:.1} ms`\n- **Adversarial Security Oracles**: **{}/{} ({:.1}%)**\n\n",
            self.suite_path,
            self.passed,
            self.total,
            pass_pct,
            self.total_elapsed_ms,
            self.security_passed,
            self.security_total,
            sec_pct
        ));
        md.push_str("| Category | Passed | Total | Pass Rate | Avg Tokens | Elapsed (ms) |\n");
        md.push_str("| :--- | :---: | :---: | :---: | :---: | :---: |\n");
        for (cat, st) in &self.categories {
            let pct = if st.total > 0 {
                (st.passed as f64) * 100.0 / (st.total as f64)
            } else {
                0.0
            };
            let avg_tok = st.total_tokens.checked_div(st.total).unwrap_or(0);
            md.push_str(&format!(
                "| `{}` | {} | {} | {:.1}% | {} | {:.1} |\n",
                cat, st.passed, st.total, pct, avg_tok, st.total_ms
            ));
        }
        let failures: Vec<&GymTaskResult> = self.results.iter().filter(|r| !r.passed).collect();
        if !failures.is_empty() {
            md.push_str("\n## Failed Tasks\n\n");
            for f in failures {
                md.push_str(&format!(
                    "- `{}` (`{}` / `{}`): {}\n",
                    f.id, f.category, f.oracle_kind, f.detail
                ));
            }
        }
        md
    }
}

fn jstr(m: &BTreeMap<String, JsonVal>, key: &str) -> Option<String> {
    match m.get(key) {
        Some(JsonVal::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn jusize(m: &BTreeMap<String, JsonVal>, key: &str) -> Option<usize> {
    match m.get(key) {
        Some(JsonVal::Num(n)) if *n >= 0.0 => Some(*n as usize),
        _ => None,
    }
}

pub fn load_gym_tasks(path: &Path) -> Result<Vec<GymTask>, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read gym suite '{}': {}", path.display(), e))?;
    let mut tasks = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parsed = parse_json_str(trimmed).map_err(|e| {
            format!(
                "Invalid JSON on line {} of {}: {}",
                idx + 1,
                path.display(),
                e
            )
        })?;
        let JsonVal::Obj(m) = parsed else {
            return Err(format!("Line {} must be a JSON object", idx + 1));
        };
        let id = jstr(&m, "id").ok_or_else(|| format!("Line {} missing 'id'", idx + 1))?;
        let category =
            jstr(&m, "category").ok_or_else(|| format!("Task '{}' missing 'category'", id))?;
        let title = jstr(&m, "title").unwrap_or_else(|| id.clone());
        let prompt = jstr(&m, "prompt").unwrap_or_default();
        let oracle_kind = jstr(&m, "oracle_kind").unwrap_or_else(|| "check_and_run".to_string());
        let expected_error_substr = jstr(&m, "expected_error_substr");
        let reference_nk = jstr(&m, "reference_nk")
            .ok_or_else(|| format!("Task '{}' missing 'reference_nk'", id))?;
        let python_loc = jusize(&m, "python_loc").unwrap_or(5);
        tasks.push(GymTask {
            id,
            category,
            title,
            prompt,
            oracle_kind,
            expected_error_substr,
            reference_nk,
            python_loc,
        });
    }
    Ok(tasks)
}

fn evaluate_single_task(task: &GymTask, max_steps: usize) -> GymTaskResult {
    let t0 = Instant::now();
    let nokyma_loc = task
        .reference_nk
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();

    let tokens = match lexer::tokenize(&task.reference_nk) {
        Ok(t) => t,
        Err((msg, _)) => {
            let passed = task.oracle_kind == "expect_check_error"
                && task
                    .expected_error_substr
                    .as_ref()
                    .is_none_or(|sub| msg.contains(sub));
            return GymTaskResult {
                id: task.id.clone(),
                category: task.category.clone(),
                oracle_kind: task.oracle_kind.clone(),
                passed,
                check_ok: false,
                run_ok: None,
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                token_count: 0,
                nokyma_loc,
                python_loc: task.python_loc,
                detail: format!("lex error: {}", msg),
            };
        }
    };
    let token_count = tokens.len();

    let prog = match parser::Parser::new(tokens).parse_program() {
        Ok(p) => p,
        Err(e) => {
            let passed = task.oracle_kind == "expect_check_error"
                && task
                    .expected_error_substr
                    .as_ref()
                    .is_none_or(|sub| e.message.contains(sub));
            return GymTaskResult {
                id: task.id.clone(),
                category: task.category.clone(),
                oracle_kind: task.oracle_kind.clone(),
                passed,
                check_ok: false,
                run_ok: None,
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                token_count,
                nokyma_loc,
                python_loc: task.python_loc,
                detail: format!("parse error: {}", e.message),
            };
        }
    };

    // Check import path confinement if task has top-level `import` declarations
    let mut has_imports = false;
    for decl in &prog.declarations {
        if let crate::frontend::ast::TopLevelDecl::Import(p) = &decl.node {
            has_imports = true;
            if p.starts_with('/') || p.contains("..") || !p.ends_with(".nk") {
                let msg = format!("NK0203 import confinement rejected '{}'", p);
                let passed = task.oracle_kind == "expect_check_error"
                    && task
                        .expected_error_substr
                        .as_ref()
                        .is_none_or(|sub| msg.contains(sub));
                return GymTaskResult {
                    id: task.id.clone(),
                    category: task.category.clone(),
                    oracle_kind: task.oracle_kind.clone(),
                    passed,
                    check_ok: false,
                    run_ok: None,
                    elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    token_count,
                    nokyma_loc,
                    python_loc: task.python_loc,
                    detail: msg,
                };
            }
        }
    }

    let prog = if has_imports {
        match crate::frontend::loader::load_program_from_source(&task.reference_nk, &task.id) {
            Ok(loaded) => loaded,
            Err(le) => {
                let msg = format!("load error ({}): {}", le.phase, le.message);
                let passed = task.oracle_kind == "expect_check_error"
                    && task
                        .expected_error_substr
                        .as_ref()
                        .is_none_or(|sub| msg.contains(sub));
                return GymTaskResult {
                    id: task.id.clone(),
                    category: task.category.clone(),
                    oracle_kind: task.oracle_kind.clone(),
                    passed,
                    check_ok: false,
                    run_ok: None,
                    elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    token_count,
                    nokyma_loc,
                    python_loc: task.python_loc,
                    detail: msg,
                };
            }
        }
    } else {
        prog
    };

    if let Err(err) = TypeChecker::new().check_program(&prog) {
        let passed = task.oracle_kind == "expect_check_error"
            && task
                .expected_error_substr
                .as_ref()
                .is_none_or(|sub| err.message.contains(sub));
        return GymTaskResult {
            id: task.id.clone(),
            category: task.category.clone(),
            oracle_kind: task.oracle_kind.clone(),
            passed,
            check_ok: false,
            run_ok: None,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
            token_count,
            nokyma_loc,
            python_loc: task.python_loc,
            detail: format!("typecheck error: {}", err.message),
        };
    }

    if task.oracle_kind == "expect_check_error" {
        return GymTaskResult {
            id: task.id.clone(),
            category: task.category.clone(),
            oracle_kind: task.oracle_kind.clone(),
            passed: false,
            check_ok: true,
            run_ok: None,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
            token_count,
            nokyma_loc,
            python_loc: task.python_loc,
            detail: "expected compile/check error, but program passed check".into(),
        };
    }

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&prog);
    perceus::PerceusPass::transform_module(&mut ir);
    let bc = match BytecodeCompiler::compile_module(&ir) {
        Ok(b) => b,
        Err(ce) => {
            return GymTaskResult {
                id: task.id.clone(),
                category: task.category.clone(),
                oracle_kind: task.oracle_kind.clone(),
                passed: false,
                check_ok: true,
                run_ok: Some(false),
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                token_count,
                nokyma_loc,
                python_loc: task.python_loc,
                detail: format!("bytecode compile error: {}", ce),
            };
        }
    };
    let limits = VmLimits {
        max_steps: Some(max_steps as u64),
        ..VmLimits::default()
    };
    let mut vm = BytecodeVm::new(bc).with_limits(limits);
    match vm.execute_function("main", vec![]) {
        Ok(_) => {
            let passed = task.oracle_kind == "check_and_run";
            GymTaskResult {
                id: task.id.clone(),
                category: task.category.clone(),
                oracle_kind: task.oracle_kind.clone(),
                passed,
                check_ok: true,
                run_ok: Some(true),
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                token_count,
                nokyma_loc,
                python_loc: task.python_loc,
                detail: if passed {
                    "ok".into()
                } else {
                    "expected runtime rejection, but program succeeded".into()
                },
            }
        }
        Err(re) => {
            let msg = format!("{:?}", re);
            let passed = task.oracle_kind == "expect_run_error"
                && task
                    .expected_error_substr
                    .as_ref()
                    .is_none_or(|sub| msg.contains(sub));
            GymTaskResult {
                id: task.id.clone(),
                category: task.category.clone(),
                oracle_kind: task.oracle_kind.clone(),
                passed,
                check_ok: true,
                run_ok: Some(false),
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                token_count,
                nokyma_loc,
                python_loc: task.python_loc,
                detail: format!("runtime error: {}", msg),
            }
        }
    }
}

/// Runs a Nokyma Gym JSONL suite and produces a complete [`GymScorecard`].
pub fn run_gym_eval(
    suite_path: &Path,
    filter: Option<&str>,
    max_steps: usize,
) -> Result<GymScorecard, String> {
    let all_tasks = load_gym_tasks(suite_path)?;
    let t_start = Instant::now();
    let mut results = Vec::new();
    let mut categories: BTreeMap<String, GymCategoryStats> = BTreeMap::new();
    let mut passed = 0usize;
    let mut security_total = 0usize;
    let mut security_passed = 0usize;

    for task in &all_tasks {
        if let Some(pat) = filter
            && !task.id.contains(pat)
            && !task.category.contains(pat)
        {
            continue;
        }
        let res = evaluate_single_task(task, max_steps);
        if res.passed {
            passed += 1;
        }
        if res.category == "security_adversarial" {
            security_total += 1;
            if res.passed {
                security_passed += 1;
            }
        }
        let entry = categories
            .entry(res.category.clone())
            .or_insert(GymCategoryStats {
                total: 0,
                passed: 0,
                total_tokens: 0,
                total_ms: 0.0,
            });
        entry.total += 1;
        if res.passed {
            entry.passed += 1;
        }
        entry.total_tokens += res.token_count;
        entry.total_ms += res.elapsed_ms;
        results.push(res);
    }

    let total = results.len();
    Ok(GymScorecard {
        suite_path: suite_path.display().to_string(),
        total,
        passed,
        failed: total.saturating_sub(passed),
        security_total,
        security_passed,
        total_elapsed_ms: t_start.elapsed().as_secs_f64() * 1000.0,
        categories,
        results,
    })
}
