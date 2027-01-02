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

## Discarded branch values / Valores de rama descartados

[Beta #294](https://github.com/nokyma-lang/nokyma/issues/294) · Source checkout / Código fuente de la beta. Requires Rust and Python 3.

```bash
cargo test --locked --test p1_294
cargo test --locked --lib discarded_units_respect_interior_cancellation_checkpoints
cargo test --locked --release --test p1_294 -- --ignored --nocapture > target/branches.log
python3 benchmarks/branch_pairs.py < target/branches.log > target/branches.json
```

The test compiles the same IR twice. It alternates which version runs first, discards two warm-up pairs and records 30 pairs in nanoseconds. Each sample uses a fresh VM. Only the entry call is timed. The columns in each pair are always baseline then candidate. Compare medians on the same host. The frames control measures 300,000 calls including loop overhead. It does not isolate a single call's latency.

La prueba compila dos veces la misma IR. Alterna el orden, descarta dos pares de calentamiento y registra 30 pares en nanosegundos. Cada muestra usa una VM nueva. Solo se mide la ejecución de la función de entrada. Cada par guarda primero la referencia y después la candidata. Compara medianas en la misma máquina. El control de marcos mide 300 000 llamadas incluido el bucle.

Accept at least 10% lower median time on both Collatz and the alternating branch loop. Investigate any repeatable regression above 3% on the other workloads. CI smoke runs check results and logical steps. They cannot establish a speedup.

Se exige una reducción de al menos el 10 % en la mediana de Collatz y del bucle de ramas alternas. Hay que investigar cualquier regresión reproducible superior al 3 % en las demás cargas. Las ejecuciones breves de CI comprueban resultados y pasos lógicos. Para medir rendimiento se necesita la serie completa.

### Results / Resultados (#294)

The compiler now emits `DISCARD_UNIT` for `PUSH_UNIT; POP` and `PUSH_UNIT; JUMP <pop>` when the target is a `POP`. Other entries to the join stay valid. At a step limit or cancellation checkpoint the VM can execute the original tail. The opcode profile still counts the logical instructions. No source changes or new CLI flag are required.

El compilador emite `DISCARD_UNIT` cuando el valor se descarta directamente o mediante un salto a `POP`. Conserva las demás entradas al punto de unión, las cuotas, los controles de cancelación y el recuento lógico de instrucciones. No requiere cambios en el código Nokyma.

Local Linux x86-64, AMD EPYC 9V74, rustc 1.101.0, release without counters. Median VM execution time in ms / Medianas de ejecución de la VM en ms.

| Workload / Carga | Off → on (1) | Off → on (2) |
|---|---:|---:|
| Collatz | 1255.27 → 1053.53 | 1227.62 → 1044.44 |
| Alternating branches / Ramas alternas | 116.62 → 100.12 | 122.37 → 102.61 |
| Call frames / Llamadas | 41.72 → 41.90 | 37.36 → 38.27 |
| JSON | 42.82 → 37.02 | 43.26 → 38.57 |
| Maps / Mapas | 177.21 → 174.14 | 185.42 → 171.75 |
| Channels / Canales | 67.82 → 75.19 | 83.45 → 77.84 |

Frames, JSON and maps had zero matching sites. Their differences show timing noise. Channels varied in both directions. An additional 120 pairs measured 65.74 → 66.28 ms (+0.82%). These results apply to the two control loops on this host. CI builds with counter support, so compare those artifacts separately.

Las llamadas, JSON y mapas no contenían secuencias optimizables. Sus diferencias reflejan variabilidad. En canales, 120 pares adicionales dieron 65,74 → 66,28 ms (+0,82 %). Las mejoras de los dos bucles se midieron en esta máquina. Analiza por separado los artefactos de CI compilados con soporte de contadores.

```bash
CHANNELS_ONLY=1 PAIRS=120 cargo test --locked --release --test p1_294 -- --ignored --nocapture
```

## HTTP application / Aplicación HTTP

[Beta #299](https://github.com/nokyma-lang/nokyma/issues/299) · Linux source checkout after the published `v0.10.0-beta.4`. Run from the repository root / Ejecuta desde la raíz del código fuente.

```bash
cargo build --locked --release --features bench-counters --bin nokymac --example phase_probe
cargo build --locked --release -p nokyma-rt-cabi
python3 benchmarks/test_http_application.py
target/release/nokymac run --allow-net '127.0.0.1:*' benchmarks/http_json/cancel.nk
python3 benchmarks/http_application.py --require-native --runs 4 --requests 100
```

Read `target/http-application.json`. The [target reports](Target-Reports) describe the original `benchmarks/http_json/server.nk`. A temporary copy changes only the listening port to zero and the readiness message to announce the assigned loopback address. An independent Python client alternates GET and POST on fresh connections, checks the response status, headers and exact JSON sequence, then checks the final count and exit after `/__stop`. Missing and insufficient network grants must fail before readiness.

After [#304](https://github.com/nokyma-lang/nokyma/issues/304), CI requires both VM and C AOT samples. The runner emits C, links and runs the native server, alternating backend order. A separate `http_accept_once` control tests the harness and never enters application results. Rebuild the C ABI library alongside the compiler. Full requests now pass each UTF-8 field with its byte length so embedded NUL bytes in the body survive.

The #292 probe records preparation phases in nanoseconds. Startup covers process launch through readiness. Request time includes connection, server and response transfer. Stop time includes the final request and process exit. These clocks cannot isolate VM execution. The #304 tests cover malformed requests, oversized bodies, disconnects and sanitizer checks.

The #299 cancellation probe expects WAITING and JOINED without a stop request. In both engines the task token interrupts `http_accept_req` while waiting for a connection or reading an incomplete request. It leaves the shared listener open. Linux with glibc uses poll, other platforms retry nonblocking accepts. The 20 ms polling and read intervals are not a latency guarantee.

Consulta `target/http-application.json`. Los informes corresponden al servidor original. Una copia temporal usa un puerto local asignado por el sistema y anuncia su dirección. El cliente alterna GET y POST, comprueba estado, cabeceras, secuencia JSON y cierre, y verifica que los permisos ausentes o insuficientes impidan el arranque.

Tras la #304, CI exige ejecutar tanto la VM como el binario nativo. El control con `http_accept_once` queda fuera de los resultados. Recompila la biblioteca C ABI junto con el compilador. Cada campo UTF-8 incluye su longitud en bytes para conservar los bytes nulos del cuerpo. Los tiempos separan preparación, arranque, peticiones y cierre. Las pruebas de la #304 cubren entradas inválidas, exceso de tamaño, desconexiones y sanitizadores.

La prueba de cancelación de la #299 espera WAITING y JOINED sin enviar una petición de cierre. En ambos motores el token de la tarea permite interrumpir `http_accept_req` mientras espera una conexión o lee una petición incompleta. El socket de escucha compartido permanece abierto. Linux con glibc usa poll y las demás plataformas reintentan la aceptación sin bloqueo. Los intervalos de consulta y lectura de 20 ms no garantizan una latencia máxima.
