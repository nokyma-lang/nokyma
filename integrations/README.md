# Nokyma Zero-Friction Agent Integrations

Connect any AI coding agent (**Claude Code**, **Cursor**, **OpenAI Codex**, **Gemini CLI**) to `nokymac` in seconds:

- **Agent Skill**: [`agent-skill/SKILL.md`](agent-skill/SKILL.md)
- **MCP Launcher (`npx @nokyma/mcp`)**: [`mcp-npm/`](mcp-npm/package.json)
- **1-Line Client Configs**:
  - Claude Code: [`configs/claude_code.mcp.json`](configs/claude_code.mcp.json) (`claude mcp add nokyma -- npx -y @nokyma/mcp`)
  - Cursor: [`configs/cursor.mcp.json`](configs/cursor.mcp.json)
  - OpenAI Codex: [`configs/codex.toml`](configs/codex.toml)
  - Gemini CLI: [`configs/gemini_cli.settings.json`](configs/gemini_cli.settings.json)
- **Multi-Arch Container**: `docker run --rm ghcr.io/nokyma-lang/nokymac:2.4.0 version`
