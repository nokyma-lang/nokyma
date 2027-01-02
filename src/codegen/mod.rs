//! Backend de compilación nativa Ahead-of-Time (**AOT**) desde `Nokyma IR` + Perceus.
//!
//! Genera ISO C11 determinista (`--emit-c`) y compila ejecutables ELF/Mach-O nativos (`--native`)
//! invocando el compilador del sistema (`cc`/`gcc`) con `-O3 -march=native` para activar SIMD/FMA
//! sin introducir dependencias pesadas (LLVM/Cranelift) en `Cargo.toml`.

pub mod c_emit;
pub mod c_runtime;
pub mod compat;
pub mod rust_emit;
pub mod wasm_emit;

use crate::ir::IrModule;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub use c_emit::emit_c11_program;
pub use compat::{
    BackendCompatError, BackendTarget, check_backend_compatibility,
    render_compatibility_matrix_json, render_compatibility_matrix_markdown,
};
pub use rust_emit::{
    RustEmitReport, emit_rust_cargo_project, emit_rust_cargo_project_with_ir, emit_rust_source,
    emit_rust_source_with_ir,
};
pub use wasm_emit::{WasmEmitOptions, emit_wasm_binary};

#[derive(Debug, Clone)]
pub struct NativeBuildReport {
    pub output_path: PathBuf,
    pub compiler_used: String,
    pub c_bytes: usize,
}

/// Emite C11 desde `module` y compila un binario nativo optimizado con `-O3 -march=native`.
pub fn compile_native_binary(
    module: &IrModule,
    output_bin: &Path,
    emit_c_path: Option<&Path>,
) -> Result<NativeBuildReport, String> {
    let c_source = emit_c11_program(module)?;
    compile_emitted_c(&c_source, output_bin, emit_c_path)
}

/// Compile previously emitted C with the exact native build flags and runtime bridge.
pub fn compile_emitted_c(
    c_source: &str,
    output_bin: &Path,
    emit_c_path: Option<&Path>,
) -> Result<NativeBuildReport, String> {
    let c_bytes = c_source.len();

    let temp_c = match emit_c_path {
        Some(p) => {
            if let Some(parent) = p.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = fs::create_dir_all(parent);
            }
            fs::write(p, c_source.as_bytes())
                .map_err(|e| format!("Error escribiendo archivo C '{}': {}", p.display(), e))?;
            p.to_path_buf()
        }
        None => {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let p = std::env::temp_dir().join(format!(
                "nokymac_aot_{}_{}.c",
                std::process::id(),
                nanos
            ));
            fs::write(&p, c_source.as_bytes())
                .map_err(|e| format!("Error creando temporal C '{}': {}", p.display(), e))?;
            p
        }
    };

    if let Some(parent) = output_bin.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }

    let compiler = std::env::var("CC").unwrap_or_else(|_| "gcc".into());
    let mut cmd = Command::new(&compiler);
    cmd.arg("-std=c11")
        .arg("-O3")
        .arg("-fno-math-errno")
        .arg("-fstack-protector-strong")
        .arg("-D_FORTIFY_SOURCE=2")
        .arg("-fPIE");
    if std::env::var("NOKYMA_NATIVE_CPU").as_deref() == Ok("1") {
        cmd.arg("-march=native");
    }
    if let Ok(extra) = std::env::var("NOKYMA_AOT_CFLAGS") {
        for flag in extra.split_whitespace() {
            cmd.arg(flag);
        }
    }
    cmd.arg(&temp_c).arg("-o").arg(output_bin);

    if c_source.contains("nk_cabi_") {
        let rt_lib = resolve_or_build_rt_cabi()?;
        cmd.arg(&rt_lib).arg("-lpthread").arg("-ldl");
    } else if c_source.contains("pthread_create") || c_source.contains("pthread_mutex_init") {
        cmd.arg("-pthread");
    }

    let status = cmd.arg("-lm").output();

    if emit_c_path.is_none() {
        let _ = fs::remove_file(&temp_c);
    }

    let out = status.map_err(|e| {
        format!(
            "No se pudo invocar el compilador nativo '{}' para AOT: {}",
            compiler, e
        )
    })?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "Fallo en compilación nativa '{}' (código {:?}):\n{}",
            compiler,
            out.status.code(),
            stderr
        ));
    }

    Ok(NativeBuildReport {
        output_path: output_bin.to_path_buf(),
        compiler_used: compiler,
        c_bytes,
    })
}

fn resolve_or_build_rt_cabi() -> Result<PathBuf, String> {
    if let Ok(explicit) = std::env::var("NOKYMA_RT_CABI_LIB") {
        let p = PathBuf::from(explicit);
        if p.exists() {
            return Ok(p);
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let exe_candidates = [
            exe_dir.join("libnokyma_rt_cabi.a"),
            exe_dir.join("../lib/libnokyma_rt_cabi.a"),
        ];
        for c in &exe_candidates {
            if c.exists() {
                return Ok(c.clone());
            }
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("target/release/libnokyma_rt_cabi.a"),
        manifest_dir.join("target/debug/libnokyma_rt_cabi.a"),
    ];
    for c in &candidates {
        if c.exists() {
            return Ok(c.clone());
        }
    }
    let build = Command::new("cargo")
        .args(["build", "-p", "nokyma-rt-cabi"])
        .current_dir(&manifest_dir)
        .output()
        .map_err(|e| format!("Error compilando libnokyma_rt_cabi.a: {}", e))?;
    if !build.status.success() {
        return Err(format!(
            "Fallo compilando libnokyma_rt_cabi.a:\n{}",
            String::from_utf8_lossy(&build.stderr)
        ));
    }
    let debug_lib = manifest_dir.join("target/debug/libnokyma_rt_cabi.a");
    if debug_lib.exists() {
        Ok(debug_lib)
    } else {
        Err("No se encontró libnokyma_rt_cabi.a tras compilar nokyma-rt-cabi".into())
    }
}
