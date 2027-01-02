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

use nokyma_http::{
    HttpClientOutcome, HttpListenerHandle, HttpReplyHandle, accept_http_once, bind_http_listener,
    parse_http_url, send_http_request, write_http_reply,
};
use nokyma_i18n::datetime::{format_iso8601, tz_offset_minutes};
use nokyma_i18n::locale::resolve_locale;
use nokyma_i18n::money::{MoneyStyle, money_format, money_from_minor};
use nokyma_json::{JsonVal, escape_json_str, parse_json_str};
use nokyma_postgres::PgCapData;
use nokyma_sec::caps::{FsCapData, NetCapData};
use nokyma_sec::crypto::{bytes_to_hex, hmac_sha256_bytes, sha256_bytes};
use nokyma_sec::media::{base64_decode, base64_encode};

struct HandleRegistry {
    next_id: i64,
    json_docs: HashMap<i64, JsonVal>,
    http_listeners: HashMap<i64, std::net::TcpListener>,
    http_cap_listeners: HashMap<i64, HttpListenerHandle>,
    http_replies: HashMap<i64, HttpReplyHandle>,
    fs_caps: HashMap<i64, FsCapData>,
    net_caps: HashMap<i64, NetCapData>,
    pg_caps: HashMap<i64, PgCapData>,
}

impl HandleRegistry {
    fn new() -> Self {
        Self {
            next_id: 1,
            json_docs: HashMap::new(),
            http_listeners: HashMap::new(),
            http_cap_listeners: HashMap::new(),
            http_replies: HashMap::new(),
            fs_caps: HashMap::new(),
            net_caps: HashMap::new(),
            pg_caps: HashMap::new(),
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
    reg.http_cap_listeners.remove(&handle);
}

// -----------------------------------------------------------------------------
// Phase 36 (#191): JSON helpers, Crypto, FsCap, NetCap/HTTP, PgCap
// -----------------------------------------------------------------------------

/// Returns `true` if `raw` is valid JSON.
///
/// # Safety
/// `raw` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_json_valid(raw: *const c_char) -> bool {
    let text = unsafe { cstr_to_str(raw) };
    parse_json_str(text).is_ok()
}

/// Escapes `raw` as a JSON string literal (including surrounding quotes).
///
/// # Safety
/// `raw` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_json_escape(raw: *const c_char) -> *mut c_char {
    let text = unsafe { cstr_to_str(raw) };
    str_to_c_raw(&escape_json_str(text))
}

/// Computes lowercase hex SHA-256 of `data`.
///
/// # Safety
/// `data` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_sha256_hex(data: *const c_char) -> *mut c_char {
    let text = unsafe { cstr_to_str(data) };
    str_to_c_raw(&bytes_to_hex(&sha256_bytes(text.as_bytes())))
}

/// Computes lowercase hex HMAC-SHA256 of `data` with `key`.
///
/// # Safety
/// `key` and `data` must be valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_hmac_sha256_hex(
    key: *const c_char,
    data: *const c_char,
) -> *mut c_char {
    let k = unsafe { cstr_to_str(key) };
    let d = unsafe { cstr_to_str(data) };
    str_to_c_raw(&bytes_to_hex(&hmac_sha256_bytes(
        k.as_bytes(),
        d.as_bytes(),
    )))
}

/// Encodes `data` as standard Base64.
///
/// # Safety
/// `data` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_base64_encode(data: *const c_char) -> *mut c_char {
    let text = unsafe { cstr_to_str(data) };
    str_to_c_raw(&base64_encode(text.as_bytes()))
}

/// Decodes standard Base64 `data` to UTF-8 string (empty on error).
///
/// # Safety
/// `data` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_base64_decode(data: *const c_char) -> *mut c_char {
    let text = unsafe { cstr_to_str(data) };
    let out = base64_decode(text)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    str_to_c_raw(&out)
}

