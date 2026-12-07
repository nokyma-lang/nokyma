//! C ABI static library bridging Nokyma AOT C11 native binaries (`nokymac build --native`)
//! to the zero-dependency Rust runtime crates (`nokyma-json`, `nokyma-i18n`, `nokyma-http`,
//! `nokyma-sec`).
//!
//! All returned `*mut c_char` strings are heap-allocated via `CString::into_raw` and must be
//! released with [`nk_cabi_str_free`].

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::{Mutex, OnceLock};

use nokyma_http::{HttpClientOutcome, parse_http_url, send_http_request};
use nokyma_i18n::datetime::{format_iso8601, tz_offset_minutes};
use nokyma_i18n::locale::resolve_locale;
use nokyma_i18n::money::{MoneyStyle, money_format, money_from_minor};
use nokyma_json::{JsonVal, parse_json_str};
use nokyma_sec::caps::NetCapData;

struct HandleRegistry {
    next_id: i64,
    json_docs: HashMap<i64, JsonVal>,
    http_listeners: HashMap<i64, std::net::TcpListener>,
}

impl HandleRegistry {
    fn new() -> Self {
        Self {
            next_id: 1,
            json_docs: HashMap::new(),
            http_listeners: HashMap::new(),
        }
    }

    fn alloc_id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

fn registry() -> &'static Mutex<HandleRegistry> {
    static REG: OnceLock<Mutex<HandleRegistry>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HandleRegistry::new()))
}

unsafe fn cstr_to_str<'a>(ptr: *const c_char) -> &'a str {
    if ptr.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
}

fn str_to_c_raw(s: &str) -> *mut c_char {
    let clean = s.replace('\0', "");
    CString::new(clean)
        .unwrap_or_else(|_| CString::new("").unwrap())
        .into_raw()
}

/// Frees a C string previously returned by any `nk_cabi_*` function.
///
/// # Safety
/// `ptr` must be null or a pointer returned by a `nk_cabi_*` function and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_str_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(unsafe { CString::from_raw(ptr) });
    }
}

// -----------------------------------------------------------------------------
// JSON (`nokyma-json`)
// -----------------------------------------------------------------------------

/// Parses a JSON document and returns a handle `>= 1`, or `-1` on parse error.
///
/// # Safety
/// `raw` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_json_parse(raw: *const c_char) -> i64 {
    let text = unsafe { cstr_to_str(raw) };
    match parse_json_str(text) {
        Ok(doc) => {
            let mut reg = registry().lock().unwrap();
            let id = reg.alloc_id();
            reg.json_docs.insert(id, doc);
            id
        }
        Err(_) => -1,
    }
}

/// Reads a string field from a parsed JSON object handle (empty string if missing).
///
/// # Safety
/// `key` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_jdoc_str(handle: i64, key: *const c_char) -> *mut c_char {
    let k = unsafe { cstr_to_str(key) };
    let reg = registry().lock().unwrap();
    let val = reg
        .json_docs
        .get(&handle)
        .and_then(|d| match d {
            JsonVal::Obj(map) => map.get(k),
            _ => None,
        })
        .and_then(|v| match v {
            JsonVal::Str(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_default();
    str_to_c_raw(&val)
}

/// Reads an integer field from a parsed JSON object handle (`0` if missing).
///
/// # Safety
/// `key` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_jdoc_int(handle: i64, key: *const c_char) -> i64 {
    let k = unsafe { cstr_to_str(key) };
    let reg = registry().lock().unwrap();
    reg.json_docs
        .get(&handle)
        .and_then(|d| match d {
            JsonVal::Obj(map) => map.get(k),
            _ => None,
        })
        .and_then(|v| match v {
            JsonVal::Num(f) => Some(*f as i64),
            _ => None,
        })
        .unwrap_or(0)
}

/// Releases a parsed JSON handle.
#[unsafe(no_mangle)]
pub extern "C" fn nk_cabi_jdoc_free(handle: i64) {
    let mut reg = registry().lock().unwrap();
    reg.json_docs.remove(&handle);
}

// -----------------------------------------------------------------------------
// Money & i18n (`nokyma-i18n`)
// -----------------------------------------------------------------------------

/// Formats an exact minor-unit monetary amount using CLDR locale rules.
///
/// # Safety
/// `locale`, `currency`, and `style` must be valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_money_format(
    locale: *const c_char,
    minor: i64,
    currency: *const c_char,
    style: *const c_char,
) -> *mut c_char {
    let loc_tag = unsafe { cstr_to_str(locale) };
    let cur = unsafe { cstr_to_str(currency) };
    let st = match unsafe { cstr_to_str(style) } {
        "code" => MoneyStyle::Code,
        _ => MoneyStyle::Symbol,
    };
    let loc = resolve_locale(loc_tag);
    let formatted = money_from_minor(minor, cur)
        .map(|m| money_format(loc, &m, st))
        .unwrap_or_else(|e| format!("ERR:{}", e));
    str_to_c_raw(&formatted)
}

