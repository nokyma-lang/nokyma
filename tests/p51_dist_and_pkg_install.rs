//! Phase 51 (`v2.3`, `#231`):
//! - Automated `@nokyma/mcp` npm publish & GHCR release tag workflows.
//! - SemVer `nokymac pkg install <url|name@semver>` resolving versions into `nokyma.lock`
//!   with mandatory Ed25519 signature + canonical AST SHA-256 verification.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

fn temp_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{}_{}_{}",
        prefix,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn spawn_static_http_server(
    root: PathBuf,
    max_requests: usize,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://127.0.0.1:{}", addr.port());
    let handle = thread::spawn(move || {
        for _ in 0..max_requests {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut buf) else {
                continue;
            };
            let req = String::from_utf8_lossy(&buf[..n]);
            let req_path = req
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let rel = req_path.trim_start_matches('/');
            let full = root.join(rel);
            if let Ok(body) = fs::read(&full) {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found",
                );
            }
        }
    });
    (base_url, handle)
}

#[test]
fn p51_231_npm_publish_and_ghcr_workflows_are_valid() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));

    let npm_wf = fs::read_to_string(root.join(".github/workflows/npm-publish.yml"))
        .expect("npm-publish.yml must exist");
    assert!(npm_wf.contains("v*.*.*"));
    assert!(npm_wf.contains("integrations/mcp-npm"));
    assert!(npm_wf.contains("npm publish --provenance --access public"));

    let ghcr_wf =
        fs::read_to_string(root.join(".github/workflows/ghcr.yml")).expect("ghcr.yml must exist");
    assert!(ghcr_wf.contains("ghcr.io/nokyma-lang/nokymac"));
    assert!(ghcr_wf.contains("refs/tags/v"));

    let pkg_json = fs::read_to_string(root.join("integrations/mcp-npm/package.json"))
        .expect("package.json must exist");
    assert!(pkg_json.contains("\"@nokyma/mcp\""));
    assert!(pkg_json.contains("\"access\": \"public\""));

    let launcher = root.join("integrations/mcp-npm/bin/nokyma-mcp.js");
    let check = Command::new("node")
        .args(["--check", launcher.to_str().unwrap()])
        .output()
        .expect("node --check failed to spawn");
    assert!(
        check.status.success(),
        "node --check nokyma-mcp.js failed: {}",
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
fn p51_231_pkg_install_semver_http_url_and_ed25519_tamper_rejection() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let workspace = temp_dir("nokyma_p51_pkg");
    let registry_dir = workspace.join("registry");
    let src_dir = workspace.join("src");
    fs::create_dir_all(&src_dir).unwrap();

    // Generate deterministic Ed25519 keypair
    let (sk, pk) = nokymac::pkg::generate_ed25519_keypair(Some(
        "1111111111111111111111111111111111111111111111111111111111111111",
    ))
    .unwrap();

    // Publish 3 versions of `mathlib`: 1.0.0, 1.0.5, 1.2.0, and 2.0.0
    for (ver, val) in [("1.0.0", 10), ("1.0.5", 15), ("1.2.0", 20), ("2.0.0", 99)] {
        let f = src_dir.join(format!("math_{}.nk", ver));
        fs::write(
            &f,
            format!("fn magic() -> Int {{\n    return {}\n}}\n", val),
        )
        .unwrap();
        nokymac::pkg::registry::publish_package(&f, "mathlib", ver, &sk, &registry_dir)
            .expect("publish must succeed");
    }

    // 1. Local registry install with caret SemVer (^1.0.0 -> resolves to 1.2.0, not 2.0.0)
    let proj1 = workspace.join("proj_caret");
    let out1 = Command::new(bin)
        .args([
            "pkg",
            "install",
            "mathlib@^1.0.0",
            "--registry",
            registry_dir.to_str().unwrap(),
            "--dir",
            proj1.to_str().unwrap(),
            "--pubkey",
            &pk,
            "--json",
        ])
        .output()
        .expect("pkg install caret failed to spawn");
    assert!(
        out1.status.success(),
        "caret install failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out1.stdout),
        String::from_utf8_lossy(&out1.stderr)
    );
    let stdout1 = String::from_utf8_lossy(&out1.stdout);
    assert!(
        stdout1.contains("\"version\":\"1.2.0\""),
        "expected ^1.0.0 to resolve to 1.2.0, got: {}",
        stdout1
    );
    let lock1 = fs::read_to_string(proj1.join("nokyma.lock")).unwrap();
    assert!(lock1.contains("name = \"mathlib\""));
    assert!(lock1.contains("version = \"1.2.0\""));
    assert!(lock1.contains(&format!("pubkey = \"{}\"", pk)));
    let toml1 = fs::read_to_string(proj1.join("nokyma.toml")).unwrap();
    assert!(toml1.contains("mathlib = { version = \"1.2.0\""));

    // 2. HTTP registry install with tilde SemVer (~1.0.0 -> resolves to 1.0.5, not 1.2.0)
    //    plus direct URL install (http://.../packages/mathlib/2.0.0)
    //    Requests: 3 for tilde (index.json + lib.nk + nokyma.pkg.json) + 2 for direct URL
    let (http_base, handle) = spawn_static_http_server(registry_dir.clone(), 5);
    let proj2 = workspace.join("proj_http");
    let out2 = Command::new(bin)
        .args([
            "pkg",
            "install",
            "mathlib@~1.0.0",
            "--registry",
            &http_base,
            "--dir",
            proj2.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("pkg install tilde failed");
    assert!(
        out2.status.success(),
        "tilde HTTP install failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );
    let stdout2 = String::from_utf8_lossy(&out2.stdout);
    assert!(
        stdout2.contains("\"version\":\"1.0.5\""),
        "expected ~1.0.0 to resolve to 1.0.5, got: {}",
        stdout2
    );

    // 3. Direct URL install upgrading to 2.0.0
    let direct_url = format!("{}/packages/mathlib/2.0.0", http_base);
    let out3 = Command::new(bin)
        .args([
            "pkg",
            "install",
            &direct_url,
            "--dir",
            proj2.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("direct URL install failed");
    assert!(
        out3.status.success(),
        "direct URL install failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out3.stdout),
        String::from_utf8_lossy(&out3.stderr)
    );
    assert!(String::from_utf8_lossy(&out3.stdout).contains("\"version\":\"2.0.0\""));
    let _ = handle.join();

    // 4. Tamper rejection (fail-closed): modify lib.nk in registry without re-signing
    let tampered_lib = registry_dir.join("packages/mathlib/1.2.0/lib.nk");
    fs::write(&tampered_lib, "fn magic() -> Int {\n    return 666\n}\n").unwrap();
    let proj_bad = workspace.join("proj_tampered");
    let out_bad = Command::new(bin)
        .args([
            "pkg",
            "install",
            "mathlib@^1.0.0",
            "--registry",
            registry_dir.to_str().unwrap(),
            "--dir",
            proj_bad.to_str().unwrap(),
        ])
        .output()
        .expect("tamper test failed to spawn");
    assert!(
        !out_bad.status.success(),
        "tampered package must be rejected fail-closed"
    );
    assert!(
        !proj_bad.join("nokyma.lock").exists(),
        "nokyma.lock must not be written when Ed25519/AST verification fails"
    );
    assert!(
        !proj_bad.join("vendor/mathlib").exists(),
        "vendor/mathlib must not remain when verification fails"
    );

    let _ = fs::remove_dir_all(&workspace);
}
