mod common;

use common::make_temp_dir;
use nokymac::pkg::generate_ed25519_keypair;
use nokymac::pkg::registry::{fetch_dependencies, init_project, publish_package};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

fn spawn_static_http_registry(root: PathBuf) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut s = stream;
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let rel = path.trim_start_matches('/');
            let full = root.join(rel);
            if let Ok(bytes) = fs::read(&full) {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = s.write_all(hdr.as_bytes());
                let _ = s.write_all(&bytes);
            } else {
                let _ = s.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });
    format!("http://{}", addr)
}

#[test]
fn test_manifest_publish_http_fetch_lockfile_and_tamper_rejection() {
    let root = make_temp_dir("p7_registry");
    let reg_dir = root.join("registry");
    let pkg_src_dir = root.join("pkg_src");
    let app_dir = root.join("consumer_app");
    fs::create_dir_all(&pkg_src_dir).unwrap();

    // 1. Author creates a pure package and signs/publishes it to the registry
    let lib_nk = pkg_src_dir.join("lib.nk");
    fs::write(
        &lib_nk,
        "fn discount(price: Int) -> Int {\n    return price - 10\n}\n",
    )
    .unwrap();
    let (priv_hex, pub_hex) = generate_ed25519_keypair(None).expect("keygen must succeed");
    let manifest = publish_package(&lib_nk, "pure-discount", "1.0.0", &priv_hex, &reg_dir)
        .expect("publish must succeed");
    assert!(reg_dir.join("index.json").exists());

    // 2. Serve the registry over real HTTP/1.1
    let http_url = spawn_static_http_registry(reg_dir.clone());

    // 3. Consumer initializes project & declares signed dependency in nokyma.toml
    init_project(&app_dir, "shop-app").expect("init_project must succeed");
    let toml = format!(
        "[package]\nname = \"shop-app\"\nversion = \"0.1.0\"\nentry = \"main.nk\"\n\n[dependencies]\npure-discount = {{ version = \"1.0.0\", pubkey = \"{}\", allow_caps = [\"PURE_COMPUTATION\"] }}\n",
        pub_hex
    );
    fs::write(app_dir.join("nokyma.toml"), toml).unwrap();

    // 4. Fetch & cryptographically verify over HTTP
    let locked = fetch_dependencies(&app_dir, &http_url).expect("HTTP fetch & verify must succeed");
    assert_eq!(locked.len(), 1);
    assert_eq!(locked[0].ast_sha256, manifest.ast_sha256);
    assert!(app_dir.join("vendor/pure-discount/lib.nk").exists());
    let lock_txt = fs::read_to_string(app_dir.join("nokyma.lock")).unwrap();
    assert!(lock_txt.contains(&manifest.ast_sha256));

    // 5. Tamper with the package in the registry -> fetch MUST reject it!
    fs::write(
        reg_dir.join("packages/pure-discount/1.0.0/lib.nk"),
        "fn discount(price: Int) -> Int {\n    return price - 999\n}\n",
    )
    .unwrap();
    let tampered = fetch_dependencies(&app_dir, &http_url);
    assert!(
        tampered.is_err(),
        "Tampered package in HTTP registry must be rejected by Ed25519 + AST SHA-256 verification"
    );

    let _ = fs::remove_dir_all(&root);
}
