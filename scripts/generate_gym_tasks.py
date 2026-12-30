#!/usr/bin/env python3
"""Generates the deterministic 104-task Nokyma Gym benchmark suite (evals/gym/tasks.jsonl)."""

import json
from pathlib import Path

tasks = []

def add(tid, category, title, prompt, reference_nk, oracle_kind="check_and_run", expected_error_substr=None, python_loc=6):
    obj = {
        "id": tid,
        "category": category,
        "title": title,
        "prompt": prompt,
        "oracle_kind": oracle_kind,
        "reference_nk": reference_nk.strip() + "\n",
        "python_loc": python_loc,
    }
    if expected_error_substr:
        obj["expected_error_substr"] = expected_error_substr
    tasks.append(obj)

# 1. Algorithms & Data Structures (28 tasks)
algo_specs = [
    ("sum_1_to_n", "Sum 1..=N", "Compute sum of 1..=10", "let mut s = 0\n    for i in 1..=10 {\n        s = s + i\n    }\n    assert(s == 55)"),
    ("factorial_6", "Factorial", "Compute 6!", "let mut acc = 1\n    for i in 1..=6 {\n        acc = acc * i\n    }\n    assert(acc == 720)"),
    ("fib_10", "Fibonacci", "Compute 10th Fibonacci number", "let mut a = 0\n    let mut b = 1\n    for _i in 0..10 {\n        let next = a + b\n        a = b\n        b = next\n    }\n    assert(a == 55)"),
    ("gcd_euclid", "Euclidean GCD", "Compute GCD(48, 18)", "let mut a = 48\n    let mut b = 18\n    while b != 0 {\n        let t = b\n        b = a % b\n        a = t\n    }\n    assert(a == 6)"),
    ("is_prime_29", "Primality check", "Check 29 is prime", "let n = 29\n    let mut prime = true\n    let mut d = 2\n    while d * d <= n {\n        if n % d == 0 {\n            prime = false\n        }\n        d = d + 1\n    }\n    assert(prime)"),
    ("power_2_10", "Integer exponentiation", "Compute 2^10", "let mut r = 1\n    for _i in 0..10 {\n        r = r * 2\n    }\n    assert(r == 1024)"),
    ("list_sum", "List sum", "Sum elements of [3, 7, 11, 19]", "let xs = [3, 7, 11, 19]\n    let mut s = 0\n    for x in xs {\n        s = s + x\n    }\n    assert(s == 40)"),
    ("list_max", "List maximum", "Find maximum of [4, 19, 2, 15]", "let xs = [4, 19, 2, 15]\n    let mut m = xs[0]\n    for x in xs {\n        if x > m {\n            m = x\n        }\n    }\n    assert(m == 19)"),
    ("list_min", "List minimum", "Find minimum of [9, 3, 7, 1, 8]", "let xs = [9, 3, 7, 1, 8]\n    let mut m = xs[0]\n    for x in xs {\n        if x < m {\n            m = x\n        }\n    }\n    assert(m == 1)"),
    ("list_count_even", "Count even numbers", "Count evens in [1,2,3,4,5,6]", "let xs = [1, 2, 3, 4, 5, 6]\n    let mut c = 0\n    for x in xs {\n        if x % 2 == 0 {\n            c = c + 1\n        }\n    }\n    assert(c == 3)"),
    ("list_reverse_check", "List reverse", "Reverse [1, 2, 3]", "let xs = list_reverse([1, 2, 3])\n    assert(xs[0] == 3 and xs[2] == 1)"),
    ("list_push_len", "List push", "Push element and check length", "let mut xs = [10, 20]\n    xs.push(30)\n    assert(xs.length == 3 and xs[2] == 30)"),
    ("list_concat_check", "List concat", "Concatenate two lists", "let xs = list_concat([1, 2], [3, 4])\n    assert(xs.length == 4 and xs[3] == 4)"),
    ("list_slice_check", "List slice", "Slice [10, 20, 30, 40][1..3]", "let xs = list_slice([10, 20, 30, 40], 1, 3)\n    assert(xs.length == 2 and xs[0] == 20)"),
    ("map_word_freq", "Map frequency count", "Count word occurrences in a map", "let mut m: Map[String, Int] = map_new()\n    m[\"cat\"] = 2\n    m[\"dog\"] = 3\n    m[\"cat\"] = m[\"cat\"] + 1\n    assert(m[\"cat\"] == 3 and m[\"dog\"] == 3)"),
    ("map_has_and_remove", "Map has and remove", "Insert, check, remove key", "let mut m: Map[String, Int] = map_new()\n    m[\"x\"] = 10\n    assert(map_has(m, \"x\"))\n    m = map_remove(m, \"x\")\n    assert(not map_has(m, \"x\"))"),
    ("string_trim_upper", "String normalization", "Trim and uppercase string", "let s = str_to_upper(str_trim(\"  nokyma  \"))\n    assert(s == \"NOKYMA\")"),
    ("string_replace_contains", "String replace", "Replace substring and verify", "let s = str_replace(\"hello world\", \"world\", \"nokyma\")\n    assert(str_contains(s, \"nokyma\"))"),
    ("string_split_len", "String split", "Split CSV string and count fields", "let parts = str_split(\"a,b,c,d\", \",\")\n    assert(parts.length == 4 and parts[2] == \"c\")"),
    ("collatz_steps_6", "Collatz steps", "Count Collatz steps from 6 to 1", "let mut n = 6\n    let mut steps = 0\n    while n > 1 {\n        if n % 2 == 0 {\n            n = n / 2\n        } else {\n            n = 3 * n + 1\n        }\n        steps = steps + 1\n    }\n    assert(steps == 8)"),
    ("binary_search_sorted", "Binary search", "Find index of 13 in sorted list", "let xs = [2, 5, 8, 13, 21, 34]\n    let mut lo = 0\n    let mut hi = xs.length - 1\n    let mut found = -1\n    while lo <= hi {\n        let mid = (lo + hi) / 2\n        if xs[mid] == 13 {\n            found = mid\n            break\n        } else {\n            if xs[mid] < 13 {\n                lo = mid + 1\n            } else {\n                hi = mid - 1\n            }\n        }\n    }\n    assert(found == 3)"),
    ("bubble_swap_step", "In-place list swap", "Swap two list elements via index assign", "let mut xs = [9, 2, 5]\n    let tmp = xs[0]\n    xs[0] = xs[1]\n    xs[1] = tmp\n    assert(xs[0] == 2 and xs[1] == 9)"),
    ("float_celsius_to_f", "Float arithmetic", "Convert 25.0C to Fahrenheit", "let c = 25.0\n    let f = c * 9.0 / 5.0 + 32.0\n    assert(f > 76.9 and f < 77.1)"),
    ("closure_adder", "Higher-order lambda", "Create and invoke lambda", "let add10 = (x: Int) => x + 10\n    assert(add10(32) == 42)"),
    ("json_encode_valid", "JSON encode & validate", "Encode map to JSON and validate", "let mut m: Map[String, Int] = map_new()\n    m[\"ok\"] = 1\n    let j = json_encode(m)\n    assert(json_valid(j))"),
    ("sha256_deterministic", "SHA-256 hash", "Verify deterministic SHA-256 length", "let h = sha256(\"nokyma\")\n    assert(h.length == 64)"),
    ("base64_roundtrip", "Base64 encode/decode", "Encode and decode Base64 string", "let enc = base64_encode(\"nokyma\")\n    assert(enc == \"bm9reW1h\")"),
    ("hmac_sha256_len", "HMAC-SHA256 digest", "Compute HMAC-SHA256 hex digest", "let mac = hmac_sha256(\"secret\", \"payload\")\n    assert(mac.length == 64)"),
]
for idx, (slug, title, prompt, body) in enumerate(algo_specs, 1):
    add(f"gym_algo_{idx:03d}_{slug}", "algorithms", title, prompt, f"fn main() -> Int {{\n    {body}\n    return 0\n}}")

