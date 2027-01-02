use nokymac::diagnostics::Diagnostic;
use nokymac::docgen;
use nokymac::frontend::loader;
use nokymac::i18n::{self, Lang};
use nokymac::ir::{lower, perceus};
use nokymac::mcp;
use nokymac::runtime::{bytecode, vm};
use nokymac::semantic::typecheck;
use nokymac::stdlib::core::{begin_stdout_capture, finish_stdout_capture, format_value};
use std::env;
use std::path::Path;
use std::process;
use std::time::Instant;

fn print_usage() {
    eprintln!("Uso: nokymac [--lang <en|es|fr|de|pt|it|ja|zh>] <comando> [opciones] [archivo.nk]");
    eprintln!(
        "  check [--json] [--fix [--atomic | --dry-run] [--expect-sha256 HASH]] [--target <vm|aot|rust|wasm> [--target-report]] [--repro-dir <dir>] <f.nk> : Valida tipos, linealidad, contratos y compatibilidad de backend."
    );
    eprintln!(
        "  backends [--json|--markdown]                       : Muestra la matriz de compatibilidad Bytecode VM / C11 AOT / --emit-rust / WASM."
    );
    eprintln!(
        "  inspect [--json] [--with-docs] [--index|--contracts|--symbol <name>] <f.nk> : Extrae Manifiesto AI-First completo o incremental."
    );
    eprintln!(
        "  ast [--json] <archivo.nk>                          : Emite el AST canónico en JSON (nokyma.ast.v1 + ast_hash)."
    );
    eprintln!(
        "  patch <archivo.nk> (--ops <f.json> | --ops-json <json>) [--json] : Aplica parches estructurales AST atómicos con rollback."
    );
    eprintln!(
        "  run [--json] [--max-steps N] [--max-alloc N] <f.nk> : Ejecuta en Bytecode VM unificada con cuotas opcionales."
    );
    eprintln!(
        "  test [--json] [--junit <f>] [--filter <pat>] [--max-steps N] [--max-alloc N] [--repro-dir <dir>] [rutas...] : Ejecuta tests nativos."
    );
    eprintln!(
        "  fmt [--check] [--stdout] <archivo_o_dir...>        : Formatea código .nk de forma canónica."
    );
    eprintln!(
        "  build [--native] [--emit-c] [--emit-rust] [--target wasm] [-o <bin|dir>] <archivo.nk>: Compila a binario nativo AOT (-O3), Rust legible o WASM."
    );
    eprintln!(
        "  disasm <archivo.nk>                                : Compila a bytecode y muestra el desensamblado."
    );
    eprintln!(
        "  explain [--list] [--json] [<NKxxxx>]               : Explica un código de diagnóstico NKxxxx con ejemplos en 8 idiomas."
    );
    eprintln!(
        "  version [--json]                                   : Muestra versión del compilador e idiomas soportados."
    );
    eprintln!(
        "  check-config [--json] <dir_config> <stage>         : Valida fusión y tipos entre default.json y <stage>.json en CI/CD."
    );
    eprintln!(
        "  pkg <keygen|sign|verify> [opciones]                : Firma Ed25519 y auditoría Zero-Trust de paquetes .nk."
    );
    eprintln!(
        "  contract <emit|verify|diff> [opciones]             : Contratos inter-agente firmados Ed25519 (AST hash + JSON Schema/OpenAPI) y diff en CI."
    );
    eprintln!(
        "  agent-card <f.nk> [--name N] [--url U] [--out F]   : Genera A2A Agent Card (/.well-known/agent.json) desde módulo .nk."
    );
    eprintln!(
        "  mcp-codegen <f.nk> [--out server.nk]               : Genera servidor MCP + A2A tipado en .nk sin esquemas manuales."
    );
    eprintln!(
        "  mcp-serve <f.nk> [--name N] [--max-steps N]        : Expone funciones anotadas de <f.nk> como servidor MCP JSON-RPC 2.0 stdio."
    );
    eprintln!(
        "  migrate <up|status|verify> [--json] [--url URL] <dir> : Migraciones SQL deterministas con checksum SHA-256 y PgTx."
    );
    eprintln!(
        "  doc [--out <dir>] [--lang en|es] [<ruta_nk_o_dir>] : Autogenera portal HTML, OpenAPI 3.1 y referencias API."
    );
    eprintln!(
        "  repro replay [--json] <bundle_dir|report.json>     : Reproduce localmente un fallo multiarchivo sin red ni credenciales."
    );
    eprintln!(
        "  mcp                                                : Inicia el servidor Model Context Protocol (JSON-RPC 2.0 stdio)."
    );
}

fn handle_repro_subcommand(args: &[String]) {
    if args.is_empty() || args[0] != "replay" {
        eprintln!("Uso: nokymac repro replay [--json] <bundle_dir|report.json>");
        process::exit(1);
    }
    let mut json_mode = false;
    let mut target: Option<String> = None;
    for arg in &args[1..] {
        match arg.as_str() {
            "--json" => json_mode = true,
            other if !other.starts_with('-') => target = Some(other.to_string()),
            other => {
                eprintln!("❌ Opción desconocida en 'repro replay': {}", other);
                process::exit(1);
            }
        }
    }
    let Some(path) = target else {
        eprintln!("❌ 'repro replay' requiere la ruta de un bundle o manifest.json.");
        process::exit(1);
    };
    match nokymac::repro::replay_bundle(Path::new(&path)) {
        Ok(res) => {
            if json_mode {
                println!("{}", res.to_json());
            } else {
                println!(
                    "Replay matched={} code={} (recorded={}) location={} (recorded={}) class={}",
                    res.matched,
                    res.replayed_code,
                    res.recorded_code,
                    res.replayed_location,
                    res.recorded_location,
                    res.classification
                );
            }
            if !res.matched {
                process::exit(1);
            }
        }
        Err(err) => {
            if json_mode {
                println!(
                    "{{\"matched\":false,\"error\":{}}}",
                    nokyma_json::escape_json_str(&err)
                );
            } else {
                eprintln!("❌ {}", err);
            }
            process::exit(1);
        }
    }
}

fn handle_migrate_subcommand(args: &[String]) {
    if args.is_empty() {
        eprintln!(
            "Uso: nokymac migrate <up|status|verify> [--json] [--url postgres://...] [--table <name>] <dir>"
        );
        process::exit(1);
    }
    let action = args[0].as_str();
    let mut json_mode = false;
    let mut url: Option<String> = None;
    let mut table = nokymac::migrate::DEFAULT_MIGRATIONS_TABLE.to_string();
    let mut dir: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json_mode = true,
            "--url" => {
                if let Some(u) = args.get(i + 1) {
                    url = Some(u.clone());
                    i += 1;
                }
            }
            "--table" => {
                if let Some(t) = args.get(i + 1) {
                    table = t.clone();
                    i += 1;
                }
            }
            other if !other.starts_with('-') => dir = Some(other.to_string()),
            other => {
                eprintln!("❌ Opción desconocida en 'migrate': {}", other);
                process::exit(1);
            }
        }
        i += 1;
    }

    let dir_str = dir.unwrap_or_else(|| "migrations".into());
    let (ep, user, pass, db) = if let Some(u) = url.or_else(|| env::var("DATABASE_URL").ok()) {
        nokymac::migrate::parse_postgres_url(&u).unwrap_or_else(|e| {
            eprintln!("❌ {}", e);
            process::exit(1);
        })
    } else {
        (
            env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into()),
            env::var("PG_USER").unwrap_or_else(|_| "nokyma".into()),
            env::var("PG_PASS").unwrap_or_else(|_| "nokyma_secret_pg_password".into()),
            env::var("PG_DB").unwrap_or_else(|_| "petshop".into()),
        )
    };

    let pool = nokyma_postgres::PgCapData::connect_pooled(ep, user, pass, db).unwrap_or_else(|e| {
        if json_mode {
            println!(
                "{{\"ok\":false,\"error\":{}}}",
                nokyma_json::escape_json_str(&e)
            );
        } else {
            eprintln!("❌ PostgreSQL connection error: {}", e);
        }
        process::exit(1);
    });

    let dir_path = Path::new(&dir_str);
    match action {
        "up" => match nokymac::migrate::migrate_up(&pool, dir_path, &table) {
            Ok(rep) => {
                if json_mode {
                    let applied: Vec<String> = rep
                        .applied
                        .iter()
                        .map(|s| nokyma_json::escape_json_str(s))
                        .collect();
                    let skipped: Vec<String> = rep
                        .skipped
                        .iter()
                        .map(|s| nokyma_json::escape_json_str(s))
                        .collect();
                    println!(
                        "{{\"ok\":true,\"applied\":[{}],\"skipped\":[{}]}}",
                        applied.join(","),
                        skipped.join(",")
                    );
                } else {
                    println!(
                        "✅ Applied {} migration(s), skipped {}.",
                        rep.applied.len(),
                        rep.skipped.len()
                    );
                    for v in &rep.applied {
                        println!("   + {}", v);
                    }
                }
            }
            Err(e) => {
                if json_mode {
                    println!(
                        "{{\"ok\":false,\"error\":{}}}",
                        nokyma_json::escape_json_str(&e)
                    );
                } else {
                    eprintln!("❌ {}", e);
                }
                process::exit(1);
            }
        },
        "status" => match nokymac::migrate::migrate_status(&pool, dir_path, &table) {
            Ok(rep) => {
                if json_mode {
                    let items: Vec<String> = rep
                        .migrations
                        .iter()
                        .map(|m| {
                            let st = match m.state {
                                nokymac::migrate::MigrationState::Applied => "applied",
                                nokymac::migrate::MigrationState::Pending => "pending",
                                nokymac::migrate::MigrationState::ChecksumMismatch => {
                                    "checksum_mismatch"
                                }
                            };
                            format!(
                                "{{\"version\":{},\"checksum\":{},\"state\":\"{}\"}}",
                                nokyma_json::escape_json_str(&m.version),
                                nokyma_json::escape_json_str(&m.checksum),
                                st
                            )
                        })
                        .collect();
                    println!(
                        "{{\"ok\":{},\"applied_count\":{},\"pending_count\":{},\"mismatch_count\":{},\"migrations\":[{}]}}",
                        rep.ok,
                        rep.applied_count,
                        rep.pending_count,
                        rep.mismatch_count,
                        items.join(",")
                    );
                } else {
                    println!(
                        "Migrations: {} applied, {} pending, {} mismatch(es)",
                        rep.applied_count, rep.pending_count, rep.mismatch_count
                    );
                    for m in &rep.migrations {
                        println!("  [{:?}] {} ({})", m.state, m.version, &m.checksum[..12]);
                    }
                }
            }
            Err(e) => {
                if json_mode {
                    println!(
                        "{{\"ok\":false,\"error\":{}}}",
                        nokyma_json::escape_json_str(&e)
                    );
                } else {
                    eprintln!("❌ {}", e);
                }
                process::exit(1);
            }
        },
        "verify" => match nokymac::migrate::migrate_verify(&pool, dir_path, &table) {
            Ok(rep) => {
                if json_mode {
                    println!(
                        "{{\"ok\":true,\"applied_count\":{},\"pending_count\":{},\"mismatch_count\":0}}",
                        rep.applied_count, rep.pending_count
                    );
                } else {
                    println!(
                        "✅ Migration checksums verified ({} applied, {} pending).",
                        rep.applied_count, rep.pending_count
                    );
                }
            }
            Err(e) => {
                if json_mode {
                    println!(
                        "{{\"ok\":false,\"error\":{}}}",
                        nokyma_json::escape_json_str(&e)
                    );
                } else {
                    eprintln!("❌ {}", e);
                }
                process::exit(1);
            }
        },
        other => {
            eprintln!(
                "❌ Acción desconocida en 'migrate': {} (esperado: up|status|verify)",
                other
            );
            process::exit(1);
        }
    }
}

fn extract_global_lang(raw_args: &[String]) -> (Vec<String>, Lang) {
    let mut cleaned = Vec::with_capacity(raw_args.len());
    let mut explicit_lang: Option<String> = None;
    let mut i = 0;
    while i < raw_args.len() {
        if i > 0 && raw_args[i] == "--lang" {
            if let Some(val) = raw_args.get(i + 1) {
                explicit_lang = Some(val.clone());
                i += 2;
                continue;
            }
        } else if i > 0 && raw_args[i].starts_with("--lang=") {
            explicit_lang = Some(raw_args[i]["--lang=".len()..].to_string());
            i += 1;
            continue;
        }
        cleaned.push(raw_args[i].clone());
        i += 1;
    }
    let lang = i18n::resolve_lang(explicit_lang.as_deref());
    (cleaned, lang)
}

fn count_workspace_crates() -> usize {
    const ROOT_CARGO_TOML: &str = include_str!("../Cargo.toml");
    let mut in_members = false;
    let mut count = 0usize;
    for line in ROOT_CARGO_TOML.lines() {
        let t = line.trim();
        if t.starts_with("members") && t.contains('[') {
            in_members = true;
            continue;
        }
        if in_members {
            if t.starts_with(']') {
                break;
            }
            if t.starts_with("\"crates/") {
                count += 1;
            }
        }
    }
    count
}

fn render_compiler_manifest_json() -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let workspace_crates = count_workspace_crates();
    let all_builtins = nokymac::stdlib::all_builtin_names();
    let fixed_count = nokymac::stdlib::fixed_signatures().len();
    let total_count = all_builtins.len();
    let poly_count = total_count.saturating_sub(fixed_count);
    let std_modules = nokymac::frontend::loader::EMBEDDED_STD_MODULES;
    let diag_codes = i18n::all_codes();
    let langs: Vec<String> = Lang::ALL
        .iter()
        .map(|l| format!("\"{}\"", l.tag()))
        .collect();
    let active_langs: Vec<String> = Lang::ACTIVE_GATE1_LANGS
        .iter()
        .map(|l| format!("\"{}\"", l.tag()))
        .collect();
    let std_mod_json: Vec<String> = std_modules
        .iter()
        .map(|m| format!("    \"{}\"", m))
        .collect();

    format!(
        "{{\n  \"version\": \"{}\",\n  \"version_tag\": \"v{}\",\n  \"workspace_crates\": {},\n  \"stdlib_primitives_total\": {},\n  \"stdlib_primitives_fixed\": {},\n  \"stdlib_primitives_polymorphic\": {},\n  \"std_modules_count\": {},\n  \"std_modules\": [\n{}\n  ],\n  \"diagnostic_codes_count\": {},\n  \"diagnostic_languages_count\": {},\n  \"diagnostic_languages\": [{}],\n  \"active_diagnostic_languages\": [{}],\n  \"frozen_surface\": [\"rust_emit\", \"nokyma-sftp\", \"nokyma-email\", \"nokyma-mongodb\", \"nokyma-tensor\", \"locales:fr,de,pt,it,ja,zh\"]\n}}",
        ver,
        ver,
        workspace_crates,
        total_count,
        fixed_count,
        poly_count,
        std_modules.len(),
        std_mod_json.join(",\n"),
        diag_codes.len(),
        Lang::ALL.len(),
        langs.join(", "),
        active_langs.join(", ")
    )
}

