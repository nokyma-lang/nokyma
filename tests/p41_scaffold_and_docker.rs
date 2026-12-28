//! Phase 41 (v1.6-b) Integration Tests:
//! - #200: `nokymac new <mcp-tool|a2a-agent|api-service> <dir>` generates projects that pass
//!   `check`, `fmt --check`, `test`, and `run` out of the box.
//! - #201: `Dockerfile.slim` and `.github/workflows/ghcr.yml` exist and target multi-arch distroless GHCR.

use std::fs;
use std::path::Path;
use std::process::Command;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p41_all_scaffold_templates_pass_check_fmt_test_and_run() {
    let root = std::env::temp_dir().join(format!("nokyma_p41_new_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    for tpl in ["mcp-tool", "a2a-agent", "api-service"] {
        let proj = root.join(format!("demo_{}", tpl.replace('-', "_")));
        let create = Command::new(nokymac_bin())
            .args(["new", tpl, proj.to_str().unwrap()])
            .output()
            .expect("run nokymac new");
        assert!(
            create.status.success(),
            "nokymac new {} failed:\n{}",
            tpl,
            String::from_utf8_lossy(&create.stderr)
        );
        assert!(proj.join("nokyma.toml").exists());
        assert!(proj.join("main.nk").exists());
        assert!(proj.join("README.md").exists());

        let main_nk = proj.join("main.nk");
        for args in [
            vec!["check", main_nk.to_str().unwrap()],
            vec!["fmt", "--check", main_nk.to_str().unwrap()],
            vec!["test", main_nk.to_str().unwrap()],
            vec!["run", main_nk.to_str().unwrap()],
        ] {
            let out = Command::new(nokymac_bin())
                .args(&args)
                .output()
                .expect("run nokymac command on template");
            assert!(
                out.status.success(),
                "template '{}' failed `nokymac {}`:\nstdout: {}\nstderr: {}",
                tpl,
                args.join(" "),
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn p41_slim_dockerfile_and_ghcr_workflow_are_valid() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let slim = fs::read_to_string(manifest_dir.join("Dockerfile.slim")).expect("Dockerfile.slim");
    assert!(slim.contains("distroless/cc-debian12:nonroot"));
    assert!(slim.contains("strip "));

    let ghcr = fs::read_to_string(manifest_dir.join(".github/workflows/ghcr.yml"))
        .expect("ghcr.yml workflow");
    assert!(ghcr.contains("ghcr.io/nokyma-lang/nokymac"));
    assert!(ghcr.contains("linux/amd64,linux/arm64"));
    assert!(ghcr.contains("Dockerfile.slim"));
}
