//! Phase 46 (`v2.0-b`, `#217`, `#218`):
//! - `#217`: WASM linear memory support for `String`, `List`, and `struct`
//!   verified by real execution in Node.js `WebAssembly.instantiate`.
//! - `#218`: Engine consolidation on `BytecodeVm` + ISO C11 AOT + WASM (retiring legacy `ir_vm`).

use nokymac::codegen::{WasmEmitOptions, emit_wasm_binary};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::lower::LoweringContext;
use std::process::Command;

fn compile_nk_to_wasm(src: &str, max_steps: u64) -> Vec<u8> {
    let tokens = lexer::tokenize(src).expect("tokenize failed");
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse failed");
    let ir = LoweringContext::new().lower_program(&ast);
    emit_wasm_binary(
        &ir,
        &WasmEmitOptions {
            max_steps,
            ..Default::default()
        },
    )
    .expect("wasm emit failed")
}

fn run_node_wasm_script(wasm_bytes: &[u8], js_body: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "nokyma_p46_wasm_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let wasm_path = dir.join("mod.wasm");
    let js_path = dir.join("run.mjs");
    std::fs::write(&wasm_path, wasm_bytes).unwrap();
    let full_js = format!(
        r#"
import fs from 'node:fs';
const bytes = fs.readFileSync({wasm_path:?});
const {{ instance }} = await WebAssembly.instantiate(bytes, {{}});
const exp = instance.exports;
function readStr(ptrBigInt) {{
  const ptr = Number(ptrBigInt);
  const view = new DataView(exp.memory.buffer);
  const len = view.getUint32(ptr, true);
  const slice = new Uint8Array(exp.memory.buffer, ptr + 4, len);
  return new TextDecoder('utf-8').decode(slice);
}}
{js_body}
"#,
        wasm_path = wasm_path.to_str().unwrap(),
        js_body = js_body
    );
    std::fs::write(&js_path, full_js).unwrap();
    let out = Command::new("node")
        .arg(&js_path)
        .output()
        .expect("node must be installed to execute wasm tests");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "Node WASM execution failed:\nSTDOUT:\n{}\nSTDERR:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn p46_217_wasm_linear_memory_strings_lists_and_structs() {
    let src = r#"
struct Point {
    x: Int,
    y: Int,
}

struct Pet {
    name: String,
    age: Int,
    pos: Point,
}

fn greet(who: String) -> String {
    return "Hello, " + who + "!"
}

fn test_strings() -> String {
    let a = "Nokyma"
    let b = " WASM"
    let c = a + b
    assert(c == "Nokyma WASM")
    assert(c != "Other")
    assert(c.length == 11)
    return greet("Agent")
}

fn test_lists() -> Int {
    let nums = [10, 20, 30]
    nums.push(40)
    nums.push(50)
    nums.push(60)
    assert(nums.length == 6)
    let mut sum = 0
    let mut i = 0
    while i < nums.length {
        sum = sum + nums[i]
        i = i + 1
    }
    return sum
}

fn manhattan(p: Point) -> Int {
    return p.x + p.y
}

fn test_structs() -> Int {
    let p = Point { x: 12, y: 30 }
    let pet = Pet { name: "Luna", age: 4, pos: p }
    assert(pet.name == "Luna")
    assert(pet.name.length == 4)
    return manhattan(pet.pos) + pet.age
}

fn test_oob() -> Int {
    let xs = [1, 2]
    return xs[5]
}
"#;

    let wasm = compile_nk_to_wasm(src, 100_000);
    let output = run_node_wasm_script(
        &wasm,
        r#"
const greeting = readStr(exp.test_strings());
const listSum = exp.test_lists();
const structVal = exp.test_structs();
let oobTrapped = false;
try {
  exp.test_oob();
} catch (e) {
  oobTrapped = true;
}
const heapPtr = exp.__nokyma_heap_ptr.value;
const steps = exp.__nokyma_steps.value;
console.log(JSON.stringify({
  greeting,
  listSum: Number(listSum),
  structVal: Number(structVal),
  oobTrapped,
  heapGrew: heapPtr > 1024,
  stepsPositive: steps > 0n
}));
"#,
    );

    assert_eq!(
        output,
        r#"{"greeting":"Hello, Agent!","listSum":210,"structVal":46,"oobTrapped":true,"heapGrew":true,"stepsPositive":true}"#
    );
}

#[test]
fn p46_218_backend_consolidation_and_wasm_cli() {
    let bin = env!("CARGO_BIN_EXE_nokymac");

    // 1. Verify `nokymac backends --json` consolidates on bytecode_vm, c_aot, rust_emit, wasm (ir_vm retired)
    let out = Command::new(bin)
        .args(["backends", "--json"])
        .output()
        .expect("nokymac backends --json failed");
    assert!(out.status.success());
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"id\":\"bytecode_vm\""));
    assert!(json.contains("\"id\":\"c_aot\""));
    assert!(json.contains("\"id\":\"rust_emit\""));
    assert!(json.contains("\"id\":\"wasm\""));
    assert!(json.contains("\"retired_backends\":[\"ir_vm\"]"));
    assert!(!json.contains("\"id\":\"ir_vm\""));

    // 2. Verify `nokymac build --target wasm` CLI compiles a String+Struct program end-to-end
    let dir = std::env::temp_dir().join(format!("nokyma_p46_cli_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src_path = dir.join("app.nk");
    let wasm_path = dir.join("app.wasm");
    std::fs::write(
        &src_path,
        r#"
struct Item {
    label: String,
    qty: Int,
}

fn main() -> Int {
    let it = Item { label: "nokyma", qty: 7 }
    return it.label.length * it.qty
}
"#,
    )
    .unwrap();

    let build = Command::new(bin)
        .args([
            "build",
            "--target",
            "wasm",
            "-o",
            wasm_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("nokymac build --target wasm failed");
    assert!(
        build.status.success(),
        "build --target wasm failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let wasm_bytes = std::fs::read(&wasm_path).expect("wasm artifact missing");
    let res = run_node_wasm_script(&wasm_bytes, "console.log(Number(exp.main()));");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(res, "42");
}
