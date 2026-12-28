use super::caps::{FsCapData, NativeHandle};
use crate::runtime::vm::{Value, VmLimits};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn borrow_fs_cap<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a FsCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::FsCap(cap)) => Ok(cap.as_ref()),
        _ => Err(format!("{}: se esperaba capacidad FsCap", fn_name)),
    }
}

fn require_writable(cap: &FsCapData, fn_name: &str) -> Result<(), String> {
    if cap.read_only {
        Err(format!(
            "Violación FsCap en '{}': la capacidad es de solo lectura (read-only)",
            fn_name
        ))
    } else {
        Ok(())
    }
}

pub fn try_call_fs(
    func_name: &str,
    args: &[Value],
    limits: &VmLimits,
) -> Option<Result<Value, String>> {
    match func_name {
        "fs_write_text" => Some({
            let cap = match borrow_fs_cap(args.first(), "fs_write_text") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            if let Err(e) = require_writable(cap, "fs_write_text") {
                return Some(Err(e));
            }
            match (args.get(1), args.get(2)) {
                (Some(Value::String(rel_path)), Some(Value::String(content))) => {
                    if let Err(e) = limits.check_alloc(content.len(), "FileWrite") {
                        return Some(Err(e));
                    }
                    match cap.resolve_confined(rel_path, true) {
                        Ok(target) => {
                            let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
                            let tmp_name = format!(
                                ".nk_tmp_{}_{}_{}",
                                std::process::id(),
                                seq,
                                target
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("data")
                            );
                            let tmp_path = target.with_file_name(tmp_name);
                            if let Err(e) = fs::write(&tmp_path, content.as_bytes()) {
                                return Some(Err(format!("Error escribiendo temporal: {}", e)));
                            }
                            if let Err(e) = fs::rename(&tmp_path, &target) {
                                let _ = fs::remove_file(&tmp_path);
                                return Some(Err(format!("Error en rename atómico: {}", e)));
                            }
                            Ok(Value::Bool(true))
                        }
                        Err(e) => Err(e),
                    }
                }
                _ => Err("fs_write_text espera (FsCap, String, String)".into()),
            }
        }),
        "fs_append_text" => Some({
            let cap = match borrow_fs_cap(args.first(), "fs_append_text") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            if let Err(e) = require_writable(cap, "fs_append_text") {
                return Some(Err(e));
            }
            match (args.get(1), args.get(2)) {
                (Some(Value::String(rel_path)), Some(Value::String(content))) => {
                    if let Err(e) = limits.check_alloc(content.len(), "FileAppend") {
                        return Some(Err(e));
                    }
                    match cap.resolve_confined(rel_path, true) {
                        Ok(target) => {
                            let mut file =
                                match OpenOptions::new().create(true).append(true).open(&target) {
                                    Ok(f) => f,
                                    Err(e) => {
                                        return Some(Err(format!(
                                            "Error abriendo '{}' para append: {}",
                                            rel_path, e
                                        )));
                                    }
                                };
                            file.write_all(content.as_bytes())
                                .map(|_| Value::Bool(true))
                                .map_err(|e| format!("Error en append '{}': {}", rel_path, e))
                        }
                        Err(e) => Err(e),
                    }
                }
                _ => Err("fs_append_text espera (FsCap, String, String)".into()),
            }
        }),
        "fs_read_text" => Some({
            let cap = match borrow_fs_cap(args.first(), "fs_read_text") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match args.get(1) {
                Some(Value::String(rel_path)) => match cap.resolve_confined(rel_path, false) {
                    Ok(target) => match fs::read_to_string(&target) {
                        Ok(s) => {
                            if let Err(e) = limits.check_alloc(s.len(), "FileRead") {
                                return Some(Err(e));
                            }
                            Ok(Value::from_string(s))
                        }
                        Err(e) => Err(format!("Error leyendo '{}': {}", rel_path, e)),
                    },
                    Err(e) => Err(e),
                },
                _ => Err("fs_read_text espera (FsCap, String)".into()),
            }
        }),
        "fs_exists" => Some({
            let cap = match borrow_fs_cap(args.first(), "fs_exists") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match args.get(1) {
                Some(Value::String(rel_path)) => match cap.resolve_confined(rel_path, false) {
                    Ok(target) => Ok(Value::Bool(target.exists())),
                    Err(e) => Err(e),
                },
                _ => Err("fs_exists espera (FsCap, String)".into()),
            }
        }),
        "fs_delete" => Some({
            let cap = match borrow_fs_cap(args.first(), "fs_delete") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            if let Err(e) = require_writable(cap, "fs_delete") {
                return Some(Err(e));
            }
            match args.get(1) {
                Some(Value::String(rel_path)) => match cap.resolve_confined(rel_path, false) {
                    Ok(target) => {
                        if !target.exists() {
                            return Some(Ok(Value::Bool(false)));
                        }
                        fs::remove_file(&target)
                            .map(|_| Value::Bool(true))
                            .map_err(|e| format!("Error borrando '{}': {}", rel_path, e))
                    }
                    Err(e) => Err(e),
                },
                _ => Err("fs_delete espera (FsCap, String)".into()),
            }
        }),
        "fs_list_dir" => Some({
            let cap = match borrow_fs_cap(args.first(), "fs_list_dir") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match args.get(1) {
                Some(Value::String(rel_dir)) => {
                    let target = if rel_dir.as_str() == "." || rel_dir.is_empty() {
                        cap.root.clone()
                    } else {
                        match cap.resolve_confined(rel_dir, false) {
                            Ok(t) => t,
                            Err(e) => return Some(Err(e)),
                        }
                    };
                    let entries = match fs::read_dir(&target) {
                        Ok(rd) => rd,
                        Err(e) => {
                            return Some(Err(format!(
                                "Error listando directorio '{}': {}",
                                rel_dir, e
                            )));
                        }
                    };
                    let mut names: Vec<String> = Vec::new();
                    for entry in entries.flatten() {
                        if let Some(name) = entry.file_name().to_str()
                            && !name.starts_with(".nk_tmp_")
                        {
                            names.push(name.to_string());
                        }
                    }
                    names.sort();
                    if let Err(e) = limits.check_alloc(names.len(), "List") {
                        return Some(Err(e));
                    }
                    Ok(Value::list(
                        names.into_iter().map(Value::from_string).collect(),
                    ))
                }
                _ => Err("fs_list_dir espera (FsCap, String)".into()),
            }
        }),
        "fs_write_base64_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let outcome = (|| {
                let cap = borrow_fs_cap(args.first(), "fs_write_base64_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::PermissionDenied, "fs_write_base64_try", e)
                })?;
                require_writable(cap, "fs_write_base64_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::PermissionDenied, "fs_write_base64_try", e)
                })?;
                let (Some(Value::String(rel_path)), Some(Value::String(b64))) =
                    (args.get(1), args.get(2))
                else {
                    return Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "fs_write_base64_try",
                        "expects (borrow FsCap, String, String)",
                    ));
                };
                let raw = nokyma_sec::base64_decode(b64).map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "fs_write_base64_try", e)
                })?;
                limits
                    .check_alloc(raw.len(), "FileWriteBytes")
                    .map_err(|e| {
                        DriverFailure::new(ErrorKind::ResourceExhausted, "fs_write_base64_try", e)
                    })?;
                let target = cap
                    .resolve_confined(rel_path, true)
                    .map_err(|e| DriverFailure::from_message("fs_write_base64_try", &e))?;
                let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
                let tmp_name = format!(
                    ".nk_tmp_{}_{}_{}",
                    std::process::id(),
                    seq,
                    target
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("blob")
                );
                let tmp_path = target.with_file_name(tmp_name);
                fs::write(&tmp_path, &raw).map_err(|e| {
                    DriverFailure::from_message(
                        "fs_write_base64_try",
                        &format!("Error writing temp file: {}", e),
                    )
                })?;
                if let Err(e) = fs::rename(&tmp_path, &target) {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(DriverFailure::from_message(
                        "fs_write_base64_try",
                        &format!("Error renaming atomic file: {}", e),
                    ));
                }
                Ok(Value::Int(raw.len() as i64))
            })();
            Ok(into_result_value(outcome))
        }),
        "fs_read_base64_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let outcome = (|| {
                let cap = borrow_fs_cap(args.first(), "fs_read_base64_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::PermissionDenied, "fs_read_base64_try", e)
                })?;
                let Some(Value::String(rel_path)) = args.get(1) else {
                    return Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "fs_read_base64_try",
                        "expects (borrow FsCap, String)",
                    ));
                };
                let target = cap
                    .resolve_confined(rel_path, false)
                    .map_err(|e| DriverFailure::from_message("fs_read_base64_try", &e))?;
                let raw = fs::read(&target).map_err(|e| {
                    DriverFailure::from_message(
                        "fs_read_base64_try",
                        &format!("Error reading '{}': {}", rel_path, e),
                    )
                })?;
                limits
                    .check_alloc(raw.len(), "FileReadBytes")
                    .map_err(|e| {
                        DriverFailure::new(ErrorKind::ResourceExhausted, "fs_read_base64_try", e)
                    })?;
                Ok(Value::from_string(nokyma_sec::base64_encode(&raw)))
            })();
            Ok(into_result_value(outcome))
        }),
        "fs_write_text_try" | "fs_append_text_try" | "fs_read_text_try" | "fs_exists_try"
        | "fs_delete_try" | "fs_list_dir_try" => {
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let base = func_name.strip_suffix("_try").unwrap();
            let outcome = match try_call_fs(base, args, limits) {
                Some(Ok(v)) => Ok(v),
                Some(Err(e)) => Err(DriverFailure::from_message(func_name, &e)),
                None => Err(DriverFailure::new(
                    ErrorKind::Internal,
                    func_name,
                    "missing base fs handler",
                )),
            };
            Some(Ok(into_result_value(outcome)))
        }
        _ => None,
    }
}
