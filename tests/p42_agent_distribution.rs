//! Phase 42 (v1.6) Integration Tests:
//! - #202: Official `nokyma-agent-skill`, `@nokyma/mcp` npm launcher, and 1-line configs
//!   for Claude Code, Cursor, OpenAI Codex, and Gemini CLI.
//! - #203: `.github/workflows/release.yml` builds Linux (amd64/arm64), macOS (arm64) & Windows (x86_64).

use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn p42_agent_skill_mcp_npm_and_client_configs_are_valid() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));

    // 1. Agent skill SKILL.md frontmatter + content
    let skill =
        fs::read_to_string(root.join("integrations/agent-skill/SKILL.md")).expect("read SKILL.md");
    assert!(skill.starts_with("---\nname: nokyma-agent-skill\n"));
    assert!(skill.contains("nokymac new"));
    assert!(skill.contains("nokymac mcp-serve"));

    // 2. @nokyma/mcp package.json + JS syntax check
    let pkg_raw = fs::read_to_string(root.join("integrations/mcp-npm/package.json"))
        .expect("read package.json");
    let pkg = nokyma_json::parse_json_str(&pkg_raw).expect("valid package.json");
    assert!(pkg.to_canonical_string().contains("\"@nokyma/mcp\""));
    assert!(
        pkg.to_canonical_string()
            .contains("\"./bin/nokyma-mcp.js\"")
    );

    let js_path = root.join("integrations/mcp-npm/bin/nokyma-mcp.js");
    assert!(js_path.exists());
    let node_chk = Command::new("node")
        .args(["--check", js_path.to_str().unwrap()])
        .output()
        .expect("node --check nokyma-mcp.js");
    assert!(
        node_chk.status.success(),
        "nokyma-mcp.js syntax error: {}",
        String::from_utf8_lossy(&node_chk.stderr)
    );

    // 3. All 4 client configs parse cleanly
    for json_cfg in [
        "integrations/configs/claude_code.mcp.json",
        "integrations/configs/cursor.mcp.json",
        "integrations/configs/gemini_cli.settings.json",
    ] {
        let raw = fs::read_to_string(root.join(json_cfg)).expect(json_cfg);
        let parsed = nokyma_json::parse_json_str(&raw).expect("valid MCP JSON config");
        assert!(parsed.to_canonical_string().contains("\"npx\""));
    }
    let codex =
        fs::read_to_string(root.join("integrations/configs/codex.toml")).expect("codex.toml");
    assert!(codex.contains("[mcp_servers.nokyma]"));
    assert!(codex.contains("@nokyma/mcp"));
}

#[test]
fn p42_release_workflow_covers_linux_macos_and_windows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let rel = fs::read_to_string(root.join(".github/workflows/release.yml")).expect("release.yml");
    assert!(rel.contains("x86_64-unknown-linux-gnu"));
    assert!(rel.contains("aarch64-unknown-linux-gnu"));
    assert!(rel.contains("aarch64-apple-darwin"));
    assert!(rel.contains("x86_64-pc-windows-msvc"));
    assert!(rel.contains("needs: [build, build-macos, build-windows]"));
}