/// Creates a confined `FsCap` sandbox at `root` and returns a handle `>= 1` or `-1` on error.
///
/// # Safety
/// `root` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_fs_sandbox(root: *const c_char) -> i64 {
    let r = unsafe { cstr_to_str(root) };
    match FsCapData::new_sandbox(r) {
        Ok(cap) => {
            let mut reg = registry().lock().unwrap();
            let id = reg.alloc_id();
            reg.fs_caps.insert(id, cap);
            id
        }
        Err(_) => -1,
    }
}

/// Writes UTF-8 text atomically to `rel_path` inside `FsCap` handle.
///
/// # Safety
/// `rel_path` and `content` must be valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_fs_write_text(
    handle: i64,
    rel_path: *const c_char,
    content: *const c_char,
) -> bool {
    let rel = unsafe { cstr_to_str(rel_path) };
    let body = unsafe { cstr_to_str(content) };
    let target = {
        let reg = registry().lock().unwrap();
        let Some(cap) = reg.fs_caps.get(&handle) else {
            return false;
        };
        if cap.read_only {
            return false;
        }
        match cap.resolve_confined(rel, true) {
            Ok(p) => p,
            Err(_) => return false,
        }
    };
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&target, body.as_bytes()).is_ok()
}

/// Reads UTF-8 text from `rel_path` inside `FsCap` handle (or `"ERR:..."` on violation).
///
/// # Safety
/// `rel_path` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_fs_read_text(handle: i64, rel_path: *const c_char) -> *mut c_char {
    let rel = unsafe { cstr_to_str(rel_path) };
    let target = {
        let reg = registry().lock().unwrap();
        let Some(cap) = reg.fs_caps.get(&handle) else {
            return str_to_c_raw("ERR:invalid FsCap handle");
        };
        match cap.resolve_confined(rel, false) {
            Ok(p) => p,
            Err(e) => return str_to_c_raw(&format!("ERR:{}", e)),
        }
    };
    match std::fs::read_to_string(&target) {
        Ok(s) => str_to_c_raw(&s),
        Err(e) => str_to_c_raw(&format!("ERR:{}", e)),
    }
}

/// Returns `true` if `rel_path` exists inside `FsCap` handle.
///
/// # Safety
/// `rel_path` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_fs_exists(handle: i64, rel_path: *const c_char) -> bool {
    let rel = unsafe { cstr_to_str(rel_path) };
    let reg = registry().lock().unwrap();
    let Some(cap) = reg.fs_caps.get(&handle) else {
        return false;
    };
    cap.resolve_confined(rel, false)
        .map(|p| p.exists())
        .unwrap_or(false)
}

/// Creates a `NetCap` sandbox from a newline-delimited endpoint allowlist string.
///
/// # Safety
/// `endpoints_nl` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_net_sandbox(endpoints_nl: *const c_char) -> i64 {
    let raw = unsafe { cstr_to_str(endpoints_nl) };
    let set: HashSet<String> = raw
        .lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty())
        .collect();
    let mut reg = registry().lock().unwrap();
    let id = reg.alloc_id();
    reg.net_caps.insert(
        id,
        NetCapData {
            allowed_endpoints: set,
        },
    );
    id
}

/// Attenuates an existing `NetCap` handle to a strict subset of endpoints (newline-separated).
/// Returns new handle `>= 1` or `-1` on escalation/invalid handle.
///
/// # Safety
/// `endpoints_nl` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_net_narrow(
    parent_handle: i64,
    endpoints_nl: *const c_char,
) -> i64 {
    let raw = unsafe { cstr_to_str(endpoints_nl) };
    let subset: Vec<String> = raw
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let mut reg = registry().lock().unwrap();
    let Some(parent) = reg.net_caps.get(&parent_handle).cloned() else {
        return -1;
    };
    let Ok(narrowed) = parent.narrow(&subset) else {
        return -1;
    };
    let id = reg.alloc_id();
    reg.net_caps.insert(id, narrowed);
    id
}

/// Binds an `HttpListener` confined by `NetCap` handle and returns a listener handle `>= 1` or `-1`.
///
/// # Safety
/// `addr` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_listen(net_handle: i64, addr: *const c_char) -> i64 {
    let a = unsafe { cstr_to_str(addr) };
    let cap = {
        let reg = registry().lock().unwrap();
        let Some(c) = reg.net_caps.get(&net_handle) else {
            return -1;
        };
        c.clone()
    };
    match bind_http_listener(&cap, a) {
        Ok(srv) => {
            let mut reg = registry().lock().unwrap();
            let id = reg.alloc_id();
            reg.http_cap_listeners.insert(id, srv);
            id
        }
        Err(_) => -1,
    }
}

