mod common;

use common::make_temp_dir;
use nokymac::codegen::emit_rust_cargo_project;
use nokymac::frontend::loader::load_program_from_file;
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::process::Command;

fn transpile_compile_clippy_and_run(name: &str, nk_source: &str, expected_stdout: &str) {
    let dir = make_temp_dir(&format!("p16_05_{name}"));
    let nk_path = dir.join("main.nk");
    fs::write(&nk_path, nk_source).expect("write nk");

    let (ast, _) = load_program_from_file(&nk_path).expect("load nk program");
    TypeChecker::new()
        .check_program(&ast)
        .expect("typecheck nk program");

    let rust_dir = dir.join("rust_out");
    let rep = emit_rust_cargo_project(&ast, name, &rust_dir).expect("emit rust cargo project");
    assert!(rep.main_rs_path.is_file());

    // 1. `cargo build`
    let build = Command::new("cargo")
        .arg("build")
        .current_dir(&rust_dir)
        .output()
        .expect("run cargo build");
    assert!(
        build.status.success(),
        "cargo build failed for {name}:\n{}\n--- src/main.rs ---\n{}",
        String::from_utf8_lossy(&build.stderr),
        fs::read_to_string(&rep.main_rs_path).unwrap_or_default()
    );

    // 2. `cargo clippy --all-targets -- -D warnings`
    let clippy = Command::new("cargo")
        .args(["clippy", "--all-targets", "--", "-D", "warnings"])
        .current_dir(&rust_dir)
        .output()
        .expect("run cargo clippy");
    assert!(
        clippy.status.success(),
        "cargo clippy failed for {name}:\n{}\n--- src/main.rs ---\n{}",
        String::from_utf8_lossy(&clippy.stderr),
        fs::read_to_string(&rep.main_rs_path).unwrap_or_default()
    );

    // 3. `cargo run` and verify exact output
    let run = Command::new("cargo")
        .arg("run")
        .current_dir(&rust_dir)
        .output()
        .expect("run cargo run");
    assert!(
        run.status.success(),
        "cargo run failed for {name}:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains(expected_stdout),
        "expected stdout '{}' for {}, got: '{}'",
        expected_stdout,
        name,
        stdout
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p16_05_emit_rust_golden_validation_compiles_clippy_and_runs() {
    let src = r#"import "std/validation.nk"

type SignupOutcome = Accepted(String) | Rejected(String)

fn validate_signup(name: String, email: String, deposit_cents: Int, lang: String) -> SignupOutcome {
    let errs = val_new()
        |> val_required("name", name)
        |> val_email("email", email)
        |> val_min_int("deposit_cents", deposit_cents, 100)
    if val_is_ok(errs) {
        return SignupOutcome::Accepted(email)
    }
    return SignupOutcome::Rejected(val_errors_json_i18n(errs, lang))
}

fn main() -> String {
    let ok_res = validate_signup("Ada Lovelace", "ada@nokyma.dev", 500, "en")
    let ok_email = match ok_res {
        SignupOutcome::Accepted(e) => e,
        SignupOutcome::Rejected(_) => ""
    }
    assert(ok_email == "ada@nokyma.dev", "valid signup must be Accepted")

    let bad_es = validate_signup("  ", "not-an-email", -10, "es")
    let json_es = match bad_es {
        SignupOutcome::Accepted(_) => "",
        SignupOutcome::Rejected(j) => j
    }
    assert(str_contains(json_es, "correo electrónico válido"), "Spanish validation")
    print("RUST_GOLDEN_VALIDATION_OK " + ok_email)
    return ok_email
}
"#;
    transpile_compile_clippy_and_run(
        "golden_validation",
        src,
        "RUST_GOLDEN_VALIDATION_OK ada@nokyma.dev",
    );
}

#[test]
fn p16_05_emit_rust_golden_workers_compiles_clippy_and_runs() {
    let src = r#"type JobMsg = Work(Int) | Stop

task worker(jobs: Channel[JobMsg], results: Channel[Int]) {
    let mut running = true
    while running {
        match recv(jobs) {
            JobMsg::Work(n) => {
                let _ = send(results, n * n)
            },
            JobMsg::Stop => {
                running = false
            },
        }
    }
}

fn main() -> String {
    let jobs: Channel[JobMsg] = channel_bounded(4)
    let results: Channel[Int] = channel_bounded(8)
    let mut sum = 0

    sync {
        spawn worker(jobs, results)
        spawn worker(jobs, results)

        let mut i = 1
        while i <= 6 {
            let _ = send(jobs, JobMsg::Work(i))
            i = i + 1
        }
        let _ = send(jobs, JobMsg::Stop)
        let _ = send(jobs, JobMsg::Stop)

        let mut received = 0
        while received < 6 {
            sum = sum + recv(results)
            received = received + 1
        }
    }

    assert(sum == 91, "bounded worker pool sum must equal 91")
    print("RUST_GOLDEN_WORKERS_OK sum=" + to_string(sum))
    return to_string(sum)
}
"#;
    transpile_compile_clippy_and_run("golden_workers", src, "RUST_GOLDEN_WORKERS_OK sum=91");
}

#[test]
fn p16_05_emit_rust_structs_try_money_and_contracts() {
    let src = r#"import "std/result.nk"

struct Order {
    id: String,
    total_cents: Int
}

fn verify_positive(cents: Int) -> StdResult
    requires cents >= 0
{
    if cents == 0 {
        return StdResult::Err("zero_amount")
    }
    return StdResult::Ok("valid")
}

fn process_order(o: Order) -> StdResult {
    let _ = verify_positive(o.total_cents)?
    let m = money_from_minor(o.total_cents, "EUR")
    return StdResult::Ok(o.id + ":" + money_format("en-US", m, "symbol"))
}

fn main() -> String {
    let ord = Order { id: "ord-1", total_cents: 450 }
    let out = match process_order(ord) {
        StdResult::Ok(s) => s,
        StdResult::Err(e) => "ERR:" + e
    }
    assert(out == "ord-1:€4.50", "exact EUR formatted")
    print("RUST_ESCAPE_HATCH_OK " + out)
    return out
}
"#;
    transpile_compile_clippy_and_run(
        "escape_hatch_order",
        src,
        "RUST_ESCAPE_HATCH_OK ord-1:€4.50",
    );
}

#[test]
fn p16_05_emit_rust_std_result_builtin_types_compile_and_run() {
    let src = r#"import "std/result.nk"

fn connect() -> Result[Int, DriverError] {
    return Result::Err(DriverError::Failure(
        ErrorKind::Unavailable,
        "pg_connect: connection refused"
    ))
}

fn main() -> String {
    let message = match connect() {
        Result::Ok(value) => to_string(value),
        Result::Err(DriverError::Failure(kind, detail)) => {
            error_kind_code(kind) + ": " + detail
        }
    }
    print("RUST_RESULT_BUILTINS_OK " + message)
    return message
}
"#;

    transpile_compile_clippy_and_run(
        "std_result_builtin_types",
        src,
        "RUST_RESULT_BUILTINS_OK unavailable: pg_connect: connection refused",
    );
}


#[test]
fn p16_05_emit_rust_user_type_alias_shadows_builtin_adt() {
    let src = r#"type ErrorKind = String

fn main() -> String {
    print("USER_TYPE_SHADOWS_BUILTIN")
    return "USER_TYPE_SHADOWS_BUILTIN"
}
"#;

    transpile_compile_clippy_and_run(
        "user_type_alias_shadows_builtin",
        src,
        "USER_TYPE_SHADOWS_BUILTIN",
    );
}