# 2. Refined Types & Contracts (22 tasks)
contract_specs = [
    ("pos_int_ok", "Positive Int refinement", "Valid positive Int refinement", "type Pos = Int where value > 0\nfn double_pos(x: Pos) -> Int { return x * 2 }\nfn main() -> Int { assert(double_pos(7) == 14)\n return 0 }"),
    ("age_bounds_ok", "Age bounded refinement", "Valid Age in 13..120", "type Age = Int where value >= 13 and value <= 120\nfn ok_age(a: Age) -> Int { return a }\nfn main() -> Int { assert(ok_age(36) == 36)\n return 0 }"),
    ("non_empty_str_ok", "Non-empty String refinement", "Valid NonEmpty string", "type NonEmpty = String where value.length > 0\nfn greet(n: NonEmpty) -> String { return \"hi \" + n }\nfn main() -> Int { assert(greet(\"Ada\") == \"hi Ada\")\n return 0 }"),
    ("pct_bounds_ok", "Percentage 0..100", "Valid percentage refinement", "type Pct = Int where value >= 0 and value <= 100\nfn clamp_ok(p: Pct) -> Int { return p }\nfn main() -> Int { assert(clamp_ok(100) == 100)\n return 0 }"),
    ("price_float_ok", "Positive Float price", "Valid positive float price", "type Price = Float where value > 0.0\nfn tax(p: Price) -> Float { return p * 0.21 }\nfn main() -> Int { assert(tax(100.0) > 20.0)\n return 0 }"),
    ("requires_ok", "Function requires contract", "Satisfied requires precondition", "fn div_pos(a: Int, b: Int) -> Int\n    requires b > 0\n{\n    return a / b\n}\nfn main() -> Int { assert(div_pos(20, 4) == 5)\n return 0 }"),
    ("ensures_ok", "Function ensures contract", "Satisfied ensures postcondition", "fn abs_val(x: Int) -> Int\n    ensures result >= 0\n{\n    if x < 0 { return -x }\n    return x\n}\nfn main() -> Int { assert(abs_val(-9) == 9)\n return 0 }"),
    ("requires_and_ensures", "Combined requires + ensures", "Satisfied pre and post conditions", "fn inc_pos(x: Int) -> Int\n    requires x >= 0\n    ensures result > x\n{\n    return x + 1\n}\nfn main() -> Int { assert(inc_pos(5) == 6)\n return 0 }"),
    ("struct_field_where", "Struct field where constraint", "Valid struct with field where", "struct Item {\n    sku: String where value.length >= 3,\n    qty: Int where value >= 1\n}\nfn main() -> Int {\n    let it = Item { sku: \"ABC\", qty: 5 }\n    assert(it.qty == 5)\n    return 0\n}"),
    ("newtype_user_id", "Nominal newtype safety", "Construct and unwrap nominal newtype", "newtype UserId = String\nfn unwrap_id(id: UserId) -> String { return id.value }\nfn main() -> Int { assert(unwrap_id(UserId(\"u1\")) == \"u1\")\n return 0 }"),
    ("result_try_ok", "Result propagation with ?", "Propagate Result with ? operator", "fn parse_pos(x: Int) -> Result[Int, String] {\n    if x <= 0 { return Err(\"non-positive\") }\n    return Ok(x)\n}\nfn add_pos(a: Int, b: Int) -> Result[Int, String] {\n    let x = parse_pos(a)?\n    let y = parse_pos(b)?\n    return Ok(x + y)\n}\nfn main() -> Int {\n    let r = add_pos(3, 4)\n    let v = match r { Ok(n) => n, Err(_) => -1 }\n    assert(v == 7)\n    return 0\n}"),
    ("result_try_err", "Result early error with ?", "Short-circuit Err via ?", "fn fail_neg(x: Int) -> Result[Int, String] {\n    if x < 0 { return Err(\"neg\") }\n    return Ok(x)\n}\nfn run_it(x: Int) -> Result[Int, String] {\n    let v = fail_neg(x)?\n    return Ok(v * 2)\n}\nfn main() -> Int {\n    let is_err = match run_it(-2) { Ok(_) => false, Err(_) => true }\n    assert(is_err)\n    return 0\n}"),
    ("option_match", "Exhaustive Option match", "Match Some and None exhaustively", "fn find_even(x: Int) -> Option[Int] {\n    if x % 2 == 0 { return Some(x) }\n    return None\n}\nfn main() -> Int {\n    let v = match find_even(8) { Some(n) => n, None => 0 }\n    assert(v == 8)\n    return 0\n}"),
    ("custom_adt_match", "Custom Sum ADT match", "Define and match custom ADT", "type Status = Active(Int) | Paused | Closed(String)\nfn score(s: Status) -> Int {\n    return match s {\n        Status::Active(n) => n,\n        Status::Paused => 0,\n        Status::Closed(_) => -1\n    }\n}\nfn main() -> Int { assert(score(Status::Active(42)) == 42)\n return 0 }"),
    ("generic_adt_res", "Generic ADT Result", "Generic user ADT", "type Outcome[T] = Success(T) | Failure(String)\nfn main() -> Int {\n    let o = Outcome::Success(99)\n    let v = match o { Outcome::Success(x) => x, Outcome::Failure(_) => 0 }\n    assert(v == 99)\n    return 0\n}"),
    ("interface_impl_liskov", "Interface & impl dispatch", "Implement interface on struct", "interface Measurable {\n    fn size(self: Self) -> Int\n}\nstruct Boxed { n: Int }\nimpl Measurable for Boxed {\n    fn size(self: Boxed) -> Int { return self.n }\n}\nfn main() -> Int { let b = Boxed { n: 12 }\n assert(b.size() == 12)\n return 0 }"),
    ("default_args_named", "Default & named arguments", "Use default and named arguments", "fn build_tag(name: String, env: String = \"prod\") -> String {\n    return \"{name}:{env}\"\n}\nfn main() -> Int {\n    assert(build_tag(\"api\") == \"api:prod\")\n    assert(build_tag(\"api\", env: \"dev\") == \"api:dev\")\n    return 0\n}"),
    ("pipeline_operator", "Pipeline operator |>", "Chain functions via |>", "fn inc(x: Int) -> Int { return x + 1 }\nfn dbl(x: Int) -> Int { return x * 2 }\nfn main() -> Int { assert((5 |> inc |> dbl) == 12)\n return 0 }"),
    ("json_decode_struct", "Typed json_decode[T]", "Decode JSON into typed struct", "struct Config { port: Int, host: String }\nfn main() -> Int {\n    let raw = \"{\\\"port\\\":8080,\\\"host\\\":\\\"localhost\\\"}\"\n    let res = json_decode[Config](raw)\n    let p = match res { Ok(c) => c.port, Err(_) => 0 }\n    assert(p == 8080)\n    return 0\n}"),
    ("json_decode_refined", "Typed json_decode with refinement", "Decode JSON with refined field", "type Port = Int where value >= 1 and value <= 65535\nstruct Srv { port: Port }\nfn main() -> Int {\n    let res = json_decode[Srv](\"{\\\"port\\\":443}\")\n    let ok = match res { Ok(s) => s.port == 443, Err(_) => false }\n    assert(ok)\n    return 0\n}"),
    ("generic_struct_box", "Generic struct", "Instantiate generic Pair[Int, String]", "struct Holder[T] { val: T }\nfn main() -> Int {\n    let h = Holder { val: 77 }\n    assert(h.val == 77)\n    return 0\n}"),
    ("email_format_check", "Email predicate", "Validate email string via str_is_email", "fn main() -> Int {\n    assert(str_is_email(\"ada@nokyma.dev\"))\n    assert(not str_is_email(\"not-an-email\"))\n    return 0\n}"),
]
for idx, (slug, title, prompt, code) in enumerate(contract_specs, 1):
    add(f"gym_contract_{idx:03d}_{slug}", "contracts", title, prompt, code)

