> 🇬🇧 **English** | [🇪🇸 Español](tutorial.es.md)

# Nokyma 10-Minute Quickstart Tutorial (`v0.10.0-alpha.1`)

This hands-on guide takes you from your first `.nk` program to contracts, generic ADTs, closures, Share-Nothing concurrency, native AOT compilation, and `--emit-rust`.

> **Golden Syntax Rule:** Nokyma has **no semicolons (`;`)**. Statements are separated by newlines, variables are immutable by default (`let`), and mutability is explicit (`let mut`).

---

## 1. Hello World & Exact Contracts

Save as `hello.nk`:

```nokyma
type PositiveInt = Int where value > 0

fn double_positive(x: PositiveInt) -> Int
    ensures result == x * 2
{
    return x * 2
}

fn main() -> Int {
    let ans = 21 |> double_positive
    print("Result: " + to_string(ans))
    return ans
}
```

Check and run:

```bash
nokymac check --json hello.nk
nokymac run hello.nk
nokymac build --native -o /tmp/hello_bin hello.nk && /tmp/hello_bin
```

---

## 2. User-Defined Generic ADTs, Closures & Exhaustive `match`

Nokyma has no `null` and no `try/catch/throw`. Model failures with sum types (including generic ADTs):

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

## 3. Bounded Share-Nothing Concurrency (`sync` / `spawn` / `Channel[T]`)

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

Compile to native `pthreads` ELF (~50 KB, `< 1 MB` RSS) or standalone Rust project:

```bash
nokymac build --native -o /tmp/workers workers.nk && /tmp/workers
nokymac build --emit-rust -o /tmp/workers_rs workers.nk
```

---

## 4. Namespaced Imports, Native Tests & Formatter

```nokyma
import "std/http_router.nk" as router

test "matches pet route" {
    assert(router::route_match("/pets/:id", "/pets/42"), "route must match")
}
```

Run formatting and native tests:

```bash
nokymac fmt --check .
nokymac test --json .
```

---

## 5. Next Steps

- Read the full [Language Reference Manual](language_reference.md).
- Understand the [Compiler & Workspace Architecture](architecture.md) and [Benchmarks & AOT/VM Boundary](benchmarks.md).
- Explore the 14 embedded `std/*.nk` modules and 344 stdlib primitives in [`../api/stdlib_reference.md`](../api/stdlib_reference.md).
