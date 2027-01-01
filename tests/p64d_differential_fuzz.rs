//! Phase 64d (#276): Deterministic differential fuzzing suite across BytecodeVm,
//! C11 AOT (`-O3`), and WebAssembly 1.0 MVP (`wasm_emit` + Node.js `WebAssembly.instantiate`).

use nokymac::codegen::c_emit::emit_c11_program;
use nokymac::codegen::wasm_emit::{WasmEmitOptions, emit_wasm_binary};
use nokymac::frontend::loader::load_program_from_source;
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::Value;
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::process::Command;

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

fn eval_bytecode_int(src: &str) -> i64 {
    let ast =
        load_program_from_source(src, "diff_fuzz.nk").expect("parse differential fuzz program");
    let mut checker = TypeChecker::new();
    checker
        .check_program(&ast)
        .expect("typecheck differential fuzz program");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile bytecode");
    let mut vm = BytecodeVm::new(compiled);
    match vm.execute_function("main", vec![]).expect("run bytecode") {
        Value::Int(n) => n,
        other => panic!("expected Int from BytecodeVm, got {:?}", other),
    }
}

fn eval_aot_int(src: &str, tag: &str) -> i64 {
    let ast = load_program_from_source(src, "diff_fuzz.nk").expect("parse");
    let mut checker = TypeChecker::new();
    checker.check_program(&ast).expect("typecheck");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let c_code = emit_c11_program(&ir).expect("emit C11");

    let dir = std::env::temp_dir().join(format!("nokyma_p64d_aot_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    let c_path = dir.join("prog.c");
    let bin_path = dir.join("prog_bin");
    fs::write(&c_path, c_code).expect("write C");

    let cc = Command::new("cc")
        .args([
            "-O2",
            "-std=c11",
            c_path.to_str().unwrap(),
            "-lm",
            "-lpthread",
            "-o",
            bin_path.to_str().unwrap(),
        ])
        .output()
        .expect("invoke cc");
    assert!(
        cc.status.success(),
        "C11 AOT compile failed for {}:\n{}",
        tag,
        String::from_utf8_lossy(&cc.stderr)
    );
    let out = Command::new(&bin_path).output().expect("run AOT bin");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "AOT binary failed for {}: {}",
        tag,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout
        .lines()
        .last()
        .unwrap_or("")
        .trim()
        .parse::<i64>()
        .unwrap_or_else(|e| panic!("failed to parse AOT int from {:?}: {}", stdout, e))
}

fn eval_wasm_int_if_node(src: &str, tag: &str) -> Option<i64> {
    let ast = load_program_from_source(src, "diff_fuzz.nk").expect("parse");
    let mut checker = TypeChecker::new();
    checker.check_program(&ast).expect("typecheck");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let opts = WasmEmitOptions {
        max_steps: 500_000,
        ..WasmEmitOptions::default()
    };
    let wasm_bytes = emit_wasm_binary(&ir, &opts).expect("emit WASM");
    assert_eq!(&wasm_bytes[0..4], b"\0asm", "valid WASM magic for {}", tag);

    let node_ok = Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !node_ok {
        return None;
    }

    let dir = std::env::temp_dir().join(format!("nokyma_p64d_wasm_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    let wasm_path = dir.join("prog.wasm");
    fs::write(&wasm_path, &wasm_bytes).expect("write wasm");

    let js = format!(
        "const fs=require('fs'); const b=fs.readFileSync({:?}); WebAssembly.instantiate(b, {{}}).then(m=>{{ console.log(String(m.instance.exports.main())); }}).catch(e=>{{ console.error(e); process.exit(1); }});",
        wasm_path.to_str().unwrap()
    );
    let out = Command::new("node")
        .args(["-e", &js])
        .output()
        .expect("run node");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "WASM execution failed for {}:\n{}",
        tag,
        String::from_utf8_lossy(&out.stderr)
    );
    let val = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<i64>()
        .unwrap_or_else(|e| panic!("failed to parse WASM int: {}", e));
    Some(val)
}

#[test]
fn p64d_diff_fuzz_arithmetic_and_control_flow_3way() {
    let mut rng = XorShift64(0x64D0_2026_CAFE_BABEu64);
    for seed in 0..12 {
        let a = rng.range(1, 50);
        let b = rng.range(1, 25);
        let c = rng.range(2, 11);
        let iters = rng.range(5, 20);
        let thresh = rng.range(10, 60);

        let src = format!(
            r#"
fn mix(x: Int, y: Int) -> Int
    requires y > 0
{{
    let q = (x * {a} + y) / y
    let r = (x + y * {b}) % {c}
    if q > {thresh} and not (r == 0) {{
        return q - r
    }} else {{
        return q + r
    }}
}}

fn main() -> Int {{
    let mut acc = {a}
    for i in 1..={iters} {{
        let m = mix(acc % 1000, i + {b})
        if (i % 2) == 0 or m > {thresh} {{
            acc += m
        }} else {{
            acc -= (m % {c})
        }}
    }}
    return acc
}}
"#
        );

        let vm_res = eval_bytecode_int(&src);
        let aot_res = eval_aot_int(&src, &format!("arith_{}", seed));
        assert_eq!(
            vm_res, aot_res,
            "BytecodeVm vs AOT mismatch on arith_{}",
            seed
        );
        if let Some(wasm_res) = eval_wasm_int_if_node(&src, &format!("arith_{}", seed)) {
            assert_eq!(
                vm_res, wasm_res,
                "BytecodeVm vs WASM mismatch on arith_{}",
                seed
            );
        }
    }
}

#[test]
fn p64d_diff_fuzz_structs_with_updates_and_lists_3way() {
    let mut rng = XorShift64(0x64D1_575C_7000_0001u64);
    for seed in 0..6 {
        let x0 = rng.range(1, 30);
        let y0 = rng.range(1, 30);
        let step = rng.range(2, 9);
        let count = rng.range(4, 12);

        let src = format!(
            r#"
struct Acc {{
    x: Int,
    y: Int,
    weight: Int
}}

fn main() -> Int {{
    let mut st = Acc {{ x: {x0}, y: {y0}, weight: 1 }}
    let mut xs: List[Int] = []
    for i in 0..{count} {{
        st = st with {{ x: st.x + i * {step}, weight: st.weight + 1 }}
        if (i % 2) == 0 {{
            st = st with {{ y: st.y + st.weight }}
        }}
        xs.push(st.x + st.y)
    }}
    let mut total = st.weight
    for v in xs {{
        total += v
    }}
    return total
}}
"#
        );

        let vm_res = eval_bytecode_int(&src);
        let aot_res = eval_aot_int(&src, &format!("struct_{}", seed));
        assert_eq!(
            vm_res, aot_res,
            "BytecodeVm vs AOT mismatch on struct_{}",
            seed
        );
        if let Some(wasm_res) = eval_wasm_int_if_node(&src, &format!("struct_{}", seed)) {
            assert_eq!(
                vm_res, wasm_res,
                "BytecodeVm vs WASM mismatch on struct_{}",
                seed
            );
        }
    }
}

#[test]
fn p64d_diff_fuzz_nkmap_adts_and_refinements_vm_aot() {
    let mut rng = XorShift64(0x64D2_AAAB_BEEF_9999u64);
    for seed in 0..6 {
        let n = rng.range(40, 140);
        let del_mod = rng.range(3, 7);
        let mul = rng.range(2, 9);

        let src = format!(
            r#"
type PositiveInt = Int where value > 0
type Lookup = Hit(Int) | Miss

fn scale_pos(v: PositiveInt, k: Int) -> Int {{
    return v * k
}}

fn main() -> Int {{
    let mut m: Map[String, Int] = map_new()
    for i in 1..={n} {{
        m = map_set(m, "k_" + to_string(i), scale_pos(i, {mul}))
    }}
    for i in 1..={n} {{
        if (i % {del_mod}) == 0 {{
            m = map_remove(m, "k_" + to_string(i))
        }}
    }}
    let mut sum = map_len(m)
    for i in 1..={n} {{
        let key = "k_" + to_string(i)
        let res = if map_has(m, key) {{
            Lookup::Hit(map_get_or(m, key, 0))
        }} else {{
            Lookup::Miss
        }}
        let add = match res {{
            Lookup::Hit(v) => v,
            Lookup::Miss => 1
        }}
        sum += add
    }}
    return sum
}}
"#
        );

        let vm_res = eval_bytecode_int(&src);
        let aot_res = eval_aot_int(&src, &format!("map_adt_{}", seed));
        assert_eq!(
            vm_res, aot_res,
            "BytecodeVm vs AOT (Swiss NkMap) mismatch on map_adt_{}",
            seed
        );
    }
}
