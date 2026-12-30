//! Capability-gated WASM host policy approval, structured JSONL audit logging,
//! and unified VM/WASM resource budgets (Phase 58 `#244`).
//!
//! Policy schema (`nokyma.wasm_policy.v1`):
//! ```json
//! {
//!   "version": "nokyma.wasm_policy.v1",
//!   "default_action": "deny",
//!   "allow_log": true,
//!   "max_total_host_calls": 32,
//!   "max_steps": 100000,
//!   "max_memory_bytes": 1048576,
//!   "allowed_ops": [
//!     { "op": "kv.get", "capability": "KvCap", "max_calls": 10, "max_arg_bytes": 4096 },
//!     { "op": "math.*", "capability": "PureHost", "max_calls": 100 }
//!   ]
//! }
//! ```

use crate::codegen::WasmEmitOptions;
use crate::runtime::vm::VmLimits;
use nokyma_json::{JsonVal, parse_json_str};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const WASM_POLICY_VERSION: &str = "nokyma.wasm_policy.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmOpRule {
    /// Exact host op name (e.g. `"kv.get"`) or prefix wildcard ending with `".*"` (e.g. `"kv.*"`).
    pub op: String,
    /// Declarative capability label audited on every call (e.g. `"KvCap"`, `"NetCap"`).
    pub capability: String,
    /// Optional maximum invocations permitted for this rule.
    pub max_calls: Option<u64>,
    /// Optional maximum UTF-8 byte length of the argument payload.
    pub max_arg_bytes: Option<usize>,
}

impl WasmOpRule {
    pub fn matches(&self, op_name: &str) -> bool {
        if let Some(prefix) = self.op.strip_suffix(".*") {
            op_name == prefix
                || (op_name.starts_with(prefix)
                    && op_name.as_bytes().get(prefix.len()) == Some(&b'.'))
        } else {
            self.op == op_name
        }
    }

