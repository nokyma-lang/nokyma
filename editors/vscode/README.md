# Nokyma for VS Code & Cursor

Official Visual Studio Code / Cursor extension for **Nokyma (`.nk`)**, powered by `nokymac lsp`.

## Features
- Full TextMate syntax highlighting (`fn`, `test`, `requires`/`ensures`, `unique`/`borrow`, `|>`, `?`, capabilities).
- Live localized diagnostics (`NK0001`–`NK2900`) in 8 languages (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`).
- Hover documentation for contracts, capabilities, `///` docs, and all 177 stdlib primitives.
- Go-to-definition, canonical format-on-save (`nokymac fmt`), and `NKxxxx` quick-fix code actions.
- Commands: **Nokyma: Run Current File**, **Nokyma: Run Native Tests**, **Nokyma: Format Current File**.

## Build `.vsix`
```bash
cd editors/vscode
npm install
npx @vscode/vsce package
code --install-extension nokyma-lang-0.8.0.vsix
```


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

Set `nokyma.compilerPath` if needed. Use **F2** for rename, **Shift+F12** for references and **Ctrl+.** for quick fixes on Windows/Linux.
