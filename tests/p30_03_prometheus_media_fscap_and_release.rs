use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;

fn run_vm_int(src: &str) -> i64 {
    run_vm_int_with_args(src, vec![])
}

fn run_vm_int_with_args(src: &str, args: Vec<Value>) -> i64 {
    let tokens = lexer::tokenize(src).expect("lex ok");
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck ok");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main fn")
        .clone();
    let ir_v = VirtualMachine::new(&ir)
        .execute_function(&main_fn, args.clone())
        .expect("ir vm ok");
    let compiled = BytecodeCompiler::compile_module(&ir).expect("bc compile ok");
    let bc_v = BytecodeVm::new(compiled)
        .execute_function("main", args)
        .expect("bc vm ok");
    match (ir_v, bc_v) {
        (Value::Int(a), Value::Int(b)) => {
            assert_eq!(a, b);
            b
        }
        other => panic!("expected Int, got {:?}", other),
    }
}

#[test]
fn p30_prometheus_v3_grouped_type_headers_and_histograms() {
    let src = r##"
fn main() -> Int {
    let l1 = map_new() |> map_set("method", "GET") |> map_set("route", "/pets")
    let l2 = map_new() |> map_set("method", "POST") |> map_set("route", "/pets")
    metric_inc_labeled("p30_http_requests_total", l1, 2)
    metric_inc_labeled("p30_http_requests_total", l2, 1)
    metric_gauge_set("p30_pets_total", 6.0)
    metric_gauge_set_labeled("p30_pets_by_species", map_new() |> map_set("species", "cat"), 2.0)
    metric_histogram_observe("p30_http_duration_seconds", l1, 0.015)
    metric_histogram_observe("p30_http_duration_seconds", l1, 0.250)

    let prom = metrics_prometheus()
    assert(str_contains(prom, "# TYPE p30_http_requests_total counter"), "counter TYPE")
    assert(str_contains(prom, "# TYPE p30_pets_total gauge"), "gauge TYPE")
    assert(str_contains(prom, "# TYPE p30_http_duration_seconds histogram"), "hist TYPE")
    assert(str_contains(prom, "p30_http_duration_seconds_bucket{"), "hist bucket")
    assert(str_contains(prom, "le=\"+Inf\""), "hist +Inf bucket")
    assert(str_contains(prom, "p30_http_duration_seconds_sum{"), "hist sum")
    assert(str_contains(prom, "p30_http_duration_seconds_count{"), "hist count")
    return 1
}
"##;
    assert_eq!(run_vm_int(src), 1);
}

#[test]
fn p30_fscap_binary_base64_and_raster_magic_byte_sniffing() {
    let tmp = std::env::temp_dir().join(format!("nokyma_p30_media_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let root = tmp.to_string_lossy().replace('\\', "/");

    let src = r#"
fn main(fs: FsCap) -> Int {
    let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
    let mime = match base64_image_mime(png_b64) {
        Option::Some(m) => m,
        Option::None => ""
    }
    assert(mime == "image/png", "detects PNG magic bytes")

    let svg_b64 = base64_encode("<svg onload=alert(1)></svg>")
    let svg_rejected = match base64_image_mime(svg_b64) {
        Option::Some(_) => false,
        Option::None => true
    }
    assert(svg_rejected, "rejects SVG")

    let written = match fs_write_base64_try(fs, "pet_1.png", png_b64) {
        Result::Ok(n) => n,
        Result::Err(_) => 0
    }
    assert(written > 0 and written == base64_decoded_len(png_b64), "exact byte count")
    let loaded = match fs_read_base64_try(fs, "pet_1.png") {
        Result::Ok(s) => s,
        Result::Err(_) => ""
    }
    assert(loaded == png_b64, "binary roundtrip exact")
    let h1 = match base64_sha256(png_b64) { Result::Ok(h) => h, Result::Err(_) => "" }
    let h2 = match base64_sha256(loaded) { Result::Ok(h) => h, Result::Err(_) => "" }
    assert(h1.length == 64 and h1 == h2, "sha256 matches")

    let esc = fs_write_base64_try(fs, "../escape.png", png_b64)
    let esc_blocked = match esc { Result::Ok(_) => false, Result::Err(_) => true }
    assert(esc_blocked, "path traversal blocked")
    return 1
}
"#;
    let cap = nokymac::stdlib::caps::FsCapData::new_sandbox(&root).expect("fs cap");
    let fs_val = Value::handle(nokymac::stdlib::caps::NativeHandle::FsCap(
        std::sync::Arc::new(cap),
    ));
    assert_eq!(run_vm_int_with_args(src, vec![fs_val]), 1);
    let _ = std::fs::remove_dir_all(&tmp);
}