    pub fn to_json_val(&self) -> JsonVal {
        let mut m = BTreeMap::new();
        m.insert("op".into(), JsonVal::Str(self.op.clone()));
        m.insert("capability".into(), JsonVal::Str(self.capability.clone()));
        if let Some(mc) = self.max_calls {
            m.insert("max_calls".into(), JsonVal::Num(mc as f64));
        }
        if let Some(ma) = self.max_arg_bytes {
            m.insert("max_arg_bytes".into(), JsonVal::Num(ma as f64));
        }
        JsonVal::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmHostPolicy {
    pub version: String,
    /// Must be `"deny"` (fail-closed). Unknown or `"allow"` defaults are rejected.
    pub default_action: String,
    pub allow_log: bool,
    pub max_total_host_calls: Option<u64>,
    pub max_steps: u64,
    pub max_memory_bytes: usize,
    pub allowed_ops: Vec<WasmOpRule>,
}

impl Default for WasmHostPolicy {
    fn default() -> Self {
        Self {
            version: WASM_POLICY_VERSION.to_string(),
            default_action: "deny".to_string(),
            allow_log: false,
            max_total_host_calls: Some(64),
            max_steps: VmLimits::DEFAULT_MAX_STEPS,
            max_memory_bytes: VmLimits::DEFAULT_MAX_MEMORY_BYTES,
            allowed_ops: Vec::new(),
        }
    }
}

fn jstr(m: &BTreeMap<String, JsonVal>, key: &str) -> Option<String> {
    match m.get(key) {
        Some(JsonVal::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn jbool(m: &BTreeMap<String, JsonVal>, key: &str) -> Option<bool> {
    match m.get(key) {
        Some(JsonVal::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn ju64(m: &BTreeMap<String, JsonVal>, key: &str) -> Result<Option<u64>, String> {
    match m.get(key) {
        None | Some(JsonVal::Null) => Ok(None),
        Some(JsonVal::Num(n)) if *n >= 0.0 && n.fract() == 0.0 => Ok(Some(*n as u64)),
        _ => Err(format!(
            "WASM policy field '{}' must be a non-negative integer",
            key
        )),
    }
}

impl WasmHostPolicy {
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let parsed = parse_json_str(raw).map_err(|e| format!("Invalid WASM policy JSON: {}", e))?;
        let JsonVal::Obj(m) = parsed else {
            return Err("WASM policy root must be a JSON object".into());
        };
        let version = jstr(&m, "version").unwrap_or_else(|| WASM_POLICY_VERSION.to_string());
        if version != WASM_POLICY_VERSION {
            return Err(format!(
                "Unsupported WASM policy version '{}' (expected '{}')",
                version, WASM_POLICY_VERSION
            ));
        }
        let default_action = jstr(&m, "default_action").unwrap_or_else(|| "deny".to_string());
        if default_action != "deny" {
            return Err(format!(
                "WASM policy default_action must be 'deny' (fail-closed), got '{}'",
                default_action
            ));
        }
        let allow_log = jbool(&m, "allow_log").unwrap_or(false);
        let max_total_host_calls = ju64(&m, "max_total_host_calls")?;
        let max_steps = ju64(&m, "max_steps")?.unwrap_or(VmLimits::DEFAULT_MAX_STEPS);
        if max_steps == 0 {
            return Err("WASM policy 'max_steps' must be >= 1".into());
        }
        let max_memory_bytes = ju64(&m, "max_memory_bytes")?
            .map(|v| v as usize)
            .unwrap_or(VmLimits::DEFAULT_MAX_MEMORY_BYTES);
        if max_memory_bytes < 65_536 {
            return Err(
                "WASM policy 'max_memory_bytes' must be >= 65536 (1 WebAssembly page)".into(),
            );
        }

        let mut allowed_ops = Vec::new();
        if let Some(ops_val) = m.get("allowed_ops") {
            let JsonVal::Arr(arr) = ops_val else {
                return Err("WASM policy 'allowed_ops' must be an array".into());
            };
            for (idx, item) in arr.iter().enumerate() {
                let JsonVal::Obj(om) = item else {
                    return Err(format!("allowed_ops[{}] must be an object", idx));
                };
                let op = jstr(om, "op")
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| format!("allowed_ops[{}] missing non-empty 'op'", idx))?;
                if op == "*" {
                    return Err(
                        "WASM policy rejects bare wildcard '*' in allowed_ops (must scope by namespace e.g. 'kv.*')"
                            .into(),
                    );
                }
                let capability = jstr(om, "capability")
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        format!("allowed_ops[{}] ('{}') missing 'capability'", idx, op)
                    })?;
                let max_calls = ju64(om, "max_calls")?;
                let max_arg_bytes = ju64(om, "max_arg_bytes")?.map(|v| v as usize);
                allowed_ops.push(WasmOpRule {
                    op,
                    capability,
                    max_calls,
                    max_arg_bytes,
                });
            }
        }

        Ok(Self {
            version,
            default_action,
            allow_log,
            max_total_host_calls,
            max_steps,
            max_memory_bytes,
            allowed_ops,
        })
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read WASM policy '{}': {}", path.display(), e))?;
        Self::from_json_str(&raw)
    }

    pub fn to_vm_limits(&self) -> VmLimits {
        VmLimits::unified_budget(self.max_steps, self.max_memory_bytes, None)
    }

    pub fn to_wasm_emit_options(&self, enable_host_imports: bool) -> WasmEmitOptions {
        WasmEmitOptions {
            max_steps: self.max_steps,
            max_memory_bytes: self.max_memory_bytes,
            enable_host_imports,
        }
    }

    pub fn to_canonical_json(&self) -> String {
        let mut m = BTreeMap::new();
        m.insert("version".into(), JsonVal::Str(self.version.clone()));
        m.insert(
            "default_action".into(),
            JsonVal::Str(self.default_action.clone()),
        );
        m.insert("allow_log".into(), JsonVal::Bool(self.allow_log));
        if let Some(mt) = self.max_total_host_calls {
            m.insert("max_total_host_calls".into(), JsonVal::Num(mt as f64));
        }
        m.insert("max_steps".into(), JsonVal::Num(self.max_steps as f64));
        m.insert(
            "max_memory_bytes".into(),
            JsonVal::Num(self.max_memory_bytes as f64),
        );
        m.insert(
            "allowed_ops".into(),
            JsonVal::Arr(self.allowed_ops.iter().map(|r| r.to_json_val()).collect()),
        );
        JsonVal::Obj(m).to_canonical_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmAuditEntry {
    pub seq: u64,
    pub event: String, // "nk_host_log" | "nk_host_call"
    pub op: String,
    pub capability: String,
    pub decision: String, // "allow" | "deny"
    pub reason: String,
    pub arg_bytes: usize,
    pub steps_used: u64,
    pub steps_limit: u64,
    pub memory_limit_bytes: usize,
}

impl WasmAuditEntry {
    pub fn to_json_line(&self) -> String {
        let mut m = BTreeMap::new();
        m.insert("seq".into(), JsonVal::Num(self.seq as f64));
        m.insert("event".into(), JsonVal::Str(self.event.clone()));
        m.insert("op".into(), JsonVal::Str(self.op.clone()));
        m.insert("capability".into(), JsonVal::Str(self.capability.clone()));
        m.insert("decision".into(), JsonVal::Str(self.decision.clone()));
        m.insert("reason".into(), JsonVal::Str(self.reason.clone()));
        m.insert("arg_bytes".into(), JsonVal::Num(self.arg_bytes as f64));
        m.insert("steps_used".into(), JsonVal::Num(self.steps_used as f64));
        m.insert("steps_limit".into(), JsonVal::Num(self.steps_limit as f64));
        m.insert(
            "memory_limit_bytes".into(),
            JsonVal::Num(self.memory_limit_bytes as f64),
        );
        JsonVal::Obj(m).to_canonical_string()
    }
}

/// Fail-closed evaluator for `--wasm-host` imports with structured JSONL audit logging.
#[derive(Debug, Clone)]
pub struct WasmPolicyEvaluator {
    policy: WasmHostPolicy,
    seq: u64,
    total_host_calls: u64,
    op_counts: HashMap<String, u64>,
    audit_log: Vec<WasmAuditEntry>,
}

impl WasmPolicyEvaluator {
    pub fn new(policy: WasmHostPolicy) -> Self {
        Self {
            policy,
            seq: 0,
            total_host_calls: 0,
            op_counts: HashMap::new(),
            audit_log: Vec::new(),
        }
    }

    pub fn policy(&self) -> &WasmHostPolicy {
        &self.policy
    }

    pub fn audit_entries(&self) -> &[WasmAuditEntry] {
        &self.audit_log
    }

    pub fn audit_jsonl(&self) -> String {
        let mut out = String::new();
        for e in &self.audit_log {
            out.push_str(&e.to_json_line());
            out.push('\n');
        }
        out
    }

    pub fn write_audit_log(&self, path: &Path) -> Result<(), String> {
        fs::write(path, self.audit_jsonl())
            .map_err(|e| format!("Failed to write audit log '{}': {}", path.display(), e))
    }

    pub fn check_log(&mut self, msg_bytes: usize, steps_used: u64) -> Result<(), String> {
        self.seq += 1;
        let (decision, reason) = if self.policy.allow_log {
            ("allow", "policy allows nk_host_log")
        } else {
            ("deny", "policy denies nk_host_log (allow_log=false)")
        };
        self.audit_log.push(WasmAuditEntry {
            seq: self.seq,
            event: "nk_host_log".into(),
            op: "host.log".into(),
            capability: "LogCap".into(),
            decision: decision.into(),
            reason: reason.into(),
            arg_bytes: msg_bytes,
            steps_used,
            steps_limit: self.policy.max_steps,
            memory_limit_bytes: self.policy.max_memory_bytes,
        });
        if decision == "allow" {
            Ok(())
        } else {
            Err(format!("WASM_POLICY_DENIED: {}", reason))
        }
    }

    pub fn check_host_call(
        &mut self,
        op: &str,
        arg_bytes: usize,
        steps_used: u64,
    ) -> Result<String, String> {
        self.seq += 1;
        if let Some(max_total) = self.policy.max_total_host_calls
            && self.total_host_calls >= max_total
        {
            let reason = format!(
                "max_total_host_calls exceeded ({}/{})",
                self.total_host_calls, max_total
            );
            self.audit_log.push(WasmAuditEntry {
                seq: self.seq,
                event: "nk_host_call".into(),
                op: op.to_string(),
                capability: "none".into(),
                decision: "deny".into(),
                reason: reason.clone(),
                arg_bytes,
                steps_used,
                steps_limit: self.policy.max_steps,
                memory_limit_bytes: self.policy.max_memory_bytes,
            });
            return Err(format!("WASM_POLICY_DENIED: {}", reason));
        }

        let Some(rule) = self.policy.allowed_ops.iter().find(|r| r.matches(op)) else {
            let reason = format!("op '{}' is not approved in allowed_ops (default deny)", op);
            self.audit_log.push(WasmAuditEntry {
                seq: self.seq,
                event: "nk_host_call".into(),
                op: op.to_string(),
                capability: "none".into(),
                decision: "deny".into(),
                reason: reason.clone(),
                arg_bytes,
                steps_used,
                steps_limit: self.policy.max_steps,
                memory_limit_bytes: self.policy.max_memory_bytes,
            });
            return Err(format!("WASM_POLICY_DENIED: {}", reason));
        };

        let cap = rule.capability.clone();
        let rule_key = rule.op.clone();
        if let Some(max_arg) = rule.max_arg_bytes
            && arg_bytes > max_arg
        {
            let reason = format!(
                "op '{}' arg size {} exceeds max_arg_bytes {}",
                op, arg_bytes, max_arg
            );
            self.audit_log.push(WasmAuditEntry {
                seq: self.seq,
                event: "nk_host_call".into(),
                op: op.to_string(),
                capability: cap,
                decision: "deny".into(),
                reason: reason.clone(),
                arg_bytes,
                steps_used,
                steps_limit: self.policy.max_steps,
                memory_limit_bytes: self.policy.max_memory_bytes,
            });
            return Err(format!("WASM_POLICY_DENIED: {}", reason));
        }

        let current_count = self.op_counts.get(&rule_key).copied().unwrap_or(0);
        if let Some(max_c) = rule.max_calls
            && current_count >= max_c
        {
            let reason = format!(
                "op '{}' exceeded max_calls ({}/{})",
                op, current_count, max_c
            );
            self.audit_log.push(WasmAuditEntry {
                seq: self.seq,
                event: "nk_host_call".into(),
                op: op.to_string(),
                capability: cap,
                decision: "deny".into(),
                reason: reason.clone(),
                arg_bytes,
                steps_used,
                steps_limit: self.policy.max_steps,
                memory_limit_bytes: self.policy.max_memory_bytes,
            });
            return Err(format!("WASM_POLICY_DENIED: {}", reason));
        }

        self.total_host_calls += 1;
        self.op_counts.insert(rule_key, current_count + 1);
        let reason = format!("approved by rule '{}' ({})", rule.op, cap);
        self.audit_log.push(WasmAuditEntry {
            seq: self.seq,
            event: "nk_host_call".into(),
            op: op.to_string(),
            capability: cap.clone(),
            decision: "allow".into(),
            reason,
            arg_bytes,
            steps_used,
            steps_limit: self.policy.max_steps,
            memory_limit_bytes: self.policy.max_memory_bytes,
        });
        Ok(cap)
    }
}

#[derive(Debug, Clone)]
pub struct WasmRunReport {
    pub ok: bool,
    pub return_value: Option<String>,
    pub error: Option<String>,
    pub steps_used: u64,
    pub steps_limit: u64,
    pub heap_ptr: u64,
    pub memory_limit_bytes: u64,
    pub audit_jsonl: String,
}

impl WasmRunReport {
    pub fn to_json(&self) -> String {
        let mut m = BTreeMap::new();
        m.insert("ok".into(), JsonVal::Bool(self.ok));
        if let Some(rv) = &self.return_value {
            m.insert("return_value".into(), JsonVal::Str(rv.clone()));
        }
        if let Some(err) = &self.error {
            m.insert("error".into(), JsonVal::Str(err.clone()));
        }
        m.insert("steps_used".into(), JsonVal::Num(self.steps_used as f64));
        m.insert("steps_limit".into(), JsonVal::Num(self.steps_limit as f64));
        m.insert("heap_ptr".into(), JsonVal::Num(self.heap_ptr as f64));
        m.insert(
            "memory_limit_bytes".into(),
            JsonVal::Num(self.memory_limit_bytes as f64),
        );
        let audit_count = self
            .audit_jsonl
            .lines()
            .filter(|l| !l.trim().is_empty())
            .count();
        m.insert("audit_events".into(), JsonVal::Num(audit_count as f64));
        JsonVal::Obj(m).to_canonical_string()
    }
}

/// Executes a compiled Nokyma `.wasm` module under Node.js `WebAssembly.instantiate`,
/// enforcing the declarative [`WasmHostPolicy`] on `env.nk_host_log` and `env.nk_host_call`
/// and emitting structured JSONL audit records.
pub fn run_wasm_with_policy(
    wasm_path: &Path,
    policy: &WasmHostPolicy,
    fn_name: &str,
    audit_log_path: Option<&Path>,
) -> Result<WasmRunReport, String> {
    let policy_json = policy.to_canonical_json();
    let runner_js = r#"
const fs = require('fs');
const [wasmPath, policyJson, fnName] = process.argv.slice(1);
const policy = JSON.parse(policyJson);
const bytes = fs.readFileSync(wasmPath);
const td = new TextDecoder('utf-8');
const te = new TextEncoder();

let instance = null;
let seq = 0;
let totalHostCalls = 0;
const opCounts = Object.create(null);
const audit = [];

function matchRule(opName) {
  for (const r of (policy.allowed_ops || [])) {
    if (r.op.endsWith('.*')) {
      const pfx = r.op.slice(0, -2);
      if (opName === pfx || opName.startsWith(pfx + '.')) return r;
    } else if (r.op === opName) {
      return r;
    }
  }
  return null;
}

function currentSteps() {
  try { return Number(instance.exports.__nokyma_steps.value); } catch { return 0; }
}

function pushAudit(event, op, capability, decision, reason, argBytes) {
  seq += 1;
  audit.push({
    arg_bytes: argBytes,
    capability,
    decision,
    event,
    memory_limit_bytes: policy.max_memory_bytes,
    op,
    reason,
    seq,
    steps_limit: policy.max_steps,
    steps_used: currentSteps()
  });
}

function readStr(ptr, len) {
  return td.decode(new Uint8Array(instance.exports.memory.buffer, ptr, len));
}

function writeNkStr(s) {
  const encoded = te.encode(s);
  const ptr = instance.exports.__nk_alloc(4 + encoded.length);
  const dv = new DataView(instance.exports.memory.buffer);
  dv.setUint32(ptr, encoded.length, true);
  new Uint8Array(instance.exports.memory.buffer, ptr + 4, encoded.length).set(encoded);
  return ptr;
}

const imports = {
  env: {
    nk_host_log(ptr, len) {
      const msg = readStr(ptr, len);
      if (!policy.allow_log) {
        const reason = 'policy denies nk_host_log (allow_log=false)';
        pushAudit('nk_host_log', 'host.log', 'LogCap', 'deny', reason, len);
        throw new Error('WASM_POLICY_DENIED: ' + reason);
      }
      pushAudit('nk_host_log', 'host.log', 'LogCap', 'allow', 'policy allows nk_host_log', len);
      void msg;
    },
    nk_host_call(opPtr, opLen, argPtr, argLen) {
      const op = readStr(opPtr, opLen);
      const arg = readStr(argPtr, argLen);
      if (policy.max_total_host_calls != null && totalHostCalls >= policy.max_total_host_calls) {
        const reason = `max_total_host_calls exceeded (${totalHostCalls}/${policy.max_total_host_calls})`;
        pushAudit('nk_host_call', op, 'none', 'deny', reason, argLen);
        throw new Error('WASM_POLICY_DENIED: ' + reason);
      }
      const rule = matchRule(op);
      if (!rule) {
        const reason = `op '${op}' is not approved in allowed_ops (default deny)`;
        pushAudit('nk_host_call', op, 'none', 'deny', reason, argLen);
        throw new Error('WASM_POLICY_DENIED: ' + reason);
      }
      if (rule.max_arg_bytes != null && argLen > rule.max_arg_bytes) {
        const reason = `op '${op}' arg size ${argLen} exceeds max_arg_bytes ${rule.max_arg_bytes}`;
        pushAudit('nk_host_call', op, rule.capability, 'deny', reason, argLen);
        throw new Error('WASM_POLICY_DENIED: ' + reason);
      }
      const prev = opCounts[rule.op] || 0;
      if (rule.max_calls != null && prev >= rule.max_calls) {
        const reason = `op '${op}' exceeded max_calls (${prev}/${rule.max_calls})`;
        pushAudit('nk_host_call', op, rule.capability, 'deny', reason, argLen);
        throw new Error('WASM_POLICY_DENIED: ' + reason);
      }
      totalHostCalls += 1;
      opCounts[rule.op] = prev + 1;
      pushAudit('nk_host_call', op, rule.capability, 'allow', `approved by rule '${rule.op}' (${rule.capability})`, argLen);
      return writeNkStr(`${op}:${arg}`);
    }
  }
};

(async () => {
  let ok = false;
  let returnValue = null;
  let error = null;
  try {
    const mod = await WebAssembly.instantiate(bytes, imports);
    instance = mod.instance;
    const fn = instance.exports[fnName];
    if (typeof fn !== 'function') {
      throw new Error(`Exported function '${fnName}' not found`);
    }
    const res = fn();
    ok = true;
    returnValue = res === undefined ? null : String(res);
  } catch (e) {
    ok = false;
    error = e && e.message ? String(e.message) : String(e);
  }
  const exp = instance ? instance.exports : {};
  const out = {
    ok,
    return_value: returnValue,
    error,
    steps_used: exp.__nokyma_steps ? Number(exp.__nokyma_steps.value) : 0,
    steps_limit: exp.__nokyma_max_steps ? Number(exp.__nokyma_max_steps.value) : policy.max_steps,
    heap_ptr: exp.__nokyma_heap_ptr ? Number(exp.__nokyma_heap_ptr.value) : 0,
    memory_limit_bytes: exp.__nokyma_max_memory_bytes ? Number(exp.__nokyma_max_memory_bytes.value) : policy.max_memory_bytes,
    audit
  };
  process.stdout.write(JSON.stringify(out));
})();
"#;

    let output = Command::new("node")
        .arg("-e")
        .arg(runner_js)
        .arg(wasm_path)
        .arg(&policy_json)
        .arg(fn_name)
        .output()
        .map_err(|e| format!("Failed to invoke node WebAssembly host: {}", e))?;

    if !output.status.success() {
        return Err(format!(
            "Node WASM host runner failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed = parse_json_str(&stdout)
        .map_err(|e| format!("Invalid JSON from WASM host runner: {} ({})", e, stdout))?;
    let JsonVal::Obj(m) = parsed else {
        return Err("WASM host runner did not return a JSON object".into());
    };
    let ok = jbool(&m, "ok").unwrap_or(false);
    let return_value = jstr(&m, "return_value");
    let error = jstr(&m, "error");
    let steps_used = ju64(&m, "steps_used")?.unwrap_or(0);
    let steps_limit = ju64(&m, "steps_limit")?.unwrap_or(policy.max_steps);
    let heap_ptr = ju64(&m, "heap_ptr")?.unwrap_or(0);
    let memory_limit_bytes =
        ju64(&m, "memory_limit_bytes")?.unwrap_or(policy.max_memory_bytes as u64);

    let mut audit_jsonl = String::new();
    if let Some(JsonVal::Arr(arr)) = m.get("audit") {
        for item in arr {
            audit_jsonl.push_str(&item.to_canonical_string());
            audit_jsonl.push('\n');
        }
    }
    if let Some(ap) = audit_log_path {
        fs::write(ap, &audit_jsonl)
            .map_err(|e| format!("Failed to write audit log '{}': {}", ap.display(), e))?;
    }

    Ok(WasmRunReport {
        ok,
        return_value,
        error,
        steps_used,
        steps_limit,
        heap_ptr,
        memory_limit_bytes,
        audit_jsonl,
    })
}
