# Paired backend measurements / Mediciones de VM y AOT

[Core #292](https://github.com/nokyma-lang/nokyma/issues/292) · Beta source checkout with the phase probe. The published `v0.10.0-beta.4` binary alone cannot run these measurements. El banco de pruebas requiere compilar el código fuente con la sonda.

## Reproduce / Reproducir

Run at repository root on Linux with Rust, Python 3 and GCC. Use trusted sources only. The runner compiles and executes the fixtures.

```bash
cargo build --locked --release --features bench-counters --bin nokymac --example phase_probe
python3 benchmarks/run_benchmarks.py --paired --smoke --counters --runs 2 --warmup 0 --out target/smoke.json
python3 benchmarks/test_paired.py target/smoke.json
python3 benchmarks/run_benchmarks.py --paired --counters --runs 30 --warmup 2 --out target/paired.json
python3 benchmarks/test_paired.py target/paired.json
```

The tiny control returns 42. El control mínimo devuelve 42.

```nokyma
fn main() -> Int {
    return 42
}
```

Use `--workloads loops,json,maps,channels,tiny` to select cases. The runner removes benchmark printing from the entry functions. Before accepting samples it checks both engines against Python Collatz counts, JSON field totals, the sum of map values, the sum of odd integers sent through channels and the tiny constant. It checks every subsequent result too. A mismatch aborts the run.

## Read the evidence

Read `workloads.<case>.raw` for alternating pairs. Each row has an order and nanoseconds under `ns`. Compare the same clock across backends. `summary_ns` gives median, sample standard deviation and interpolated p95. Compare architectures separately and retain the commit, toolchain and fixture hashes.

| Clock | Scope |
|---|---|
| frontend | Read, parse, resolve imports and type check |
| ir | Lower AST and run Perceus |
| bytecode_lower | Compile the bytecode module |
| native_emit | Generate C |
| compile_link | Write temporary C, invoke native compiler and linker |
| vm_setup | Create a fresh VM sharing only the first immutable bytecode module |
| vm_execute / native_execute | Execute the entry function. VM includes entry dispatch. Native uses a monotonic timer around the generated call |
| vm_process / native_process | Parent wall time including startup, output and exit. VM CLI loads source. Native launches a built executable |

The probe measures preparation again on each pair. The native process prints its timing to stderr. Process time already includes execution. Subtracting the entry clock does not isolate pure OS startup. Tiny entry times are sensitive to timer resolution and compiler folding.

With `--counters`, a second fresh VM records root VM opcode frequencies, call instructions and Perceus statistics. Child VM instructions are excluded. The probe allocator counts successful Rust allocations and reallocations across threads and their requested bytes during the entry call, including instrumentation. Bytes are cumulative, not peak resident memory. `counter_overhead_pct` is 100 × (instrumented median / plain median − 1) within the same probe binary. It does not estimate compile-time feature overhead. Omit the option for plain runs. Production builds omit the opcode feature and the benchmark allocator.

## Guía para agentes

Para evaluar una optimización compara `vm_execute` con `native_execute`. Para medir la experiencia de ejecutar un comando usa los tiempos de proceso y ten en cuenta que el binario nativo ya está compilado. Consulta por separado el coste de generar y enlazar ese binario. Cada ejecución de VM empieza con estado nuevo. Se descartan la verificación inicial y los calentamientos.

La prueba corta valida el formato y los resultados. Para conclusiones de rendimiento usa los 30 pares del flujo semanal o manual por arquitectura, la mediana, la desviación y el p95. El artefacto `backend-phases-*` conserva las muestras. Los contadores miden también parte del trabajo de instrumentación. Los SLO históricos siguen en el flujo original sin `--paired`. Para comprobar primero si una aplicación admite AOT consulta [Compatibilidad por aplicación](Target-Reports).
