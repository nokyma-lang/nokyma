# How-To: Quickstart (<5 min) & LLM IDE Setup

> Bare `check --fix` may leave partial changes. See [Atomic fixes](Atomic-Fixes) for preview and guarded writes in beta source builds.

Go from zero to a verified Nokyma program — and connect **Claude Code, Cursor, OpenAI Codex, or Gemini CLI** — in under 5 minutes.

---

## 1. Install `nokymac` (`v0.10.0-beta.4` — Prebuilt Binary, ~15 seconds)

Prebuilt archives with SHA-256 checksums are published on [GitHub Releases](https://github.com/nokyma-lang/nokyma/releases/tag/v0.10.0-beta.4) for Linux (`x86_64` / `aarch64`), macOS (`arm64`), and Windows (`x86_64`):

```bash
# Example: Linux x86_64 (swap target to aarch64-unknown-linux-gnu or aarch64-apple-darwin)
VER="v0.10.0-beta.4"
ARCH="x86_64-unknown-linux-gnu"
BASE="https://github.com/nokyma-lang/nokyma/releases/download/${VER}"

curl -fsSLO "${BASE}/nokymac-${VER}-${ARCH}.tar.gz"
curl -fsSLO "${BASE}/nokymac-${VER}-${ARCH}.tar.gz.sha256"
sha256sum -c "nokymac-${VER}-${ARCH}.tar.gz.sha256"

tar -xzf "nokymac-${VER}-${ARCH}.tar.gz"
sudo install -m 0755 nokymac /usr/local/bin/nokymac
nokymac version --json
```

<details>
<summary>Alternative: Build from source (Rust 1.85+)</summary>

```bash
git clone https://github.com/nokyma-lang/nokyma.git
cd nokyma
cargo build --release --locked --bin nokymac
./target/release/nokymac version --json
```
</details>

---

## 2. Write, Check, Audit Permissions & Test Your First File (2 minutes)

Save this as `hello.nk`:

```nokyma
type PriceCents = Int where value > 0

fn apply_vat(cents: PriceCents) -> Int
    ensures result >= cents
{
    return cents + (cents * 21) / 100
}

test "apply_vat computes exact integer cents" {
    assert(apply_vat(1000) == 1210, "10.00 EUR + 21% VAT = 12.10 EUR")
}

fn main() -> Int {
    return apply_vat(1000)
}
```

Run the 4 core developer commands:

```bash
# 1. Type-check + deterministic 0-turn auto-fix for common LLM syntax drifts
nokymac check --fix hello.nk

# 2. Audit exact OS capabilities before executing (reports: pure_computation = true)
nokymac perms hello.nk --json

# 3. Run native tests (<20ms)
nokymac test hello.nk

# 4. Run on the Bytecode VM (or compile to native C11 AOT with `nokymac build --native`)
nokymac run hello.nk
```

---

## 3. Connect Your AI Coding Agent (Zero-Friction MCP Setup)

Nokyma ships an official MCP `2026-07-28` server (`@nokyma/mcp`) exposing compiler tools (`nokyma_check`, `nokyma_apply_fix`, `nokyma_inspect`, `nokyma_perms`, `nokyma_test`, `nokyma_fmt`, `nokyma_stdlib`, `nokyma_repro`) directly to your AI assistant.

### Claude Code
```bash
claude mcp add nokyma -- npx -y @nokyma/mcp
```
Config template: [`integrations/configs/claude_code.mcp.json`](https://github.com/nokyma-lang/nokyma/blob/main/integrations/configs/claude_code.mcp.json).

### Cursor (`.cursor/mcp.json`)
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

### OpenAI Codex (`config.toml`)
```toml
[mcp_servers.nokyma]
command = "npx"
args = ["-y", "@nokyma/mcp"]
```

### Gemini CLI (`settings.json`)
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

Point your agent or IDE rules file to Nokyma's compiler-verified AI entry points:

- **`llms.txt` index**: `https://nokyma-lang.github.io/nokyma/llms.txt`
- **Compact system prompt (<1.5k tokens)**: [`docs/ai_ready/system_prompt_compact.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/system_prompt_compact.md)
- **Agent Skill**: [`integrations/agent-skill/SKILL.md`](https://github.com/nokyma-lang/nokyma/blob/main/integrations/agent-skill/SKILL.md)

---

## Next Steps
- [Cheatsheet from TypeScript, Python & Rust](How-To-Cheatsheet-from-TS-Python-Rust)
- [Build an MCP Server (`2026-07-28`)](How-To-Build-an-MCP-Server)
- [CI Permission Gates & Executor SDKs](How-To-CI-Perms-and-Executor-SDKs)
- [PetShop Reference App (File-by-File Guide)](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide)
