use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;

fn run_both_vms(src: &str) -> Value {
    run_both_vms_with_args(src, vec![])
}

fn run_both_vms_with_args(src: &str, args: Vec<Value>) -> Value {
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");

    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main fn");
    let mut tree_vm = VirtualMachine::new(&ir);
    let tree_value = tree_vm
        .execute_function(main_fn, args.clone())
        .expect("tree VM");

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_value = bytecode_vm
        .execute_function("main", args)
        .expect("bytecode VM");

    assert_eq!(
        format!("{:?}", tree_value),
        format!("{:?}", bytecode_value),
        "VM parity"
    );
    bytecode_value
}

#[test]
fn generic_try_substitutes_concrete_error_payload_before_propagation() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => error
    }
}
"#;
    assert!(
        matches!(run_both_vms(src), Value::String(value) if value.as_str() == "upstream_unavailable")
    );
}

#[test]
fn generic_try_rejects_incompatible_concrete_error_payload() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(Int)

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> Int {
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let err = TypeChecker::new()
        .check_program(&ast)
        .expect_err("String error payload must not propagate into Err(Int)");
    assert!(
        err.message.contains("String") && err.message.contains("Int"),
        "unexpected type error: {}",
        err.message
    );
}

#[test]
fn try_rejects_ambiguous_error_protocol_before_lowering() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String) | JsonErr(String)

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> Int {
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let err = TypeChecker::new()
        .check_program(&ast)
        .expect_err("ambiguous error variants must be rejected");
    assert!(
        err.message.contains("exactly") || err.message.contains("unambiguous"),
        "unexpected protocol diagnostic: {}",
        err.message
    );
}

#[test]
fn try_rejects_multi_payload_builtin_http_result() {
    let src = r#"
fn fetch() -> HttpResult {
    return HttpResult::HttpErr("offline")
}

fn service() -> HttpResult {
    let response = fetch()?
    return HttpResult::HttpOk(200, response)
}

fn main() -> Int {
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let err = TypeChecker::new()
        .check_program(&ast)
        .expect_err("HttpResult's two-payload success variant is not supported by '?'");
    assert!(
        err.message.contains("exactly one payload"),
        "unexpected protocol diagnostic: {}",
        err.message
    );
}

#[test]
fn chained_try_uses_the_success_payload_protocol_after_intermediate_propagation() {
    let src = r#"
type FetchResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(JsonDoc) | Err(String)

fn fetch() -> FetchResult[JsonParseResult, String] {
    return FetchResult::Ok(json_parse("{\"answer\":42}"))
}

fn service() -> ServiceResult {
    let parsed = fetch()?
    let document = parsed?
    return ServiceResult::Ok(document)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(document) => jdoc_to_json(document),
        ServiceResult::Err(error) => error
    }
}
"#;
    assert!(matches!(
        run_both_vms(src),
        Value::String(value) if value.contains("\"answer\":42")
    ));
}

#[test]
fn try_propagates_into_alias_of_result_return_type() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)
type PublicServiceResult = ServiceResult

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> PublicServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => error
    }
}
"#;
    assert!(matches!(
        run_both_vms(src),
        Value::String(value) if value.as_str() == "upstream_unavailable"
    ));
}

fn run_both_vms_with_stdout(src: &str) -> (Value, Vec<String>, Vec<String>) {
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");

    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main fn");

    nokymac::stdlib::core::begin_stdout_capture();
    let mut tree_vm = VirtualMachine::new(&ir);
    let tree_value = tree_vm.execute_function(main_fn, vec![]).expect("tree VM");
    let tree_stdout = nokymac::stdlib::core::finish_stdout_capture();

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    nokymac::stdlib::core::begin_stdout_capture();
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_value = bytecode_vm
        .execute_function("main", vec![])
        .expect("bytecode VM");
    let bytecode_stdout = nokymac::stdlib::core::finish_stdout_capture();

    assert_eq!(
        format!("{:?}", tree_value),
        format!("{:?}", bytecode_value),
        "VM parity"
    );
    (bytecode_value, tree_stdout, bytecode_stdout)
}

