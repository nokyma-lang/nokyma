> [🇬🇧 English](tutorial.md) | 🇪🇸 **Español**

# Tutorial Rápido de Nokyma (`v0.10.0-alpha.3`)

Esta guía práctica te lleva en 10 minutos desde tu primer programa `.nk` hasta contratos ejecutables, ADTs genéricos, closures, concurrencia Share-Nothing, compilación nativa AOT y `--emit-rust`.

> **Regla de oro sintáctica:** En Nokyma **no existen puntos y coma (`;`)**. Las sentencias se separan por saltos de línea, las variables son inmutables por defecto (`let`) y la mutabilidad es explícita (`let mut`).

---

## 1. Hola Mundo y Contratos Exactos

Guárdalo como `hola.nk`:

```nokyma
type PositiveInt = Int where value > 0

fn double_positive(x: PositiveInt) -> Int
    ensures result == x * 2
{
    return x * 2
}

fn main() -> Int {
    let ans = 21 |> double_positive
    print("Resultado: " + to_string(ans))
    return ans
}
```

Valida y ejecuta:

```bash
nokymac check --json hola.nk
nokymac run hola.nk
nokymac build --native -o /tmp/hola_bin hola.nk && /tmp/hola_bin
```

---

## 2. ADTs Genéricos de Usuario, Closures y `match` Exhaustivo

Nokyma no tiene `null` ni `try/catch/throw`. Los fallos recuperables se modelan con tipos suma (incluyendo ADTs genéricos):

```nokyma
type Res[T] = Ok(T) | Err(String)

fn safe_div(a: Int, b: Int) -> Res[Int] {
    if b == 0 {
        return Res::Err("division by zero")
    }
    return Res::Ok(a / b)
}

fn apply_twice(x: Int, f: Fn(Int) -> Int) -> Int {
    return f(f(x))
}

fn main() -> Int {
    let r = safe_div(84, 2)
    let base = match r {
        Res::Ok(v) => v,
        Res::Err(_) => 0,
    }
    return apply_twice(base, (n: Int) => n + 1)
}
```

---

## 3. Concurrencia Share-Nothing Acotada (`sync` / `spawn` / `Channel[T]`)

```nokyma
type JobMsg = Work(Int) | Stop

task worker(jobs: Channel[JobMsg], out: Channel[Int]) {
    let mut active = true
    while active {
        match recv(jobs) {
            JobMsg::Work(n) => { let _ = send(out, n * n) },
            JobMsg::Stop => { active = false },
        }
    }
}

fn main() -> Int {
    let jobs: Channel[JobMsg] = channel_bounded(16)
    let out: Channel[Int] = channel_bounded(16)
    let mut sum = 0
    sync {
        spawn worker(jobs, out)
        let _ = send(jobs, JobMsg::Work(3))
        let _ = send(jobs, JobMsg::Work(4))
        let _ = send(jobs, JobMsg::Stop)
        sum = recv(out) + recv(out)
    }
    return sum
}
```

Compílalo a binario nativo `pthreads` (~50 KB, `< 1 MB` RSS) o a un proyecto Rust independiente:

```bash
nokymac build --native -o /tmp/workers workers.nk && /tmp/workers
nokymac build --emit-rust -o /tmp/workers_rs workers.nk
```

---

## 4. Imports con Namespace, Tests Nativos y Formateador

```nokyma
import "std/http_router.nk" as router

test "coincide ruta de mascotas" {
    assert(router::route_match("/pets/:id", "/pets/42"), "la ruta debe coincidir")
}
```

Ejecuta el formateador y los tests nativos:

```bash
nokymac fmt --check .
nokymac test --json .
```

---

## 5. Siguientes Pasos

- Lee el [Manual de Referencia del Lenguaje (LRM)](language_reference.es.md).
- Consulta la [Arquitectura del Compilador y Workspace](architecture.es.md) y los [Benchmarks y Frontera AOT/VM](benchmarks.es.md).
- Explora los 14 módulos embebidos `std/*.nk` y las 344 primitivas stdlib en [`../api/stdlib_reference.md`](../api/stdlib_reference.md).