fn handle_version_subcommand(args: &[String]) {
    if args.iter().any(|a| a == "--manifest") {
        println!("{}", render_compiler_manifest_json());
        return;
    }
    let json_mode = args.iter().any(|a| a == "--json");
    let ver = env!("CARGO_PKG_VERSION");
    if json_mode {
        let langs: Vec<String> = Lang::ALL
            .iter()
            .map(|l| format!("\"{}\"", l.tag()))
            .collect();
        println!(
            "{{\"version\":\"{}\",\"langs\":[{}]}}",
            ver,
            langs.join(",")
        );
    } else {
        let langs: Vec<&str> = Lang::ALL.iter().map(|l| l.tag()).collect();
        println!("nokymac {} (langs: {})", ver, langs.join(", "));
    }
}

fn handle_explain_subcommand(args: &[String], lang: Lang) {
    let mut json_mode = false;
    let mut list_mode = false;
    let mut code: Option<String> = None;
    for a in args {
        match a.as_str() {
            "--json" => json_mode = true,
            "--list" => list_mode = true,
            other if !other.starts_with('-') => code = Some(other.to_ascii_uppercase()),
            other => {
                eprintln!("❌ Opción desconocida en 'explain': {}", other);
                process::exit(1);
            }
        }
    }
    if list_mode || code.is_none() {
        let codes = i18n::all_codes();
        if json_mode {
            let items: Vec<String> = codes.iter().map(|c| format!("\"{}\"", c)).collect();
            println!(
                "{{\"lang\":\"{}\",\"codes\":[{}]}}",
                lang.tag(),
                items.join(",")
            );
        } else {
            for c in codes {
                let t = i18n::title(c, lang).unwrap_or_default();
                println!("{} — {}", c, t);
            }
        }
        return;
    }
    let c = code.unwrap();
    if json_mode {
        match i18n::explain_json(&c, lang) {
            Some(j) => println!("{}", j),
            None => {
                println!(
                    "{{\"ok\":false,\"error\":\"unknown_code\",\"code\":{},\"lang\":\"{}\"}}",
                    nokyma_json::escape_json_str(&c),
                    lang.tag()
                );
                process::exit(1);
            }
        }
    } else if let Some(e) = i18n::entry(&c, lang) {
        println!("[{}] {}", c, e.title);
        println!("  {}", e.message);
        if !e.help.is_empty() {
            println!("  = help: {}", e.help);
        }
        if let Some(ex) = i18n::example(&c) {
            if !ex.bad.is_empty() {
                println!("\n--- Incorrect ---\n{}", ex.bad);
            }
            if !ex.good.is_empty() {
                println!("\n--- Correct ---\n{}", ex.good);
            }
        }
    } else {
        eprintln!("❌ Unknown diagnostic code: {}", c);
        process::exit(1);
    }
}

fn format_stdout_json(lines: &[String]) -> String {
    let items: Vec<String> = lines
        .iter()
        .map(|l| nokyma_json::escape_json_str(l))
        .collect();
    format!("[{}]", items.join(","))
}

fn handle_pkg_subcommand(args: &[String]) {
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        eprintln!("Uso: nokymac pkg <keygen | sign | verify> ...");
        process::exit(1);
    };
    match sub {
        "keygen" => {
            let mut seed_opt: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--seed" {
                    i += 1;
                    seed_opt = args.get(i).cloned();
                }
                i += 1;
            }
            match nokymac::pkg::generate_ed25519_keypair(seed_opt.as_deref()) {
                Ok((sk, pk)) => {
                    println!("{{\"public_key\":\"{}\",\"secret_key\":\"{}\"}}", pk, sk);
                }
                Err(e) => {
                    eprintln!("❌ Error generando claves Ed25519: {}", e);
                    process::exit(1);
                }
            }
        }
        "sign" => {
            let mut entry: Option<String> = None;
            let mut name = String::from("unnamed-pkg");
            let mut version = String::from("0.1.0");
            let mut key: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--name" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            name = v.clone();
                        }
                    }
                    "--version" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            version = v.clone();
                        }
                    }
                    "--key" => {
                        i += 1;
                        key = args.get(i).cloned();
                    }
                    p if !p.starts_with('-') => entry = Some(p.to_string()),
                    other => {
                        eprintln!("❌ Opción desconocida en 'pkg sign': {}", other);
                        process::exit(1);
                    }
                }
                i += 1;
            }
            let (Some(entry_file), Some(seed_hex)) = (entry, key) else {
                eprintln!(
                    "Uso: nokymac pkg sign <entry.nk> --name <pkg> --version <ver> --key <secret_hex>"
                );
                process::exit(1);
            };
            match nokymac::pkg::sign_package_ed25519(
                Path::new(&entry_file),
                &name,
                &version,
                &seed_hex,
            ) {
                Ok(m) => {
                    println!(
                        "✅ Paquete '{}@{}' firmado con Ed25519 (ast_sha256={}, pure={}).",
                        m.name, m.version, m.ast_sha256, m.pure_computation
                    );
                }
                Err(e) => {
                    eprintln!("❌ {}", e);
                    process::exit(1);
                }
            }
        }
        "verify" => {
            let mut entry: Option<String> = None;
            let mut pubkey: Option<String> = None;
            let mut allow_caps: Option<Vec<String>> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--pubkey" => {
                        i += 1;
                        pubkey = args.get(i).cloned();
                    }
                    "--allow-caps" => {
                        i += 1;
                        if let Some(csv) = args.get(i) {
                            allow_caps = Some(
                                csv.split(',')
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .collect(),
                            );
                        }
                    }
                    p if !p.starts_with('-') => entry = Some(p.to_string()),
                    other => {
                        eprintln!("❌ Opción desconocida en 'pkg verify': {}", other);
                        process::exit(1);
                    }
                }
                i += 1;
            }
            let Some(entry_file) = entry else {
                eprintln!(
                    "Uso: nokymac pkg verify <entry.nk> [--pubkey <hex>] [--allow-caps PURE_COMPUTATION|Cap1,Cap2]"
                );
                process::exit(1);
            };
            match nokymac::pkg::verify_package_entry(
                Path::new(&entry_file),
                pubkey.as_deref(),
                None,
                allow_caps.as_deref(),
            ) {
                Ok(m) => {
                    println!(
                        "✅ Paquete '{}@{}' verificado criptográficamente (pubkey={}, ast_sha256={}, pure={}).",
                        m.name, m.version, m.pubkey, m.ast_sha256, m.pure_computation
                    );
                }
                Err(e) => {
                    eprintln!("❌ {}", e);
                    process::exit(1);
                }
            }
        }
        "init" => {
            let mut name = String::from("nokyma-app");
            let mut dir = String::from(".");
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--name" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            name = v.clone();
                        }
                    }
                    "--dir" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            dir = v.clone();
                        }
                    }
                    other if !other.starts_with('-') => dir = other.to_string(),
                    other => {
                        eprintln!("❌ Unknown option in 'pkg init': {}", other);
                        process::exit(1);
                    }
                }
                i += 1;
            }
            match nokymac::pkg::registry::init_project(Path::new(&dir), &name) {
                Ok(p) => println!("✅ Initialized Nokyma manifest at '{}'.", p.display()),
                Err(e) => {
                    eprintln!("❌ {}", e);
                    process::exit(1);
                }
            }
        }
        "publish" => {
            let mut entry: Option<String> = None;
            let mut name = String::from("unnamed-pkg");
            let mut version = String::from("0.1.0");
            let mut key: Option<String> = None;
            let mut registry: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--name" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            name = v.clone();
                        }
                    }
                    "--version" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            version = v.clone();
                        }
                    }
                    "--key" => {
                        i += 1;
                        key = args.get(i).cloned();
                    }
                    "--registry" => {
                        i += 1;
                        registry = args.get(i).cloned();
                    }
                    p if !p.starts_with('-') => entry = Some(p.to_string()),
                    other => {
                        eprintln!("❌ Unknown option in 'pkg publish': {}", other);
                        process::exit(1);
                    }
                }
                i += 1;
            }
            let (Some(entry_file), Some(key_hex), Some(reg_dir)) = (entry, key, registry) else {
                eprintln!(
                    "Usage: nokymac pkg publish <entry.nk> --name <n> --version <v> --key <priv_hex> --registry <dir>"
                );
                process::exit(1);
            };
            match nokymac::pkg::registry::publish_package(
                Path::new(&entry_file),
                &name,
                &version,
                &key_hex,
                Path::new(&reg_dir),
            ) {
                Ok(m) => println!(
                    "✅ Published '{}@{}' to registry '{}' (pubkey={}, ast_sha256={}).",
                    m.name, m.version, reg_dir, m.pubkey, m.ast_sha256
                ),
                Err(e) => {
                    eprintln!("❌ {}", e);
                    process::exit(1);
                }
            }
        }
        "fetch" => {
            let mut dir = String::from(".");
            let mut registry: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--dir" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            dir = v.clone();
                        }
                    }
                    "--registry" => {
                        i += 1;
                        registry = args.get(i).cloned();
                    }
                    other if !other.starts_with('-') => dir = other.to_string(),
                    other => {
                        eprintln!("❌ Unknown option in 'pkg fetch': {}", other);
                        process::exit(1);
                    }
                }
                i += 1;
            }
            let Some(reg) = registry else {
                eprintln!(
                    "Usage: nokymac pkg fetch [--dir <project_dir>] --registry <dir|http://url>"
                );
                process::exit(1);
            };
            match nokymac::pkg::registry::fetch_dependencies(Path::new(&dir), &reg) {
                Ok(locked) => println!(
                    "✅ Fetched, verified (Ed25519 + AST SHA-256), and locked {} package(s) into nokyma.lock.",
                    locked.len()
                ),
                Err(e) => {
                    eprintln!("❌ {}", e);
                    process::exit(1);
                }
            }
        }
        "install" => {
            let mut spec: Option<String> = None;
            let mut dir = String::from(".");
            let mut registry: Option<String> = None;
            let mut pubkey: Option<String> = None;
            let mut allow_caps: Option<Vec<String>> = None;
            let mut json_out = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--dir" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            dir = v.clone();
                        }
                    }
                    "--registry" => {
                        i += 1;
                        registry = args.get(i).cloned();
                    }
                    "--pubkey" => {
                        i += 1;
                        pubkey = args.get(i).cloned();
                    }
                    "--allow-caps" => {
                        i += 1;
                        if let Some(csv) = args.get(i) {
                            allow_caps = Some(
                                csv.split(',')
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .collect(),
                            );
                        }
                    }
                    "--json" => json_out = true,
                    other if !other.starts_with('-') => {
                        if spec.is_none() {
                            spec = Some(other.to_string());
                        } else {
                            eprintln!("❌ Unexpected argument in 'pkg install': {}", other);
                            process::exit(1);
                        }
                    }
                    other => {
                        eprintln!("❌ Unknown option in 'pkg install': {}", other);
                        process::exit(1);
                    }
                }
                i += 1;
            }
            let Some(pkg_spec) = spec else {
                eprintln!(
                    "Usage: nokymac pkg install <url|name@semver> [--registry <dir|http://url>] [--dir <project_dir>] [--pubkey <hex>] [--allow-caps Cap1,Cap2] [--json]"
                );
                process::exit(1);
            };
            match nokymac::pkg::registry::install_package(
                Path::new(&dir),
                &pkg_spec,
                registry.as_deref(),
                pubkey.as_deref(),
                allow_caps.as_deref(),
            ) {
                Ok(locked) => {
                    if json_out {
                        println!(
                            "{{\"ok\":true,\"name\":\"{}\",\"version\":\"{}\",\"pubkey\":\"{}\",\"ast_sha256\":\"{}\",\"path\":\"{}\"}}",
                            locked.name,
                            locked.version,
                            locked.pubkey,
                            locked.ast_sha256,
                            locked.local_path
                        );
                    } else {
                        println!(
                            "✅ Installed '{}@{}' into '{}' (Ed25519 verified, ast_sha256={}, locked in nokyma.lock).",
                            locked.name, locked.version, locked.local_path, locked.ast_sha256
                        );
                    }
                }
                Err(e) => {
                    if json_out {
                        println!(
                            "{{\"ok\":false,\"error\":{}}}",
                            nokyma_json::escape_json_str(&e)
                        );
                    } else {
                        eprintln!("❌ {}", e);
                    }
                    process::exit(1);
                }
            }
        }
        other => {
            eprintln!("❌ Subcomando 'pkg' desconocido: {}", other);
            process::exit(1);
        }
    }
}

fn emit_diagnostic(diag: &Diagnostic, json_mode: bool) {
    if json_mode {
        println!("{}", diag.to_json());
    } else if diag.ok {
        println!("{}", diag.format_human());
    } else {
        eprintln!("{}", diag.format_human());
    }
}

