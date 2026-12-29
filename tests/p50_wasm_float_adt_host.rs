//! Phase 50 (`v2.2-b`, `#229`, `#230`):
//! - `#229`: WASM `Float` (IEEE-754 `f64` bit-encoded in `i64`), `Option`/`Result`/user ADT
//!   tagged linear memory, and exhaustive `match` verified in Node.js `WebAssembly.instantiate`.
//! - `#230`: Optional deterministic host imports (`--wasm-host` / `enable_host_imports: true`)
//!   exposing `env.nk_host_log`, `env.nk_host_call`, and exported `__nk_alloc`, while keeping
//!   zero-import pure WASM as the default.

use nokymac::codegen::{WasmEmitOptions, emit_wasm_binary};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::lower::LoweringContext;
use std::process::Command;

fn compile_nk_to_wasm(src: &str, opts: &WasmEmitOptions) -> Result<Vec<u8>, String> {
    let tokens = lexer::tokenize(src).expect("tokenize failed");
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse failed");
    let ir = LoweringContext::new().lower_program(&ast);
    emit_wasm_binary(&ir, opts)
}

fn run_node_wasm_script(wasm_bytes: &[u8], js_body: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "nokyma_p50_wasm_{}_{}",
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
const wasmPath = {wasm_path:?};
const bytes = fs.readFileSync(wasmPath);
function i64BitsToF64(bitsBigInt) {{
  const buf = new ArrayBuffer(8);
  const view = new DataView(buf);
  view.setBigInt64(0, bitsBigInt, true);
  return view.getFloat64(0, true);
}}
function readStrFromMemory(memory, ptrBigInt) {{
  const ptr = Number(ptrBigInt);
  const view = new DataView(memory.buffer);
  const len = view.getUint32(ptr, true);
  const slice = new Uint8Array(memory.buffer, ptr + 4, len);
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
        .expect("node must be available in test environment");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "node wasm execution failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn p50_229_wasm_float_arithmetic_and_conversions() {
    let src = r#"
fn calc_price(base: Float, tax_pct: Int) -> Float {
    let rate = to_float(tax_pct) / 100.0
    let total = base * (1.0 + rate)
    let discount = -2.5
    return total + discount
}

fn is_over_budget(x: Float, limit: Float) -> Int {
    if x > limit {
        return 1
    } else {
        return 0
    }
}

fn truncate_sum(a: Float, b: Float) -> Int {
    return to_int(a + b)
}

fn main() -> Int {
    return truncate_sum(calc_price(100.0, 21), 0.5)
}
"#;
    let wasm = compile_nk_to_wasm(src, &WasmEmitOptions::default())
        .expect("float wasm emit must succeed");
    let out = run_node_wasm_script(
        &wasm,
        r#"
const { instance } = await WebAssembly.instantiate(bytes, {});
const exp = instance.exports;
function f64ToI64Bits(v) {
  const buf = new ArrayBuffer(8);
  const view = new DataView(buf);
  view.setFloat64(0, v, true);
  return view.getBigInt64(0, true);
}
const price = i64BitsToF64(exp.calc_price(f64ToI64Bits(100.0), 21n));
const over1 = Number(exp.is_over_budget(f64ToI64Bits(120.5), f64ToI64Bits(100.0)));
const over0 = Number(exp.is_over_budget(f64ToI64Bits(50.0), f64ToI64Bits(100.0)));
const trunc = Number(exp.truncate_sum(f64ToI64Bits(10.7), f64ToI64Bits(5.6)));
const mainRes = Number(exp.main());
console.log(JSON.stringify({ price, over1, over0, trunc, mainRes }));
"#,
    );
    assert_eq!(
        out,
        r#"{"price":118.5,"over1":1,"over0":0,"trunc":16,"mainRes":119}"#
    );
}

#[test]
fn p50_229_wasm_option_result_and_user_adt_match() {
    let src = r#"
type Shape = Circle(Float) | Rect(Int, Int) | Empty

fn unwrap_or_zero(flag: Int) -> Int {
    let opt = if flag == 1 {
        Option::Some(42)
    } else {
        Option::None
    }
    return match opt {
        Option::Some(v) => v,
        Option::None => 0
    }
}

fn eval_result(ok_flag: Int) -> Int {
    let res = if ok_flag == 1 {
        Result::Ok(100)
    } else {
        Result::Err("failed")
    }
    return match res {
        Result::Ok(v) => v + 7,
        Result::Err(msg) => str_len(msg)
    }
}

fn shape_score(kind: Int) -> Int {
    let s = if kind == 1 {
        Shape::Circle(3.5)
    } else {
        if kind == 2 {
            Shape::Rect(4, 9)
        } else {
            Shape::Empty
        }
    }
    return match s {
        Shape::Circle(r) => to_int(r * 10.0),
        Shape::Rect(w, h) => w * h,
        _ => -1
    }
}

fn main() -> Int {
    return unwrap_or_zero(1) + eval_result(1) + shape_score(2)
}
"#;
    let wasm =
        compile_nk_to_wasm(src, &WasmEmitOptions::default()).expect("ADT wasm emit must succeed");
    let out = run_node_wasm_script(
        &wasm,
        r#"
const { instance } = await WebAssembly.instantiate(bytes, {});
const exp = instance.exports;
console.log(JSON.stringify({
  some: Number(exp.unwrap_or_zero(1n)),
  none: Number(exp.unwrap_or_zero(0n)),
  ok: Number(exp.eval_result(1n)),
  errLen: Number(exp.eval_result(0n)),
  circle: Number(exp.shape_score(1n)),
  rect: Number(exp.shape_score(2n)),
  empty: Number(exp.shape_score(3n)),
  mainRes: Number(exp.main())
}));
"#,
    );
    assert_eq!(
        out,
        r#"{"some":42,"none":0,"ok":107,"errLen":6,"circle":35,"rect":36,"empty":-1,"mainRes":185}"#
    );
}

#[test]
fn p50_230_wasm_host_imports_plugin_bridge_and_pure_default() {
    let src = r#"
fn plugin_run() -> String {
    host_log("booting plugin")
    let out = host_call("upper", "nokyma")
    host_log(out)
    return out
}

fn main() -> Int {
    let s = plugin_run()
    return s.length
}
"#;
    // 1. Default pure WASM must reject host_log / host_call cleanly.
    let err = compile_nk_to_wasm(src, &WasmEmitOptions::default())
        .expect_err("pure WASM must reject host imports when enable_host_imports=false");
    assert!(
        err.contains("--wasm-host"),
        "error should mention --wasm-host, got: {}",
        err
    );

    // 2. CLI `nokymac build --target wasm --wasm-host -o plugin.wasm plugin.nk`
    let dir = std::env::temp_dir().join(format!(
        "nokyma_p50_cli_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let nk_path = dir.join("plugin.nk");
    let wasm_path = dir.join("plugin.wasm");
    std::fs::write(&nk_path, src).unwrap();

    let bin = env!("CARGO_BIN_EXE_nokymac");
    let build = Command::new(bin)
        .args([
            "build",
            "--target",
            "wasm",
            "--wasm-host",
            "-o",
            wasm_path.to_str().unwrap(),
            nk_path.to_str().unwrap(),
        ])
        .output()
        .expect("nokymac build --target wasm --wasm-host failed to spawn");
    assert!(
        build.status.success(),
        "nokymac build --target wasm --wasm-host failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let wasm_bytes = std::fs::read(&wasm_path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // 3. Instantiate in Node.js with deterministic host bridge (`env.nk_host_log` + `env.nk_host_call`)
    let out = run_node_wasm_script(
        &wasm_bytes,
        r#"
const logs = [];
let instanceRef = null;
const decoder = new TextDecoder('utf-8');
const encoder = new TextEncoder();

function readRawBytes(ptr, len) {
  return decoder.decode(new Uint8Array(instanceRef.exports.memory.buffer, ptr, len));
}

function writeNokymaString(str) {
  const utf8 = encoder.encode(str);
  const ptr = instanceRef.exports.__nk_alloc(4 + utf8.length);
  const view = new DataView(instanceRef.exports.memory.buffer);
  view.setUint32(ptr, utf8.length, true);
  new Uint8Array(instanceRef.exports.memory.buffer, ptr + 4, utf8.length).set(utf8);
  return ptr;
}

const imports = {
  env: {
    nk_host_log(ptr, len) {
      logs.push(readRawBytes(ptr, len));
    },
    nk_host_call(opPtr, opLen, argPtr, argLen) {
      const op = readRawBytes(opPtr, opLen);
      const arg = readRawBytes(argPtr, argLen);
      const result = op === 'upper' ? arg.toUpperCase() : arg;
      return writeNokymaString(result);
    }
  }
};

const { instance } = await WebAssembly.instantiate(bytes, imports);
instanceRef = instance;
const exp = instance.exports;
const strPtr = exp.plugin_run();
const pluginStr = readStrFromMemory(exp.memory, strPtr);
const mainLen = Number(exp.main());
console.log(JSON.stringify({ pluginStr, mainLen, logs }));
"#,
    );
    assert_eq!(
        out,
        r#"{"pluginStr":"NOKYMA","mainLen":6,"logs":["booting plugin","NOKYMA","booting plugin","NOKYMA"]}"#
    );
}
