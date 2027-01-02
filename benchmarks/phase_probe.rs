//! Private stdin protocol for run_benchmarks.py. Only run trusted benchmark fixtures.
use nokymac::{
    codegen,
    frontend::loader,
    ir::{lower::LoweringContext, perceus::PerceusPass},
    runtime::{
        bytecode::{BytecodeCompiler, BytecodeVm},
        vm::Value,
    },
    semantic::typecheck::TypeChecker,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    io::{self, BufRead, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::Instant,
};

struct Meter;
static ENABLED: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

fn record(ptr: *mut u8, size: usize) -> *mut u8 {
    if !ptr.is_null() && ENABLED.load(Relaxed) {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size as u64, Relaxed);
    }
    ptr
}

// SAFETY: identical pointers and layouts are forwarded to System. Counter updates
// do not allocate. The benchmark process runs only one sample at a time.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(unsafe { System.alloc(layout) }, layout.size())
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(unsafe { System.alloc_zeroed(layout) }, layout.size())
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(unsafe { System.realloc(ptr, layout, size) }, size)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static HEAP: Meter = Meter;

fn timed<T>(f: impl FnOnce() -> T) -> (T, u128) {
    let start = Instant::now();
    let value = f();
    (value, start.elapsed().as_nanos())
}

mod json_reads;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "--json-reads") {
        return json_reads::run();
    }
    let mut shared = None;
    for command in io::stdin().lock().lines().map_while(Result::ok) {
        match command.as_str() {
            "prepare" | "prepare-http-vm" | "prepare-http-native" => {
                let (ast, frontend) = timed(|| {
                    let (ast, _) = loader::load_program_from_file(Path::new(&args[1])).unwrap();
                    TypeChecker::new().check_program(&ast).unwrap();
                    ast
                });
                let (ir, ir_ns) = timed(|| {
                    let mut ir = LoweringContext::new().lower_program(&ast);
                    PerceusPass::transform_module(&mut ir);
                    ir
                });
                let (module, lower) =
                    timed(|| Arc::new(BytecodeCompiler::compile_module(&ir).unwrap()));
                shared.get_or_insert(module);
                if command == "prepare-http-vm" {
                    println!(r#"{{"frontend":{frontend},"ir":{ir_ns},"bytecode_lower":{lower}}}"#);
                    io::stdout().flush().unwrap();
                    continue;
                }
                let (source, emit) = timed(|| codegen::emit_c11_program(&ir).unwrap());
                if command == "prepare-http-native" {
                    // The client owns the HTTP clock. Keep the server entry point intact.
                    let (_, link) = timed(|| {
                        codegen::compile_emitted_c(&source, Path::new(&args[2]), None).unwrap()
                    });
                    println!(r#"{{"native_emit":{emit},"compile_link":{link}}}"#);
                    io::stdout().flush().unwrap();
                    continue;
                }
                // Both clocks surround the application entry, excluding process setup.
                let marker = "    NkVal res = nk_fn_main();";
                assert_eq!(source.matches(marker).count(), 1);
                let measured = source.replace(marker, r#"    struct timespec begin, end;
    if (clock_gettime(CLOCK_MONOTONIC, &begin)) return 2;
    NkVal res = nk_fn_main();
    if (clock_gettime(CLOCK_MONOTONIC, &end)) return 2;
    fprintf(stderr, "execution_ns=%lld\n", (long long)(end.tv_sec-begin.tv_sec)*1000000000LL + end.tv_nsec-begin.tv_nsec);"#);
                let (_, link) = timed(|| {
                    codegen::compile_emitted_c(&measured, Path::new(&args[2]), None).unwrap()
                });
                println!(
                    r#"{{"frontend":{frontend},"ir":{ir_ns},"bytecode_lower":{lower},"native_emit":{emit},"compile_link":{link}}}"#
                );
            }
            "vm" | "profile" => {
                let profile = command == "profile";
                let (mut vm, setup) =
                    timed(|| BytecodeVm::from_shared(Arc::clone(shared.as_ref().unwrap())));
                if profile {
                    vm.enable_opcode_counts();
                }
                ALLOCS.store(0, Relaxed);
                BYTES.store(0, Relaxed);
                ENABLED.store(profile, Relaxed);
                let (result, elapsed) = timed(|| vm.execute_function("main", vec![]).unwrap());
                ENABLED.store(false, Relaxed);
                let Value::Int(value) = result else {
                    panic!("expected Int")
                };
                let extra = if let Some(ops) = vm.opcode_counts() {
                    let stats = vm.memory_stats();
                    let calls = ops.get("Call").copied().unwrap_or(0)
                        + ops.get("CallDirect").copied().unwrap_or(0);
                    format!(
                        r#","counters":{{"allocations":{},"requested_bytes":{},"opcodes":{ops:?},"calls":{calls},"steps":{},"dups":{},"drops":{},"moves":{},"in_place_reuses":{}}}"#,
                        ALLOCS.load(Relaxed),
                        BYTES.load(Relaxed),
                        stats.steps,
                        stats.dups,
                        stats.drops,
                        stats.moves,
                        stats.in_place_reuses
                    )
                } else {
                    String::new()
                };
                println!(
                    r#"{{"result":{value},"vm_setup":{setup},"vm_execute":{elapsed}{extra}}}"#
                );
            }
            _ => panic!("invalid command"),
        }
        io::stdout().flush().unwrap();
    }
}
