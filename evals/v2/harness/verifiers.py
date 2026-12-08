"""Real external language verifiers for Nokyma, TypeScript, Python, and Rust.

Every verifier executes an external, hidden oracle test suite strictly outside
the model's context and parses per-test oracle outcomes.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
RUST_SHARED_TARGET = Path(tempfile.gettempdir()) / "nokyma_evals_v2_rust_target"


@dataclass
class OracleCaseResult:
    name: str
    passed: bool
    detail: str = ""


@dataclass
class VerificationResult:
    language: str
    passed: bool
    compile_ok: bool
    typecheck_ok: bool
    oracle_passed: int
    oracle_total: int
    verifier_latency_ms: float
    tool_calls: int
    error_summary: str
    per_oracle_results: list[OracleCaseResult] = field(default_factory=list)
    raw_output: str = ""

    def to_dict(self) -> dict:
        return {
            "language": self.language,
            "passed": self.passed,
            "compile_ok": self.compile_ok,
            "typecheck_ok": self.typecheck_ok,
            "oracle_passed": self.oracle_passed,
            "oracle_total": self.oracle_total,
            "verifier_latency_ms": round(self.verifier_latency_ms, 2),
            "tool_calls": self.tool_calls,
            "error_summary": self.error_summary,
            "per_oracle_results": [
                {"name": c.name, "passed": c.passed, "detail": c.detail}
                for c in self.per_oracle_results
            ],
        }


def find_nokymac() -> str:
    env_bin = os.environ.get("NOKYMAC_BIN")
    if env_bin and Path(env_bin).is_file():
        return env_bin
    cands = [
        p
        for p in (
            ROOT / "target" / "release" / "nokymac",
            ROOT / "target" / "debug" / "nokymac",
        )
        if p.is_file()
    ]
    if cands:
        return str(max(cands, key=lambda p: p.stat().st_mtime))
    which = shutil.which("nokymac")
    if which:
        return which
    raise FileNotFoundError(
        "nokymac binary not found; build with `cargo build --bin nokymac` or set NOKYMAC_BIN"
    )


def _redact_oracle_paths(text: str, workdir: Path) -> str:
    """Strip temporary workdir prefixes and oracle filenames from repair feedback."""
    cleaned = text.replace(str(workdir), "<workspace>")
    cleaned = re.sub(r"oracle_test\.nk|oracle\.test\.[jt]s|test_oracle\.py|oracle\.rs", "<hidden_oracle>", cleaned)
    return cleaned.strip()[:2500]


def _write_files(base: Path, files: dict[str, str]) -> None:
    for rel, content in files.items():
        # Confinement check: block path traversal in model-emitted file paths
        rel_path = Path(rel)
        if rel_path.is_absolute() or ".." in rel_path.parts:
            raise ValueError(f"unsafe relative file path from model: {rel!r}")
        dest = (base / rel_path).resolve()
        if not dest.is_relative_to(base.resolve()):
            raise ValueError(f"path escapes workspace: {rel!r}")
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(content, encoding="utf-8")


def _copy_tree_contents(src: Path, dst: Path) -> None:
    if not src.is_dir():
        return
    for item in src.rglob("*"):
        if item.is_file():
            rel = item.relative_to(src)
            target = dst / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(item, target)


def verify_nokyma(
    task_dir: Path,
    solution_files: dict[str, str],
    nokymac_bin: str | None = None,
    include_explain: bool = True,
) -> VerificationResult:
    nokymac = nokymac_bin or find_nokymac()
    t0 = time.perf_counter()
    tool_calls = 0

    with tempfile.TemporaryDirectory(prefix="nk_v2_") as tmp:
        workdir = Path(tmp)
        _copy_tree_contents(task_dir / "starter" / "nokyma", workdir)
        try:
            _write_files(workdir, solution_files)
        except ValueError as exc:
            return VerificationResult(
                language="nokyma",
                passed=False,
                compile_ok=False,
                typecheck_ok=False,
                oracle_passed=0,
                oracle_total=0,
                verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
                tool_calls=0,
                error_summary=str(exc),
            )
        _copy_tree_contents(task_dir / "oracles" / "nokyma", workdir)

        oracle_file = workdir / "oracle_test.nk"
        if not oracle_file.is_file():
            raise FileNotFoundError(f"Missing Nokyma oracle: {task_dir / 'oracles' / 'nokyma' / 'oracle_test.nk'}")

        # Step 1: check --json on solution files and oracle
        tool_calls += 1
        chk = subprocess.run(
            [nokymac, "--lang", "en", "check", "--json", str(oracle_file)],
            capture_output=True,
            text=True,
            cwd=str(workdir),
            timeout=25,
        )
        if chk.returncode != 0:
            err = (chk.stdout + "\n" + chk.stderr).strip()
            if include_explain:
                m = re.search(r"NK\d{4}", err)
                if m:
                    tool_calls += 1
                    exp = subprocess.run(
                        [nokymac, "--lang", "en", "explain", m.group(0), "--json"],
                        capture_output=True,
                        text=True,
                        cwd=str(workdir),
                        timeout=10,
                    )
                    if exp.returncode == 0:
                        err += "\nEXPLAIN:\n" + exp.stdout.strip()
            return VerificationResult(
                language="nokyma",
                passed=False,
                compile_ok=False,
                typecheck_ok=False,
                oracle_passed=0,
                oracle_total=0,
                verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
                tool_calls=tool_calls,
                error_summary=_redact_oracle_paths(err, workdir),
                raw_output=err,
            )

        # Step 2: nokymac test --json
        tool_calls += 1
        tst = subprocess.run(
            [nokymac, "test", "--json", str(oracle_file)],
            capture_output=True,
            text=True,
            cwd=str(workdir),
            timeout=30,
        )
        cases: list[OracleCaseResult] = []
        oracle_passed = 0
        oracle_total = 0
        raw = (tst.stdout + "\n" + tst.stderr).strip()
        try:
            payload = json.loads(tst.stdout)
            results_list = payload.get("results") or payload.get("tests") or []
            for item in results_list:
                name = str(item.get("name", "unnamed"))
                ok = bool(item.get("passed", item.get("status") == "pass"))
                detail = str(item.get("error", "") or "")
                cases.append(OracleCaseResult(name=name, passed=ok, detail=detail))
            oracle_total = int(payload.get("total", len(cases)))
            oracle_passed = int(payload.get("passed", sum(1 for c in cases if c.passed)))
        except (json.JSONDecodeError, TypeError, ValueError):
            # Fallback regex parse if stdout had extra lines
            for line in raw.splitlines():
                m_ok = re.search(r"(?:PASS|ok)\s+(.+)", line)
                m_fail = re.search(r"(?:FAIL|FAILED)\s+(.+)", line)
                if m_ok:
                    cases.append(OracleCaseResult(name=m_ok.group(1).strip(), passed=True))
                elif m_fail:
                    cases.append(OracleCaseResult(name=m_fail.group(1).strip(), passed=False))
            oracle_total = len(cases)
            oracle_passed = sum(1 for c in cases if c.passed)

        ok_all = tst.returncode == 0 and oracle_total > 0 and oracle_passed == oracle_total
        return VerificationResult(
            language="nokyma",
            passed=ok_all,
            compile_ok=True,
            typecheck_ok=True,
            oracle_passed=oracle_passed,
            oracle_total=oracle_total,
            verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
            tool_calls=tool_calls,
            error_summary="" if ok_all else _redact_oracle_paths(raw, workdir),
            per_oracle_results=cases,
            raw_output=raw,
        )


def verify_typescript(
    task_dir: Path,
    solution_files: dict[str, str],
) -> VerificationResult:
    tsc = shutil.which("tsc")
    node = shutil.which("node")
    if not tsc:
        raise FileNotFoundError("`tsc` (TypeScript compiler) not found on PATH")
    if not node:
        raise FileNotFoundError("`node` not found on PATH")

    t0 = time.perf_counter()
    tool_calls = 0

    with tempfile.TemporaryDirectory(prefix="ts_v2_") as tmp:
        workdir = Path(tmp)
        (workdir / "package.json").write_text(
            json.dumps({"name": "eval-v2-ts", "type": "module"}, indent=2),
            encoding="utf-8",
        )
        tsconfig = {
            "compilerOptions": {
                "target": "ES2022",
                "module": "NodeNext",
                "moduleResolution": "NodeNext",
                "strict": True,
                "noUncheckedIndexedAccess": True,
                "noImplicitOverride": True,
                "noFallthroughCasesInSwitch": True,
                "esModuleInterop": True,
                "skipLibCheck": True,
                "outDir": "dist",
                "rootDir": ".",
            },
            "include": ["src/**/*.ts", "tests/**/*.ts"],
        }
        (workdir / "tsconfig.json").write_text(json.dumps(tsconfig, indent=2), encoding="utf-8")

        _copy_tree_contents(task_dir / "starter" / "typescript", workdir / "src")
        try:
            # Normalize: if solution keys don't start with src/, place under src/
            normalized = {
                (k if k.startswith("src/") else f"src/{k}"): v
                for k, v in solution_files.items()
            }
            _write_files(workdir, normalized)
        except ValueError as exc:
            return VerificationResult(
                language="typescript",
                passed=False,
                compile_ok=False,
                typecheck_ok=False,
                oracle_passed=0,
                oracle_total=0,
                verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
                tool_calls=0,
                error_summary=str(exc),
            )
        _copy_tree_contents(task_dir / "oracles" / "typescript", workdir / "tests")
        (workdir / "tests" / "node_test.d.ts").write_text(
            'declare module "node:test" {\n'
            "  export default function test(name: string, fn: () => void | Promise<void>): void;\n"
            "}\n"
            'declare module "node:assert/strict" {\n'
            "  const assert: {\n"
            "    equal<T>(actual: unknown, expected: T, message?: string): void;\n"
            "    deepEqual<T>(actual: unknown, expected: T, message?: string): void;\n"
            "    ok(value: unknown, message?: string): void;\n"
            "  };\n"
            "  export default assert;\n"
            "}\n",
            encoding="utf-8",
        )

        # Step 1: tsc --strict
        tool_calls += 1
        comp = subprocess.run(
            [tsc, "--project", str(workdir / "tsconfig.json")],
            capture_output=True,
            text=True,
            cwd=str(workdir),
            timeout=30,
        )
        if comp.returncode != 0:
            err = (comp.stdout + "\n" + comp.stderr).strip()
            return VerificationResult(
                language="typescript",
                passed=False,
                compile_ok=False,
                typecheck_ok=False,
                oracle_passed=0,
                oracle_total=0,
                verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
                tool_calls=tool_calls,
                error_summary=_redact_oracle_paths(err, workdir),
                raw_output=err,
            )

        # Step 2: node --test --test-reporter=tap
        test_files = sorted((workdir / "dist" / "tests").glob("*.test.js"))
        if not test_files:
            raise FileNotFoundError(f"No compiled TypeScript oracle test files in {workdir / 'dist' / 'tests'}")

        tool_calls += 1
        run = subprocess.run(
            [node, "--test", "--test-reporter=tap", *[str(p) for p in test_files]],
            capture_output=True,
            text=True,
            cwd=str(workdir),
            timeout=30,
        )
        raw = (run.stdout + "\n" + run.stderr).strip()
        cases: list[OracleCaseResult] = []
        for line in run.stdout.splitlines():
            m = re.match(r"^(ok|not ok)\s+\d+\s+-\s+(.+)$", line.strip())
            if m:
                cases.append(OracleCaseResult(name=m.group(2).strip(), passed=(m.group(1) == "ok")))

        oracle_total = len(cases)
        oracle_passed = sum(1 for c in cases if c.passed)
        ok_all = run.returncode == 0 and oracle_total > 0 and oracle_passed == oracle_total
        return VerificationResult(
            language="typescript",
            passed=ok_all,
            compile_ok=True,
            typecheck_ok=True,
            oracle_passed=oracle_passed,
            oracle_total=oracle_total,
            verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
            tool_calls=tool_calls,
            error_summary="" if ok_all else _redact_oracle_paths(raw, workdir),
            per_oracle_results=cases,
            raw_output=raw,
        )


def verify_python(
    task_dir: Path,
    solution_files: dict[str, str],
) -> VerificationResult:
    mypy = shutil.which("mypy")
    pytest = shutil.which("pytest")
    if not mypy:
        raise FileNotFoundError("`mypy` not found on PATH")
    if not pytest:
        raise FileNotFoundError("`pytest` not found on PATH")

    t0 = time.perf_counter()
    tool_calls = 0

    with tempfile.TemporaryDirectory(prefix="py_v2_") as tmp:
        workdir = Path(tmp)
        _copy_tree_contents(task_dir / "starter" / "python", workdir)
        try:
            _write_files(workdir, solution_files)
        except ValueError as exc:
            return VerificationResult(
                language="python",
                passed=False,
                compile_ok=False,
                typecheck_ok=False,
                oracle_passed=0,
                oracle_total=0,
                verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
                tool_calls=0,
                error_summary=str(exc),
            )

        py_solution_paths = sorted(
            str(workdir / rel) for rel in solution_files if rel.endswith(".py")
        )
        if not py_solution_paths:
            py_solution_paths = sorted(str(p) for p in workdir.glob("*.py"))

        # Step 1: mypy --strict on solution files
        tool_calls += 1
        tc = subprocess.run(
            [
                mypy,
                "--strict",
                "--no-incremental",
                "--cache-dir=/dev/null",
                *py_solution_paths,
            ],
            capture_output=True,
            text=True,
            cwd=str(workdir),
            timeout=30,
        )
        if tc.returncode != 0:
            err = (tc.stdout + "\n" + tc.stderr).strip()
            return VerificationResult(
                language="python",
                passed=False,
                compile_ok=True,
                typecheck_ok=False,
                oracle_passed=0,
                oracle_total=0,
                verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
                tool_calls=tool_calls,
                error_summary=_redact_oracle_paths(err, workdir),
                raw_output=err,
            )

        # Copy hidden oracle after typecheck of solution files
        _copy_tree_contents(task_dir / "oracles" / "python", workdir)
        oracle_py = workdir / "test_oracle.py"
        if not oracle_py.is_file():
            raise FileNotFoundError(f"Missing Python oracle: {task_dir / 'oracles' / 'python' / 'test_oracle.py'}")

        # Step 2: pytest -v --tb=short
        tool_calls += 1
        env = dict(os.environ)
        env["PYTHONPATH"] = str(workdir)
        run = subprocess.run(
            [pytest, "-v", "--tb=short", "--no-header", "-o", "cache_dir=/tmp/pytest_v2_cache", str(oracle_py)],
            capture_output=True,
            text=True,
            cwd=str(workdir),
            env=env,
            timeout=30,
        )
        raw = (run.stdout + "\n" + run.stderr).strip()
        cases: list[OracleCaseResult] = []
        for line in run.stdout.splitlines():
            m = re.match(r"^.+::([^\s]+)\s+(PASSED|FAILED|ERROR)", line.strip())
            if m:
                cases.append(OracleCaseResult(name=m.group(1), passed=(m.group(2) == "PASSED")))

        oracle_total = len(cases)
        oracle_passed = sum(1 for c in cases if c.passed)
        ok_all = run.returncode == 0 and oracle_total > 0 and oracle_passed == oracle_total
        return VerificationResult(
            language="python",
            passed=ok_all,
            compile_ok=True,
            typecheck_ok=True,
            oracle_passed=oracle_passed,
            oracle_total=oracle_total,
            verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
            tool_calls=tool_calls,
            error_summary="" if ok_all else _redact_oracle_paths(raw, workdir),
            per_oracle_results=cases,
            raw_output=raw,
        )


def verify_rust(
    task_dir: Path,
    solution_files: dict[str, str],
) -> VerificationResult:
    cargo = shutil.which("cargo")
    if not cargo:
        raise FileNotFoundError("`cargo` not found on PATH")

    t0 = time.perf_counter()
    tool_calls = 0

    with tempfile.TemporaryDirectory(prefix="rs_v2_") as tmp:
        workdir = Path(tmp)
        _copy_tree_contents(task_dir / "oracles" / "rust", workdir)
        _copy_tree_contents(task_dir / "starter" / "rust", workdir / "src")
        try:
            normalized = {
                (k if k.startswith("src/") else f"src/{k}"): v
                for k, v in solution_files.items()
            }
            _write_files(workdir, normalized)
        except ValueError as exc:
            return VerificationResult(
                language="rust",
                passed=False,
                compile_ok=False,
                typecheck_ok=False,
                oracle_passed=0,
                oracle_total=0,
                verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
                tool_calls=0,
                error_summary=str(exc),
            )

        RUST_SHARED_TARGET.mkdir(parents=True, exist_ok=True)
        env = dict(os.environ)
        env["CARGO_TARGET_DIR"] = str(RUST_SHARED_TARGET)

        tool_calls += 1
        run = subprocess.run(
            [cargo, "test", "--offline", "--test", "oracle", "--", "--test-threads=1"],
            capture_output=True,
            text=True,
            cwd=str(workdir),
            env=env,
            timeout=60,
        )
        raw = (run.stdout + "\n" + run.stderr).strip()
        cases: list[OracleCaseResult] = []
        for line in run.stdout.splitlines():
            m = re.match(r"^test\s+([^\s]+)\s+\.\.\.\s+(ok|FAILED)$", line.strip())
            if m:
                cases.append(OracleCaseResult(name=m.group(1), passed=(m.group(2) == "ok")))

        oracle_total = len(cases)
        oracle_passed = sum(1 for c in cases if c.passed)
        compile_ok = oracle_total > 0 or ("error[" not in raw and "could not compile" not in raw)
        ok_all = run.returncode == 0 and oracle_total > 0 and oracle_passed == oracle_total
        return VerificationResult(
            language="rust",
            passed=ok_all,
            compile_ok=compile_ok,
            typecheck_ok=compile_ok,
            oracle_passed=oracle_passed,
            oracle_total=oracle_total,
            verifier_latency_ms=(time.perf_counter() - t0) * 1000.0,
            tool_calls=tool_calls,
            error_summary="" if ok_all else _redact_oracle_paths(raw, workdir),
            per_oracle_results=cases,
            raw_output=raw,
        )


def verify_solution(
    language: str,
    task_dir: Path,
    solution_files: dict[str, str],
    nokymac_bin: str | None = None,
    include_explain: bool = True,
) -> VerificationResult:
    if language == "nokyma":
        return verify_nokyma(task_dir, solution_files, nokymac_bin=nokymac_bin, include_explain=include_explain)
    if language == "typescript":
        return verify_typescript(task_dir, solution_files)
    if language == "python":
        return verify_python(task_dir, solution_files)
    if language == "rust":
        return verify_rust(task_dir, solution_files)
    raise ValueError(f"Unsupported language: {language!r}")