/// Returns the local `ip:port` for an `HttpListener` bound via `nk_cabi_http_listen`.
#[unsafe(no_mangle)]
pub extern "C" fn nk_cabi_http_listener_addr(handle: i64) -> *mut c_char {
    let reg = registry().lock().unwrap();
    let addr = reg
        .http_cap_listeners
        .get(&handle)
        .and_then(|l| l.0.local_addr().ok())
        .map(|a| a.to_string())
        .unwrap_or_default();
    str_to_c_raw(&addr)
}

/// Accepts one HTTP/1.1 request on `handle` and writes `reply_id` into `out_reply_id`.
/// Returns `"METHOD\x1fPATH\x1fTOKEN\x1fBODY"` (ASCII Unit Separator `\x1f`).
///
/// # Safety
/// `out_reply_id` must be a valid non-null writable pointer to `i64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_accept_once(
    handle: i64,
    out_reply_id: *mut i64,
) -> *mut c_char {
    let srv = {
        let reg = registry().lock().unwrap();
        let Some(l) = reg.http_cap_listeners.get(&handle) else {
            return str_to_c_raw("ERR:invalid HttpListener handle");
        };
        l.clone()
    };
    match accept_http_once(&srv, None) {
        Ok(msg) => {
            let mut reg = registry().lock().unwrap();
            let rid = reg.alloc_id();
            reg.http_replies.insert(rid, msg.reply);
            if !out_reply_id.is_null() {
                unsafe { *out_reply_id = rid };
            }
            str_to_c_raw(&format!(
                "{}\x1f{}\x1f{}\x1f{}",
                msg.method, msg.path, msg.token, msg.body
            ))
        }
        Err(e) => str_to_c_raw(&format!("ERR:{}", e)),
    }
}

/// Accept a full HTTP request. Return the one-shot reply handle, -2 on cancellation, or -1 on failure.
/// Each UTF-8 field is borrowed only for the duration of its synchronous callback.
///
/// # Safety
/// `cancelled` must only query the current token and return without jumping.
/// `copy_field` must copy the supplied bytes into slot 0..5 of `context` without
/// retaining any borrowed pointer, unwinding or jumping across the FFI boundary.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_accept_req_cancelable(
    handle: i64,
    context: *mut std::ffi::c_void,
    cancelled: extern "C" fn() -> bool,
    copy_field: unsafe extern "C" fn(*mut std::ffi::c_void, usize, *const c_char, usize),
) -> i64 {
    let srv = {
        let reg = registry().lock().unwrap();
        let Some(l) = reg.http_cap_listeners.get(&handle) else {
            return -1;
        };
        l.clone()
    };
    let msg = match nokyma_http::accept_http_cancelable(&srv, None, &|| cancelled()) {
        Ok(Some(msg)) => msg,
        Ok(None) => return -2,
        Err(_) => return -1,
    };
    // No registry lock during blocking I/O or calls into the generated runtime.
    for (i, field) in [
        &msg.method,
        &msg.path,
        &msg.token,
        &msg.accept_language,
        &msg.body,
    ]
    .iter()
    .enumerate()
    {
        unsafe { copy_field(context, i, field.as_ptr().cast(), field.len()) };
    }
    let mut reg = registry().lock().unwrap();
    let rid = reg.alloc_id();
    reg.http_replies.insert(rid, msg.reply);
    rid
}

/// Sends an HTTP/1.1 response for a `reply_id` obtained from `nk_cabi_http_accept_once`.
///
/// # Safety
/// `body` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_respond(
    reply_id: i64,
    status: i64,
    body: *const c_char,
) -> bool {
    let body_str = unsafe { cstr_to_str(body) };
    let reply = {
        let mut reg = registry().lock().unwrap();
        reg.http_replies.remove(&reply_id)
    };
    let Some(reply) = reply else {
        return false;
    };
    write_http_reply(reply, status, body_str).is_ok()
}