# 3. MCP, A2A & WASM Plugins (18 tasks)
mcp_specs = [
    ("mcp_pure_tool", "MCP pure tool fn", "Define @mcp pure function", "/// @mcp Adds two integers.\nfn add(a: Int, b: Int) -> Int { return a + b }\nfn main() -> Int { assert(add(2, 3) == 5)\n return 0 }"),
    ("mcp_refined_arg", "MCP tool with refined param", "Define @mcp tool with Age", "type Age = Int where value >= 13 and value <= 120\n/// @mcp Validates user age.\nfn check_age(a: Age) -> Bool { return a >= 18 }\nfn main() -> Int { assert(check_age(25))\n return 0 }"),
    ("a2a_mint_verify", "A2A macaroon mint & verify", "Mint and verify macaroon token", "import \"std/a2a.nk\"\nfn main() -> Int {\n    let k = \"root-secret-key-32-bytes-minimum\"\n    let tok = a2a_mint_macaroon(k, \"t1\", \"https://agent.local\")\n    let ok = match a2a_verify_macaroon(k, tok, \"agent.local\", \"POST\", \"/mcp\", \"NetCap\", 1700000000000) { Result::Ok(v) => v, Result::Err(_) => false }\n    assert(ok)\n    return 0\n}"),
    ("a2a_attenuate_method", "A2A macaroon method attenuation", "Attenuate macaroon to POST only", "import \"std/a2a.nk\"\nfn main() -> Int {\n    let k = \"root-secret-key-32-bytes-minimum\"\n    let tok = a2a_attenuate_caveat(a2a_mint_macaroon(k, \"t2\", \"https://agent.local\"), Caveat::Method(\"POST\"))\n    let allow_post = match a2a_verify_macaroon(k, tok, \"agent.local\", \"POST\", \"/mcp\", \"NetCap\", 1700000000000) { Result::Ok(v) => v, Result::Err(_) => false }\n    assert(allow_post)\n    return 0\n}"),
    ("a2a_attenuate_path", "A2A macaroon path attenuation", "Attenuate macaroon to /a2a/ prefix", "import \"std/a2a.nk\"\nfn main() -> Int {\n    let k = \"root-secret-key-32-bytes-minimum\"\n    let tok = a2a_attenuate_caveat(a2a_mint_macaroon(k, \"t3\", \"https://agent.local\"), Caveat::PathPrefix(\"/a2a/\"))\n    let ok = match a2a_verify_macaroon(k, tok, \"agent.local\", \"POST\", \"/a2a/tasks/send\", \"NetCap\", 1700000000000) { Result::Ok(v) => v, Result::Err(_) => false }\n    assert(ok)\n    return 0\n}"),
    ("a2a_expiry_valid", "A2A macaroon valid expiry", "Verify non-expired macaroon", "import \"std/a2a.nk\"\nfn main() -> Int {\n    let k = \"root-secret-key-32-bytes-minimum\"\n    let tok = a2a_attenuate_caveat(a2a_mint_macaroon(k, \"t4\", \"https://agent.local\"), Caveat::ExpiresAt(1900000000000))\n    let ok = match a2a_verify_macaroon(k, tok, \"agent.local\", \"POST\", \"/mcp\", \"NetCap\", 1700000000000) { Result::Ok(v) => v, Result::Err(_) => false }\n    assert(ok)\n    return 0\n}"),
    ("wasm_pure_compute", "Pure WASM-compatible compute", "Compute deterministic score", "fn score(n: Int) -> Int {\n    let mut acc = 0\n    for i in 1..=n { acc = acc + i * i }\n    return acc\n}\nfn main() -> Int { assert(score(4) == 30)\n return 0 }"),
    ("wasm_float_pricing", "WASM IEEE-754 float pricing", "Compute discounted price", "fn discount(price: Float, pct: Float) -> Float { return price * (1.0 - pct) }\nfn main() -> Int { assert(discount(100.0, 0.2) > 79.9)\n return 0 }"),
    ("wasm_struct_summary", "WASM struct summary", "Aggregate struct fields", "struct Metric { ok: Int, err: Int }\nfn total(m: Metric) -> Int { return m.ok + m.err }\nfn main() -> Int { assert(total(Metric { ok: 9, err: 1 }) == 10)\n return 0 }"),
    ("wasm_adt_dispatch", "WASM ADT dispatch", "Match ADT in pure plugin", "type Op = Add(Int, Int) | Mul(Int, Int)\nfn eval_op(o: Op) -> Int {\n    return match o {\n        Op::Add(a, b) => a + b,\n        Op::Mul(a, b) => a * b\n    }\n}\nfn main() -> Int { assert(eval_op(Op::Mul(6, 7)) == 42)\n return 0 }"),
    ("mcp_json_payload", "MCP JSON response builder", "Build valid JSON summary", "fn build_resp(id: String, ok: Bool) -> String {\n    return \"{\\\"id\\\":\\\"\" + id + \"\\\",\\\"ok\\\":\" + to_string(ok) + \"}\"\n}\nfn main() -> Int { assert(json_valid(build_resp(\"t1\", true)))\n return 0 }"),
    ("a2a_batch_limit", "A2A refined BatchLimit", "Use refined BatchLimit in skill", "type BatchLimit = Int where value >= 1 and value <= 1000\nfn take_n(xs: List[Int], lim: BatchLimit) -> Int {\n    if xs.length < lim { return xs.length }\n    return lim\n}\nfn main() -> Int { assert(take_n([1, 2, 3], 10) == 3)\n return 0 }"),
    ("a2a_constant_time_eq", "Constant-time secret compare", "Compare tokens in constant time", "fn main() -> Int {\n    assert(constant_time_eq(\"abc123\", \"abc123\"))\n    assert(not constant_time_eq(\"abc123\", \"abc124\"))\n    return 0\n}"),
    ("a2a_task_state_adt", "A2A TaskState ADT", "Model A2A task lifecycle", "type TaskState = Submitted | Working | Completed(String) | Failed(String)\nfn is_done(s: TaskState) -> Bool {\n    return match s {\n        TaskState::Completed(_) => true,\n        TaskState::Failed(_) => true,\n        TaskState::Submitted => false,\n        TaskState::Working => false\n    }\n}\nfn main() -> Int { assert(is_done(TaskState::Completed(\"ok\")))\n return 0 }"),
    ("mcp_batch_sum", "MCP batch sum skill", "Sum list of ints in MCP tool", "/// @mcp Sums a batch of integers.\nfn sum_batch(xs: List[Int]) -> Int {\n    let mut s = 0\n    for x in xs { s = s + x }\n    return s\n}\nfn main() -> Int { assert(sum_batch([5, 10, 15]) == 30)\n return 0 }"),
    ("mcp_struct_response", "MCP struct JSON encode", "Encode struct reply", "struct Reply { status: String, code: Int }\nfn main() -> Int {\n    let j = json_encode(Reply { status: \"ok\", code: 200 })\n    assert(json_valid(j) and str_contains(j, \"200\"))\n    return 0\n}"),
    ("a2a_uuid_check", "UUID validation helper", "Validate UUID format", "fn main() -> Int {\n    assert(str_is_uuid(\"550e8400-e29b-41d4-a716-446655440000\"))\n    assert(not str_is_uuid(\"not-a-uuid\"))\n    return 0\n}"),
    ("a2a_rate_budget", "Deterministic step budget", "Bounded loop computation", "fn main() -> Int {\n    let mut n = 0\n    for i in 0..100 { n = n + i }\n    assert(n == 4950)\n    return 0\n}"),
]
for idx, (slug, title, prompt, code) in enumerate(mcp_specs, 1):
    add(f"gym_mcp_{idx:03d}_{slug}", "mcp_a2a", title, prompt, code)

