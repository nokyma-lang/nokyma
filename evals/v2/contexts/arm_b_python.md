# Target Language Quick Reference: Python 3.12 (strict mypy) — Arm B (Token-Budget-Matched)

## 1. Core Types & Bindings
- Python 3.12 with full type annotations verified under `mypy --strict` (`disallow_untyped_defs`, `disallow_incomplete_defs`, `no_implicit_optional`).
- Primitives: `int`, `float`, `str`, `bool`, `None`, `list[T]`, `dict[str, V]`, `tuple[...]`.
- Structured data: `@dataclass(frozen=True)` for immutable value objects and discriminated result dataclasses or `Union` / `|` types.
- Always annotate every function parameter, return type, and empty container (`items: list[int] = []`, `counts: dict[str, int] = {}`).

## 2. Collections & String Helpers
- Lists: `xs: list[int] = []`, `xs.append(v)`, `len(xs)`, `xs[i]`, `sorted(xs)`.
- Dicts: `d: dict[str, int] = {}`, `d.get(k, default)`, `k in d`, `d.pop(k, None)`, `list(d.keys())`, `len(d)`.
- Strings: `s.strip()`, `s.split(sep)`, `sub in s`, `s.startswith(p)`, `s.endswith(sfx)`, `s[start:end]`, `s.replace(a, b)`, `s.lower()`, `s.upper()`, `s.find(sub)`, `str(n)`, `int(s)`.

## 3. Error Handling & Typed Contracts
- When a task requests structured errors, return explicit typed result objects (e.g. `Ok` / `Err` dataclasses or `tuple[bool, ...]`) rather than raising uncaught exceptions.
- Check `isinstance(x, bool)` carefully if validating `int` since `bool` is a subclass of `int` in Python.
- Never use `float` for monetary calculations; use exact `int` minor units (cents) with integer floor division `//` and remainder `%`.

## 4. Multi-File Imports & Namespaces
- Use clean relative or sibling module imports (`from money import ...` or `import money`) within the task workspace directory.
- Keep module-level symbols explicitly typed and exported via standard top-level `def` and `class` definitions (no side effects at import time).
- Stick to the Python standard library (`dataclasses`, `concurrent.futures`, `queue`, `threading`, `re`, `json`, `hmac`, `hashlib`, `urllib.parse`).

## 5. Concurrency Primitives
- Use `queue.Queue(maxsize=cap)` for bounded channels and `concurrent.futures.ThreadPoolExecutor(max_workers=n)` or `threading.Thread` for worker pools and multi-stage pipelines.
- Terminate worker threads cleanly with explicit sentinel objects (`None` or a typed stop marker) and `join()` every worker before returning.
- Aggregate outputs deterministically without race conditions or shared mutable state without locks.

## 6. Strict Verifier & Common Pitfalls
- Verified with `mypy --strict` + `pytest -q` against a hidden external oracle `test_oracle.py` file.
- Top pitfalls: missing type annotations on helper functions or empty lists/dicts; forgetting `isinstance(..., ...)` narrowing before accessing union fields; `float` division `/` instead of `//` for integer cents; leaking unjoined threads.
