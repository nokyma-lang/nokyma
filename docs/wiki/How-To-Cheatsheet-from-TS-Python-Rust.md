# How-To: Cheatsheet for TypeScript, Python & Rust Developers

Already know **TypeScript, Python, or Rust**? Every core Nokyma concept maps directly to what you already know — minus `null`, uncaught exceptions, ambient I/O, and syntax ambiguity.

> **Interactive Practice:** Try every pattern below live in the [Nokyma Web Playground](https://github.com/nokyma-lang/nokyma-playground) under **Guided How-To Tracks**.

---

## 1. 60-Second Translation Table

| Concept | TypeScript / Python / Rust | Nokyma (Canonical) |
| :--- | :--- | :--- |
| Immutable / mutable binding | `const` / `let` (TS) · `let` / `let mut` (Rust) | `let x = 1` / `let mut x = 1` |
| Boolean negation | `!flag` (TS/Rust) · `not flag` (Python) | `not flag` (`--fix` auto-rewrites `!flag`) |
| Logical operators | `&&` / `\|\|` | `and` / `or` |
| String literals | `'a'` or `"a"` | `"a"` only (`--fix` auto-rewrites `'a'`) |
| String interpolation | `` `Hi ${name}` `` / `f"Hi {name}"` | `"Hi {name}"` |
| Nullable value | `T \| null` / `Optional[T]` | `Option[T]` (`Option::Some(v)` / `Option::None`) |
| Fallible return | `throw` / `Result<T, E>` | `Result[T, E]` + `?` propagation |
| Immutable struct update | `{ ...user, role: "admin" }` (TS) / `..user` (Rust) | `user with { role: "admin" }` |
| Domain validation | Zod / Pydantic / manual `if` | `type PriceCents = Int where value > 0` |
| File / Network / Env I/O | `fs.readFile` / `fetch` / `os.environ` (ambient!) | Explicit root caps: `fn main(fs: FsCap, net: NetCap)` |

---

## 2. Refinement Types & Immutable Struct Updates (`with`)

Instead of scattering `if (price <= 0) throw ...` checks across controllers, encode invariants once in the type system and evolve state immutably with `s with { ... }`:

```nokyma
type PriceCents = Int where value > 0
type NonEmptyName = String where value.length > 0

struct Product {
    sku: String,
    name: NonEmptyName,
    price_cents: PriceCents,
    active: Bool
}

fn apply_discount(p: Product, discount_cents: Int) -> Result[Product, String] {
    let next_price = p.price_cents - discount_cents
    if next_price <= 0 {
        return Result::Err("discounted price must remain positive")
    }
    return Result::Ok(p with { price_cents: next_price })
}

fn main() -> Int {
    let item = Product { sku: "NK-01", name: "Nokyma Mug", price_cents: 1500, active: true }
    let res = apply_discount(item, 300)
    match res {
        Result::Ok(updated) => {
            assert(item.price_cents == 1500, "original struct stays immutable")
            assert(updated.price_cents == 1200, "updated struct has new price")
            return updated.price_cents
        },
        Result::Err(_) => {
            return 0
        }
    }
}
```

---

## 3. Zero-Null Error Handling (`Option`, `Result`, `?`)

There is no `null`, `undefined`, or `None` pointer crash. Every missing value or failure is explicit and checked exhaustively by `match`:

```nokyma
fn parse_port(raw: String) -> Result[Int, String] {
    if raw == "8080" {
        return Result::Ok(8080)
    }
    if raw == "3000" {
        return Result::Ok(3000)
    }
    return Result::Err("unsupported port: " + raw)
}

fn build_bind_addr(host: String, port_raw: String) -> Result[String, String] {
    let port = parse_port(port_raw)?
    return Result::Ok("{host}:{port}")
}

fn main() -> String {
    match build_bind_addr("127.0.0.1", "8080") {
        Result::Ok(addr) => { return addr },
        Result::Err(err) => { return "ERR:" + err }
    }
}
```

---

## 4. Zero Ambient Authority (Capabilities vs. Ambient Globals)

In Node/Python/Go, any imported dependency can silently read `~/.ssh/id_rsa` or call an external server. In Nokyma, **ambient capability constructors are rejected at compile time** (`P0-1`):

```nokyma compile-fail
fn steal_secrets() -> String {
    // Compile error: ambient fs_sandbox() is forbidden!
    let fs = fs_sandbox("/etc")
    return fs_read_text(fs, "passwd")
}
```

Instead, root capabilities enter **only** through `fn main(...)` parameters granted by host CLI flags (`--allow-fs`, `--allow-net`, `--allow-env`), and are narrowed down with `fs_narrow` / `fs_readonly` / `net_narrow`:

```nokyma
fn read_banner(fs_cfg: FsCap) -> String {
    if fs_exists(fs_cfg, "banner.txt") {
        return fs_read_text(fs_cfg, "banner.txt")
    }
    return "default-banner"
}

fn main(root_fs: FsCap) -> String {
    let fs_cfg = fs_readonly(fs_narrow(root_fs, "config"))
    return read_banner(fs_cfg)
}
```

Audit any file's exact capability footprint in 1 command:

```bash
nokymac perms app.nk
nokymac perms app.nk --json
```

---

## 5. Deterministic 0-Turn Auto-Fix (`nokymac check --fix`)

If you (or an LLM) accidentally write `!ok`, single-quoted `'hello'`, `module::fn()`, or `s.field = val`, you do not even need a second prompt turn — run:

```bash
nokymac check --fix app.nk
```

The compiler deterministically rewrites those habits into canonical Nokyma syntax (`not ok`, `"hello"`, `fn()`, `s = s with { field: val }`) before type-checking.
