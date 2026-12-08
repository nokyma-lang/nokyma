> [🇬🇧 English](benchmarks.md) | 🇪🇸 **Español**

# Benchmarks Reproducibles de Runtime, HTTP y Memoria de Nokyma

Todos los benchmarks de este documento son **100% reproducibles** con [`benchmarks/run_benchmarks.py`](../../benchmarks/run_benchmarks.py) y comparan **Nokyma AOT (`-O3`)** y **Nokyma Bytecode VM** frente a implementaciones equivalentes en **C (`gcc -O3`)**, **Rust (`rustc -O`)**, **Go (`go build`)** y **Python 3.12** en el mismo hardware.

> **Frontera Honesta AOT vs. VM:**
> - **Nokyma AOT (`nokymac build --native`)** compila cómputo, `Map`, JSON RFC 8259 zero-copy, `Matrix` SIMD y concurrencia `pthreads` (con aislamiento `setjmp` por tarea) a binarios ELF `-O3` de `~50 KB` usando **`0.50–0.75 MB` de RSS**. **No** ejecuta la E/S enterprise completa (`pg_*`, `mongo_*`, `http_listen`/`http_respond`, closures).
> - **Nokyma Bytecode VM (`nokymac run`)** ejecuta las 213 primitivas enterprise de E/S (HTTP/TLS, PostgreSQL 16, MongoDB 7 con SCRAM-SHA-256, SFTP, Email, KV, Queue, closures) en **`~4–5 MB` de RSS**. Es un intérprete de bytecode sin JIT (más lento que Python en bucles puros de CPU, rápido en I/O y JSON). Para generación nativa full-stack, usa `nokymac build --emit-rust`.

## Entorno de Hardware y Compiladores

- **CPU:** Intel(R) Xeon(R) CPU @ 2.30GHz (2 vCPUs, 1 hilo/núcleo, `x86_64`)
- **SO / Kernel:** Linux `6.18.57-x86_64` (Ubuntu 24.04, glibc 2.39)
- **Nokyma:** `nokymac v1.1.0+` (Fase 20: medición aislada de RSS vía `/usr/bin/time -f '%M'`, aritmética `i64` con trampa de overflow por defecto, RC single-thread no-atómico, literales inmortales en `.rodata`, `NkMap` FxHash64, slab pool `NkEnum`, parser JSON RFC 8259 zero-copy en C11, `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`)
- **C:** `gcc 13.3.0` (`-O3`) · **Rust:** `rustc 1.100.0` (`-O`) · **Go:** `go1.24.3 linux/amd64` · **Python:** `Python 3.12.16`
- **Metodología:** 3 ejecuciones por benchmark (mediana en ms); **RSS pico aislado medido por proceso hijo vía GNU `/usr/bin/time -f '%M'`** (sin contaminación de `fork()` del harness Python). Loopback HTTP/1.1 medido sobre 500 peticiones secuenciales tras 10 de calentamiento.

### Reproducir Localmente
```bash
cargo build --release --bin nokymac && cargo build --release -p nokyma-rt-cabi
python3 benchmarks/run_benchmarks.py
```

---

## 1. Parseo JSON — `20,000` Objetos Estructurados (`price_cents` suma = `250,000,000`) — **#1 Velocidad y #1 Memoria**

| Runtime / Parser | Mediana (ms) | RSS Pico Aislado (MB) |
| :--- | ---: | ---: |
| **Nokyma AOT (C11 RFC 8259 zero-copy nativo)** | **`16.52 ms`** | **`0.62 MB`** |
| Go (`encoding/json`) | `57.61 ms` | `6.21 MB` |
| **Nokyma VM (`nokyma-json`)** | **`57.74 ms`** | **`4.19 MB`** |
| Python `3.12` (`json.loads`) | `115.04 ms` | `8.38 MB` |

---

## 2. Loopback HTTP/1.1 JSON — `500` Peticiones Secuenciales — **#1 Throughput**

