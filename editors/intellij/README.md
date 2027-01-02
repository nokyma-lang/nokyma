# Nokyma for IntelliJ IDEA & JetBrains IDEs

Official JetBrains plugin connecting `.nk` files to `nokymac lsp` via **LSP4IJ**.

## Build & Run Sandbox IDE
```bash
cd editors/intellij
gradle buildPlugin
gradle runIde
```

Ensure `nokymac` is on `PATH` (or set `NOKYMAC_BIN=/path/to/nokymac` and optional `NOKYMA_LANG=en|es|...`).


## Editing a project

Use a current `nokymac` binary. See the [server capability matrix](../LSP.md).
Open the application entry point so its imports are loaded. The server searches
open buffers and their imports, including files on disk. It does not scan
unopened consumers. Open those before a project rename.

- Use the outline and workspace symbol search for top-level declarations.
- Request completion for visible declarations, locals, standard library signatures
  and capability notes, `alias::` functions, `Type::` variants and fields of
  typed parameters, annotated locals or direct struct initializers.
- Find references and rename functions, tasks, module aliases, simple parameters
  and single-name `let` bindings. Review the preview before applying. Fields,
  variants and type names have no rename support. Unsupported bindings such as
  match arms, loops, lambdas and uses in interpolated strings can suppress
  results. Rename checks proposed edits in memory and rejects new type errors
  in previously valid open roots. Syntax errors or possible name collisions
  can prevent rename.
- Quick fixes use machine-applicable compiler patches. Full-document sync uses
  UTF-16 positions. Clients supporting document changes receive versioned edits.
  Hover and go-to-definition retain their existing name-based lookup and may
  be ambiguous for duplicate names.

Install LSP4IJ and use its LSP actions. Availability depends on the client version. Build with a local Gradle installation.