/// Formats an epoch millisecond timestamp as ISO-8601 in the requested IANA timezone.
///
/// # Safety
/// `tz` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_i18n_format_iso8601(ms: i64, tz: *const c_char) -> *mut c_char {
    let tz_str = unsafe { cstr_to_str(tz) };
    let out = match tz_offset_minutes(tz_str, ms) {
        Ok(off) => format_iso8601(ms, off),
        Err(e) => format!("ERR:{}", e),
    };
    str_to_c_raw(&out)
}

// -----------------------------------------------------------------------------
// HTTP Client & Listener (`nokyma-http` / std::net)
// -----------------------------------------------------------------------------

/// Performs an HTTP/1.1 GET request to `http://host:port/path` and returns the response body.
///
/// # Safety
/// `url` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_get(url: *const c_char) -> *mut c_char {
    let u = unsafe { cstr_to_str(url) };
    let host_port = match parse_http_url(u) {
        Ok((hp, _)) => hp,
        Err(e) => return str_to_c_raw(&format!("ERR:{}", e)),
    };
    let cap = NetCapData {
        allowed_endpoints: HashSet::from([host_port]),
    };
    match send_http_request(&cap, "GET", u, None, None, None) {
        HttpClientOutcome::Ok { body, .. } => str_to_c_raw(&body),
        HttpClientOutcome::Err(e) => str_to_c_raw(&format!("ERR:{}", e)),
    }
}

/// Binds a TCP HTTP listener on `addr` (e.g. `127.0.0.1:0`) and returns a handle `>= 1` or `-1`.
///
/// # Safety
/// `addr` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_bind(addr: *const c_char) -> i64 {
    let a = unsafe { cstr_to_str(addr) };
    match std::net::TcpListener::bind(a) {
        Ok(listener) => {
            let mut reg = registry().lock().unwrap();
            let id = reg.alloc_id();
            reg.http_listeners.insert(id, listener);
            id
        }
        Err(_) => -1,
    }
}

/// Returns the bound local address (`ip:port`) for an HTTP listener handle.
#[unsafe(no_mangle)]
pub extern "C" fn nk_cabi_http_local_addr(handle: i64) -> *mut c_char {
    let reg = registry().lock().unwrap();
    let addr = reg
        .http_listeners
        .get(&handle)
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.to_string())
        .unwrap_or_default();
    str_to_c_raw(&addr)
}

/// Accepts one HTTP/1.1 connection on `handle`, replies with `status` and `body`, and returns `"METHOD PATH"`.
///
/// # Safety
/// `body` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_serve_once(
    handle: i64,
    status: i64,
    body: *const c_char,
) -> *mut c_char {
    use std::io::{BufRead, BufReader, Write};
    let body_str = unsafe { cstr_to_str(body) };
    let listener = {
        let reg = registry().lock().unwrap();
        reg.http_listeners
            .get(&handle)
            .and_then(|l| l.try_clone().ok())
    };
    let Some(listener) = listener else {
        return str_to_c_raw("ERR:invalid listener handle");
    };
    match listener.accept() {
        Ok((mut stream, _)) => {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut req_line = String::new();
            {
                let mut reader = BufReader::new(&stream);
                let _ = reader.read_line(&mut req_line);
            }
            let mut parts = req_line.split_whitespace();
            let method = parts.next().unwrap_or("GET");
            let path = parts.next().unwrap_or("/");
            let reason = match status {
                200 => "OK",
                201 => "Created",
                400 => "Bad Request",
                404 => "Not Found",
                _ => "OK",
            };
            let resp = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                status,
                reason,
                body_str.len(),
                body_str
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            str_to_c_raw(&format!("{} {}", method, path))
        }
        Err(e) => str_to_c_raw(&format!("ERR:{}", e)),
    }
}

/// Closes an HTTP listener handle.
#[unsafe(no_mangle)]
pub extern "C" fn nk_cabi_http_close(handle: i64) {
    let mut reg = registry().lock().unwrap();
    reg.http_listeners.remove(&handle);
}
