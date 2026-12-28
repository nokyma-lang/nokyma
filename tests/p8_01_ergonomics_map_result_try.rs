use nokymac::fmt::format_source;
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;

fn run_both_vms(src: &str) -> Value {
    let tokens = lexer::tokenize(src).expect("lex ok");
    let prog = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let mut tc = TypeChecker::new();
    tc.check_program(&prog).expect("typecheck ok");
    let mut ir = lower::LoweringContext::new().lower_program(&prog);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main fn");
    let mut ref_vm = VirtualMachine::new(&ir);
    let v_ref = ref_vm.execute_function(main_fn, vec![]).expect("ref vm ok");

    let chunk = BytecodeCompiler::compile_module(&ir).expect("bc compile ok");
    let mut bc_vm = BytecodeVm::new(chunk);
    let v_bc = bc_vm.execute_function("main", vec![]).expect("bc vm ok");

    assert_eq!(format!("{:?}", v_ref), format!("{:?}", v_bc), "VM parity");
    v_bc
}

#[test]
fn test_map_operations_indexing_length_and_canonical_json() {
    let src = r#"
fn main() -> String {
    let m0 = map_new()
    let m1 = map_set(m0, "b", 20)
    let m2 = map_set(m1, "a", 10)
    let m3 = map_set(m2, "c", 30)
    let m4 = map_remove(m3, "c")
    assert(map_len(m4) == 2, "len 2")
    assert(m4.length == 2, "field .length 2")
    assert(map_has(m4, "a"), "has a")
    assert(not map_has(m4, "c"), "no c")
    assert(m4["a"] == 10, "index a")
    assert(map_get(m4, "missing", 99) == 99, "default 99")
    let ks = map_keys(m4)
    assert(ks[0] == "a", "sorted key 0")
    assert(ks[1] == "b", "sorted key 1")
    return json_stringify(m4)
}
"#;
    let res = run_both_vms(src);
    match res {
        Value::String(s) => assert_eq!(s.as_str(), "{\"a\":10,\"b\":20}"),
        other => panic!("expected canonical JSON string, got {:?}", other),
    }
}

#[test]
fn test_try_operator_propagation_on_result_and_json_parse() {
    let src = r#"
type ParsePriceResult = Ok(Int) | Err(String)

fn extract_price(raw: String) -> ParsePriceResult {
    let doc = json_parse(raw)?
    let p = jdoc_int(doc, "price")
    if p <= 0 {
        return ParsePriceResult::Err("invalid_price")
    }
    return ParsePriceResult::Ok(p)
}

fn double_price(raw: String) -> ParsePriceResult {
    let base = extract_price(raw)?
    return ParsePriceResult::Ok(base * 2)
}

fn main() -> String {
    let ok_res = double_price("{\"price\":21}")
    let err_json = double_price("{broken")
    let err_val = double_price("{\"price\":0}")

    let s1 = match ok_res {
        ParsePriceResult::Ok(v) => to_string(v),
        ParsePriceResult::Err(e) => "ERR:" + e
    }
    let s2 = match err_json {
        ParsePriceResult::Ok(v) => to_string(v),
        ParsePriceResult::Err(_) => "JSON_ERR"
    }
    let s3 = match err_val {
        ParsePriceResult::Ok(v) => to_string(v),
        ParsePriceResult::Err(e) => e
    }
    return s1 + "|" + s2 + "|" + s3
}
"#;
    let res = run_both_vms(src);
    match res {
        Value::String(s) => assert_eq!(s.as_str(), "42|JSON_ERR|invalid_price"),
        other => panic!("expected '42|JSON_ERR|invalid_price', got {:?}", other),
    }

    // Also verify formatter preserves `?` idempotently
    let f1 = format_source(src).expect("format ok");
    let f2 = format_source(&f1).expect("format 2 ok");
    assert_eq!(f1, f2);
    assert!(f1.contains("json_parse(raw)?"));
    assert!(f1.contains("extract_price(raw)?"));
}

#[test]
fn test_try_operator_rejected_in_non_result_function() {
    let src = r#"
fn bad(raw: String) -> Int {
    let doc = json_parse(raw)?
    return 1
}
"#;
    let tokens = lexer::tokenize(src).unwrap();
    let prog = parser::Parser::new(tokens).parse_program().unwrap();
    let mut tc = TypeChecker::new();
    let err = tc
        .check_program(&prog)
        .expect_err("must reject ? in fn -> Int");
    assert!(err.message.contains("?"));
}