#[test]
fn try_evaluates_side_effecting_operand_exactly_once_on_both_paths() {
    let success_src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)

fn probe() -> ApiResult[Int, String] {
    print("probe-called")
    return ApiResult::Ok(7)
}

fn service() -> ServiceResult {
    let value = probe()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => error
    }
}
"#;

    let (success_value, success_tree_stdout, success_bytecode_stdout) =
        run_both_vms_with_stdout(success_src);
    assert!(matches!(success_value, Value::String(ref value) if value.as_str() == "7"));
    assert_eq!(success_tree_stdout, vec!["probe-called"]);
    assert_eq!(success_bytecode_stdout, vec!["probe-called"]);

    let error_src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)

fn probe() -> ApiResult[Int, String] {
    print("probe-called")
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = probe()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => error
    }
}
"#;

    let (error_value, error_tree_stdout, error_bytecode_stdout) =
        run_both_vms_with_stdout(error_src);
    assert!(
        matches!(error_value, Value::String(ref value) if value.as_str() == "upstream_unavailable")
    );
    assert_eq!(error_tree_stdout, vec!["probe-called"]);
    assert_eq!(error_bytecode_stdout, vec!["probe-called"]);
}

#[test]
fn try_early_return_drops_live_unique_kv_transaction_on_both_vms() {
    let src = r#"
type GateResult = Ok(Int) | Err(String)
type ServiceResult = Ok(Bool) | Err(String)

fn gate(should_fail: Bool) -> GateResult {
    if should_fail {
        return GateResult::Err("forced_failure")
    }
    return GateResult::Ok(1)
}

fn register(store: KvStore, should_fail: Bool) -> ServiceResult {
    let tx = kv_begin(store)
    let tx = kv_tx_put(tx, "try:record", "pending")

    // On Err, '?' returns immediately while the unique transaction is still live.
    // Perceus must drop tx here, causing an automatic rollback.
    let _value = gate(should_fail)?
    let committed = kv_commit(tx)
    return ServiceResult::Ok(committed)
}

fn main() -> String {
    let store = kv_open()

    let failed = register(store, true)
    let rollback_count = kv_rollback_count(store)
    let exists_after_failure = kv_has(store, "try:record")

    let succeeded = register(store, false)
    let commit_count = kv_commit_count(store)
    let exists_after_success = kv_has(store, "try:record")

    let failed_text = match failed {
        ServiceResult::Ok(_) => "unexpected_ok",
        ServiceResult::Err(error) => "Err:" + error
    }
    let success_text = match succeeded {
        ServiceResult::Ok(committed) => "Ok:" + to_string(committed),
        ServiceResult::Err(error) => "Err:" + error
    }

    return failed_text
        + "|" + to_string(exists_after_failure)
        + "|rb=" + to_string(rollback_count)
        + "|" + success_text
        + "|" + to_string(exists_after_success)
        + "|cm=" + to_string(commit_count)
}
"#;

    assert!(matches!(
        run_both_vms(src),
        Value::String(value)
            if value.as_str() == "Err:forced_failure|false|rb=1|Ok:true|true|cm=1"
    ));
}

