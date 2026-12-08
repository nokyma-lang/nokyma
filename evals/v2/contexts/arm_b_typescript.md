# Target Language Quick Reference: TypeScript (strict) — Arm B (Token-Budget-Matched)

## 1. Core Types & Bindings
- Strict mode (`strict: true`, `noUncheckedIndexedAccess: true`, ESM `"module": "NodeNext"`).
- Bindings: `const x = 10` (immutable), `let y: number = 0` (mutable). Prefer `readonly` on fields and arrays.
- Primitives: `number`, `string`, `boolean`, `void`, `null`, `undefined`, `bigint`. Avoid `any`; use interfaces or union types.
- Discriminated unions: `export type Res<T> = { ok: true; value: T } | { ok: false; error: string }`.
- Exhaustive narrowing via `switch` or `if (res.ok)` checks.

## 2. Collections & String Helpers
- Arrays: `const xs: number[] = []`, `xs.push(v)`, `xs.length`, `xs[i]` (guard `undefined` under `noUncheckedIndexedAccess`), `Array.isArray(x)`.
- Maps/Records: `new Map<string, V>()` (`get`, `set`, `has`, `delete`, `size`), `Record<string, V>`, `Object.entries(r)`.
- Strings: `s.trim()`, `s.split(sep)`, `s.includes(sub)`, `s.startsWith(p)`, `s.endsWith(sfx)`, `s.slice(start, end)`, `s.replaceAll(a, b)`, `s.toLowerCase()`, `s.toUpperCase()`, `s.indexOf(sub)`, `Number.parseInt(s, 10)`, `String(n)`.

## 3. Error Handling & Typed Contracts
- Prefer explicit discriminated union results (`{ ok: true; value } | { ok: false; error }`) over throwing untyped exceptions when the task specifies structured errors.
- Always validate `Number.isInteger(...)` and `Number.isFinite(...)` for integer domain inputs.
- Never use floating-point arithmetic for monetary values; keep all currency amounts as integer minor units (cents) with `Math.trunc` / integer division.

## 4. Multi-File Imports & Namespaces
- Use standard ES Modules with explicit `.js` extensions on relative imports (`import { addMoney } from "./money.js";`) as required by TypeScript `NodeNext` module resolution.
- Export every required function, type, and interface with named `export` declarations (`export function ...`, `export interface ...`, `export type ...`).
- Keep all imports confined to relative paths within the task workspace and Node.js built-ins (`node:worker_threads`, `node:crypto`).

## 5. Concurrency Primitives
- Node.js supports `async`/`await`, `Promise.all`, `Promise.allSettled`, bounded queues, and `node:worker_threads`.
- Respect bounded concurrency limits and settle all workers/promises cleanly without hanging handles.
- Aggregate concurrent results deterministically (preserving index order or commutative sums).

## 6. Strict Verifier & Common Pitfalls
- Verified with `tsc --strict --noUncheckedIndexedAccess` + `node --test` against a hidden external oracle `.test.ts` file.
- Top pitfalls: forgetting `.js` extension in relative ESM imports; indexing arrays without guarding `undefined` under `noUncheckedIndexedAccess`; implicit `any` on parameters; floating-point drift on division.
