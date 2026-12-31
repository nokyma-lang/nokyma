<p align="right"><a href="README.md">English</a> | <strong>Español</strong></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — Lenguaje Experimental Verificable para Agentes IA" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v0.9.0-alpha.2 — Experimental · Pre-1.0)</h1>

<p align="center">
  <strong>Sintaxis Canónica de Baja Ambigüedad · Capacidades Solo en Raíz · Análisis de Retorno Sólido · Propiedad Perceus · MCP y A2A · C11 AOT y WASM</strong>
</p>

<p align="center">
  <a href="https://github.com/nokyma-lang/nokyma/wiki/Inicio-ES"><strong>📖 Wiki de GitHub (How-Tos y Roadmap Puertas 1–3)</strong></a> ·
  <a href="https://nokyma-lang.github.io/nokyma/">Portal API</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-examples">Ejemplos</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-playground">Playground</a>
</p>

> [!CAUTION]
> **Aviso de Seguridad y Estado Experimental (`v0.9.0-alpha.2` — NO apto para producción):**
> **NO utilices Nokyma en producción todavía.** La Fase 61 ha cerrado los dos defectos fundacionales de solidez del compilador (**P0-1** [#253](https://github.com/nokyma-lang/nokyma/issues/253) capacidades ambientales y **P0-2** [#254](https://github.com/nokyma-lang/nokyma/issues/254) análisis de retorno en todas las rutas) y ha incorporado `nokymac perms` ([#255](https://github.com/nokyma-lang/nokyma/issues/255)) + `tests/redteam_soundness.rs` ([#256](https://github.com/nokyma-lang/nokyma/issues/256)). Bloqueos restantes de la **Puerta 1** antes de `v0.9.0`:
> - **P0-3 ([#257](https://github.com/nokyma-lang/nokyma/issues/257)) y P0-4 ([#258](https://github.com/nokyma-lang/nokyma/issues/258))**: Correcciones de `$defs`/valores por defecto en esquemas MCP y actualización a MCP `2026-07-28` + A2A `1.0` (Fase 62).
> - **P1-5 ([#259](https://github.com/nokyma-lang/nokyma/issues/259))**: Servidor HTTP cerrado por defecto en `127.0.0.1` + validación `Origin` (Fase 62).
> - **Sin auditoría externa de seguridad** todavía y con el **barrido comparativo multi-modelo (`evals/v2`, [#196](https://github.com/nokyma-lang/nokyma/issues/196))** pendiente.
>
> **Nota de Versionado:** Nokyma ha reiniciado su versionado desde las etiquetas prototipo históricas (`v1.x`–`v3.0.0`) a SemVer pre-1.0 honesto (`0.9.0-alpha.x`) y ha retirado las garantías prematuras de LTS. La versión `1.0.0` estable queda reservada para la Puerta 3 (tras auditorías externas y despliegues reales de terceros). Ver [`GOVERNANCE.md`](GOVERNANCE.md) y [`docs/manifest.json`](docs/manifest.json).

---

## Qué Busca Nokyma (y Qué Funciona Hoy)

**Nicho objetivo:** El lenguaje en el que un agente de IA escribe código que orquesta herramientas MCP, con **permisos verificables antes de ejecutarlo**.

### Qué Funciona Bien Hoy (Prototipos, Herramientas MCP `stdio` Locales y Auditoría Estática de Permisos)
- **Capacidades solo en raíz y manifiesto estático de permisos**: Los constructores ambientales están prohibidos en tiempo de compilación; las capacidades raíz solo entran por parámetros de `fn main(...)` concedidos por el host (`--allow-fs`, `--allow-net`, `--allow-env`, `--allow-clock`, `--allow-rand`, `--allow-stdio`), auditables con `nokymac perms <file.nk> --json [--fail-on-escalation baseline.json]`.
- **Análisis sólido de retorno y superficie compacta**: Sintaxis de baja ambigüedad, tipado estático, análisis de retorno definitivo en todas las ramas, tipos refinados (`type Age = Int where value >= 13`) y `Result`/`Option`/`?` explícitos (sin `null` ni excepciones).
- **Ciclo rápido de verificación en un solo binario**: `nokymac check --json`, diagnósticos `NKxxxx` estables, `fmt`, `test --json`, `inspect --json` y `perms --json`.
- **Validación en frontera**: Los tipos refinados validan argumentos MCP en la entrada señalando el campo exacto.
- **Ejecución híbrida**: `BytecodeVm` (344 primitivas, 14 módulos `std/*.nk`), C11 AOT (`-O3`) y objetivo WebAssembly.

### Qué NO Está Garantizado Todavía (Bloqueantes Restantes de Puerta 1–2)
- **Interoperabilidad MCP `2026-07-28` / A2A `1.0`** — en curso en [#257](https://github.com/nokyma-lang/nokyma/issues/257) y [#258](https://github.com/nokyma-lang/nokyma/issues/258) (P0-3/P0-4).
- **Servidor HTTP cerrado por defecto** — en curso en [#259](https://github.com/nokyma-lang/nokyma/issues/259) (P1-5).
- **Ventaja empírica demostrada frente a TypeScript/Python** — pendiente en [#196](https://github.com/nokyma-lang/nokyma/issues/196) y [#263](https://github.com/nokyma-lang/nokyma/issues/263) (P1-7).
- **Auditoría externa independiente de seguridad** — planificada en Puerta 2 ([#268](https://github.com/nokyma-lang/nokyma/issues/268)).

---

## Inicio Rápido (Compilando desde Fuentes)

```bash
# Compilar nokymac desde fuentes (Rust stable)
cargo build --release --bin nokymac

# Verificar, auto-corregir, formatear, auditar permisos y ejecutar tests nativos .nk
./target/release/nokymac check --fix std/option.nk
./target/release/nokymac fmt --check std/option.nk
./target/release/nokymac perms std/option.nk --json
./target/release/nokymac test --json std

# Servir una herramienta MCP local por stdio (solo código local revisado)
./target/release/nokymac mcp-serve tools.nk
```

---

## Repositorios de la Organización Nokyma

| Repositorio | Rol |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(este repo)* | Compilador núcleo (`nokymac v0.9.0-alpha.2`), 13 crates de workspace, 14 módulos `std/*.nk`, CLI (`check`/`fmt`/`test`/`inspect`/`perms`/`ast`/`patch`/`wasm-policy`/`mcp-serve`) y [Wiki](https://github.com/nokyma-lang/nokyma/wiki/Inicio-ES). |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Web Playground experimental con aislamiento a nivel de kernel Linux (`seccomp-bpf` + namespaces + Landlock, ver `THREAT_MODEL.md`), ejecutor WASM en navegador, inspector AST/Patch y [Wiki](https://github.com/nokyma-lang/nokyma-playground/wiki/Inicio-ES). |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Aplicaciones escaparate experimentales (PetShop CQRS, sandbox de plugins WASM, MCP/A2A políglota, golden paths) y [Wiki](https://github.com/nokyma-lang/nokyma-examples/wiki/Inicio-ES). |

---

## Roadmap, Especificación y Documentación

- **Wiki y Estrategia Puertas 1–3**: [Wiki de GitHub](https://github.com/nokyma-lang/nokyma/wiki/Inicio-ES) · [`ROADMAP.es.md`](ROADMAP.es.md) · [`GOVERNANCE.md`](GOVERNANCE.md) · [Alcance Auditoría Externa](docs/spec/external-security-audit-scope.md) · [`ADR-001` E/S Rápida](docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md)
- **Portal API y Rustdoc**: [Portal API (344 primitivas + 14 `std/*.nk`)](https://nokyma-lang.github.io/nokyma/) · [Rustdoc del Compilador](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) · [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt)
- **Guías Humanas**: [`docs/human_ready/`](docs/human_ready/) ([Filosofía](docs/human_ready/philosophy.es.md) · [Tutorial](docs/human_ready/tutorial.es.md) · [LRM](docs/human_ready/language_reference.es.md) · [Benchmarks](docs/human_ready/benchmarks.es.md) · [Evidencia de Seguridad](docs/human_ready/security_checklist_v1_1.es.md))
- **Especificaciones para Agentes IA**: [`docs/ai_ready/`](docs/ai_ready/) ([Prompt Compacto <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [Gramática GBNF y Adaptadores](docs/ai_ready/gbnf_adapters/README.md) · [Nokyma Gym](evals/gym/README.md) · [Reglas Perceus](docs/ai_ready/memory_rules.md) · [CLI y MCP](docs/ai_ready/diagnostics_and_cli.md))

## Licencia

Doble licencia bajo **MIT OR Apache-2.0**.