fn main() {
    let raw_args: Vec<String> = env::args().collect();
    let (args, lang) = extract_global_lang(&raw_args);
    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    let command = args[1].as_str();
    if command == "version" || command == "--version" || command == "-V" {
        handle_version_subcommand(&args[2..]);
        return;
    }
    if command == "manifest" {
        println!("{}", render_compiler_manifest_json());
        return;
    }
    if command == "explain" {
        handle_explain_subcommand(&args[2..], lang);
        return;
    }
    if command == "backends" {
        let md_mode = args[2..].iter().any(|a| a == "--markdown" || a == "--md");
        if md_mode {
            print!(
                "{}",
                nokymac::codegen::render_compatibility_matrix_markdown()
            );
        } else {
            println!("{}", nokymac::codegen::render_compatibility_matrix_json());
        }
        return;
    }
    if command == "pkg" {
        handle_pkg_subcommand(&args[2..]);
        return;
    }
    if command == "contract" {
        handle_contract_subcommand(&args[2..]);
        return;
    }
    if command == "agent-card" {
        handle_agent_card_subcommand(&args[2..]);
        return;
    }
    if command == "mcp-codegen" {
        handle_mcp_codegen_subcommand(&args[2..]);
        return;
    }
    if command == "mcp-serve" {
        handle_mcp_serve_subcommand(&args[2..]);
        return;
    }
    if command == "repro" {
        handle_repro_subcommand(&args[2..]);
        return;
    }
    if command == "migrate" {
        handle_migrate_subcommand(&args[2..]);
        return;
    }
    if command == "mcp-executor" {
        handle_mcp_executor_subcommand(&args[2..]);
        return;
    }
    if command == "mcp" {
        if args.get(2).map(|s| s.as_str()) == Some("import") {
            handle_mcp_import_subcommand(&args[3..]);
            return;
        }
        if let Err(e) = mcp::run_stdio_server() {
            eprintln!("❌ Error en servidor MCP: {}", e);
            process::exit(1);
        }
        return;
    }

    if command == "lsp" {
        if let Err(e) = nokymac::lsp::serve_stdio(lang) {
            eprintln!("❌ LSP server error: {}", e);
            process::exit(1);
        }
        return;
    }

    if command == "new" {
        if args.len() < 3 {
            eprintln!("Usage: nokymac new <mcp-tool|a2a-agent|api-service> [target-dir]");
            process::exit(1);
        }
        let template = match nokymac::scaffold::ScaffoldTemplate::parse(&args[2]) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("❌ {}", e);
                process::exit(1);
            }
        };
        let target_dir = if args.len() >= 4 {
            std::path::PathBuf::from(&args[3])
        } else {
            std::path::PathBuf::from(template.as_str())
        };
        match nokymac::scaffold::scaffold_project(template, &target_dir) {
            Ok(report) => {
                println!(
                    "✅ Created Nokyma '{}' project in '{}' ({} files):",
                    report.template.as_str(),
                    report.project_dir.display(),
                    report.files_created.len()
                );
                for f in &report.files_created {
                    println!("   - {}", f.display());
                }
            }
            Err(e) => {
                eprintln!("❌ Failed to scaffold project: {}", e);
                process::exit(1);
            }
        }
        return;
    }

    if command == "migrate-syntax" {
        let mut check_only = false;
        let mut targets: Vec<String> = Vec::new();
        for arg in &args[2..] {
            match arg.as_str() {
                "--check" => check_only = true,
                other if other.starts_with('-') => {
                    eprintln!("❌ Unknown option for 'migrate-syntax': {}", other);
                    process::exit(1);
                }
                p => targets.push(p.to_string()),
            }
        }
        if targets.is_empty() {
            eprintln!("Usage: nokymac migrate-syntax [--check] <file-or-dir...>");
            process::exit(1);
        }
        let mut total_checked = 0usize;
        let mut total_changed = Vec::new();
        for t in &targets {
            match nokymac::fmt::format_path(std::path::Path::new(t), check_only) {
                Ok(report) => {
                    total_checked += report.files_checked;
                    total_changed.extend(report.files_changed);
                }
                Err(e) => {
                    eprintln!("❌ migrate-syntax failed on '{}': {}", t, e);
                    process::exit(1);
                }
            }
        }
        if check_only && !total_changed.is_empty() {
            for f in &total_changed {
                eprintln!("Needs Edition 2027 syntax migration: {}", f.display());
            }
            process::exit(1);
        }
        println!(
            "✅ Edition 2027 syntax migration checked {} file(s), updated {} file(s).",
            total_checked,
            total_changed.len()
        );
        return;
    }

    if command == "fmt" {
        let mut check_only = false;
        let mut to_stdout = false;
        let mut targets: Vec<String> = Vec::new();
        for arg in &args[2..] {
            match arg.as_str() {
                "--check" => check_only = true,
                "--stdout" => to_stdout = true,
                other if other.starts_with('-') => {
                    eprintln!("❌ Unknown option for 'fmt': {}", other);
                    process::exit(1);
                }
                p => targets.push(p.to_string()),
            }
        }
        if targets.is_empty() {
            eprintln!("Usage: nokymac fmt [--check] [--stdout] <file-or-dir...>");
            process::exit(1);
        }
        if to_stdout {
            for t in &targets {
                let raw = match std::fs::read_to_string(t) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("❌ Could not read '{}': {}", t, e);
                        process::exit(1);
                    }
                };
                match nokymac::fmt::format_source(&raw) {
                    Ok(f) => print!("{}", f),
                    Err(e) => {
                        eprintln!("❌ {}: {}", t, e);
                        process::exit(1);
                    }
                }
            }
            return;
        }
        let mut total_checked = 0usize;
        let mut total_changed = Vec::new();
        for t in &targets {
            match nokymac::fmt::format_path(Path::new(t), check_only) {
                Ok(rep) => {
                    total_checked += rep.files_checked;
                    total_changed.extend(rep.files_changed);
                }
                Err(e) => {
                    eprintln!("❌ {}", e);
                    process::exit(1);
                }
            }
        }
        if check_only {
            if !total_changed.is_empty() {
                for p in &total_changed {
                    eprintln!("Diff in {}", p.display());
                }
                eprintln!(
                    "❌ {} of {} file(s) need formatting.",
                    total_changed.len(),
                    total_checked
                );
                process::exit(1);
            }
            println!("✅ {} file(s) formatted canonically.", total_checked);
        } else {
            println!(
                "✅ Formatted {} of {} file(s).",
                total_changed.len(),
                total_checked
            );
        }
        return;
    }

    if command == "test" {
        let mut json_mode = false;
        let mut junit_out: Option<String> = None;
        let mut filter: Option<String> = None;
        let mut repro_dir: Option<String> = None;
        let mut limits = vm::VmLimits::default();
        let mut targets: Vec<std::path::PathBuf> = Vec::new();
        let mut i = 2;
        while i < args.len() {
            match args[i].as_str() {
                "--json" => json_mode = true,
                "--junit" => {
                    i += 1;
                    junit_out = args.get(i).cloned();
                }
                "--filter" => {
                    i += 1;
                    filter = args.get(i).cloned();
                }
                "--repro-dir" => {
                    i += 1;
                    repro_dir = args.get(i).cloned();
                }
                "--max-steps" => {
                    i += 1;
                    limits.max_steps = args.get(i).and_then(|s| s.parse::<u64>().ok());
                }
                "--max-alloc" => {
                    i += 1;
                    limits.max_collection_items = args.get(i).and_then(|s| s.parse::<usize>().ok());
                }
                other if other.starts_with('-') => {
                    eprintln!("❌ Unknown option for 'test': {}", other);
                    process::exit(1);
                }
                p => targets.push(std::path::PathBuf::from(p)),
            }
            i += 1;
        }
        if targets.is_empty() {
            targets.push(std::path::PathBuf::from("."));
        }
        match nokymac::test_runner::run_tests_with_limits(&targets, filter.as_deref(), limits) {
            Ok(report) => {
                if let Some(jpath) = junit_out
                    && let Err(e) = std::fs::write(&jpath, report.to_junit_xml())
                {
                    eprintln!("❌ Could not write JUnit XML '{}': {}", jpath, e);
                    process::exit(1);
                }
                let report_json = report.to_json();
                if report.failed > 0
                    && let Some(ref rdir) = repro_dir
                    && let Some(first_fail) = report.cases.iter().find(|c| !c.passed)
                {
                    let src = std::fs::read_to_string(&first_fail.file).unwrap_or_default();
                    let _ = nokymac::repro::write_repro_bundle(
                        Path::new(rdir),
                        "test",
                        &first_fail.file,
                        &src,
                        &report_json,
                        filter.as_deref(),
                    );
                }
                if json_mode {
                    println!("{}", report_json);
                } else {
                    for c in &report.cases {
                        if c.passed {
                            println!("  ✓ {} :: {} ({} µs)", c.file, c.name, c.elapsed_us);
                        } else {
                            println!(
                                "  ✗ {} :: {} — {}",
                                c.file,
                                c.name,
                                c.error.as_deref().unwrap_or("failed")
                            );
                        }
                    }
                    println!(
                        "Tests: {} passed, {} failed ({} total) in {} µs.",
                        report.passed, report.failed, report.total, report.elapsed_us
                    );
                }
                if report.failed > 0 {
                    process::exit(1);
                }
            }
            Err(e) => {
                if json_mode {
                    println!(
                        "{{\"ok\":false,\"phase\":\"test\",\"message\":{}}}",
                        nokyma_json::escape_json_str(&e)
                    );
                } else {
                    eprintln!("❌ {}", e);
                }
                process::exit(1);
            }
        }
        return;
    }

    if command == "check-config" {
        let mut json_mode = false;
        let mut positional = Vec::new();
        for arg in &args[2..] {
            if arg == "--json" {
                json_mode = true;
            } else if arg.starts_with("--") {
                eprintln!("❌ Opción desconocida para 'check-config': {}", arg);
                process::exit(1);
            } else {
                positional.push(arg.as_str());
            }
        }
        if positional.len() != 2 {
            eprintln!("Uso: nokymac check-config [--json] <dir_config> <stage>");
            process::exit(1);
        }
        let cfg_dir = positional[0];
        let stage = positional[1];
        let mut fcap = match nokymac::stdlib::caps::FsCapData::new_sandbox(cfg_dir) {
            Ok(c) => c,
            Err(e) => {
                let diag = Diagnostic::error("config", cfg_dir, e, None, None);
                emit_diagnostic(&diag, json_mode);
                process::exit(1);
            }
        };
        fcap.read_only = true;

        match nokymac::stdlib::config::load_and_validate_stage_config(&fcap, None, stage, true) {
            Ok(cfg) => {
                let diag = Diagnostic::ok(
                    &format!("{}/{}.json", cfg_dir, stage),
                    &format!(
                        "Configuración del stage '{}' validada sin conflictos de tipos sobre default.json ({} secciones raíz).",
                        cfg.stage,
                        cfg.root.len()
                    ),
                );
                emit_diagnostic(&diag, json_mode);
                return;
            }
            Err(e) => {
                let diag = Diagnostic::error(
                    "config",
                    &format!("{}/{}.json", cfg_dir, stage),
                    e,
                    None,
                    None,
                );
                emit_diagnostic(&diag, json_mode);
                process::exit(1);
            }
        }
    }

    if command == "doc" {
        let mut out_dir = String::from("docs/api");
        let mut target_path = String::from("std");
        let mut target_set = false;
        let mut idx = 2;
        while idx < args.len() {
            match args[idx].as_str() {
                "--out" => {
                    idx += 1;
                    out_dir = args.get(idx).cloned().unwrap_or_else(|| {
                        eprintln!("❌ '--out' requiere un directorio de salida.");
                        process::exit(1);
                    });
                }
                other if other.starts_with("--") => {
                    eprintln!("❌ Opción desconocida para 'doc': {}", other);
                    process::exit(1);
                }
                p => {
                    if !target_set {
                        target_path = p.to_string();
                        target_set = true;
                    } else {
                        eprintln!("❌ Argumento extra inesperado en 'doc': {}", p);
                        process::exit(1);
                    }
                }
            }
            idx += 1;
        }

        match docgen::generate_api_docs(Path::new(&target_path), Path::new(&out_dir)) {
            Ok(summary) => {
                println!(
                    "✅ Documentación API y Corpus LLM generados en '{}': {} módulos, {} endpoints OpenAPI 3.1, {} primitivas stdlib, {} doctests compilados, {} ejemplos JSONL.",
                    summary.out_dir.display(),
                    summary.modules_documented,
                    summary.endpoints_discovered,
                    summary.stdlib_primitives,
                    summary.doctests_verified,
                    summary.llm_training_pairs
                );
                return;
            }
            Err(e) => {
                eprintln!("❌ {}", e);
                process::exit(1);
            }
        }
    }

    if command == "grammar" {
        let mode = args.get(2).map(|s| s.as_str()).unwrap_or("--gbnf");
        match mode {
            "--gbnf" => {
                print!("{}", include_str!("../docs/ai_ready/nokyma.gbnf"));
            }
            "--ebnf" => {
                print!("{}", include_str!("../docs/ai_ready/grammar.ebnf"));
            }
            other => {
                eprintln!(
                    "Usage: nokymac grammar [--gbnf | --ebnf] (unknown option '{}')",
                    other
                );
                process::exit(1);
            }
        }
        return;
    }

    if command == "eval" {
        let mut suite_arg: Option<String> = None;
        let mut filter_arg: Option<String> = None;
        let mut out_jsonl: Option<String> = None;
        let mut out_md: Option<String> = None;
        let mut json_mode = false;
        let mut max_steps: usize = 500_000;
        let mut idx = 2;
        while idx < args.len() {
            match args[idx].as_str() {
                "--json" => {
                    json_mode = true;
                    idx += 1;
                }
                "--filter" => {
                    idx += 1;
                    filter_arg = args.get(idx).cloned();
                    idx += 1;
                }
                "--out-jsonl" => {
                    idx += 1;
                    out_jsonl = args.get(idx).cloned();
                    idx += 1;
                }
                "--out-md" => {
                    idx += 1;
                    out_md = args.get(idx).cloned();
                    idx += 1;
                }
                "--max-steps" => {
                    idx += 1;
                    if let Some(v) = args.get(idx)
                        && let Ok(n) = v.parse::<usize>()
                    {
                        max_steps = n;
                    }
                    idx += 1;
                }
                other if !other.starts_with('-') && suite_arg.is_none() => {
                    suite_arg = Some(other.to_string());
                    idx += 1;
                }
                other => {
                    eprintln!("❌ Unknown option for 'eval': {}", other);
                    process::exit(1);
                }
            }
        }
        let suite_path = suite_arg.unwrap_or_else(|| "evals/gym/tasks.jsonl".to_string());
        match nokymac::eval::run_gym_eval(Path::new(&suite_path), filter_arg.as_deref(), max_steps)
        {
            Ok(card) => {
                if let Some(jp) = out_jsonl
                    && let Err(e) = std::fs::write(&jp, card.to_jsonl())
                {
                    eprintln!("❌ Failed to write JSONL '{}': {}", jp, e);
                    process::exit(1);
                }
                if let Some(mp) = out_md
                    && let Err(e) = std::fs::write(&mp, card.to_markdown())
                {
                    eprintln!("❌ Failed to write Markdown scorecard '{}': {}", mp, e);
                    process::exit(1);
                }
                if json_mode {
                    println!("{}", card.to_summary_json());
                } else {
                    print!("{}", card.to_markdown());
                }
                if card.failed > 0 {
                    process::exit(1);
                }
            }
            Err(e) => {
                eprintln!("❌ eval failed: {}", e);
                process::exit(1);
            }
        }
        return;
    }

    if command == "wasm-policy" {
        let sub = args.get(2).map(|s| s.as_str()).unwrap_or("");
        match sub {
            "check" => {
                let mut policy_arg: Option<String> = None;
                let mut json_mode = false;
                let mut idx = 3;
                while idx < args.len() {
                    match args[idx].as_str() {
                        "--json" => {
                            json_mode = true;
                            idx += 1;
                        }
                        other if !other.starts_with('-') && policy_arg.is_none() => {
                            policy_arg = Some(other.to_string());
                            idx += 1;
                        }
                        other => {
                            eprintln!("❌ Unknown option for 'wasm-policy check': {}", other);
                            process::exit(1);
                        }
                    }
                }
                let Some(pp) = policy_arg else {
                    eprintln!("Usage: nokymac wasm-policy check <policy.json> [--json]");
                    process::exit(1);
                };
                match nokymac::wasm_policy::WasmHostPolicy::from_file(Path::new(&pp)) {
                    Ok(pol) => {
                        if json_mode {
                            println!("{}", pol.to_canonical_json());
                        } else {
                            println!(
                                "✅ Valid WASM host policy '{}' (default={}, allow_log={}, ops={}, max_steps={}, max_memory_bytes={}).",
                                pp,
                                pol.default_action,
                                pol.allow_log,
                                pol.allowed_ops.len(),
                                pol.max_steps,
                                pol.max_memory_bytes
                            );
                        }
                    }
                    Err(e) => {
                        eprintln!("❌ Invalid WASM policy: {}", e);
                        process::exit(1);
                    }
                }
            }
            "run" => {
                let mut wasm_arg: Option<String> = None;
                let mut policy_arg: Option<String> = None;
                let mut fn_name = "main".to_string();
                let mut audit_log: Option<String> = None;
                let mut json_mode = false;
                let mut idx = 3;
                while idx < args.len() {
                    match args[idx].as_str() {
                        "--policy" => {
                            idx += 1;
                            policy_arg = args.get(idx).cloned();
                            idx += 1;
                        }
                        "--fn" => {
                            idx += 1;
                            if let Some(f) = args.get(idx) {
                                fn_name = f.clone();
                            }
                            idx += 1;
                        }
                        "--audit-log" => {
                            idx += 1;
                            audit_log = args.get(idx).cloned();
                            idx += 1;
                        }
                        "--json" => {
                            json_mode = true;
                            idx += 1;
                        }
                        other if !other.starts_with('-') && wasm_arg.is_none() => {
                            wasm_arg = Some(other.to_string());
                            idx += 1;
                        }
                        other => {
                            eprintln!("❌ Unknown option for 'wasm-policy run': {}", other);
                            process::exit(1);
                        }
                    }
                }
                let (Some(wp), Some(pp)) = (wasm_arg, policy_arg) else {
                    eprintln!(
                        "Usage: nokymac wasm-policy run <module.wasm> --policy <policy.json> [--fn <name>] [--audit-log <file.jsonl>] [--json]"
                    );
                    process::exit(1);
                };
                let policy = match nokymac::wasm_policy::WasmHostPolicy::from_file(Path::new(&pp)) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("❌ Invalid WASM policy: {}", e);
                        process::exit(1);
                    }
                };
                match nokymac::wasm_policy::run_wasm_with_policy(
                    Path::new(&wp),
                    &policy,
                    &fn_name,
                    audit_log.as_deref().map(Path::new),
                ) {
                    Ok(rep) => {
                        if json_mode {
                            println!("{}", rep.to_json());
                        } else if rep.ok {
                            println!(
                                "✅ WASM '{}'::{}( ) => {} (steps={}/{}, heap={}/{} bytes)",
                                wp,
                                fn_name,
                                rep.return_value.as_deref().unwrap_or("void"),
                                rep.steps_used,
                                rep.steps_limit,
                                rep.heap_ptr,
                                rep.memory_limit_bytes
                            );
                        } else {
                            eprintln!(
                                "❌ WASM '{}'::{}( ) rejected: {}",
                                wp,
                                fn_name,
                                rep.error.as_deref().unwrap_or("unknown error")
                            );
                        }
                        if !rep.ok {
                            process::exit(1);
                        }
                    }
                    Err(e) => {
                        eprintln!("❌ wasm-policy run failed: {}", e);
                        process::exit(1);
                    }
                }
            }
            _ => {
                eprintln!(
                    "Usage:\n  nokymac wasm-policy check <policy.json> [--json]\n  nokymac wasm-policy run <module.wasm> --policy <policy.json> [--fn <name>] [--audit-log <file.jsonl>] [--json]"
                );
                process::exit(1);
            }
        }
        return;
    }

    if command == "impact" {
        let mut file_arg: Option<String> = None;
        let mut symbol_arg: Option<String> = None;
        let mut json_out = false;
        let mut idx = 2;
        while idx < args.len() {
            match args[idx].as_str() {
                "--symbol" if idx + 1 < args.len() => {
                    symbol_arg = Some(args[idx + 1].clone());
                    idx += 2;
                }
                "--json" => {
                    json_out = true;
                    idx += 1;
                }
                other if !other.starts_with('-') && file_arg.is_none() => {
                    file_arg = Some(other.to_string());
                    idx += 1;
                }
                other => {
                    eprintln!("❌ Unknown option for 'impact': {}", other);
                    process::exit(1);
                }
            }
        }
        let (Some(f), Some(sym)) = (file_arg, symbol_arg) else {
            eprintln!("Usage: nokymac impact <file.nk> --symbol <name> [--json]");
            process::exit(1);
        };
        let p = Path::new(&f);
        let (prog, _) = loader::load_program_raw_no_policy(p).unwrap_or_else(|e| {
            eprintln!("❌ {}", e.message);
            process::exit(1);
        });
        let mod_name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("module.nk");
        let report = nokymac::mcp::analyze_symbol_impact(&prog, mod_name, &sym);
        if json_out {
            println!("{}", report.to_json());
        } else {
            println!(
                "Impact for '{}' ({}): blast_radius={}, direct_callers={:?}, transitive_callers={:?}, dependent_types={:?}, affected_tests={:?}, capabilities={:?}",
                report.symbol,
                report.kind,
                report.blast_radius,
                report.direct_callers,
                report.transitive_callers,
                report.dependent_types,
                report.affected_tests,
                report.capabilities
            );
        }
        return;
    }

    if command == "ast" {
        let mut file_arg: Option<String> = None;
        let mut from_json_arg: Option<String> = None;
        let mut out_arg: Option<String> = None;
        let mut full_mode = false;
        let mut idx = 2;
        while idx < args.len() {
            match args[idx].as_str() {
                "--json" => {
                    idx += 1;
                }
                "--full" => {
                    full_mode = true;
                    idx += 1;
                }
                "--from-json" => {
                    idx += 1;
                    from_json_arg = args.get(idx).cloned();
                    idx += 1;
                }
                "--out" | "-o" => {
                    idx += 1;
                    out_arg = args.get(idx).cloned();
                    idx += 1;
                }
                other if !other.starts_with('-') && file_arg.is_none() => {
                    file_arg = Some(other.to_string());
                    idx += 1;
                }
                other => {
                    eprintln!("❌ Unknown option for 'ast': {}", other);
                    process::exit(1);
                }
            }
        }
        if let Some(json_path) = from_json_arg {
            let res = if json_path == "-" {
                use std::io::Read;
                let mut buf = String::new();
                if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
                    Err(format!("Failed to read stdin: {}", e))
                } else {
                    nokymac::mcp::reconstruct_source_from_ast_json(&buf)
                }
            } else {
                nokymac::mcp::reconstruct_source_from_ast_json_file(Path::new(&json_path))
            };
            match res {
                Ok(src) => {
                    if let Some(out_path) = out_arg {
                        if let Err(e) = std::fs::write(&out_path, &src) {
                            eprintln!("❌ Failed to write '{}': {}", out_path, e);
                            process::exit(1);
                        }
                    } else {
                        print!("{}", src);
                    }
                }
                Err(e) => {
                    eprintln!("❌ ast --from-json failed: {}", e);
                    process::exit(1);
                }
            }
            return;
        }
        let Some(f) = file_arg else {
            eprintln!(
                "Usage: nokymac ast [--json] [--full] <file.nk> | nokymac ast --from-json <ast.json> [--out <file.nk>]"
            );
            process::exit(1);
        };
        match nokymac::mcp::emit_canonical_ast_json_file_with_options(Path::new(&f), full_mode) {
            Ok(json) => println!("{}", json),
            Err(e) => {
                eprintln!("❌ ast failed: {}", e);
                process::exit(1);
            }
        }
        return;
    }

    if command == "verify" {
        let mut file_arg: Option<String> = None;
        let mut contract_baseline: Option<String> = None;
        let mut check_fmt = true;
        let mut json_out = false;
        let mut idx = 2;
        while idx < args.len() {
            match args[idx].as_str() {
                "--json" => {
                    json_out = true;
                    idx += 1;
                }
                "--no-fmt" => {
                    check_fmt = false;
                    idx += 1;
                }
                "--contract" if idx + 1 < args.len() => {
                    contract_baseline = Some(args[idx + 1].clone());
                    idx += 2;
                }
                other if !other.starts_with('-') && file_arg.is_none() => {
                    file_arg = Some(other.to_string());
                    idx += 1;
                }
                other => {
                    eprintln!("❌ Unknown option for 'verify': {}", other);
                    process::exit(1);
                }
            }
        }
        let Some(f) = file_arg else {
            eprintln!(
                "Usage: nokymac verify [--json] [--no-fmt] [--contract <baseline.json>] <file.nk>"
            );
            process::exit(1);
        };
        let report = nokymac::mcp::verify_file(
            Path::new(&f),
            contract_baseline.as_deref().map(Path::new),
            check_fmt,
        );
        if json_out {
            println!("{}", report.to_json());
        } else if report.ok {
            println!(
                "✅ Verified '{}': fmt={} check={} tests={}/{} contract={}",
                report.path,
                report.fmt_ok,
                report.check_ok,
                report.tests_passed,
                report.tests_passed + report.tests_failed,
                report.contract_ok
            );
        } else {
            eprintln!("❌ Verification failed for '{}':", report.path);
            for err in &report.errors {
                eprintln!("  - {}", err);
            }
        }
        if !report.ok {
            process::exit(1);
        }
        return;
    }

    if command == "patch" {
        let mut file_arg: Option<String> = None;
        let mut old_text: Option<String> = None;
        let mut new_text: Option<String> = None;
        let mut ops_file: Option<String> = None;
        let mut ops_inline: Option<String> = None;
        let mut start_line: Option<usize> = None;
        let mut end_line: Option<usize> = None;
        let mut allow_breaking = false;
        let mut rollback_on_error = true;
        let mut json_out = false;
        let mut idx = 2;
        while idx < args.len() {
            match args[idx].as_str() {
                "--ops" if idx + 1 < args.len() => {
                    ops_file = Some(args[idx + 1].clone());
                    idx += 2;
                }
                "--ops-json" if idx + 1 < args.len() => {
                    ops_inline = Some(args[idx + 1].clone());
                    idx += 2;
                }
                "--old" if idx + 1 < args.len() => {
                    old_text = Some(args[idx + 1].clone());
                    idx += 2;
                }
                "--new" | "--replacement" if idx + 1 < args.len() => {
                    new_text = Some(args[idx + 1].clone());
                    idx += 2;
                }
                "--start-line" if idx + 1 < args.len() => {
                    start_line = args[idx + 1].parse::<usize>().ok();
                    idx += 2;
                }
                "--end-line" if idx + 1 < args.len() => {
                    end_line = args[idx + 1].parse::<usize>().ok();
                    idx += 2;
                }
                "--allow-breaking" => {
                    allow_breaking = true;
                    idx += 1;
                }
                "--no-rollback" => {
                    rollback_on_error = false;
                    idx += 1;
                }
                "--json" => {
                    json_out = true;
                    idx += 1;
                }
                other if !other.starts_with('-') && file_arg.is_none() => {
                    file_arg = Some(other.to_string());
                    idx += 1;
                }
                other => {
                    eprintln!("❌ Unknown option for 'patch': {}", other);
                    process::exit(1);
                }
            }
        }
        if ops_file.is_some() || ops_inline.is_some() {
            let Some(f) = file_arg else {
                eprintln!(
                    "Usage: nokymac patch <file.nk> (--ops <ops.json> | --ops-json <json>) [--json]"
                );
                process::exit(1);
            };
            let raw_ops = if let Some(inline) = ops_inline {
                inline
            } else {
                let p = ops_file.unwrap();
                match std::fs::read_to_string(&p) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("❌ Could not read ops file '{}': {}", p, e);
                        process::exit(1);
                    }
                }
            };
            match nokymac::mcp::apply_structural_ops_file(Path::new(&f), &raw_ops) {
                Ok(report) => {
                    if json_out {
                        println!("{}", report.to_json());
                    } else if report.ok {
                        println!(
                            "✅ Applied {} structural AST op(s) to '{}' ({} -> {}).",
                            report.ops_applied, f, report.ast_hash_before, report.ast_hash_after
                        );
                    } else {
                        eprintln!(
                            "❌ Structural patch rolled back: {}",
                            report.error.as_deref().unwrap_or("unknown error")
                        );
                    }
                    if !report.ok {
                        process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("❌ Structural patch error: {}", e);
                    process::exit(1);
                }
            }
            return;
        }
        let (Some(f), Some(rep)) = (file_arg, new_text) else {
            eprintln!(
                "Usage: nokymac patch <file.nk> (--ops <ops.json> | --old <text> --new <text> | --start-line <n> --end-line <m> --new <text>) [--json]"
            );
            process::exit(1);
        };
        let spec = nokymac::mcp::AtomicEditSpec {
            old_text,
            new_text: rep,
            start_line,
            end_line,
            allow_breaking,
            rollback_on_error,
        };
        let report = nokymac::mcp::apply_atomic_edit(Path::new(&f), &spec);
        if json_out {
            println!("{}", report.to_json());
        } else if report.ok {
            println!("✅ {}", report.message);
        } else {
            eprintln!(
                "❌ Patch failed at '{}' (rolled_back={}): {}",
                report.phase, report.rolled_back, report.message
            );
        }
        if !report.ok {
            process::exit(1);
        }
        return;
    }

    if command == "perms" {
        let mut file_arg: Option<String> = None;
        let mut json_out = false;
        let mut baseline_path: Option<String> = None;
        let mut idx = 2;
        while idx < args.len() {
            match args[idx].as_str() {
                "--json" => {
                    json_out = true;
                    idx += 1;
                }
                "--fail-on-escalation" if idx + 1 < args.len() => {
                    baseline_path = Some(args[idx + 1].clone());
                    idx += 2;
                }
                other if !other.starts_with('-') && file_arg.is_none() => {
                    file_arg = Some(other.to_string());
                    idx += 1;
                }
                other => {
                    eprintln!("❌ Unknown option for 'perms': {}", other);
                    process::exit(1);
                }
            }
        }
        let Some(f) = file_arg else {
            eprintln!(
                "Usage: nokymac perms <file.nk> [--json] [--fail-on-escalation <baseline.json>]"
            );
            process::exit(1);
        };
        let (program, _src) = match loader::load_program_from_file(Path::new(&f)) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("❌ Failed to load '{}': {}", f, e.message);
                process::exit(1);
            }
        };
        let manifest = mcp::introspect::inspect_program(&f, &program);
        let mut effective_caps: std::collections::BTreeSet<String> =
            std::collections::BTreeSet::new();
        for c in manifest
            .capabilities_required
            .iter()
            .chain(manifest.capabilities_minted.iter())
        {
            effective_caps.insert(c.clone());
        }
        let effective_vec: Vec<String> = effective_caps.iter().cloned().collect();

        let summary = if effective_vec.is_empty() {
            "Pure computation (0 capabilities): no filesystem, no network, no environment, no clock/rand/stdio access.".to_string()
        } else {
            let fn_list: Vec<String> = manifest
                .functions
                .iter()
                .filter(|func| !func.capabilities.is_empty())
                .map(|func| format!("{} [{}]", func.name, func.capabilities.join(", ")))
                .collect();
            if fn_list.is_empty() {
                format!("Requires capabilities: {}.", effective_vec.join(", "))
            } else {
                format!(
                    "Requires capabilities: {}. Functions touching capabilities: {}.",
                    effective_vec.join(", "),
                    fn_list.join("; ")
                )
            }
        };

        let mut escalated: Vec<String> = Vec::new();
        if let Some(ref bpath) = baseline_path {
            let raw = match std::fs::read_to_string(bpath) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("❌ Could not read baseline '{}': {}", bpath, e);
                    process::exit(1);
                }
            };
            let parsed = match nokyma_json::parse_json_str(&raw) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("❌ Invalid JSON in baseline '{}': {}", bpath, e);
                    process::exit(1);
                }
            };
            let mut baseline_caps: std::collections::BTreeSet<String> =
                std::collections::BTreeSet::new();
            if let nokyma_json::JsonVal::Obj(map) = parsed {
                for key in [
                    "capabilities",
                    "capabilities_required",
                    "capabilities_minted",
                ] {
                    if let Some(nokyma_json::JsonVal::Arr(arr)) = map.get(key) {
                        for item in arr {
                            if let nokyma_json::JsonVal::Str(s) = item {
                                baseline_caps.insert(s.clone());
                            }
                        }
                    }
                }
            } else {
                eprintln!("❌ Baseline JSON '{}' must be an object.", bpath);
                process::exit(1);
            }
            for cap in &effective_vec {
                if !baseline_caps.contains(cap) {
                    escalated.push(cap.clone());
                }
            }
        }

        let ok = escalated.is_empty();
        if json_out {
            let caps_json: Vec<String> = effective_vec
                .iter()
                .map(|c| nokyma_json::escape_json_str(c))
                .collect();
            let req_json: Vec<String> = manifest
                .capabilities_required
                .iter()
                .map(|c| nokyma_json::escape_json_str(c))
                .collect();
            let mint_json: Vec<String> = manifest
                .capabilities_minted
                .iter()
                .map(|c| nokyma_json::escape_json_str(c))
                .collect();
            let esc_json: Vec<String> = escalated
                .iter()
                .map(|c| nokyma_json::escape_json_str(c))
                .collect();
            let fns_json: Vec<String> = manifest
                .functions
                .iter()
                .map(|func| {
                    let fc: Vec<String> = func
                        .capabilities
                        .iter()
                        .map(|c| nokyma_json::escape_json_str(c))
                        .collect();
                    format!(
                        "{{\"name\":{},\"capabilities\":[{}]}}",
                        nokyma_json::escape_json_str(&func.name),
                        fc.join(",")
                    )
                })
                .collect();
            println!(
                "{{\"ok\":{},\"file\":{},\"pure_computation\":{},\"capabilities\":[{}],\"capabilities_required\":[{}],\"capabilities_minted\":[{}],\"escalated\":[{}],\"summary\":{},\"functions\":[{}]}}",
                ok,
                nokyma_json::escape_json_str(&f),
                effective_vec.is_empty(),
                caps_json.join(","),
                req_json.join(","),
                mint_json.join(","),
                esc_json.join(","),
                nokyma_json::escape_json_str(&summary),
                fns_json.join(",")
            );
        } else {
            println!("Permissions for '{}': {}", f, summary);
            if !escalated.is_empty() {
                eprintln!(
                    "❌ Capability escalation detected vs baseline: [{}]",
                    escalated.join(", ")
                );
            }
        }
        if !ok {
            process::exit(1);
        }
        return;
    }

    if args.len() < 3 {
        print_usage();
        process::exit(1);
    }

    let mut json_mode = false;
    let mut with_docs = false;
    let mut fix_mode = false;
    let mut report = false;
    let mut atomic = false;
    let mut dry_run = false;
    let mut expected = None;
    let mut repro_dir: Option<String> = None;
    let mut repro_shareable: Option<String> = None;
    let mut target_backend: Option<nokymac::codegen::BackendTarget> = None;
    let mut inspect_index = false;
    let mut inspect_contracts = false;
    let mut inspect_symbol: Option<String> = None;
    let mut compact_mode = false;
    let mut compact_max_bytes: Option<usize> = None;
    let mut use_ir_vm = false;
    let mut sandbox_mode = false;
    let mut profile_mode = false;
    let mut emit_c_only = false;
    let mut emit_rust_only = false;
    let mut emit_wasm_only = false;
    let mut wasm_host_imports = false;
    let mut wasm_policy_path: Option<String> = None;
    let mut output_path: Option<String> = None;
    let mut limits = vm::VmLimits::default();
    let mut filename: Option<String> = None;
    let mut host_allow_fs: Option<String> = None;
    let mut host_allow_net: Option<Vec<String>> = None;
    let mut host_allow_env: Option<Vec<String>> = None;
    let mut host_allow_clock = false;
    let mut host_allow_rand = false;
    let mut host_allow_stdio = false;

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json_mode = true,
            "--with-docs" => with_docs = true,
            "--fix" => fix_mode = true,
            "--target-report" => {
                report = true;
                json_mode = true;
            }
            "--atomic" => atomic = true,
            "--dry-run" => dry_run = true,
            "--expect-sha256" => {
                i += 1;
                expected = Some(
                    args.get(i)
                        .unwrap_or_else(|| {
                            eprintln!("--expect-sha256 requires the source hash from --dry-run");
                            process::exit(1)
                        })
                        .as_str(),
                );
            }
            "--target" => {
                i += 1;
                let raw = args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--target' requires one of: vm, ir, aot, rust, wasm.");
                    process::exit(1);
                });
                if raw.eq_ignore_ascii_case("wasm") {
                    emit_wasm_only = true;
                    target_backend = Some(nokymac::codegen::BackendTarget::Wasm);
                } else {
                    target_backend = match nokymac::codegen::BackendTarget::parse(&raw) {
                        Some(t) => Some(t),
                        None => {
                            eprintln!(
                                "❌ Unknown backend target '{}'. Expected: vm, ir, aot, rust, wasm.",
                                raw
                            );
                            process::exit(1);
                        }
                    };
                }
            }
            "--repro-dir" => {
                i += 1;
                repro_dir = Some(args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--repro-dir' requires a directory path.");
                    process::exit(1);
                }));
            }
            "--repro-shareable" => {
                i += 1;
                repro_shareable = Some(args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--repro-shareable' requires an output file path.");
                    process::exit(1);
                }));
            }
            "--index" => inspect_index = true,
            "--contracts" => inspect_contracts = true,
            "--symbol" => {
                i += 1;
                let sym = args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--symbol' requires a symbol name.");
                    process::exit(1);
                });
                inspect_symbol = Some(sym);
            }
            "--compact" => compact_mode = true,
            "--max-bytes" => {
                i += 1;
                let val = args
                    .get(i)
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|&v| v >= nokymac::context::MIN_CONTEXT_MAX_BYTES)
                    .unwrap_or_else(|| {
                        eprintln!("❌ '--max-bytes' requires at least 256 bytes.");
                        process::exit(1);
                    });
                compact_max_bytes = Some(val);
            }
            "--ir" => use_ir_vm = true,
            "--sandbox" => sandbox_mode = true,
            "--allow-fs" => {
                i += 1;
                let root = args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--allow-fs' requires a root directory path.");
                    process::exit(1);
                });
                host_allow_fs = Some(root);
            }
            "--allow-net" => {
                i += 1;
                let csv = args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--allow-net' requires a comma-separated endpoint list.");
                    process::exit(1);
                });
                host_allow_net = Some(
                    csv.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                );
            }
            "--allow-env" => {
                i += 1;
                let csv = args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--allow-env' requires a comma-separated env key list.");
                    process::exit(1);
                });
                host_allow_env = Some(
                    csv.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                );
            }
            "--allow-clock" => host_allow_clock = true,
            "--allow-rand" => host_allow_rand = true,
            "--allow-stdio" => host_allow_stdio = true,
            "--profile" => profile_mode = true,
            "--native" => {}
            "--emit-c" => emit_c_only = true,
            "--emit-rust" => emit_rust_only = true,
            "--emit-wasm" => emit_wasm_only = true,
            "--wasm-host" => wasm_host_imports = true,
            "--wasm-policy" => {
                i += 1;
                let p = args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '--wasm-policy' requiere una ruta a policy.json.");
                    process::exit(1);
                });
                wasm_policy_path = Some(p);
                wasm_host_imports = true;
            }
            "-o" | "--out" => {
                i += 1;
                let out = args.get(i).cloned().unwrap_or_else(|| {
                    eprintln!("❌ '-o' requiere una ruta de salida.");
                    process::exit(1);
                });
                output_path = Some(out);
            }
            "--max-steps" => {
                i += 1;
                let val = args
                    .get(i)
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("❌ '--max-steps' requiere un entero positivo.");
                        process::exit(1);
                    });
                limits.max_steps = Some(val);
            }
            "--max-alloc" => {
                i += 1;
                let val = args
                    .get(i)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("❌ '--max-alloc' requiere un entero positivo.");
                        process::exit(1);
                    });
                limits.max_collection_items = Some(val);
            }
            "--max-memory" => {
                i += 1;
                let val = args
                    .get(i)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("❌ '--max-memory' requiere un entero positivo en bytes.");
                        process::exit(1);
                    });
                limits.max_memory_bytes = Some(val);
            }
            other if other.starts_with('-') => {
                eprintln!("❌ Opción desconocida: {}", other);
                print_usage();
                process::exit(1);
            }
            path => {
                if filename.is_none() {
                    filename = Some(path.to_string());
                } else {
                    eprintln!("❌ Argumento inesperado: {}", path);
                    print_usage();
                    process::exit(1);
                }
            }
        }
        i += 1;
    }

    let filename = match filename {
        Some(f) => f,
        None => {
            print_usage();
            process::exit(1);
        }
    };

    if !matches!(command, "check" | "inspect" | "run" | "build" | "disasm") {
        eprintln!(
            "❌ Comando desconocido: {}. Usa 'check', 'inspect', 'run', 'build', 'disasm', 'check-config', 'doc' o 'mcp'.",
            command
        );
        print_usage();
        process::exit(1);
    }

    if report && (command != "check" || target_backend.is_none() || fix_mode) {
        eprintln!("Use check --target <backend> --target-report without --fix");
        process::exit(1);
    }
    let mut origins = Vec::new();
    if atomic || dry_run || expected.is_some() {
        if command != "check" || !fix_mode || !(atomic || dry_run) {
            eprintln!("Use check --fix with --atomic or --dry-run");
            process::exit(1);
        }
        match nokymac::repair::file_plan(
            Path::new(&filename),
            expected,
            lang,
            target_backend,
            !dry_run,
        ) {
            Ok((plan, written)) => println!(
                "{}",
                if json_mode {
                    plan.json(written)
                } else {
                    plan.summary(written)
                }
            ),
            Err(diag) => {
                emit_diagnostic(&diag, json_mode);
                process::exit(1);
            }
        }
        return;
    }

    // 1. Frontend: Carga multi-archivo (import) + Lexer + Parser (con autofix iterativo en `check --fix`)
    let (ast, entry_source) = {
        let mut applied_lex_parse_fixes = 0usize;
        loop {
            let loaded = if report {
                loader::load_for_report(Path::new(&filename), &mut origins)
            } else {
                loader::load_program_from_file(Path::new(&filename))
            };
            match loaded {
                Ok(res) => {
                    if applied_lex_parse_fixes > 0 && !json_mode {
                        println!(
                            "✅ Applied {} syntax fix(es): {}",
                            applied_lex_parse_fixes, filename
                        );
                    }
                    break res;
                }
                Err(err) => {
                    let (code, cargs) = match i18n::classify_static_error(err.phase, &err.message) {
                        Some((c, a)) => (Some(c), a),
                        None => (None, vec![]),
                    };
                    let diag = Diagnostic::error_localized(
                        err.phase,
                        &err.file.display().to_string(),
                        code,
                        &cargs,
                        err.message,
                        None,
                        lang,
                        err.source.as_deref(),
                        err.span.as_ref(),
                    );
                    if command == "check"
                        && fix_mode
                        && applied_lex_parse_fixes < 16
                        && let Some(ref fix) = diag.suggested_fix
                        && fix.applicability == "machine_applicable"
                        && let Some(src) = err.source.as_deref()
                        && let Some(patched) = nokymac::diagnostics::apply_suggested_fix(src, fix)
                        && patched != src
                        && std::fs::write(&err.file, &patched).is_ok()
                    {
                        applied_lex_parse_fixes += 1;
                        continue;
                    }
                    if command == "check" && json_mode && compact_mode {
                        let max_b =
                            compact_max_bytes.unwrap_or(nokymac::context::DEFAULT_RETRY_MAX_BYTES);
                        let src = err.source.as_deref();
                        let edits = nokymac::repair::file_plan(
                            Path::new(&filename),
                            None,
                            lang,
                            target_backend,
                            false,
                        )
                        .ok()
                        .map(|(plan, _)| plan.edits().to_vec());
                        println!(
                            "{}",
                            nokymac::context::render_compact_retry_context(
                                &diag,
                                src,
                                edits.as_deref(),
                                lang,
                                max_b
                            )
                        );
                    } else {
                        emit_diagnostic(&diag, json_mode);
                    }
                    if (repro_dir.is_some() || repro_shareable.is_some())
                        && let Ok(entry) = std::fs::read_to_string(&filename)
                    {
                        // err.source belongs to the failing module, possibly an import.
                        let failure = nokymac::repro::CausalFailure {
                            phase: err.phase.to_string(),
                            code: diag.code.clone().unwrap_or_else(|| "NK0001".to_string()),
                            classification: nokymac::repro::classify_failure(
                                err.phase,
                                diag.code.as_deref().unwrap_or("NK0001"),
                                &diag.message,
                            ),
                            file: Some(err.file.to_string_lossy().into_owned()),
                            line: diag.line,
                            column: diag.column,
                            message: diag.message.clone(),
                            task_chain: vec![nokymac::repro::TaskTraceEvent {
                                task_id: "root".to_string(),
                                parent_task_id: None,
                                kind: "error".to_string(),
                                function: "load".to_string(),
                                file: Some(err.file.to_string_lossy().into_owned()),
                                line: diag.line,
                                detail: Some(diag.message.clone()),
                            }],
                        };
                        if let Some(ref rdir) = repro_dir {
                            let _ = nokymac::repro::write_multifile_repro_bundle(
                                Path::new(rdir),
                                "check",
                                "check",
                                Path::new(&filename),
                                &entry,
                                &diag.to_json(),
                                &failure,
                                None,
                            );
                        }
                        if let Some(ref spath) = repro_shareable {
                            let _ = nokymac::repro::write_shareable_report_file(
                                Path::new(spath),
                                "check",
                                "check",
                                Path::new(&filename),
                                &entry,
                                &failure,
                            );
                        }
                    }
                    process::exit(1);
                }
            }
        }
    };

    // 2. Type Checker, Interfaces, Linealidad y Share-Nothing Guard (con autofix iterativo en `check --fix`)
    let mut current_ast = ast;
    let mut current_source = entry_source;
    let mut applied_typecheck_fixes = 0usize;
    let mut last_applied_fix: Option<nokymac::diagnostics::SuggestedFix> = None;
    loop {
        let mut checker = typecheck::TypeChecker::new();
        match checker.check_program(&current_ast) {
            Ok(()) => {
                if command == "check" && fix_mode && applied_typecheck_fixes > 0 {
                    let ok_diag =
                        Diagnostic::ok_with_lang(&filename, i18n::check_ok_message(lang), lang);
                    if json_mode {
                        if let Some(ref fix) = last_applied_fix {
                            println!(
                                "{{\"ok\":true,\"fixed\":true,\"fixes_applied\":{},\"file\":{},\"fix\":{{\"span\":[{},{}],\"replacement\":{},\"title\":{},\"applicability\":{}}},\"check\":{}}}",
                                applied_typecheck_fixes,
                                nokyma_json::escape_json_str(&filename),
                                fix.span.start,
                                fix.span.end,
                                nokyma_json::escape_json_str(&fix.replacement),
                                nokyma_json::escape_json_str(&fix.title),
                                nokyma_json::escape_json_str(fix.applicability),
                                ok_diag.to_json()
                            );
                        } else {
                            println!("{}", ok_diag.to_json());
                        }
                    } else if let Some(ref fix) = last_applied_fix {
                        println!(
                            "✅ Applied {} fix(es) ({}): {}",
                            applied_typecheck_fixes, fix.title, filename
                        );
                    }
                    return;
                }
                break;
            }
            Err(e) => {
                let (code, cargs) = match i18n::classify_static_error("typecheck", &e.message) {
                    Some((c, a)) => (Some(c), a),
                    None => (None, vec![]),
                };
                let diag = Diagnostic::error_localized(
                    "typecheck",
                    &filename,
                    code,
                    &cargs,
                    e.message,
                    None,
                    lang,
                    Some(&current_source),
                    Some(&e.span),
                );
                if command == "check"
                    && fix_mode
                    && applied_typecheck_fixes < 16
                    && let Some(ref fix) = diag.suggested_fix
                    && fix.applicability == "machine_applicable"
                    && let Some(patched) =
                        nokymac::diagnostics::apply_suggested_fix(&current_source, fix)
                    && patched != current_source
                    && std::fs::write(&filename, &patched).is_ok()
                    && let Ok((patched_ast, patched_src)) =
                        loader::load_program_from_file(Path::new(&filename))
                {
                    applied_typecheck_fixes += 1;
                    last_applied_fix = Some(fix.clone());
                    current_ast = patched_ast;
                    current_source = patched_src;
                    continue;
                }
                if command == "check" && json_mode && compact_mode {
                    let max_b =
                        compact_max_bytes.unwrap_or(nokymac::context::DEFAULT_RETRY_MAX_BYTES);
                    let edits = nokymac::repair::file_plan(
                        Path::new(&filename),
                        None,
                        lang,
                        target_backend,
                        false,
                    )
                    .ok()
                    .map(|(plan, _)| plan.edits().to_vec());
                    println!(
                        "{}",
                        nokymac::context::render_compact_retry_context(
                            &diag,
                            Some(&current_source),
                            edits.as_deref(),
                            lang,
                            max_b
                        )
                    );
                } else {
                    emit_diagnostic(&diag, json_mode);
                }
                if let Some(ref rdir) = repro_dir {
                    let _ = nokymac::repro::write_repro_bundle(
                        Path::new(rdir),
                        "check",
                        &filename,
                        &current_source,
                        &diag.to_json(),
                        None,
                    );
                }
                if let Some(ref spath) = repro_shareable {
                    let code_str = diag.code.clone().unwrap_or_else(|| "NK1000".to_string());
                    let failure = nokymac::repro::CausalFailure {
                        phase: "typecheck".to_string(),
                        code: code_str.clone(),
                        classification: nokymac::repro::classify_failure(
                            "typecheck",
                            &code_str,
                            &diag.message,
                        ),
                        file: Some(filename.clone()),
                        line: diag.line,
                        column: diag.column,
                        message: diag.message.clone(),
                        task_chain: vec![nokymac::repro::TaskTraceEvent {
                            task_id: "root".to_string(),
                            parent_task_id: None,
                            kind: "error".to_string(),
                            function: "typecheck".to_string(),
                            file: Some(filename.clone()),
                            line: diag.line,
                            detail: Some(diag.message.clone()),
                        }],
                    };
                    let _ = nokymac::repro::write_shareable_report_file(
                        Path::new(spath),
                        "check",
                        "check",
                        Path::new(&filename),
                        &current_source,
                        &failure,
                    );
                }
                process::exit(1);
            }
        }
    }
    let ast = current_ast;
    let entry_source = current_source;
    let _ = &entry_source;

    if command == "check" {
        if let Some(target) = target_backend {
            let mut lowerer = lower::LoweringContext::new();
            let mut indices = std::collections::HashMap::new();
            let mut ir_module = lowerer.lower_with_origins(&ast, report.then_some(&mut indices));
            perceus::PerceusPass::transform_module(&mut ir_module);
            if report {
                let (json, ok) = nokymac::codegen::compat::target_report(
                    target, &ir_module, &ast, &origins, &indices,
                );
                println!("{json}");
                if !ok {
                    process::exit(1);
                }
                return;
            }
            if let Err(err) = nokymac::codegen::check_backend_compatibility(target, &ir_module) {
                let diag = Diagnostic::error_localized(
                    "backend",
                    &filename,
                    Some(err.code),
                    &[err.backend.to_string(), err.item],
                    err.message,
                    None,
                    lang,
                    None,
                    None,
                );
                emit_diagnostic(&diag, json_mode);
                process::exit(1);
            }
        }
        let diag = Diagnostic::ok_with_lang(&filename, i18n::check_ok_message(lang), lang);
        if json_mode && compact_mode {
            let max_b = compact_max_bytes.unwrap_or(nokymac::context::DEFAULT_RETRY_MAX_BYTES);
            println!(
                "{}",
                nokymac::context::render_compact_retry_context(
                    &diag,
                    Some(&entry_source),
                    None,
                    lang,
                    max_b
                )
            );
        } else {
            emit_diagnostic(&diag, json_mode);
        }
        return;
    }

    if command == "inspect" {
        let manifest = mcp::inspect_program(&filename, &ast);
        if let Some(ref sym) = inspect_symbol {
            if compact_mode {
                let max_b = compact_max_bytes.unwrap_or(nokymac::context::DEFAULT_SYMBOL_MAX_BYTES);
                println!(
                    "{}",
                    nokymac::context::render_compact_symbol_context(
                        &manifest,
                        &ast,
                        Some(&entry_source),
                        sym,
                        lang,
                        max_b
                    )
                );
            } else {
                println!("{}", manifest.query_symbol_json(sym, with_docs));
            }
        } else if inspect_index {
            if json_mode {
                println!("{}", manifest.to_index_json());
            } else {
                print!("{}", manifest.to_index_text());
            }
        } else if inspect_contracts {
            println!("{}", manifest.to_contracts_json());
        } else {
            match (json_mode, with_docs) {
                (true, false) => println!("{}", manifest.to_json()),
                (true, true) => println!("{}", manifest.to_json_with_docs()),
                (false, false) => print!("{}", manifest.to_compact_text()),
                (false, true) => print!("{}", manifest.to_compact_text_with_docs()),
            }
        }
        return;
    }

    // 3. Lowering & Perceus Optimizer
    let mut lowerer = lower::LoweringContext::new();
    let mut ir_module = lowerer.lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir_module);

    if command == "build" {
        let fail_build = |backend_label: &str, err: String| -> ! {
            let code_opt = if err.starts_with("NK2601:") {
                Some("NK2601")
            } else if err.starts_with("NK2602:") {
                Some("NK2602")
            } else {
                None
            };
            let quoted_item = err.split('\'').nth(3).unwrap_or(backend_label).to_string();
            let diag = Diagnostic::error_localized(
                "backend",
                &filename,
                code_opt,
                &[backend_label.to_string(), quoted_item],
                err,
                None,
                lang,
                None,
                None,
            );
            emit_diagnostic(&diag, json_mode);
            process::exit(1);
        };
        if emit_rust_only {
            let pkg_name = Path::new(&filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("nokyma_app");
            if let Some(out_dir) = &output_path {
                match nokymac::codegen::emit_rust_cargo_project_with_ir(
                    &ast,
                    &ir_module,
                    pkg_name,
                    Path::new(out_dir),
                ) {
                    Ok(rep) => {
                        println!(
                            "✅ Proyecto Cargo Rust legible emitido en '{}' ({} bytes en src/main.rs).",
                            rep.project_dir.display(),
                            rep.rust_bytes
                        );
                        return;
                    }
                    Err(e) => fail_build("rust_emit", e),
                }
            } else {
                match nokymac::codegen::emit_rust_source_with_ir(&ast, &ir_module) {
                    Ok(rs_src) => {
                        print!("{}", rs_src);
                        return;
                    }
                    Err(e) => fail_build("rust_emit", e),
                }
            }
        }
        if emit_wasm_only {
            let wasm_opts = if let Some(ref pol_path) = wasm_policy_path {
                match nokymac::wasm_policy::WasmHostPolicy::from_file(Path::new(pol_path)) {
                    Ok(pol) => {
                        let mut opts = pol.to_wasm_emit_options(wasm_host_imports);
                        if let Some(ms) = limits.max_steps {
                            opts.max_steps = ms;
                        }
                        if let Some(mm) = limits.max_memory_bytes {
                            opts.max_memory_bytes = mm;
                        }
                        opts
                    }
                    Err(e) => {
                        eprintln!("❌ Política WASM inválida '{}': {}", pol_path, e);
                        process::exit(1);
                    }
                }
            } else {
                nokymac::codegen::WasmEmitOptions::from_vm_limits(&limits, wasm_host_imports)
            };
            match nokymac::codegen::emit_wasm_binary(&ir_module, &wasm_opts) {
                Ok(wasm_bytes) => {
                    let default_wasm = format!(
                        "{}.wasm",
                        Path::new(&filename)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("module")
                    );
                    let target_wasm = output_path.unwrap_or(default_wasm);
                    if let Err(e) = std::fs::write(&target_wasm, &wasm_bytes) {
                        eprintln!("❌ Error escribiendo '{}': {}", target_wasm, e);
                        process::exit(1);
                    }
                    println!(
                        "✅ Módulo WASM determinista emitido en '{}' ({} bytes, max_steps={}, max_memory_bytes={}, host_imports={}).",
                        target_wasm,
                        wasm_bytes.len(),
                        wasm_opts.max_steps,
                        wasm_opts.effective_max_memory_bytes(),
                        wasm_opts.enable_host_imports
                    );
                    return;
                }
                Err(e) => {
                    eprintln!("❌ Error emitiendo WASM: {}", e);
                    process::exit(1);
                }
            }
        }
        if emit_c_only {
            match nokymac::codegen::emit_c11_program(&ir_module) {
                Ok(c_src) => {
                    if let Some(out_file) = output_path {
                        if let Err(e) = std::fs::write(&out_file, c_src) {
                            eprintln!("❌ Error escribiendo '{}': {}", out_file, e);
                            process::exit(1);
                        }
                        println!("✅ Código C11 AOT emitido en '{}'.", out_file);
                    } else {
                        print!("{}", c_src);
                    }
                    return;
                }
                Err(e) => fail_build("c_aot", e),
            }
        }

        let default_bin = Path::new(&filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("a.out")
            .to_string();
        let target_bin = output_path.unwrap_or(default_bin);
        match nokymac::codegen::compile_native_binary(&ir_module, Path::new(&target_bin), None) {
            Ok(rep) => {
                println!(
                    "✅ Binario nativo AOT compilado en '{}' ({}, {} bytes C11 + Perceus + SIMD).",
                    rep.output_path.display(),
                    rep.compiler_used,
                    rep.c_bytes
                );
                return;
            }
            Err(e) => fail_build("c_aot", e),
        }
    }

    if command == "disasm" {
        match bytecode::BytecodeCompiler::compile_module(&ir_module) {
            Ok(compiled) => {
                print!("{}", bytecode::disassemble(&compiled));
                return;
            }
            Err(e) => {
                eprintln!("❌ Error compilando a bytecode: {}", e);
                process::exit(1);
            }
        }
    }

    // 4. Ejecución (Bytecode VM por defecto, o VM IR de referencia con --ir)
    let main_func = match ir_module.functions.iter().find(|f| f.name == "main") {
        Some(f) => f,
        None => {
            if json_mode {
                let diag = Diagnostic::error_localized(
                    "link",
                    &filename,
                    Some("NK2403"),
                    &[],
                    "Link error: function 'main' was not found".into(),
                    None,
                    lang,
                    None,
                    None,
                );
                println!("{}", diag.to_json());
            } else {
                eprintln!("❌ {}", i18n::render("NK2403", &[], lang));
            }
            process::exit(1);
        }
    };

    if sandbox_mode
        && (host_allow_fs.is_some()
            || host_allow_net.is_some()
            || host_allow_env.is_some()
            || host_allow_clock
            || host_allow_rand
            || host_allow_stdio)
    {
        eprintln!(
            "❌ OS Sandbox (--sandbox) fail-closed: host capability flags (--allow-*) are not permitted in sandbox mode."
        );
        process::exit(1);
    }

    let ast_main = ast.declarations.iter().find_map(|d| match &d.node {
        nokymac::frontend::ast::TopLevelDecl::Fn(f) if f.name == "main" => Some(f),
        _ => None,
    });

    let input_args = if main_func.params.is_empty() {
        vec![]
    } else if let Some(main_decl) = ast_main {
        let mut built = Vec::with_capacity(main_decl.params.len());
        for p in &main_decl.params {
            let ty_name = match &p.type_expr {
                nokymac::frontend::ast::TypeExpr::Simple { name, .. } => name.as_str(),
                _ => "",
            };
            match ty_name {
                "FsCap" => {
                    let Some(ref root) = host_allow_fs else {
                        eprintln!(
                            "❌ Host policy denied 'FsCap' requested by 'main' (parameter '{}'). Pass --allow-fs <root> to grant.",
                            p.name
                        );
                        process::exit(1);
                    };
                    match nokymac::stdlib::caps::FsCapData::new_sandbox(root) {
                        Ok(cap) => built.push(vm::Value::handle(
                            nokymac::stdlib::caps::NativeHandle::FsCap(std::sync::Arc::new(cap)),
                        )),
                        Err(e) => {
                            eprintln!("❌ Invalid --allow-fs '{}': {}", root, e);
                            process::exit(1);
                        }
                    }
                }
                "NetCap" => {
                    let Some(ref eps) = host_allow_net else {
                        eprintln!(
                            "❌ Host policy denied 'NetCap' requested by 'main' (parameter '{}'). Pass --allow-net <ep1,ep2> to grant.",
                            p.name
                        );
                        process::exit(1);
                    };
                    let set: std::collections::HashSet<String> = eps.iter().cloned().collect();
                    built.push(vm::Value::handle(
                        nokymac::stdlib::caps::NativeHandle::NetCap(std::sync::Arc::new(
                            nokymac::stdlib::caps::NetCapData {
                                allowed_endpoints: set,
                            },
                        )),
                    ));
                }
                "EnvCap" => {
                    let Some(ref keys) = host_allow_env else {
                        eprintln!(
                            "❌ Host policy denied 'EnvCap' requested by 'main' (parameter '{}'). Pass --allow-env <KEY1,KEY2> to grant.",
                            p.name
                        );
                        process::exit(1);
                    };
                    let set: std::collections::HashSet<String> = keys.iter().cloned().collect();
                    built.push(vm::Value::handle(
                        nokymac::stdlib::caps::NativeHandle::EnvCap(std::sync::Arc::new(
                            nokymac::stdlib::caps::EnvCapData { allowed_keys: set },
                        )),
                    ));
                }
                "ClockCap" => {
                    if !host_allow_clock {
                        eprintln!(
                            "❌ Host policy denied 'ClockCap' requested by 'main' (parameter '{}'). Pass --allow-clock to grant.",
                            p.name
                        );
                        process::exit(1);
                    }
                    built.push(vm::Value::handle(
                        nokymac::stdlib::caps::NativeHandle::ClockCap(None),
                    ));
                }
                "RandCap" => {
                    if !host_allow_rand {
                        eprintln!(
                            "❌ Host policy denied 'RandCap' requested by 'main' (parameter '{}'). Pass --allow-rand to grant.",
                            p.name
                        );
                        process::exit(1);
                    }
                    built.push(vm::Value::handle(
                        nokymac::stdlib::caps::NativeHandle::RandCap(std::sync::Arc::new(
                            std::sync::Mutex::new(nokymac::stdlib::caps::RandCapSource::System),
                        )),
                    ));
                }
                "StdioCap" => {
                    if !host_allow_stdio {
                        eprintln!(
                            "❌ Host policy denied 'StdioCap' requested by 'main' (parameter '{}'). Pass --allow-stdio to grant.",
                            p.name
                        );
                        process::exit(1);
                    }
                    built.push(vm::Value::handle(
                        nokymac::stdlib::caps::NativeHandle::StdioCap,
                    ));
                }
                "Tensor" => {
                    built.push(vm::Value::Tensor(100));
                }
                other => {
                    eprintln!(
                        "❌ Unsupported 'main' parameter '{}' of type '{}'. Only capability parameters (FsCap, NetCap, EnvCap, ClockCap, RandCap, StdioCap) are injected by the host.",
                        p.name, other
                    );
                    process::exit(1);
                }
            }
        }
        built
    } else {
        vec![vm::Value::Tensor(100)]
    };

    if sandbox_mode {
        // P0-1 defense-in-depth: clear ALL host environment variables before sandboxed execution
        // so secrets (e.g. AWS_SECRET_ACCESS_KEY) cannot be read from process memory.
        let env_keys: Vec<std::ffi::OsString> = std::env::vars_os().map(|(k, _)| k).collect();
        for key in env_keys {
            // SAFETY: single-threaded CLI entry point prior to spawning VM worker threads.
            unsafe {
                std::env::remove_var(key);
            }
        }
        if limits.max_steps.is_none() {
            limits.max_steps = Some(1_000_000);
        }
        if limits.max_collection_items.is_none() {
            limits.max_collection_items = Some(100_000);
        }
        let policy = nokymac::sandbox::SandboxPolicy::default();
        if let Err(e) = nokymac::sandbox::apply_os_sandbox(&policy) {
            eprintln!("❌ OS Sandbox (--sandbox) fail-closed: {}", e);
            process::exit(1);
        }
    }

    if json_mode {
        begin_stdout_capture();
        let vm_name = "bytecode";
        let started = Instant::now();
        let mut captured_stack: Vec<String> = Vec::new();
        let mut captured_profile: Vec<(String, u64, u128)> = Vec::new();
        let mut captured_stats = vm::MemoryStats::default();
        let exec_res = match bytecode::BytecodeCompiler::compile_module(&ir_module) {
            Ok(compiled) => {
                let mut runtime = bytecode::BytecodeVm::new(compiled)
                    .with_limits(limits)
                    .with_profiling(profile_mode);
                let res = runtime.execute_function("main", input_args);
                captured_stack = runtime.stack_trace().to_vec();
                if profile_mode {
                    captured_profile = runtime.profile_report();
                    captured_stats = runtime.memory_stats().clone();
                }
                res
            }
            Err(e) => Err(e),
        };
        let elapsed_us = started.elapsed().as_micros();
        let stdout_lines = finish_stdout_capture();
        let stdout_json = format_stdout_json(&stdout_lines);
        match exec_res {
            Ok(result) => {
                let formatted = format_value(&result);
                if profile_mode {
                    let fns_json: Vec<String> = captured_profile
                        .iter()
                        .map(|(n, c, ns)| {
                            format!(
                                "{{\"name\":{},\"calls\":{},\"elapsed_us\":{}}}",
                                nokyma_json::escape_json_str(n),
                                c,
                                ns / 1000
                            )
                        })
                        .collect();
                    println!(
                        "{{\"ok\":true,\"vm\":\"{}\",\"result\":{},\"stdout\":{},\"elapsed_us\":{},\"profile\":{{\"functions\":[{}],\"perceus\":{{\"steps\":{},\"dups\":{},\"drops\":{},\"moves\":{},\"in_place_reuses\":{}}}}}}}",
                        vm_name,
                        nokyma_json::escape_json_str(&formatted),
                        stdout_json,
                        elapsed_us,
                        fns_json.join(","),
                        captured_stats.steps,
                        captured_stats.dups,
                        captured_stats.drops,
                        captured_stats.moves,
                        captured_stats.in_place_reuses
                    );
                } else {
                    println!(
                        "{{\"ok\":true,\"vm\":\"{}\",\"result\":{},\"stdout\":{},\"elapsed_us\":{}}}",
                        vm_name,
                        nokyma_json::escape_json_str(&formatted),
                        stdout_json,
                        elapsed_us
                    );
                }
            }
            Err(e) => {
                let loc = i18n::localize_runtime_error(&e, lang);
                let help_json = match &loc.help {
                    Some(h) => nokyma_json::escape_json_str(h),
                    None => "null".into(),
                };
                let trace_items: Vec<String> = captured_stack
                    .iter()
                    .rev()
                    .map(|f| nokyma_json::escape_json_str(f))
                    .collect();
                let diag_json = format!(
                    "{{\"ok\":false,\"phase\":\"runtime\",\"vm\":\"{}\",\"code\":{},\"category\":{},\"lang\":\"{}\",\"message\":{},\"message_en\":{},\"help\":{},\"stack_trace\":[{}],\"stdout\":{},\"elapsed_us\":{}}}",
                    vm_name,
                    nokyma_json::escape_json_str(&loc.code),
                    nokyma_json::escape_json_str(loc.category),
                    lang.tag(),
                    nokyma_json::escape_json_str(&loc.message),
                    nokyma_json::escape_json_str(&loc.message_en),
                    help_json,
                    trace_items.join(","),
                    stdout_json,
                    elapsed_us
                );
                if repro_dir.is_some() || repro_shareable.is_some() {
                    let task_chain: Vec<nokymac::repro::TaskTraceEvent> = captured_stack
                        .iter()
                        .enumerate()
                        .map(|(idx, frame)| nokymac::repro::TaskTraceEvent {
                            task_id: "root".to_string(),
                            parent_task_id: None,
                            kind: if idx + 1 == captured_stack.len() {
                                "error".to_string()
                            } else {
                                "call".to_string()
                            },
                            function: frame.clone(),
                            file: Some(filename.clone()),
                            line: None,
                            detail: if idx + 1 == captured_stack.len() {
                                Some(e.clone())
                            } else {
                                None
                            },
                        })
                        .collect();
                    let top_fn = captured_stack
                        .last()
                        .cloned()
                        .unwrap_or_else(|| "main".to_string());
                    let failure = nokymac::repro::CausalFailure {
                        phase: "runtime".to_string(),
                        code: loc.code.to_string(),
                        classification: nokymac::repro::classify_failure("runtime", &loc.code, &e),
                        file: Some(format!("{}::{}", filename, top_fn)),
                        line: None,
                        column: None,
                        message: e.clone(),
                        task_chain,
                    };
                    if let Some(ref rdir) = repro_dir {
                        let _ = nokymac::repro::write_multifile_repro_bundle(
                            Path::new(rdir),
                            "run",
                            "bytecode_vm",
                            Path::new(&filename),
                            &entry_source,
                            &diag_json,
                            &failure,
                            None,
                        );
                    }
                    if let Some(ref spath) = repro_shareable {
                        let _ = nokymac::repro::write_shareable_report_file(
                            Path::new(spath),
                            "run",
                            "bytecode_vm",
                            Path::new(&filename),
                            &entry_source,
                            &failure,
                        );
                    }
                }
                println!("{}", diag_json);
                process::exit(1);
            }
        }
        return;
    }

    let is_es = matches!(lang, i18n::Lang::Es);
    if use_ir_vm {
        if is_es {
            eprintln!("ℹ️  Nota: '--ir' está deprecado y unificado en la Bytecode VM rápida.");
        } else {
            eprintln!("ℹ️  Note: '--ir' is deprecated and unified into the fast Bytecode VM.");
        }
    }
    let compiled = bytecode::BytecodeCompiler::compile_module(&ir_module).unwrap_or_else(|e| {
        if is_es {
            eprintln!("❌ Error compilando a bytecode: {}", e);
        } else {
            eprintln!("❌ Error compiling to bytecode: {}", e);
        }
        process::exit(1);
    });
    if is_es {
        println!(
            "⚡ Nokyma Bytecode VM v{}: Ejecutando '{}'...\n",
            env!("CARGO_PKG_VERSION"),
            filename
        );
    } else {
        println!(
            "⚡ Nokyma Bytecode VM v{}: Running '{}'...\n",
            env!("CARGO_PKG_VERSION"),
            filename
        );
    }
    let mut runtime = bytecode::BytecodeVm::new(compiled)
        .with_limits(limits)
        .with_profiling(profile_mode);
    match runtime.execute_function("main", input_args) {
        Ok(result) => {
            if is_es {
                println!("\n✅ Proceso completado.");
                println!(">> RESULTADO FINAL: {:?}", result);
            } else {
                println!("\n✅ Process completed.");
                println!(">> FINAL RESULT: {:?}", result);
            }
            if profile_mode {
                let st = runtime.memory_stats();
                println!("\n📊 Profile Report:");
                for (name, calls, ns) in runtime.profile_report() {
                    println!("  - {:<24} calls={:<6} time={} µs", name, calls, ns / 1000);
                }
                println!(
                    "  Perceus: steps={} dups={} drops={} moves={} in_place_reuses={}",
                    st.steps, st.dups, st.drops, st.moves, st.in_place_reuses
                );
            }
        }
        Err(e) => {
            let loc = i18n::localize_runtime_error(&e, lang);
            eprintln!("\n🚨 [{}] ({}) {}", loc.code, loc.category, loc.message);
            if let Some(h) = loc.help {
                eprintln!("  help: {}", h);
            }
            let trace = runtime.stack_trace();
            if !trace.is_empty() {
                eprintln!("Stack trace:");
                for frame in trace.iter().rev() {
                    eprintln!("  at {}()", frame);
                }
            }
            if repro_dir.is_some() || repro_shareable.is_some() {
                let task_chain: Vec<nokymac::repro::TaskTraceEvent> = trace
                    .iter()
                    .enumerate()
                    .map(|(idx, frame)| nokymac::repro::TaskTraceEvent {
                        task_id: "root".to_string(),
                        parent_task_id: None,
                        kind: if idx + 1 == trace.len() {
                            "error".to_string()
                        } else {
                            "call".to_string()
                        },
                        function: frame.clone(),
                        file: Some(filename.clone()),
                        line: None,
                        detail: if idx + 1 == trace.len() {
                            Some(e.clone())
                        } else {
                            None
                        },
                    })
                    .collect();
                let top_fn = trace.last().cloned().unwrap_or_else(|| "main".to_string());
                let failure = nokymac::repro::CausalFailure {
                    phase: "runtime".to_string(),
                    code: loc.code.to_string(),
                    classification: nokymac::repro::classify_failure("runtime", &loc.code, &e),
                    file: Some(format!("{}::{}", filename, top_fn)),
                    line: None,
                    column: None,
                    message: e.clone(),
                    task_chain,
                };
                let diag_json = format!(
                    "{{\"ok\":false,\"phase\":\"runtime\",\"code\":{},\"message\":{}}}",
                    nokyma_json::escape_json_str(&loc.code),
                    nokyma_json::escape_json_str(&loc.message)
                );
                if let Some(ref rdir) = repro_dir {
                    let _ = nokymac::repro::write_multifile_repro_bundle(
                        Path::new(rdir),
                        "run",
                        "bytecode_vm",
                        Path::new(&filename),
                        &entry_source,
                        &diag_json,
                        &failure,
                        None,
                    );
                }
                if let Some(ref spath) = repro_shareable {
                    let _ = nokymac::repro::write_shareable_report_file(
                        Path::new(spath),
                        "run",
                        "bytecode_vm",
                        Path::new(&filename),
                        &entry_source,
                        &failure,
                    );
                }
            }
            process::exit(1);
        }
    }
}

fn handle_contract_subcommand(args: &[String]) {
    if args.is_empty() {
        eprintln!(
            "Uso: nokymac contract <emit|verify|diff> [opciones]\n  emit <f.nk> [--out nokyma.contract.json] [--sign-key <hex_or_file>]\n  verify <contract.json> [--pubkey <hex>]\n  diff <old.contract.json> <new.contract.json> [--json]"
        );
        process::exit(1);
    }
    match args[0].as_str() {
        "emit" => {
            let mut file: Option<String> = None;
            let mut out_path: Option<String> = None;
            let mut sign_key: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" | "-o" if i + 1 < args.len() => {
                        out_path = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--sign-key" if i + 1 < args.len() => {
                        let raw = &args[i + 1];
                        let key_str = if Path::new(raw).exists() {
                            std::fs::read_to_string(raw)
                                .unwrap_or_else(|e| {
                                    eprintln!("Error leyendo clave '{}': {}", raw, e);
                                    process::exit(1);
                                })
                                .trim()
                                .to_string()
                        } else {
                            raw.clone()
                        };
                        sign_key = Some(key_str);
                        i += 2;
                    }
                    "--json" => i += 1,
                    other if !other.starts_with('-') => {
                        file = Some(other.to_string());
                        i += 1;
                    }
                    other => {
                        eprintln!("Opción desconocida para contract emit: {}", other);
                        process::exit(1);
                    }
                }
            }
            let Some(f) = file else {
                eprintln!(
                    "Uso: nokymac contract emit <f.nk> [--out nokyma.contract.json] [--sign-key <hex>]"
                );
                process::exit(1);
            };
            match nokymac::pkg::emit_contract_from_file(Path::new(&f), sign_key.as_deref()) {
                Ok(doc) => {
                    let json = doc.to_json_string();
                    if let Some(out) = out_path {
                        if let Err(e) = std::fs::write(&out, &json) {
                            eprintln!("Error escribiendo '{}': {}", out, e);
                            process::exit(1);
                        }
                    } else {
                        println!("{}", json);
                    }
                }
                Err(e) => {
                    eprintln!("❌ {}", e);
                    process::exit(1);
                }
            }
        }
        "verify" => {
            let mut file: Option<String> = None;
            let mut pubkey: Option<String> = None;
            let mut json_mode = false;
            let mut allow_self_signed = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--pubkey" if i + 1 < args.len() => {
                        pubkey = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--allow-self-signed" => {
                        allow_self_signed = true;
                        i += 1;
                    }
                    "--json" => {
                        json_mode = true;
                        i += 1;
                    }
                    other if !other.starts_with('-') => {
                        file = Some(other.to_string());
                        i += 1;
                    }
                    other => {
                        eprintln!("Opción desconocida para contract verify: {}", other);
                        process::exit(1);
                    }
                }
            }
            let Some(f) = file else {
                eprintln!(
                    "Uso: nokymac contract verify <contract.json> --pubkey <hex> [--json] (o --allow-self-signed solo para integridad)"
                );
                process::exit(1);
            };
            if pubkey.is_none() && !allow_self_signed {
                let err = "Authenticity check requires --pubkey <hex> (verifying without --pubkey only checks self-signed integrity; pass --allow-self-signed to opt in)";
                if json_mode {
                    println!(r#"{{"ok":false,"error":"{}"}}"#, err);
                } else {
                    eprintln!("❌ Verificación rechazada (fail-closed): {}", err);
                }
                process::exit(1);
            }
            let raw = std::fs::read_to_string(&f).unwrap_or_else(|e| {
                eprintln!("Error leyendo '{}': {}", f, e);
                process::exit(1);
            });
            let doc = nokymac::pkg::ContractDocument::from_json_str(&raw).unwrap_or_else(|e| {
                eprintln!("❌ Contrato inválido: {}", e);
                process::exit(1);
            });
            match nokymac::pkg::verify_contract_signature(&doc, pubkey.as_deref()) {
                Ok(()) => {
                    let trust_mode = if pubkey.is_some() {
                        "verified-pubkey"
                    } else {
                        "self-signed-integrity-only"
                    };
                    if json_mode {
                        println!(
                            r#"{{"ok":true,"trust":"{}","module":"{}","ast_sha256":"{}"}}"#,
                            trust_mode, doc.module, doc.ast_sha256
                        );
                    } else {
                        println!(
                            "✅ Contrato '{}' verificado (trust={}, Ed25519 + SHA-256 ok, ast_sha256={})",
                            doc.module, trust_mode, doc.ast_sha256
                        );
                    }
                }
                Err(e) => {
                    if json_mode {
                        println!(r#"{{"ok":false,"error":"{}"}}"#, e.replace('"', "\\\""));
                    } else {
                        eprintln!("❌ Verificación fallida: {}", e);
                    }
                    process::exit(1);
                }
            }
        }
        "diff" => {
            let mut files: Vec<String> = Vec::new();
            let mut json_mode = false;
            for arg in &args[1..] {
                if arg == "--json" {
                    json_mode = true;
                } else if !arg.starts_with('-') {
                    files.push(arg.clone());
                }
            }
            if files.len() != 2 {
                eprintln!(
                    "Uso: nokymac contract diff <old.contract.json> <new.contract.json> [--json]"
                );
                process::exit(1);
            }
            let old_raw = std::fs::read_to_string(&files[0]).unwrap_or_else(|e| {
                eprintln!("Error leyendo '{}': {}", files[0], e);
                process::exit(1);
            });
            let new_raw = std::fs::read_to_string(&files[1]).unwrap_or_else(|e| {
                eprintln!("Error leyendo '{}': {}", files[1], e);
                process::exit(1);
            });
            let old_doc =
                nokymac::pkg::ContractDocument::from_json_str(&old_raw).unwrap_or_else(|e| {
                    eprintln!("❌ Contrato base inválido: {}", e);
                    process::exit(1);
                });
            let new_doc =
                nokymac::pkg::ContractDocument::from_json_str(&new_raw).unwrap_or_else(|e| {
                    eprintln!("❌ Contrato nuevo inválido: {}", e);
                    process::exit(1);
                });
            let report = nokymac::pkg::diff_contracts(&old_doc, &new_doc);
            if json_mode {
                println!("{}", report.to_json_string());
            } else if report.is_compatible() {
                println!(
                    "✅ Contrato compatible ({} cambios no rupturistas, ast_changed={})",
                    report.non_breaking.len(),
                    report.ast_changed
                );
            } else {
                eprintln!(
                    "❌ Se detectaron {} cambios BREAKING:",
                    report.breaking.len()
                );
                for b in &report.breaking {
                    eprintln!("  - [{}] {}: {}", b.kind, b.symbol, b.detail);
                }
            }
            if !report.is_compatible() {
                process::exit(1);
            }
        }
        other => {
            eprintln!("Acción desconocida '{}'. Usa emit, verify o diff.", other);
            process::exit(1);
        }
    }
}

