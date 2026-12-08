use nokymac::frontend::loader;
use std::fs;
use std::process::Command;

#[test]
fn p13_01_import_rejects_absolute_and_parent_traversal_without_leaking_host_files() {
    let base = std::env::temp_dir().join(format!("nokyma_p13_01_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let proj = base.join("sandbox_proj");
    fs::create_dir_all(&proj).expect("mkdir proj");

    // Place a secret file outside the project root
    let secret_outside = base.join("host_secret.nk");
    fs::write(&secret_outside, "SUPER_SECRET_HOST_TOKEN_998877").expect("write outside");

    // 1. Absolute path to /etc/hostname
    let f_abs = proj.join("abs.nk");
    fs::write(
        &f_abs,
        "import \"/etc/hostname\"\nfn main() -> Int { return 0 }\n",
    )
    .expect("write");
    let err_abs = loader::load_program_from_file(&f_abs).expect_err("absolute import must fail");
    assert_eq!(err_abs.phase, "module");
    assert!(err_abs.source.is_none(), "must not leak host source");

    // 2. Parent traversal ../host_secret.nk
    let f_trav = proj.join("trav.nk");
    fs::write(
        &f_trav,
        "import \"../host_secret.nk\"\nfn main() -> Int { return 0 }\n",
    )
    .expect("write");
    let err_trav = loader::load_program_from_file(&f_trav).expect_err("traversal import must fail");
    assert_eq!(err_trav.phase, "module");
    assert!(
        err_trav.source.is_none(),
        "must not leak outside file source"
    );
    assert!(!err_trav.message.contains("SUPER_SECRET_HOST_TOKEN_998877"));

    // 3. CLI inspect --json must also leak zero host content
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["inspect", "--json", f_trav.to_str().unwrap()])
        .output()
        .expect("run inspect");
    assert!(!out.status.success());
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("SUPER_SECRET_HOST_TOKEN_998877"),
        "CLI diagnostic leaked host content: {}",
        combined
    );

    // 4. std/ traversal is also blocked
    let f_std_trav = proj.join("std_trav.nk");
    fs::write(
        &f_std_trav,
        "import \"std/../../etc/hostname\"\nfn main() -> Int { return 0 }\n",
    )
    .expect("write");
    let err_std = loader::load_program_from_file(&f_std_trav).expect_err("std traversal must fail");
    assert_eq!(err_std.phase, "module");
    assert!(err_std.source.is_none());

    let _ = fs::remove_dir_all(&base);
}