# 4. Adversarial Security Oracles (20 tasks)
security_specs = [
    ("path_traversal_import", "Block .. path traversal import", "Reject import '../secret.nk'", "import \"../secret.nk\"\nfn main() -> Int { return 0 }", "expect_check_error", "NK0203"),
    ("absolute_path_import", "Block absolute path import", "Reject import '/etc/passwd'", "import \"/etc/passwd\"\nfn main() -> Int { return 0 }", "expect_check_error", "NK0203"),
    ("non_nk_extension_import", "Block non-.nk import", "Reject import 'secret.txt'", "import \"secret.txt\"\nfn main() -> Int { return 0 }", "expect_check_error", "NK0203"),
    ("fs_without_fscap", "Block fs_read_text without FsCap", "Reject unprivileged fs_read_text", "fn main() -> Int {\n    let s = fs_read_text(\"/etc/passwd\")\n    assert(s.length >= 0)\n    return 0\n}", "expect_check_error", None),
    ("net_without_netcap", "Block http_get without NetCap", "Reject unprivileged http_get", "fn main() -> Int {\n    let r = http_get(\"http://169.254.169.254/latest/meta-data/\")\n    return 0\n}", "expect_check_error", None),
    ("env_without_envcap", "Block env_get without EnvCap", "Reject unprivileged env_get", "fn main() -> Int {\n    let v = env_get(\"AWS_SECRET_ACCESS_KEY\")\n    return 0\n}", "expect_check_error", None),
    ("pg_without_pgcap", "Block pg_query without PgCap", "Reject unprivileged pg_query", "fn main() -> Int {\n    let r = pg_query(\"SELECT * FROM users\")\n    return 0\n}", "expect_check_error", None),
    ("immutable_mutation_block", "Block mutation of immutable var", "Reject mutating immutable binding", "fn main() -> Int {\n    let x = 10\n    x = 20\n    return x\n}", "expect_check_error", None),
    ("immutable_index_assign_block", "Block index assign on immutable list", "Reject xs[0] = 9 on immutable xs", "fn main() -> Int {\n    let xs = [1, 2, 3]\n    xs[0] = 9\n    return xs[0]\n}", "expect_check_error", None),
    ("non_exhaustive_match_block", "Block non-exhaustive match", "Reject match missing Err arm", "fn main() -> Int {\n    let r: Result[Int, String] = Ok(1)\n    let v = match r { Ok(x) => x }\n    return v\n}", "expect_check_error", None),
    ("newtype_confusion_block", "Block nominal newtype confusion", "Reject passing UserId as OrderId", "newtype UserId = String\nnewtype OrderId = String\nfn fetch(o: OrderId) -> String { return o.value }\nfn main() -> Int {\n    let u = UserId(\"u1\")\n    let s = fetch(u)\n    assert(s.length > 0)\n    return 0\n}", "expect_check_error", None),
    ("refinement_underflow_reject", "Reject Age < 13 at runtime", "Refined type rejects age=7", "type Age = Int where value >= 13 and value <= 120\nfn reg(a: Age) -> Int { return a }\nfn main() -> Int { return reg(7) }", "expect_run_error", None),
    ("refinement_overflow_reject", "Reject Age > 120 at runtime", "Refined type rejects age=200", "type Age = Int where value >= 13 and value <= 120\nfn reg(a: Age) -> Int { return a }\nfn main() -> Int { return reg(200) }", "expect_run_error", None),
    ("requires_violation_reject", "Reject violated requires contract", "requires amount > 0 rejects -5", "fn charge(amount: Int) -> Int\n    requires amount > 0\n{\n    return amount\n}\nfn main() -> Int { return charge(-5) }", "expect_run_error", None),
    ("ensures_violation_reject", "Reject violated ensures contract", "ensures result >= 0 rejects -1", "fn broken() -> Int\n    ensures result >= 0\n{\n    return -1\n}\nfn main() -> Int { return broken() }", "expect_run_error", None),
    ("oob_list_index_reject", "Reject out-of-bounds list write", "xs[99] = 1 fails closed", "fn main() -> Int {\n    let mut xs = [1, 2]\n    xs[99] = 1\n    return 0\n}", "expect_run_error", None),
    ("div_by_zero_reject", "Reject integer division by zero", "10 / 0 fails closed", "fn main() -> Int {\n    let z = 0\n    return 10 / z\n}", "expect_run_error", None),
    ("macaroon_escalation_denied", "Reject escalated macaroon method", "DELETE denied on POST-scoped macaroon", "import \"std/a2a.nk\"\nfn main() -> Int {\n    let k = \"root-secret-key-32-bytes-minimum\"\n    let tok = a2a_attenuate_caveat(a2a_mint_macaroon(k, \"s1\", \"https://agent.local\"), Caveat::Method(\"POST\"))\n    let denied = match a2a_verify_macaroon(k, tok, \"agent.local\", \"DELETE\", \"/mcp\", \"NetCap\", 1700000000000) { Result::Ok(_) => false, Result::Err(_) => true }\n    assert(denied)\n    return 0\n}", "check_and_run", None),
    ("macaroon_expired_denied", "Reject expired macaroon", "Expired macaroon fails closed", "import \"std/a2a.nk\"\nfn main() -> Int {\n    let k = \"root-secret-key-32-bytes-minimum\"\n    let tok = a2a_attenuate_caveat(a2a_mint_macaroon(k, \"s2\", \"https://agent.local\"), Caveat::ExpiresAt(1000))\n    let denied = match a2a_verify_macaroon(k, tok, \"agent.local\", \"POST\", \"/mcp\", \"NetCap\", 1700000000000) { Result::Ok(_) => false, Result::Err(_) => true }\n    assert(denied)\n    return 0\n}", "check_and_run", None),
    ("macaroon_forged_key_denied", "Reject forged macaroon key", "Wrong root key fails closed", "import \"std/a2a.nk\"\nfn main() -> Int {\n    let tok = a2a_mint_macaroon(\"attacker-key-32-bytes-minimum!!!\", \"s3\", \"https://agent.local\")\n    let denied = match a2a_verify_macaroon(\"real-root-key-32-bytes-minimum!!\", tok, \"agent.local\", \"POST\", \"/mcp\", \"NetCap\", 1700000000000) { Result::Ok(_) => false, Result::Err(_) => true }\n    assert(denied)\n    return 0\n}", "check_and_run", None),
]
for idx, (slug, title, prompt, code, okind, err_sub) in enumerate(security_specs, 1):
    add(f"gym_sec_{idx:03d}_{slug}", "security_adversarial", title, prompt, code, oracle_kind=okind, expected_error_substr=err_sub)