fn handle_agent_card_subcommand(args: &[String]) {
    let mut file: Option<String> = None;
    let mut name: Option<String> = None;
    let mut version = "1.0.0".to_string();
    let mut url = "http://localhost:8080".to_string();
    let mut out_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" if i + 1 < args.len() => {
                name = Some(args[i + 1].clone());
                i += 2;
            }
            "--version" if i + 1 < args.len() => {
                version = args[i + 1].clone();
                i += 2;
            }
            "--url" if i + 1 < args.len() => {
                url = args[i + 1].clone();
                i += 2;
            }
            "--out" | "-o" if i + 1 < args.len() => {
                out_path = Some(args[i + 1].clone());
                i += 2;
            }
            "--json" => i += 1,
            other if !other.starts_with('-') => {
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("Opción desconocida para agent-card: {}", other);
                process::exit(1);
            }
        }
    }
    let Some(f) = file else {
        eprintln!(
            "Uso: nokymac agent-card <f.nk> [--name N] [--version V] [--url U] [--out agent.json]"
        );
        process::exit(1);
    };
    match mcp::generate_agent_card_from_file(Path::new(&f), name.as_deref(), &version, &url) {
        Ok(json) => {
            if let Some(out) = out_path {
                if let Err(e) = std::fs::write(&out, &json) {
                    eprintln!("Error escribiendo '{}': {}", out, e);
                    process::exit(1);
                }
            } else {
                println!("{}", json);
            }
        }
        Err(e) => {
            eprintln!("❌ Error generando Agent Card: {}", e);
            process::exit(1);
        }
    }
}

