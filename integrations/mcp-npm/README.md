# `@nokyma/mcp`

Zero-friction MCP & A2A launcher for the **Nokyma** AI-first compiler (`nokymac`).

## Usage

### Stdio MCP server (Claude Code, Cursor, Codex, Gemini CLI)

```bash
npx -y @nokyma/mcp
```

### Streamable HTTP MCP + A2A Server (with SSE & Macaroon Auth)

```bash
npx -y @nokyma/mcp --http 127.0.0.1:8787
```

## Binary Resolution

`@nokyma/mcp` locates `nokymac` in the following order:
1. `NOKYMAC_BIN` environment variable
2. `nokymac` on `PATH`
3. `~/.nokyma/bin/nokymac`

Releases are published for Linux (`x86_64`, `aarch64`), macOS (`arm64`), Windows (`x86_64`), and multi-arch GHCR (`ghcr.io/nokyma-lang/nokymac:latest`).
