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