fn handle_mcp_codegen_subcommand(args: &[String]) {
    let mut file: Option<String> = None;
    let mut name: Option<String> = None;
    let mut version = "1.0.0".to_string();
    let mut url = "http://localhost:8080".to_string();
    let mut out_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" if i + 1 < args.len() => {
                name = Some(args[i + 1].clone());
                i += 2;
            }
            "--version" if i + 1 < args.len() => {
                version = args[i + 1].clone();
                i += 2;
            }
            "--url" if i + 1 < args.len() => {
                url = args[i + 1].clone();
                i += 2;
            }
            "--out" | "-o" if i + 1 < args.len() => {
                out_path = Some(args[i + 1].clone());
                i += 2;
            }
            other if !other.starts_with('-') => {
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("Opción desconocida para mcp-codegen: {}", other);
                process::exit(1);
            }
        }
    }
    let Some(f) = file else {
        eprintln!(
            "Uso: nokymac mcp-codegen <f.nk> [--name N] [--version V] [--url U] [--out server.nk]"
        );
        process::exit(1);
    };
    let path = Path::new(&f);
    let (prog, _src) = match nokymac::frontend::loader::load_program_raw_no_policy(path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("❌ {}", e.message);
            process::exit(1);
        }
    };
    let srv_name = name.unwrap_or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("nokyma-mcp")
            .to_string()
    });
    let import_stem = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("module.nk");
    let code = mcp::generate_mcp_wrapper_nk(import_stem, &prog, &srv_name, &version, &url);
    if let Some(out) = out_path {
        if let Err(e) = std::fs::write(&out, &code) {
            eprintln!("Error escribiendo '{}': {}", out, e);
            process::exit(1);
        }
    } else {
        print!("{}", code);
    }
}

