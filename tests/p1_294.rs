//! Differential tests and paired VM entry clocks for #294.
use nokymac::{
    frontend::{lexer, parser::Parser},
    ir::{lower::LoweringContext, perceus::PerceusPass},
    runtime::{
        bytecode::{BytecodeCompiler, BytecodeVm, CompiledModule, OpCode},
        vm::{Value, VmLimits},
    },
    semantic::typecheck::TypeChecker,
};
use std::{sync::Arc, time::Instant};

fn pair(src: &str) -> [Arc<CompiledModule>; 2] {
    let ast = Parser::new(lexer::tokenize(src).unwrap())
        .parse_program()
        .unwrap();
    TypeChecker::new().check_program(&ast).unwrap();
    let mut ir = LoweringContext::new().lower_program(&ast);
    PerceusPass::transform_module(&mut ir);
    [false, true]
        .map(|enabled| Arc::new(BytecodeCompiler::compile_with_discard(&ir, enabled).unwrap()))
}

const BRANCH: &str = r#"
fn main() -> Int {
    let mut n = 0
    let mut score = 0
    while n < 3000000 {
        if n % 2 == 0 { score = score + 3 } else { score = score - 1 }
        n = n + 1
    }
    return score
}"#;
const FRAMES: &str = r#"
fn tick(i: Int) -> Int { return i + 1 }
fn main() -> Int {
    let mut n = 0
    while n < 300000 { n = tick(n) }
    return n
}"#;

#[test]
#[ignore = "release measurements only"]
fn paired_entries() {
    let runs: usize = std::env::var("PAIRS")
        .unwrap_or("30".into())
        .parse()
        .unwrap();
    let cases = [
        (
            "collatz",
            include_str!("../benchmarks/compute_collatz/bench.nk"),
            22938602,
        ),
        ("branches", BRANCH, 3000000),
        ("frames", FRAMES, 300000),
        (
            "json",
            include_str!("../benchmarks/json_parse/bench.nk"),
            250000000,
        ),
        (
            "maps",
            include_str!("../benchmarks/map_100k/bench.nk"),
            4999950000,
        ),
        (
            "channels",
            include_str!("../benchmarks/workers_pool/bench.nk"),
            400000000,
        ),
    ];
    for (name, src, expected) in cases {
        if std::env::var_os("CHANNELS_ONLY").is_some() && name != "channels" {
            continue;
        }
        let src = src
            .lines()
            .filter(|l| !l.trim().starts_with("print("))
            .collect::<Vec<_>>()
            .join("\n");
        let modules = pair(&src);
        let sites = modules[1]
            .functions_vec
            .iter()
            .flat_map(|f| &f.code)
            .filter(|op| matches!(op, OpCode::DiscardUnit { .. }))
            .count();
        for r in 0..runs + 2 {
            let mut nanos = [0; 2];
            let mut steps = [0; 2];
            for index in [r % 2, 1 - r % 2] {
                let mut vm = BytecodeVm::from_shared(modules[index].clone());
                let start = Instant::now();
                let result = vm.execute_function("main", vec![]).unwrap();
                nanos[index] = start.elapsed().as_nanos();
                steps[index] = vm.memory_stats().steps;
                assert!(
                    matches!(result, Value::Int(v) if v == expected),
                    "{name} {result:?}"
                );
            }
            assert_eq!(steps[0], steps[1]);
            if r >= 2 {
                println!(
                    "PAIR {name} {} {sites} {} {} {}",
                    r - 2,
                    steps[0],
                    nanos[0],
                    nanos[1]
                );
            }
        }
    }
}

fn outcome(
    module: &Arc<CompiledModule>,
    limit: Option<u64>,
    items: Option<usize>,
) -> (String, u64, Vec<String>) {
    let mut vm = BytecodeVm::from_shared(module.clone()).with_limits(VmLimits {
        max_steps: limit,
        max_collection_items: items,
        ..Default::default()
    });
    let result = vm.execute_function("main", vec![]);
    (
        format!("{result:?}"),
        vm.memory_stats().steps,
        vm.stack_trace().to_vec(),
    )
}

#[test]
fn same_results_errors_frames_and_every_step_boundary() {
    let source = BRANCH.replace("3000000", "12");
    let modules = pair(&source);
    let code = &modules[1].functions["main"].code;
    for cost in [1, 2] {
        assert!(
            code.iter()
                .any(|op| matches!(op,OpCode::DiscardUnit{extra,..} if *extra==cost)),
            "{code:?}"
        );
    }
    let baseline = outcome(&modules[0], None, None);
    assert_eq!(baseline.0, "Ok(Int(12))");
    for limit in 0..=baseline.1 + 1 {
        assert_eq!(
            outcome(&modules[0], Some(limit), None),
            outcome(&modules[1], Some(limit), None),
            "limit {limit}"
        );
    }
}

#[test]
fn preserves_early_returns_contracts_resources_and_live_branch_values() {
    for (tail, items, fails) in [
        ("if n > 0 { return n } else { return 0 }", None, false),
        ("return if n > 0 { 41 } else { 42 }", None, false),
        ("return checked(n)", None, true),
        ("let s = \"resource\"\n return n", Some(2), true),
        ("return 9 / (n - 1)", None, true),
    ] {
        let src = format!(
            "fn checked(i: Int) -> Int requires i > 5 {{ return i }}\nfn main() -> Int {{\nlet mut n = 0\nif n == 0 {{ n = 1 }} else {{ n = 2 }}\n{tail}\n}}"
        );
        let modules = pair(&src);
        let baseline = outcome(&modules[0], None, items);
        assert_eq!(baseline.0.starts_with("Err("), fails, "{tail} {baseline:?}");
        assert_eq!(baseline, outcome(&modules[1], None, items));
    }
}

#[cfg(feature = "bench-counters")]
#[test]
fn profiling_reports_original_logical_opcodes() {
    let counts = pair(&BRANCH.replace("3000000", "12")).map(|module| {
        let mut vm = BytecodeVm::from_shared(module);
        vm.enable_opcode_counts();
        vm.execute_function("main", vec![]).unwrap();
        let profile = vm.opcode_counts().unwrap();
        assert_eq!(profile.values().sum::<u64>(), vm.memory_stats().steps);
        profile
    });
    assert_eq!(counts[0], counts[1]);
}
