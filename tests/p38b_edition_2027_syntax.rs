//! Phase 38b (Edition 2027 Ergonomics) Integration Tests:
//! - #214: Canonical `for` loops (`for i in a..b`, `for i in a..=b`, `for x in xs`, `for (k, v) in m`)
//!   with `continue` / `break` and VM + AOT C11 parity.
//! - #215: Nominal `newtype`, type-prefixed UFCS (`s.trim()`, `s.to_upper()`, `xs.len()`, `m.has()`),
//!   named & default arguments, unified modifier position (`x: borrow T`), and `nokymac migrate-syntax`.

use std::fs;
use std::process::Command;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p38b_for_loops_ranges_lists_maps_and_aot_parity() {
    let dir = std::env::temp_dir().join(format!("nokyma_p38b_for_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let file = dir.join("loops.nk");
    let src = r#"
fn main() -> Int {
    // 1. Exclusive range with continue
    let mut sum_excl = 0
    for i in 0..5 {
        if i == 2 {
            continue
        }
        sum_excl = sum_excl + i
    }
    assert(sum_excl == 8, "0+1+3+4 = 8")

    // 2. Inclusive range
    let mut sum_incl = 0
    for i in 1..=4 {
        sum_incl = sum_incl + i
    }
    assert(sum_incl == 10, "1+2+3+4 = 10")

    // 3. List iteration with break
    let nums = [10, 20, 30, 40]
    let mut list_sum = 0
    for x in nums {
        if x == 30 {
            break
        }
        list_sum = list_sum + x
    }
    assert(list_sum == 30, "10+20 = 30")

    // 4. Map iteration (k, v)
    let m0 = map_new()
    let m1 = map_set(m0, "luna", 3)
    let m2 = map_set(m1, "max", 5)
    let mut total_age = 0
    let mut key_count = 0
    for (k, v) in m2 {
        assert(k.len() > 0, "map key non-empty")
        total_age = total_age + v
        key_count = key_count + 1
    }
    assert(total_age == 8, "3+5 = 8")
    assert(key_count == 2, "two keys visited")

    print("for_ok:{sum_excl}:{sum_incl}:{list_sum}:{total_age}")
    return 0
}
"#;
    fs::write(&file, src).unwrap();

    // Run on Bytecode VM
    let vm_out = Command::new(nokymac_bin())
        .args(["run", file.to_str().unwrap()])
        .output()
        .expect("run loops.nk on VM");
    assert!(
        vm_out.status.success(),
        "VM failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&vm_out.stdout),
        String::from_utf8_lossy(&vm_out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&vm_out.stdout).contains("for_ok:8:10:30:8"),
        "unexpected VM stdout: {}",
        String::from_utf8_lossy(&vm_out.stdout)
    );

    // Run on AOT C11 native binary to verify multi-backend parity
    let bin_path = dir.join("loops_native");
    let build_out = Command::new(nokymac_bin())
        .args([
            "build",
            file.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
        ])
        .output()
        .expect("build loops.nk");
    assert!(
        build_out.status.success(),
        "AOT build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr)
    );
    let native_out = Command::new(&bin_path).output().expect("run native loops");
    assert!(
        native_out.status.success(),
        "Native binary failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&native_out.stdout),
        String::from_utf8_lossy(&native_out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&native_out.stdout).contains("for_ok:8:10:30:8"),
        "unexpected native stdout: {}",
        String::from_utf8_lossy(&native_out.stdout)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p38b_newtype_ufcs_named_default_args_and_migrate_syntax() {
    let dir = std::env::temp_dir().join(format!("nokyma_p38b_ergo_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // 1. Valid program exercising newtype, UFCS, named & default arguments
    let ok_file = dir.join("ergo.nk");
    let ok_src = r#"
newtype UserId = String
newtype PetId = String

fn greet(name: String, greeting: String = "Hello", suffix: String = "!") -> String {
    return "{greeting}, {name}{suffix}"
}

fn describe_owner(uid: UserId, pid: PetId) -> String {
    return "{uid.value}->{pid.value}"
}

fn main() -> Int {
    let u = UserId("u-42")
    let p = PetId("p-7")
    assert(describe_owner(u, p) == "u-42->p-7", "newtype wrap/unwrap works")

    // UFCS on String, List, Map (including chaining)
    let clean = "  nokyma  ".trim().to_upper()
    assert(clean == "NOKYMA", "chained String UFCS")
    assert(clean.len() == 6, "String .len() UFCS")

    let xs = [1, 2, 3]
    assert(xs.len() == 3, "List .len() UFCS")
    let rev = xs.reverse()
    assert(rev[0] == 3, "List .reverse() UFCS")

    let m = map_new().set("a", 10).set("b", 20)
    assert(m.has("a"), "Map .has() UFCS")
    assert(m.len() == 2, "Map .len() UFCS")

    // Named and default arguments
    assert(greet("Luna") == "Hello, Luna!", "default args")
    assert(greet("Luna", suffix: "?") == "Hello, Luna?", "positional + named arg")
    assert(greet(suffix: "!!", name: "Max", greeting: "Hola") == "Hola, Max!!", "reordered named args")

    print("ergo_ok")
    return 0
}
"#;
    fs::write(&ok_file, ok_src).unwrap();

    let run_out = Command::new(nokymac_bin())
        .args(["run", ok_file.to_str().unwrap()])
        .output()
        .expect("run ergo.nk");
    assert!(
        run_out.status.success(),
        "ergo.nk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr)
    );
    assert!(String::from_utf8_lossy(&run_out.stdout).contains("ergo_ok"));

    // 2. Nominal newtype safety: passing PetId where UserId is expected MUST fail typecheck
    let bad_newtype = dir.join("bad_newtype.nk");
    fs::write(
        &bad_newtype,
        r#"
newtype UserId = String
newtype PetId = String
fn take_user(u: UserId) -> String { return u.value }
fn main() -> Int {
    let p = PetId("p-1")
    let _ = take_user(p)
    return 0
}
"#,
    )
    .unwrap();
    let bad_out = Command::new(nokymac_bin())
        .args(["check", bad_newtype.to_str().unwrap()])
        .output()
        .expect("check bad_newtype.nk");
    assert!(
        !bad_out.status.success(),
        "Passing PetId to UserId parameter must fail nominal typecheck"
    );

    // 3. `nokymac migrate-syntax` unifies legacy `borrow x: T` -> `x: borrow T`
    let legacy = dir.join("legacy.nk");
    fs::write(
        &legacy,
        "fn inspect(borrow clock: ClockCap) -> Int {\n    return clock_now_ms(clock)\n}\n",
    )
    .unwrap();
    let mig_out = Command::new(nokymac_bin())
        .args(["migrate-syntax", legacy.to_str().unwrap()])
        .output()
        .expect("migrate-syntax");
    assert!(
        mig_out.status.success(),
        "migrate-syntax failed: {}",
        String::from_utf8_lossy(&mig_out.stderr)
    );
    let migrated = fs::read_to_string(&legacy).unwrap();
    assert!(
        migrated.contains("fn inspect(clock: borrow ClockCap) -> Int"),
        "expected unified modifier position after migrate-syntax, got:\n{}",
        migrated
    );

    let _ = fs::remove_dir_all(&dir);
}
