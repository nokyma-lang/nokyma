# How-To: Quickstart & LLM IDE Setup

Go from zero to a verified Nokyma project—and connect **Claude Code, Cursor, OpenAI Codex, or Gemini CLI**—in under 3 minutes.

---

## 1. Install `nokymac` (`v3.0.0`)

```bash
# One-line installer (Linux x86_64/arm64 with SHA-256 verification)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh

# Verify installation
nokymac version
```

Or run via Docker without local installation:
```bash
docker run --rm ghcr.io/nokyma-lang/nokymac:3.0.0 version
```

---

## 2. Create, Check, Format & Test Your First Project

```bash
# Scaffold a project (templates: a2a-agent, mcp-server, api)
nokymac new --template a2a-agent my-agent
cd my-agent

# Type-check + apply machine-applicable fixes + format
nokymac check --fix src/main.nk
nokymac fmt --check src/main.nk

# Run native .nk tests with structured JSON output
nokymac test --json src/
```

---

## 3. Connect Your AI Coding Agent (Zero-Friction MCP Setup)

Nokyma ships an official MCP server (`@nokyma/mcp`) exposing compiler tools (`nokyma_check`, `nokyma_apply_fix`, `nokyma_inspect`, `nokyma_test`, `nokyma_fmt`, `nokyma_stdlib`, `nokyma_repro`, etc.) directly to your AI assistant.

### Claude Code
```bash
claude mcp add nokyma -- npx -y @nokyma/mcp
```
Or copy [`integrations/configs/claude_code.mcp.json`](https://github.com/nokyma-lang/nokyma/blob/main/integrations/configs/claude_code.mcp.json).

### Cursor
Add to `.cursor/mcp.json` (from [`integrations/configs/cursor.mcp.json`](https://github.com/nokyma-lang/nokyma/blob/main/integrations/configs/cursor.mcp.json)):
```json
{
  "mcpServers": {
    "nokyma": {
      "command": "npx",
      "args": ["-y", "@nokyma/mcp"]
    }
  }
}
```

### OpenAI Codex
Add to your Codex config (from [`integrations/configs/codex.toml`](https://github.com/nokyma-lang/nokyma/blob/main/integrations/configs/codex.toml)):
```toml
[mcp_servers.nokyma]
command = "npx"
args = ["-y", "@nokyma/mcp"]
```

### Gemini CLI
Add to your Gemini CLI settings (from [`integrations/configs/gemini_cli.settings.json`](https://github.com/nokyma-lang/nokyma/blob/main/integrations/configs/gemini_cli.settings.json)):
```json
{
  "mcpServers": {
    "nokyma": {
      "command": "npx",
      "args": ["-y", "@nokyma/mcp"]
    }
  }
}
```

---

## 4. Give Your Agent Compact Language Context (<1.5k Tokens)

Instead of feeding an entire manual into context, point your agent or RAG pipeline to Nokyma's compiler-verified AI entry points:

- **`llms.txt` index**: `https://nokyma-lang.github.io/nokyma/llms.txt`
- **Failure-first compact system prompt (<1.5k tokens)**: [`docs/ai_ready/system_prompt_compact.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/system_prompt_compact.md)
- **Agent Skill**: [`integrations/agent-skill/SKILL.md`](https://github.com/nokyma-lang/nokyma/blob/main/integrations/agent-skill/SKILL.md)
- **Constrained Decoding (GBNF)** for local models (`llama.cpp`, `Ollama`, `vLLM`): [`docs/ai_ready/gbnf_adapters/README.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/gbnf_adapters/README.md)

---

## Next Steps
- [Build an MCP Server](How-To-Build-an-MCP-Server)
- [Build an A2A Agent](How-To-Build-an-A2A-Agent)
- [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch)
