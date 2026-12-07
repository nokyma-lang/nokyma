# Nokyma for IntelliJ IDEA & JetBrains IDEs

Official JetBrains plugin connecting `.nk` files to `nokymac lsp` via **LSP4IJ** (plus TextMate syntax highlighting reusing `editors/vscode/syntaxes/nokyma.tmLanguage.json`).

## Build & Run Sandbox IDE
```bash
cd editors/intellij
./gradlew buildPlugin
./gradlew runIde
```

Ensure `nokymac` is on `PATH` (or set `NOKYMAC_BIN=/path/to/nokymac` and optional `NOKYMA_LANG=en|es|...`).