fn handle_mcp_serve_subcommand(args: &[String]) {
    let mut file: Option<String> = None;
    let mut name: Option<String> = None;
    let mut version = "1.0.0".to_string();
    let mut http_bind: Option<String> = None;
    let mut sign_seed_hex: Option<String> = None;
    let mut auth_key: Option<String> = None;
    let mut require_macaroon = false;
    let mut allow_public_bind = false;
    let mut allowed_origins: Vec<String> = Vec::new();
    let mut limits = nokymac::runtime::vm::VmLimits::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" if i + 1 < args.len() => {
                name = Some(args[i + 1].clone());
                i += 2;
            }
            "--version" if i + 1 < args.len() => {
                version = args[i + 1].clone();
                i += 2;
            }
            "--http" if i + 1 < args.len() => {
                http_bind = Some(args[i + 1].clone());
                i += 2;
            }
            "--sign-seed" if i + 1 < args.len() => {
                sign_seed_hex = Some(args[i + 1].clone());
                i += 2;
            }
            "--auth-key" if i + 1 < args.len() => {
                auth_key = Some(args[i + 1].clone());
                i += 2;
            }
            "--require-macaroon" => {
                require_macaroon = true;
                i += 1;
            }
            "--allow-public-bind" => {
                allow_public_bind = true;
                i += 1;
            }
            "--allow-origin" if i + 1 < args.len() => {
                allowed_origins.push(args[i + 1].clone());
                i += 2;
            }
            "--max-steps" if i + 1 < args.len() => {
                limits.max_steps = args[i + 1].parse().ok();
                i += 2;
            }
            "--max-alloc" if i + 1 < args.len() => {
                limits.max_collection_items = args[i + 1].parse().ok();
                i += 2;
            }
            other if !other.starts_with('-') => {
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("Unknown option for mcp-serve: {}", other);
                process::exit(1);
            }
        }
    }
    let Some(f) = file else {
        eprintln!(
            "Usage: nokymac mcp-serve <f.nk> [--http :PORT] [--name N] [--version V] [--sign-seed HEX] [--auth-key SECRET] [--require-macaroon] [--allow-public-bind] [--allow-origin ORIGIN] [--max-steps N] [--max-alloc N]"
        );
        process::exit(1);
    };
    if let Some(bind_addr) = http_bind {
        let sign_seed = match sign_seed_hex {
            Some(hex) => match nokyma_sec::hex_to_bytes(&hex) {
                Ok(b) if b.len() == 32 => {
                    let mut arr = [0u8; 32];
                    arr.copy_from_slice(&b);
                    Some(arr)
                }
                _ => {
                    eprintln!("❌ --sign-seed must be a valid 64-char hex Ed25519 seed");
                    process::exit(1);
                }
            },
            None => None,
        };
        let cfg = mcp::HttpMcpConfig {
            bind_addr,
            server_name: name,
            server_version: version,
            limits,
            sign_seed,
            auth_key,
            require_macaroon,
            allow_public_bind,
            allowed_origins,
        };
        if let Err(e) = mcp::run_module_mcp_http(Path::new(&f), cfg) {
            eprintln!("❌ mcp-serve --http error: {}", e);
            process::exit(1);
        }
        return;
    }
    if let Err(e) = mcp::run_module_mcp_stdio(Path::new(&f), name.as_deref(), &version, limits) {
        eprintln!("❌ mcp-serve error: {}", e);
        process::exit(1);
    }
}

