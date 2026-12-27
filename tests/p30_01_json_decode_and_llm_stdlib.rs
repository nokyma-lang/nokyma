use nokymac::diagnostics::Diagnostic;
use nokymac::frontend::{lexer, parser};
use nokymac::i18n::{self, Lang};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;

fn run_both_vms_int(src: &str) -> i64 {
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
    let ir_val = VirtualMachine::new(&ir)
        .execute_function(&main_fn, vec![])
        .expect("ir vm ok");
    let compiled = BytecodeCompiler::compile_module(&ir).expect("bc compile ok");
    let bc_val = BytecodeVm::new(compiled)
        .execute_function("main", vec![])
        .expect("bytecode vm ok");
    match (ir_val, bc_val) {
        (Value::Int(a), Value::Int(b)) => {
            assert_eq!(a, b, "IR VM and Bytecode VM must agree");
            b
        }
        other => panic!("expected Int from both VMs, got {:?}", other),
    }
}

#[test]
fn p30_json_decode_structs_options_lists_maps_adts_and_non_aborting_refinements() {
    let src = r#"
type PositiveCents = Int where value > 0
type NonEmptyName = String where value.length > 0
type Status = Available | Reserved(String)

struct PetInput {
    name: NonEmptyName,
    price_cents: PositiveCents,
    nickname: Option[String],
    tags: List[String],
    meta: Map[String, Int],
    status: Status
}

fn main() -> Int {
    let valid_json = "{\"name\":\"Luna\",\"price_cents\":4500,\"tags\":[\"cat\",\"indoor\"],\"meta\":{\"age\":14},\"status\":{\"tag\":\"Reserved\",\"args\":[\"ana\"]}}"
    let ok_val = match json_decode[PetInput](valid_json) {
        Result::Ok(p) => {
            let nick_is_none = match p.nickname {
                Option::None => true,
                Option::Some(_) => false
            }
            assert(p.name == "Luna", "name decoded")
            assert(p.price_cents == 4500, "price decoded")
            assert(nick_is_none, "missing optional field -> None")
            assert(p.tags.length == 2 and p.tags[1] == "indoor", "list decoded")
            assert(map_get(p.meta, "age", 0) == 14, "map decoded")
            let res_by = match p.status {
                Status::Available => "",
                Status::Reserved(who) => who
            }
            assert(res_by == "ana", "adt decoded")
            1
        },
        Result::Err(e) => {
            assert(false, "unexpected decode error: " + e.message)
            0
        }
    }

    // Refinement failure MUST return Result::Err(DecodeError), NEVER abort the VM
    let bad_price = "{\"name\":\"Luna\",\"price_cents\":-10,\"tags\":[],\"meta\":{},\"status\":\"Available\"}"
    let ref_err_ok = match json_decode[PetInput](bad_price) {
        Result::Ok(_) => false,
        Result::Err(e) => str_contains(e.path, "price_cents") and str_contains(e.expected, "PositiveCents")
    }
    assert(ref_err_ok, "non-aborting refinement error reports path and expected type")

    // Missing required field returns structured DecodeError
    let missing = "{\"price_cents\":100,\"tags\":[],\"meta\":{},\"status\":\"Available\"}"
    let miss_ok = match json_decode[PetInput](missing) {
        Result::Ok(_) => false,
        Result::Err(e) => str_contains(e.path, "name") and e.found == "missing"
    }
    assert(miss_ok, "missing field returns DecodeError")

    return ok_val
}
"#;
    assert_eq!(run_both_vms_int(src), 1);
}

#[test]
fn p30_json_decode_rejects_capabilities_at_compile_time() {
    let src = r#"
fn main() -> Int {
    let _ = json_decode[FsCap]("{}")
    return 0
}
"#;
    let tokens = lexer::tokenize(src).unwrap();
    let ast = parser::Parser::new(tokens).parse_program().unwrap();
    let mut tc = TypeChecker::new();
    let err = tc
        .check_program(&ast)
        .expect_err("FsCap must not be JsonDecodable");
    let (code, _) = i18n::classify_static_error("typecheck", &err.message).expect("classified");
    assert_eq!(code, "NK1001");
}