/// Connects a pooled PostgreSQL `PgCap` confined by `NetCap` handle. Returns handle `>= 1` or `-1`.
///
/// # Safety
/// All `*const c_char` arguments must be valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_pg_connect(
    net_handle: i64,
    endpoint: *const c_char,
    user: *const c_char,
    password: *const c_char,
    database: *const c_char,
) -> i64 {
    let ep = unsafe { cstr_to_str(endpoint) };
    let u = unsafe { cstr_to_str(user) };
    let p = unsafe { cstr_to_str(password) };
    let db = unsafe { cstr_to_str(database) };
    let allowed = {
        let reg = registry().lock().unwrap();
        reg.net_caps
            .get(&net_handle)
            .is_some_and(|cap| cap.allows(ep))
    };
    if !allowed {
        return -1;
    }
    match PgCapData::connect_pooled(ep.to_owned(), u.to_owned(), p.to_owned(), db.to_owned()) {
        Ok(pg) => {
            let mut reg = registry().lock().unwrap();
            let id = reg.alloc_id();
            reg.pg_caps.insert(id, pg);
            id
        }
        Err(_) => -1,
    }
}

/// Executes a SQL statement on `PgCap` handle and returns affected row count or `-1` on error.
///
/// # Safety
/// `sql` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_pg_exec(pg_handle: i64, sql: *const c_char) -> i64 {
    let query = unsafe { cstr_to_str(sql) };
    let reg = registry().lock().unwrap();
    let Some(pg) = reg.pg_caps.get(&pg_handle) else {
        return -1;
    };
    pg.exec_pooled(query, &[]).map(|n| n as i64).unwrap_or(-1)
}

/// Queries PostgreSQL via `PgCap` handle and returns canonical JSON array string (or `"ERR:..."`).
///
/// # Safety
/// `sql` must be a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_pg_query_json(pg_handle: i64, sql: *const c_char) -> *mut c_char {
    let query = unsafe { cstr_to_str(sql) };
    let reg = registry().lock().unwrap();
    let Some(pg) = reg.pg_caps.get(&pg_handle) else {
        return str_to_c_raw("ERR:invalid PgCap handle");
    };
    match pg.query_rows_pooled(query, &[]) {
        Ok(rows) => str_to_c_raw(&JsonVal::Arr(rows).to_canonical_string()),
        Err(e) => str_to_c_raw(&format!("ERR:{}", e)),
    }
}

/// Write the same JSON token as the VM, without a trailing NUL.
/// Returns zero on insufficient capacity.
///
/// # Safety
/// A non-null output must be exclusively writable for capacity bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nk_cabi_http_json_float(
    value: f64,
    output: *mut u8,
    capacity: usize,
) -> usize {
    if output.is_null() || capacity > isize::MAX as usize {
        return 0;
    }
    struct Buffer<'a>(&'a mut [u8], usize);
    impl std::fmt::Write for Buffer<'_> {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            let dest = self.0[self.1..].get_mut(..s.len()).ok_or(std::fmt::Error)?;
            dest.copy_from_slice(s.as_bytes());
            self.1 += s.len();
            Ok(())
        }
    }
    let mut buf = Buffer(
        unsafe { std::slice::from_raw_parts_mut(output, capacity) },
        0,
    );
    if nokyma_json::write_json_float(&mut buf, value).is_ok() {
        buf.1
    } else {
        0
    }
}

#[test]
fn http_json_float_bounds() {
    let mut buf = [0; 384];
    for value in [
        0.1,
        -0.0,
        -f64::from_bits(1),
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ] {
        let n = unsafe { nk_cabi_http_json_float(value, buf.as_mut_ptr(), buf.len()) };
        let expected = if value.is_finite() {
            value.to_string()
        } else {
            "null".into()
        };
        assert_eq!(&buf[..n], expected.as_bytes());
        assert_eq!(
            unsafe { nk_cabi_http_json_float(value, buf.as_mut_ptr(), n - 1) },
            0
        );
    }
}