fn handle_mcp_import_subcommand(args: &[String]) {
    let mut source: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut cap_kind = "NetCap".to_string();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                if i + 1 < args.len() {
                    out_path = Some(args[i + 1].clone());
                    i += 2;
                } else {
                    eprintln!("❌ --out requires a file path");
                    process::exit(1);
                }
            }
            "--cap" => {
                if i + 1 < args.len() {
                    cap_kind = args[i + 1].clone();
                    i += 2;
                } else {
                    eprintln!("❌ --cap requires NetCap, FsCap, or None");
                    process::exit(1);
                }
            }
            "-h" | "--help" => {
                println!(
                    "Usage: nokymac mcp import <http://...|stdio:cmd|tools.json> [--out <file.nk>] [--cap NetCap|FsCap|None]"
                );
                return;
            }
            s if !s.starts_with('-') && source.is_none() => {
                source = Some(s.to_string());
                i += 1;
            }
            other => {
                eprintln!("❌ Unknown mcp import option: {}", other);
                process::exit(1);
            }
        }
    }
    let Some(src) = source else {
        eprintln!(
            "Usage: nokymac mcp import <http://...|stdio:cmd|tools.json> [--out <file.nk>] [--cap NetCap|FsCap|None]"
        );
        process::exit(1);
    };
    let tools = match mcp::fetch_tools_from_source(&src) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("❌ mcp import failed: {}", e);
            process::exit(1);
        }
    };
    let nk_code = match mcp::generate_nokyma_module(&src, &tools, &cap_kind) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("❌ mcp import codegen failed: {}", e);
            process::exit(1);
        }
    };
    if let Some(out) = out_path {
        if let Err(e) = std::fs::write(&out, &nk_code) {
            eprintln!("❌ Failed to write '{}': {}", out, e);
            process::exit(1);
        }
        println!(
            "✅ Imported {} MCP tool(s) from '{}' -> '{}' (cap: {})",
            tools.len(),
            src,
            out,
            cap_kind
        );
    } else {
        print!("{}", nk_code);
    }
}