#[test]
fn try_early_return_drops_live_unique_pg_transaction_on_both_vms() {
    use std::net::TcpStream;
    use std::time::Duration;

    let endpoint = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    let socket = endpoint
        .parse()
        .unwrap_or_else(|_| "127.0.0.1:5432".parse().unwrap());
    if TcpStream::connect_timeout(&socket, Duration::from_millis(500)).is_err() {
        assert_ne!(
            std::env::var("REQUIRE_DB_TESTS").unwrap_or_default(),
            "1",
            "REQUIRE_DB_TESTS=1 activo pero PostgreSQL no está accesible"
        );
        eprintln!("Aviso: omitiendo prueba live de PgTx (PostgreSQL no iniciado localmente)");
        return;
    }

    let table = format!("nokyma_try_pg_tx_{}", std::process::id());
    let src = format!(
        r#"
type GateResult = Ok(Int) | Err(String)
type ServiceResult = Ok(Bool) | Err(String)

fn gate(should_fail: Bool) -> GateResult {{
    if should_fail {{
        return GateResult::Err("forced_failure")
    }}
    return GateResult::Ok(1)
}}

fn register(pg: PgCap, should_fail: Bool, table: String, id: String) -> ServiceResult {{
    let tx = pg_begin(pg)
    let tx = pg_tx_exec(tx, "INSERT INTO " + table + " (id) VALUES ($1)", [id])
    let _value = gate(should_fail)?
    let committed = pg_commit(tx)
    return match committed {{
        PgCommitResult::Ok(value) => ServiceResult::Ok(value),
        PgCommitResult::Err(error) => ServiceResult::Err(error)
    }}
}}

fn main(env: EnvCap, net: NetCap) -> String {{
    let table = "{table}"
    let endpoint = env_get_or(env, "PG_ENDPOINT", "127.0.0.1:5432")
    let user = env_get_or(env, "PG_USER", "nokyma")
    let password = env_get_or(env, "PG_PASS", "nokyma_secret_pg_password")
    let database = env_get_or(env, "PG_DB", "petshop")
    let pg = pg_connect(net, endpoint, user, password, database)

    let _ = pg_exec(pg, "DROP TABLE IF EXISTS " + table, [])
    let _ = pg_exec(pg, "CREATE TABLE " + table + " (id TEXT PRIMARY KEY)", [])

    let failed = register(pg, true, table, "must_rollback")
    let failed_rows = pg_query_doc(pg, "SELECT id FROM " + table + " WHERE id = $1", ["must_rollback"])

    let succeeded = register(pg, false, table, "must_commit")
    let success_rows = pg_query_doc(pg, "SELECT id FROM " + table + " WHERE id = $1", ["must_commit"])

    let failed_text = match failed {{
        ServiceResult::Ok(_) => "unexpected_ok",
        ServiceResult::Err(error) => "Err:" + error
    }}
    let success_text = match succeeded {{
        ServiceResult::Ok(value) => "Ok:" + to_string(value),
        ServiceResult::Err(error) => "Err:" + error
    }}
    let summary = failed_text + "|failed_rows=" + to_string(jdoc_len(failed_rows))
        + "|" + success_text + "|success_rows=" + to_string(jdoc_len(success_rows))

    let _ = pg_exec(pg, "DROP TABLE " + table, [])
    return summary
}}
"#,
        table = table
    );

    let env_cap = Value::handle(nokymac::stdlib::caps::NativeHandle::EnvCap(
        std::sync::Arc::new(nokymac::stdlib::caps::EnvCapData {
            allowed_keys: ["PG_ENDPOINT", "PG_USER", "PG_PASS", "PG_DB"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }),
    ));
    let net_cap = Value::handle(nokymac::stdlib::caps::NativeHandle::NetCap(
        std::sync::Arc::new(nokymac::stdlib::caps::NetCapData {
            allowed_endpoints: [endpoint.clone()].into_iter().collect(),
        }),
    ));
    assert!(matches!(
        run_both_vms_with_args(&src, vec![env_cap, net_cap]),
        Value::String(value)
            if value.as_str() == "Err:forced_failure|failed_rows=0|Ok:true|success_rows=1"
    ));
}

#[test]
fn try_early_return_requeues_live_unique_queue_message_on_both_vms() {
    let src = r#"
type GateResult = Ok(Int) | Err(String)
type ServiceResult = Ok(String) | Err(String)

fn gate(should_fail: Bool) -> GateResult {
    if should_fail {
        return GateResult::Err("forced_failure")
    }
    return GateResult::Ok(1)
}

fn process_one(q: QueueCap, should_fail: Bool) -> ServiceResult {
    match queue_lease(q) {
        QueueLease::QueueEmpty => ServiceResult::Err("empty"),
        QueueLease::QueueItem(msg) => {
            let body = queue_msg_body(msg)
            // On Err, msg remains live and Perceus must requeue it exactly once.
            let _value = gate(should_fail)?
            let _acked = queue_ack(msg)
            return ServiceResult::Ok(body)
        }
    }
}

fn main() -> String {
    let q = queue_open(3)
    let _pushed = queue_push(q, "try:queue-message")

    let failed = process_one(q, true)
    let requeued_after_failure = queue_requeued_count(q)
    let ready_after_failure = queue_len(q)

    let retried = process_one(q, false)
    let acked_after_retry = queue_acked_count(q)
    let ready_after_retry = queue_len(q)

    let failed_text = match failed {
        ServiceResult::Ok(body) => "unexpected_ok:" + body,
        ServiceResult::Err(error) => "Err:" + error
    }
    let retry_text = match retried {
        ServiceResult::Ok(body) => "Ok:" + body,
        ServiceResult::Err(error) => "Err:" + error
    }

    return failed_text
        + "|req=" + to_string(requeued_after_failure)
        + "|ready=" + to_string(ready_after_failure)
        + "|" + retry_text
        + "|ack=" + to_string(acked_after_retry)
        + "|ready=" + to_string(ready_after_retry)
}
"#;

    assert!(matches!(
        run_both_vms(src),
        Value::String(value)
            if value.as_str() == "Err:forced_failure|req=1|ready=1|Ok:try:queue-message|ack=1|ready=0"
    ));
}

#[test]
fn try_early_return_from_sync_drops_live_unique_kv_transaction_on_both_vms() {
    let src = r#"
type GateResult = Ok(Int) | Err(String)
type ServiceResult = Ok(Bool) | Err(String)

fn gate(should_fail: Bool) -> GateResult {
    if should_fail {
        return GateResult::Err("forced_failure")
    }
    return GateResult::Ok(1)
}

fn register(store: KvStore, should_fail: Bool) -> ServiceResult {
    let tx = kv_begin(store)
    let tx = kv_tx_put(tx, "try:sync-record", "pending")

    // The early return crosses the sync block while tx remains live.
    sync {
        let _value = gate(should_fail)?
    }

    let committed = kv_commit(tx)
    return ServiceResult::Ok(committed)
}

fn main() -> String {
    let store = kv_open()

    let failed = register(store, true)
    let rollback_count = kv_rollback_count(store)
    let exists_after_failure = kv_has(store, "try:sync-record")

    let succeeded = register(store, false)
    let commit_count = kv_commit_count(store)
    let exists_after_success = kv_has(store, "try:sync-record")

    let failed_text = match failed {
        ServiceResult::Ok(_) => "unexpected_ok",
        ServiceResult::Err(error) => "Err:" + error
    }
    let success_text = match succeeded {
        ServiceResult::Ok(committed) => "Ok:" + to_string(committed),
        ServiceResult::Err(error) => "Err:" + error
    }

    return failed_text
        + "|" + to_string(exists_after_failure)
        + "|rb=" + to_string(rollback_count)
        + "|" + success_text
        + "|" + to_string(exists_after_success)
        + "|cm=" + to_string(commit_count)
}
"#;

    assert!(matches!(
        run_both_vms(src),
        Value::String(value)
            if value.as_str() == "Err:forced_failure|false|rb=1|Ok:true|true|cm=1"
    ));
}

#[test]
fn try_rejects_missing_protocol_roles_and_invalid_payload_arity() {
    let cases = [
        (
            r#"
type BadResult = Ok(Int) | Other(String)
type ServiceResult = Ok(Int) | Err(String)

fn fetch() -> BadResult {
    return BadResult::Ok(1)
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> Int {
    return 0
}
"#,
            "unambiguous",
        ),
        (
            r#"
type BadResult = Ok(Int, String) | Err(String)
type ServiceResult = Ok(Int) | Err(String)

fn fetch() -> BadResult {
    return BadResult::Ok(1, "extra")
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> Int {
    return 0
}
"#,
            "exactly one payload",
        ),
    ];

    for (src, expected_diagnostic) in cases {
        let tokens = lexer::tokenize(src).expect("tokenize");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        let err = TypeChecker::new()
            .check_program(&ast)
            .expect_err("invalid TryProtocol must be rejected during typechecking");
        assert!(
            err.message.contains(expected_diagnostic),
            "expected diagnostic containing '{}', got: {}",
            expected_diagnostic,
            err.message
        );
    }
}