| Runtime / Servidor | Throughput (req/s) | Latencia p50 (ms) | Latencia p99 (ms) |
| :--- | ---: | ---: | ---: |
| **Nokyma VM (`nokyma-http` + `TCP_NODELAY` + `HttpReply` lineal)** | **`1,996.0 req/s`** | **`0.462 ms`** | **`2.609 ms`** |
| Python `3.12` (`http.server`) | `1,351.6 req/s` | `0.714 ms` | `1.477 ms` |
| Go (`net/http`) | `1,265.6 req/s` | `0.731 ms` | `1.333 ms` |

---

## 3. Cómputo Entero — Pasos de Collatz (`1..=200,000`, suma = `22,938,602`)

| Runtime / Compilador | Mediana (ms) | RSS Pico Aislado (MB) | Notas |
| :--- | ---: | ---: | :--- |
| Rust (`rustc -O`) | `42.07 ms` | `0.93 MB` | Checks de overflow desactivados en release |
| C (`gcc -O3`) | `58.48 ms` | `0.50 MB` | Signed overflow es UB |
| **Nokyma AOT (`-O3`, overflow-safe)** | **`83.90 ms`** | **`0.50 MB`** | **Empata con C en RSS (`0.50 MB`)**, supera a Go (`89.06 ms`), trampa de overflow activa |
| Go (`1.24`) | `89.06 ms` | `1.77 MB` | Complemento a dos envolvente |
| Python `3.12` | `2,851.46 ms` | `7.12 MB` | Interpretado |
| **Nokyma Bytecode VM** | **`9,485.75 ms`** | **`4.10 MB`** | Intérprete sin JIT (más lento que Python en bucles CPU; corregido desde `1,239.67 MB` RSS) |

---

## 4. Mapa Hash — `100,000` Inserciones + `100,000` Consultas (suma = `4,999,950,000`)

| Runtime / Implementación | Mediana (ms) | RSS Pico Aislado (MB) | Notas |
| :--- | ---: | ---: | :--- |
| Go (`map[string]int64`) | `54.51 ms` | `8.64 MB` | SwissTable nativo |
| Rust (`std::collections::HashMap`) | `73.17 ms` | `8.99 MB` | SipHash 1-3 |
| **Nokyma AOT (`NkMap` FxHash64 + RC single-thread + COW)** | **`104.36 ms`** | **`23.24 MB`** | Verificado 0 leaks con ASan/UBSan |
| Python `3.12` (`dict`) | `130.79 ms` | `19.34 MB` | `dict` en C de CPython |
| **Nokyma Bytecode VM (`Arc<BTreeMap>` Perceus COW)** | **`238.37 ms`** | **`24.79 MB`** | Corregido desde timeout `>120s` |

---

## 5. Pool de Workers Concurrente — `4` Workers, `20,000` Mensajes (`suma = 400,000,000`)

| Runtime / Modelo de Concurrencia | Mediana (ms) | RSS Pico Aislado (MB) |
| :--- | ---: | ---: |
| Go (`goroutines` + `chan` con buffer) | `10.98 ms` | `1.77 MB` |
| Rust (`std::sync::mpsc` + 4 hilos OS) | `21.18 ms` | `1.11 MB` |
| **Nokyma AOT (`pthreads` + slab `NkEnum` + `NkChan`)** | **`60.71 ms`** (`47.19 ms` mín.) | **`0.75 MB`** *(menor RSS)* |
| **Nokyma VM (`sync`/`spawn` + `channel_bounded`)** | **`133.29 ms`** | **`4.82 MB`** |
| Python `3.12` (`threading` + `queue.Queue`) | `192.55 ms` | `8.12 MB` |

> Verificado con **0 data races** bajo ThreadSanitizer (`-fsanitize=thread`).

---

## 6. Huella de Binarios y Contenedores

- **ELF compilado AOT (`collatz_nk` / `map_nk` / `json_nk` / `workers_nk`)**: `~52–62 KB` (`gcc -O3`, `0.50–0.75 MB` RSS).
- **Binario standalone `nokymac`**: `~6.8 MB` comprimido (`~4.1 MB` RSS en ejecución).
- **Imagen Docker PetShop (`debian:bookworm-slim` + `nokymac` fijado)**: `~115 MB` total comprimida.

Salida JSON cruda de la última ejecución en [`benchmarks/results.json`](../../benchmarks/results.json).