fn handle_mcp_executor_subcommand(args: &[String]) {
    let mut cfg = mcp::ExecutorConfig::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--catalog" => {
                if i + 1 < args.len() {
                    match mcp::fetch_tools_from_source(&args[i + 1]) {
                        Ok(tools) => cfg.catalog = tools,
                        Err(e) => {
                            eprintln!("❌ Failed to load --catalog '{}': {}", args[i + 1], e);
                            process::exit(1);
                        }
                    }
                    i += 2;
                } else {
                    eprintln!("❌ --catalog requires a source path or URL");
                    process::exit(1);
                }
            }
            "--audit-log" => {
                if i + 1 < args.len() {
                    cfg.audit_log_path = Some(std::path::PathBuf::from(&args[i + 1]));
                    i += 2;
                } else {
                    eprintln!("❌ --audit-log requires a file path");
                    process::exit(1);
                }
            }
            "--allow-caps" => {
                if i + 1 < args.len() {
                    cfg.allowed_caps = args[i + 1]
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    i += 2;
                } else {
                    eprintln!("❌ --allow-caps requires a comma-separated list");
                    process::exit(1);
                }
            }
            "--max-steps" => {
                if i + 1 < args.len() {
                    if let Ok(v) = args[i + 1].parse::<u64>() {
                        cfg.limits.max_steps = Some(v);
                    }
                    i += 2;
                } else {
                    eprintln!("❌ --max-steps requires an integer");
                    process::exit(1);
                }
            }
            "--max-mem-bytes" => {
                if i + 1 < args.len() {
                    if let Ok(v) = args[i + 1].parse::<usize>() {
                        cfg.limits.max_memory_bytes = Some(v);
                    }
                    i += 2;
                } else {
                    eprintln!("❌ --max-mem-bytes requires an integer");
                    process::exit(1);
                }
            }
            "-h" | "--help" => {
                println!(
                    "Usage: nokymac mcp-executor [--catalog <tools.json|http://...>] [--audit-log <audit.jsonl>] [--allow-caps <csv>] [--max-steps <N>] [--max-mem-bytes <N>]"
                );
                return;
            }
            other => {
                eprintln!("❌ Unknown mcp-executor option: {}", other);
                process::exit(1);
            }
        }
    }
    if let Err(e) = mcp::run_executor_stdio(&cfg) {
        eprintln!("❌ mcp-executor error: {}", e);
        process::exit(1);
    }
}
