//! First-class native test runner for Nokyma (`nokymac test`).
//!
//! Discovers `test "name" { ... }` declarations across `.nk` files, executes each test
//! in an isolated Share-Nothing `BytecodeVm`, and supports human, `--json`, and `--junit` XML reports.

use crate::frontend::ast::TopLevelDecl;
use crate::frontend::loader::load_program_from_file;
use crate::ir::{lower, perceus};
use crate::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use crate::runtime::vm::VmLimits;
use crate::semantic::typecheck::TypeChecker;
use crate::stdlib::core::{begin_stdout_capture, finish_stdout_capture};
use nokyma_json::escape_json_str;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Outcome of a single `test "..." { ... }` case.
#[derive(Debug, Clone)]
pub struct TestCaseResult {
    pub file: String,
    pub name: String,
    pub passed: bool,
    pub error: Option<String>,
    pub stdout: Vec<String>,
    pub elapsed_us: u128,
}

/// Aggregated report for a `nokymac test` invocation.
#[derive(Debug, Clone)]
pub struct TestRunReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub elapsed_us: u128,
    pub cases: Vec<TestCaseResult>,
}

impl TestRunReport {
    pub fn to_json(&self) -> String {
        let mut items = Vec::with_capacity(self.cases.len());
        for c in &self.cases {
            let err_json = match &c.error {
                Some(e) => escape_json_str(e),
                None => "null".to_string(),
            };
            let out_items: Vec<String> = c.stdout.iter().map(|s| escape_json_str(s)).collect();
            items.push(format!(
                r#"{{"file":{},"name":{},"passed":{},"elapsed_us":{},"error":{},"stdout":[{}]}}"#,
                escape_json_str(&c.file),
                escape_json_str(&c.name),
                c.passed,
                c.elapsed_us,
                err_json,
                out_items.join(",")
            ));
        }
        format!(
            r#"{{"ok":{},"total":{},"passed":{},"failed":{},"elapsed_us":{},"cases":[{}]}}"#,
            self.failed == 0,
            self.total,
            self.passed,
            self.failed,
            self.elapsed_us,
            items.join(",")
        )
    }

    pub fn to_junit_xml(&self) -> String {
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        let secs = self.elapsed_us as f64 / 1_000_000.0;
        xml.push_str(&format!(
            "<testsuites tests=\"{}\" failures=\"{}\" time=\"{:.6}\">\n",
            self.total, self.failed, secs
        ));
        xml.push_str(&format!(
            "  <testsuite name=\"nokymac\" tests=\"{}\" failures=\"{}\" time=\"{:.6}\">\n",
            self.total, self.failed, secs
        ));
        for c in &self.cases {
            let t = c.elapsed_us as f64 / 1_000_000.0;
            xml.push_str(&format!(
                "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.6}\"",
                esc_xml(&c.file),
                esc_xml(&c.name),
                t
            ));
            if let Some(err) = &c.error {
                xml.push_str(">\n");
                xml.push_str(&format!(
                    "      <failure message=\"{}\">{}</failure>\n",
                    esc_xml(err),
                    esc_xml(err)
                ));
                xml.push_str("    </testcase>\n");
            } else {
                xml.push_str(" />\n");
            }
        }
        xml.push_str("  </testsuite>\n</testsuites>\n");
        xml
    }
}

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Discovers and runs all `test "..." { ... }` blocks under `paths`.
pub fn run_tests(paths: &[PathBuf], filter: Option<&str>) -> Result<TestRunReport, String> {
    let mut files = Vec::new();
    for p in paths {
        collect_nk_files(p, &mut files)?;
    }
    files.sort();
    files.dedup();

    let suite_start = Instant::now();
    let mut cases = Vec::new();

    for file in files {
        let display = file.to_string_lossy().replace('\\', "/");
        let (program, _src) = load_program_from_file(&file).map_err(|e| {
            format!("Failed loading '{}': {}", display, e.message)
        })?;

        let test_names: Vec<(usize, String)> = program
            .declarations
            .iter()
            .filter_map(|d| match &d.node {
                TopLevelDecl::Test(t) => Some(t.name.clone()),
                _ => None,
            })
            .enumerate()
            .collect();

        if test_names.is_empty() {
            continue;
        }

        let selected: Vec<(usize, String)> = test_names
            .into_iter()
            .filter(|(_, name)| filter.map(|f| name.contains(f)).unwrap_or(true))
            .collect();

        if selected.is_empty() {
            continue;
        }

        let mut checker = TypeChecker::new();
        if let Err(e) = checker.check_program(&program) {
            for (_, name) in selected {
                cases.push(TestCaseResult {
                    file: display.clone(),
                    name,
                    passed: false,
                    error: Some(format!("Type error: {}", e.message)),
                    stdout: Vec::new(),
                    elapsed_us: 0,
                });
            }
            continue;
        }

        let mut ir = lower::LoweringContext::new().lower_program(&program);
        perceus::PerceusPass::transform_module(&mut ir);
        let chunk = match BytecodeCompiler::compile_module(&ir) {
            Ok(c) => c,
            Err(e) => {
                for (_, name) in selected {
                    cases.push(TestCaseResult {
                        file: display.clone(),
                        name,
                        passed: false,
                        error: Some(format!("Bytecode compile error: {}", e)),
                        stdout: Vec::new(),
                        elapsed_us: 0,
                    });
                }
                continue;
            }
        };

        for (idx, name) in selected {
            let fn_name = format!("__nokyma_test_{}", idx);
            let t0 = Instant::now();
            begin_stdout_capture();
            let mut vm = BytecodeVm::new(chunk.clone()).with_limits(VmLimits::default());
            let exec_res = vm.execute_function(&fn_name, vec![]);
            let stdout = finish_stdout_capture();
            let elapsed_us = t0.elapsed().as_micros();

            match exec_res {
                Ok(_) => cases.push(TestCaseResult {
                    file: display.clone(),
                    name,
                    passed: true,
                    error: None,
                    stdout,
                    elapsed_us,
                }),
                Err(msg) => cases.push(TestCaseResult {
                    file: display.clone(),
                    name,
                    passed: false,
                    error: Some(msg),
                    stdout,
                    elapsed_us,
                }),
            }
        }
    }

    let passed = cases.iter().filter(|c| c.passed).count();
    let failed = cases.len() - passed;

    Ok(TestRunReport {
        total: cases.len(),
        passed,
        failed,
        elapsed_us: suite_start.elapsed().as_micros(),
        cases,
    })
}

fn collect_nk_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("nk") {
            out.push(path.to_path_buf());
        }
        return Ok(());
    }
    let entries = fs::read_dir(path)
        .map_err(|e| format!("Could not read '{}': {}", path.display(), e))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_nk_files(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("nk") {
            out.push(p);
        }
    }
    Ok(())
}