#[test]
fn p30_zero_training_llm_core_stdlib_parity() {
    let src = r#"
fn main() -> Int {
    // Safe parsing
    let i_ok = match parse_int("-42") { Result::Ok(v) => v, Result::Err(_) => 0 }
    let i_bad = match parse_int("abc") { Result::Ok(_) => false, Result::Err(_) => true }
    assert(i_ok == -42 and i_bad, "parse_int")
    let f_ok = match parse_float("2.5") { Result::Ok(v) => v, Result::Err(_) => 0.0 }
    assert(f_ok == 2.5 and float_is_finite(f_ok) and not float_is_nan(f_ok), "parse_float")
    let b_ok = match parse_bool("true") { Result::Ok(v) => v, Result::Err(_) => false }
    assert(b_ok, "parse_bool")

    // Math & polymorphic numeric
    assert(abs(-9) == 9 and min(3, 8) == 3 and max(3, 8) == 8 and clamp(20, 0, 10) == 10, "int math")
    assert(int_pow(2, 8) == 256 and floor(3.9) == 3 and ceil(3.1) == 4 and round(3.6) == 4, "scalar math")
    assert(sqrt(16.0) == 4.0 and pow(2.0, 3.0) == 8.0, "float math")

    // Strings, URL, Regex (ReDoS-immune linear NFA)
    assert(str_to_upper("hola") == "HOLA" and str_to_lower("HOLA") == "hola", "case")
    assert(str_ends_with("pet.webp", ".webp") and str_replace("a-b-c", "-", "_") == "a_b_c", "ends_with/replace")
    assert(str_join(["x", "y", "z"], ":") == "x:y:z" and str_repeat("ab", 3) == "ababab", "join/repeat")
    assert(str_pad_start("7", 3, "0") == "007" and str_is_digits("9081"), "pad/digits")
    assert(url_encode("a b") == "a%20b", "url_encode")
    let dec = match url_decode("Espa%C3%B1a") { Result::Ok(s) => s, Result::Err(_) => "" }
    assert(dec == "España", "url_decode UTF-8")
    let re_ok = match regex_match("^(a+)+$", "aaaaaaaaaaaaaaaaaaaaaaaa!") {
        Result::Ok(b) => not b,
        Result::Err(_) => false
    }
    assert(re_ok, "ReDoS pathological pattern finishes linearly without backtracking blowup")

    // Lists, Maps, RandCap, Hex/Base64
    let sorted = list_sort([3, 1, 2])
    let rev = list_reverse(sorted)
    let ded = list_dedup([1, 2, 1, 3, 2])
    assert(rev[0] == 3 and ded.length == 3 and list_contains(ded, 2) and list_index_of(ded, 3) == 2, "list helpers")
    let rng = rand_seeded(12345)
    let u = uuid_v4(rng)
    assert(str_is_uuid(u) and random_hex(rng, 8).length == 16, "RandCap")
    assert(hex_encode("ok") == "6f6b" and base64_encode("ok") == "b2s=", "hex/b64")
    return 42
}
"#;
    assert_eq!(run_both_vms_int(src), 42);
}

#[test]
fn p30_nk1003_synonym_fix_its_are_machine_applicable() {
    let cases = [
        (
            "fn main() -> Int { let xs = sort([3, 1, 2])\n return xs[0] }",
            "list_sort",
        ),
        (
            "fn main() -> String { return join([\"a\", \"b\"], \",\") }",
            "str_join",
        ),
        (
            "fn main() -> String { return upper(\"hi\") }",
            "str_to_upper",
        ),
        (
            "fn main() -> Bool { return ends_with(\"a.png\", \".png\") }",
            "str_ends_with",
        ),
    ];
    for (src, expected_replacement) in cases {
        let tokens = lexer::tokenize(src).unwrap();
        let ast = parser::Parser::new(tokens).parse_program().unwrap();
        let mut tc = TypeChecker::new();
        let err = tc.check_program(&ast).expect_err("should fail NK1003");
        let (code, args) = i18n::classify_static_error("typecheck", &err.message).unwrap();
        assert_eq!(code, "NK1003");
        let diag = Diagnostic::error_localized(
            "typecheck",
            "syn.nk",
            Some(code),
            &args,
            err.message,
            None,
            Lang::En,
            Some(src),
            Some(&err.span),
        );
        let fix = diag.suggested_fix.expect("synonym suggested_fix present");
        assert_eq!(fix.applicability, "machine_applicable");
        assert_eq!(fix.replacement, expected_replacement);
    }
}
