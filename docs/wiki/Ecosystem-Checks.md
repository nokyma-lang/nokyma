# Ecosystem checks / Sincronización entre repositorios

[Core #293](https://github.com/nokyma-lang/nokyma/issues/293) · Source checkout with Python 3.11+, Rust, Git and GitHub CLI. These checks are available from source. They do not publish or retag any artifact.

## Which compiler am I using? / ¿Qué compilador uso?

The compiler built from source and the published consumer compiler may both say `v0.10.0-beta.4`. Check the commit and the availability note on the feature page. Playground has its own package version. Its Docker image and Examples consume the released compiler pinned in [docs/ecosystem.json](https://github.com/nokyma-lang/nokyma/blob/main/docs/ecosystem.json).

El compilador local puede incluir cambios posteriores a la publicación aunque la versión coincida. Comprueba el commit, la disponibilidad de la función en la Wiki y el binario que usa tu aplicación. Playground tiene una versión de aplicación independiente.

Save this control as `answer.nk` outside the consumer checkouts. Guarda este ejemplo fuera de los repositorios de consumidores.

```nokyma
fn main() -> Int {
    return 6 * 7
}
```

```bash
nokymac version --json
nokymac run --json answer.nk
```

Expect 42. A successful control confirms basic execution only. El resultado esperado es 42. Este ejemplo solo comprueba la ejecución básica.

## Review a candidate / Revisar una propuesta

Use clean sibling checkouts at the two commits in the lock file. Run from core. The published check requires authenticated read access through GitHub CLI.

```bash
cargo build --locked -p nokymac
python3 scripts/ecosystem.py published
python3 scripts/check_docs_drift.py --nokymac target/debug/nokymac
python3 scripts/test_doc_snippets.py --nokymac target/debug/nokymac
python3 scripts/check_consumers.py ../nokyma-examples ../nokyma-playground
```

For each consumer, the PR description needs its adoption PR URL or a reason. Use both lines and replace the example reasons with the actual impact.

```text
Examples impact: unchanged — Only the compiler benchmark harness changed.
Playground impact: unchanged — The editor uses no benchmark commands.
```

A release pin moves only after published Linux archives have digests for both architectures and the coordinated consumer PRs have merged with passing checks. Update the lock, CI checkout SHAs, compiler references and examples together. The consumer nightlies check the latest core main. PRs test immutable snapshots. Wiki publication runs on main and compares the published pages with the source after pushing.

En cada PR enlaza la adopción en ambos repositorios o explica en esas dos líneas por qué quedan sin cambios. Mantén las versiones publicadas hasta disponer de los binarios, sus sumas SHA-256 y las PR coordinadas con pruebas en verde. Revisa los ejemplos positivos y los diagnósticos negativos al cambiar el inventario. Las pruebas nocturnas cubren la última rama principal. Si la Wiki falla, revisa el flujo de sincronización antes de dar por publicada la documentación.