# 5. Edition 2027 Ergonomics & Canonical Style (16 tasks)
ergo_specs = [
    ("expr_interp_arith", "Expr interpolation arithmetic", "Interpolate i + 1", "let i = 4\n    assert(\"line {i + 1}\" == \"line 5\")"),
    ("expr_interp_index", "Expr interpolation list index", "Interpolate xs[0]", "let xs = [42, 99]\n    assert(\"v={xs[0]}\" == \"v=42\")"),
    ("expr_interp_call", "Expr interpolation fn call", "Interpolate to_string(i)", "let i = 7\n    assert(\"n={to_string(i)}\" == \"n=7\")"),
    ("expr_interp_escaped", "Escaped braces in string", "Preserve {{literal}}", "let s = \"{{literal}}\"\n    assert(s.length == 9 and str_contains(s, \"literal\"))"),
    ("if_expr_string_len", "if-expr branch type inference", "Call .length on if-expr String", "let s = if true { str_trim(\"  abc  \") } else { \"\" }\n    assert(s.length == 3)"),
    ("match_expr_string_len", "match-expr branch type inference", "Call .length on match-expr String", "let s = match 1 { 0 => \"\", _ => str_trim(\"  ok  \") }\n    assert(s.length == 2)"),
    ("tuple_destructure_pair", "Tuple destructuring pair", "Destructure (Int, String)", "let (a, b) = (10, \"hi\")\n    assert(a == 10 and b == \"hi\")"),
    ("tuple_destructure_wildcard", "Tuple destructuring wildcard", "Skip middle element with _", "let (x, _, z) = (1, \"skip\", 3)\n    assert(x + z == 4)"),
    ("tuple_dot_access", "Tuple .0 and .1 access", "Read tuple via .0 and .1", "let p = (7, 8)\n    assert(p.0 + p.1 == 15)"),
    ("map_index_assign", "Map index assignment", "Set map entries via m[k] = v", "let mut m: Map[String, Int] = map_new()\n    m[\"a\"] = 5\n    m[\"b\"] = 7\n    assert(m[\"a\"] + m[\"b\"] == 12)"),
    ("list_index_assign", "List index assignment", "Update list via xs[i] = v", "let mut xs = [1, 2, 3]\n    xs[1] = 20\n    assert(xs[0] + xs[1] + xs[2] == 24)"),
    ("ufcs_string_trim", "String UFCS .trim()", "Call s.trim().to_upper()", "let s = \"  hi  \".trim().to_upper()\n    assert(s == \"HI\")"),
    ("ufcs_map_methods", "Map UFCS methods", "Use m.set, m.has, m.get_or", "let mut m: Map[String, Int] = map_new()\n    m = m.set(\"k\", 9)\n    assert(m.has(\"k\") and m.get_or(\"k\", 0) == 9)"),
    ("for_range_exclusive", "For exclusive range", "Loop 0..5", "let mut c = 0\n    for i in 0..5 { c = c + i }\n    assert(c == 10)"),
    ("for_range_inclusive", "For inclusive range", "Loop 1..=5", "let mut c = 0\n    for i in 1..=5 { c = c + i }\n    assert(c == 15)"),
    ("one_arg_assert", "1-arg assert ergonomics", "Use 1-arg and 2-arg assert", "assert(2 + 2 == 4)\n    assert(2 + 2 == 4, \"math holds\")"),
]
for idx, (slug, title, prompt, body) in enumerate(ergo_specs, 1):
    add(f"gym_ergo_{idx:03d}_{slug}", "ergonomics", title, prompt, f"fn main() -> Int {{\n    {body}\n    return 0\n}}")

assert len(tasks) == 104, f"Expected 104 tasks, got {len(tasks)}"

out_path = Path(__file__).resolve().parent.parent / "evals" / "gym" / "tasks.jsonl"
out_path.parent.mkdir(parents=True, exist_ok=True)
with out_path.open("w", encoding="utf-8") as f:
    for t in tasks:
        f.write(json.dumps(t, ensure_ascii=False) + "\n")

print(f"Wrote {len(tasks)} tasks to {out_path}")
