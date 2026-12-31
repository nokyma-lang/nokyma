//! Diagnósticos deterministas legibles por humanos y por agentes IA (`--json`).
//!
//! Convierte desplazamientos de bytes (`Span`) a coordenadas exactas `(line, column)` base 1
//! y extrae el fragmento de código fuente afectado.
//!
//! ```rust
//! use nokymac::diagnostics::Diagnostic;
//!
//! let src = "fn main() -> Int {\n    let x: Int = \"texto\"\n    return x\n}";
//! let diag = Diagnostic::error("typecheck", "demo.nk", "Tipo incompatible".into(), Some(src), Some(&(23..43)));
//! assert!(!diag.ok);
//! assert_eq!(diag.line, Some(2));
//! assert!(diag.to_json().contains("\"phase\":\"typecheck\""));
//! ```

use crate::frontend::ast::Span;
use crate::i18n::{self, Lang};

/// Machine-applicable source patch emitted in `--json` diagnostics and LSP quick-fixes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestedFix {
    pub title: String,
    pub applicability: &'static str,
    pub span: Span,
    pub replacement: String,
}

/// Applies a `SuggestedFix` byte-span edit to `source`, returning `None` if bounds are invalid.
pub fn apply_suggested_fix(source: &str, fix: &SuggestedFix) -> Option<String> {
    if fix.span.start > fix.span.end || fix.span.end > source.len() {
        return None;
    }
    if !source.is_char_boundary(fix.span.start) || !source.is_char_boundary(fix.span.end) {
        return None;
    }
    let mut out = String::with_capacity(
        source.len() - (fix.span.end - fix.span.start) + fix.replacement.len(),
    );
    out.push_str(&source[..fix.span.start]);
    out.push_str(&fix.replacement);
    out.push_str(&source[fix.span.end..]);
    Some(out)
}

/// Diagnóstico estructurado emitido por cualquiera de las fases del compilador `nokymac`.
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub ok: bool,
    pub phase: String,
    pub code: Option<String>,
    pub lang: String,
    pub file: String,
    pub message: String,
    pub message_en: String,
    pub help: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub snippet: Option<String>,
    pub suggested_fix: Option<SuggestedFix>,
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let n = b_chars.len();
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr: Vec<usize> = vec![0; n + 1];
    for (i, ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn collect_declared_identifiers(src: &str, include_fns: bool, include_vars: bool) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    let bytes = src.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let is_ident_start = |b: u8| b.is_ascii_alphabetic() || b == b'_';
    let read_ident = |start: usize| -> Option<String> {
        let mut i = start;
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= bytes.len() || !is_ident_start(bytes[i]) {
            return None;
        }
        let s = i;
        while i < bytes.len() && is_ident(bytes[i]) {
            i += 1;
        }
        Some(src[s..i].to_string())
    };

    for line in src.lines() {
        let trimmed = line.trim_start();
        if include_vars && let Some(rest) = trimmed.strip_prefix("let ") {
            let rest = rest.strip_prefix("mut ").unwrap_or(rest);
            let off = trimmed.len() - rest.len();
            if let Some(name) = read_ident(
                line.as_ptr() as usize - src.as_ptr() as usize + (line.len() - trimmed.len()) + off,
            ) && name != "_"
            {
                names.insert(name);
            }
        }
        if include_fns
            && trimmed.starts_with("fn ")
            && let Some(name) = read_ident(
                line.as_ptr() as usize - src.as_ptr() as usize + (line.len() - trimmed.len()) + 3,
            )
        {
            names.insert(name);
        }
        if include_vars
            && let Some(rest) = trimmed.strip_prefix("fn ")
            && let Some(open) = rest.find('(')
            && let Some(close) = rest[open..].find(')')
        {
            let params = &rest[open + 1..open + close];
            for part in params.split(',') {
                if let Some((lhs, _)) = part.split_once(':') {
                    let pname = lhs.split_whitespace().last().unwrap_or("");
                    if !pname.is_empty()
                        && pname.bytes().all(is_ident)
                        && is_ident_start(pname.as_bytes()[0])
                    {
                        names.insert(pname.to_string());
                    }
                }
            }
        }
    }
    if include_fns {
        for sig in crate::stdlib::fixed_signatures() {
            names.insert(sig.name.to_string());
        }
        for name in crate::stdlib::all_builtin_names() {
            names.insert((*name).to_string());
        }
    }
    names.into_iter().collect()
}

fn narrow_expr_span(src: &str, sp: &Span) -> Option<(Span, String)> {
    let raw = src.get(sp.start..sp.end)?;
    let leading_ws = raw.len() - raw.trim_start().len();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let trim_start = sp.start + leading_ws;
    let trim_end = trim_start + trimmed.len();
    if trimmed.starts_with("let ")
        && let Some(eq_rel) = trimmed.find('=')
    {
        let rhs_raw = &trimmed[eq_rel + 1..];
        let rhs_ws = rhs_raw.len() - rhs_raw.trim_start().len();
        let rhs = rhs_raw.trim();
        if !rhs.is_empty() && !rhs.contains('\n') {
            let s = trim_start + eq_rel + 1 + rhs_ws;
            let e = s + rhs.len();
            return Some((s..e, rhs.to_string()));
        }
        return None;
    }
    if let Some(after) = trimmed.strip_prefix("return ") {
        let rhs_ws = after.len() - after.trim_start().len();
        let rhs = after.trim();
        if !rhs.is_empty() && !rhs.contains('\n') {
            let s = trim_start + 7 + rhs_ws;
            let e = s + rhs.len();
            return Some((s..e, rhs.to_string()));
        }
        return None;
    }
    if trimmed.contains('\n') {
        return None;
    }
    Some((trim_start..trim_end, trimmed.to_string()))
}

fn extract_first_quoted(msg: &str) -> Option<&str> {
    let first = msg.find('\'')?;
    let rest = msg.get(first + 1..)?;
    let end = rest.find('\'')?;
    Some(&rest[..end])
}

fn infer_suggested_fix(
    code: Option<&str>,
    fallback_message: &str,
    source: Option<&str>,
    span: Option<&Span>,
) -> Option<SuggestedFix> {
    let src = source?;
    let sp = span?;

    // 0. Top-20 LLM syntax & silent-trap fix-its (Phase 38 #194)
    // 0a. Unused pure call (`map_set(m, ...)`) -> `m = map_set(m, ...)`
    if fallback_message.contains("Unused return value of pure function")
        && let Some(line_slice) = src.get(sp.start..sp.end)
    {
        let trimmed = line_slice.trim();
        if let Some(open) = trimmed.find('(')
            && let Some(rest) = trimmed.get(open + 1..)
        {
            let first_arg = rest
                .split([',', ')'])
                .next()
                .map(|s| s.trim())
                .unwrap_or("");
            if !first_arg.is_empty()
                && first_arg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                let lead_ws = line_slice.len() - line_slice.trim_start().len();
                let ins = sp.start + lead_ws;
                return Some(SuggestedFix {
                    title: format!("Assign immutable result back to '{}'", first_arg),
                    applicability: "machine_applicable",
                    span: ins..ins,
                    replacement: format!("{} = ", first_arg),
                });
            }
        }
    }

    // 0b. JS/Shell `${expr}` in string literal -> Nokyma typed interpolation `{expr}`
    if fallback_message.contains("'${...}'")
        && let Some(slice) = src.get(sp.start..sp.end)
        && let Some(rel) = slice.find("${")
    {
        let pos = sp.start + rel;
        return Some(SuggestedFix {
            title: "Use Nokyma typed string interpolation `\"{expr}\"` instead of `${expr}`".into(),
            applicability: "machine_applicable",
            span: pos..pos + 1,
            replacement: String::new(),
        });
    }

    // 0b2. Exact lexer '!' -> `not` (canonical Decision A: keep `not` strictly, fix `!` deterministically)
    if src.get(sp.start..sp.end) == Some("!") && src.as_bytes().get(sp.end) != Some(&b'=') {
        let replacement = if matches!(src.as_bytes().get(sp.end), Some(b' ' | b'\t')) {
            "not"
        } else {
            "not "
        };
        return Some(SuggestedFix {
            title: "Use Nokyma canonical logical operator `not` instead of `!`".into(),
            applicability: "machine_applicable",
            span: sp.start..sp.end,
            replacement: replacement.into(),
        });
    }

    // 0b3. Single-quoted string literal `'...'` -> double-quoted `"..."`
    if src.get(sp.start..sp.end) == Some("'") {
        let bytes = src.as_bytes();
        let mut i = sp.end;
        let mut escaped = false;
        let mut close_pos = None;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\n' || b == b'\r' {
                break;
            }
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'\'' {
                close_pos = Some(i);
                break;
            }
            i += 1;
        }
        if let Some(close) = close_pos
            && let Some(inner) = src.get(sp.end..close)
        {
            let mut converted = String::with_capacity(inner.len() + 2);
            let mut chars = inner.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    match chars.peek() {
                        Some('\'') => {
                            chars.next();
                            converted.push('\'');
                        }
                        Some(next_c) => {
                            converted.push('\\');
                            converted.push(*next_c);
                            chars.next();
                        }
                        None => converted.push('\\'),
                    }
                } else if c == '"' {
                    converted.push_str("\\\"");
                } else {
                    converted.push(c);
                }
            }
            return Some(SuggestedFix {
                title:
                    "Use double-quoted string literal `\"...\"` instead of single quotes `'...'`"
                        .into(),
                applicability: "machine_applicable",
                span: sp.start..close + 1,
                replacement: format!("\"{}\"", converted),
            });
        }
    }

    // 0b4. Qualified `module::Type`, `module::Struct`, `module::fn` -> flat-scope `Type`/`Struct`/`fn`
    if fallback_message.contains("without a module prefix")
        && let Some(qual) = extract_first_quoted(fallback_message)
        && let Some((_prefix, member)) = qual.split_once("::")
        && !member.is_empty()
        && let Some(slice) = src.get(sp.start..sp.end)
        && let Some(rel) = slice.find(qual)
    {
        let start = sp.start + rel;
        return Some(SuggestedFix {
            title: format!(
                "Remove module prefix `{}` (Nokyma imports symbols flatly into scope)",
                qual
            ),
            applicability: "machine_applicable",
            span: start..start + qual.len(),
            replacement: member.to_string(),
        });
    }

    // 0b5. Direct struct field assignment (`s.field = val` / `xs[i].field = val`) -> `with { field: val }`
    if fallback_message.contains("Cannot assign directly to struct field")
        && let Some(raw) = src.get(sp.start..sp.end)
    {
        let lead_ws = raw.len() - raw.trim_start().len();
        let trimmed = raw.trim();
        if !trimmed.contains('\n')
            && let Some(eq_idx) = trimmed.find('=')
        {
            let prev = trimmed.as_bytes().get(eq_idx.wrapping_sub(1)).copied();
            let next = trimmed.as_bytes().get(eq_idx + 1).copied();
            let is_plain_assign = !matches!(
                prev,
                Some(b'+' | b'-' | b'*' | b'/' | b'!' | b'<' | b'>' | b'=')
            ) && next != Some(b'=');
            if is_plain_assign {
                let lhs = trimmed[..eq_idx].trim();
                let rhs = trimmed[eq_idx + 1..].trim();
                if let Some(dot) = lhs.rfind('.') {
                    let base = lhs[..dot].trim();
                    let field = lhs[dot + 1..].trim();
                    let valid_field = !field.is_empty()
                        && field
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
                    let simple_base = !base.is_empty() && !base.contains('.');
                    if valid_field && simple_base && !rhs.is_empty() {
                        let trim_start = sp.start + lead_ws;
                        let trim_end = trim_start + trimmed.len();
                        return Some(SuggestedFix {
                            title: format!(
                                "Rewrite immutable struct field assignment using `with {{ {}: ... }}`",
                                field
                            ),
                            applicability: "machine_applicable",
                            span: trim_start..trim_end,
                            replacement: format!("{base} = {base} with {{ {field}: {rhs} }}"),
                        });
                    }
                }
            }
        }
    }

    // 0c. Lexer/Parser foreign-language habit fix-its around the error span
    let window_start = sp.start.saturating_sub(2);
    let window_end = (sp.end + 4).min(src.len());
    if let Some(win) = src.get(window_start..window_end) {
        if let Some(rel) = win.find("&&") {
            let p = window_start + rel;
            return Some(SuggestedFix {
                title: "Use Nokyma logical operator `and` instead of `&&`".into(),
                applicability: "machine_applicable",
                span: p..p + 2,
                replacement: "and".into(),
            });
        }
        if let Some(rel) = win.find("||") {
            let p = window_start + rel;
            return Some(SuggestedFix {
                title: "Use Nokyma logical operator `or` instead of `||`".into(),
                applicability: "machine_applicable",
                span: p..p + 2,
                replacement: "or".into(),
            });
        }
        if let Some(rel) = win.find('!') {
            let p = window_start + rel;
            let next_is_eq = src.as_bytes().get(p + 1) == Some(&b'=');
            if !next_is_eq {
                let replacement = if matches!(src.as_bytes().get(p + 1), Some(b' ' | b'\t')) {
                    "not"
                } else {
                    "not "
                };
                return Some(SuggestedFix {
                    title: "Use Nokyma canonical logical operator `not` instead of `!`".into(),
                    applicability: "machine_applicable",
                    span: p..p + 1,
                    replacement: replacement.into(),
                });
            }
        }
        if let Some(rel) = win.find(';') {
            let p = window_start + rel;
            return Some(SuggestedFix {
                title: "Remove unnecessary semicolon `;` (Nokyma is newline-delimited)".into(),
                applicability: "machine_applicable",
                span: p..p + 1,
                replacement: String::new(),
            });
        }
        if let Some(rel) = win.find("++") {
            let p = window_start + rel;
            return Some(SuggestedFix {
                title: "Replace `++` with explicit assignment (`x = x + 1`)".into(),
                applicability: "maybe_incorrect",
                span: p..p + 2,
                replacement: " = /* var */ + 1".into(),
            });
        }
        if let Some(rel) = win.find("+=") {
            let p = window_start + rel;
            return Some(SuggestedFix {
                title: "Replace `+=` with explicit assignment (`x = x + y`)".into(),
                applicability: "maybe_incorrect",
                span: p..p + 2,
                replacement: " = /* var */ +".into(),
            });
        }
        if let Some(rel) = win.find('#') {
            let p = window_start + rel;
            return Some(SuggestedFix {
                title: "Use `//` for comments instead of `#`".into(),
                applicability: "machine_applicable",
                span: p..p + 1,
                replacement: "//".into(),
            });
        }
    }

    // 0d. Foreign angle-bracket generics `List<T>` / `Map<K, V>` -> `List[T]` / `Map[K, V]`
    if fallback_message.contains("found '<'")
        && let Some(tail) = src.get(sp.start..)
        && tail.starts_with('<')
        && let Some(close_rel) = tail.find('>')
    {
        let inner = &tail[1..close_rel];
        if !inner.is_empty() && !inner.contains('\n') && !inner.contains('<') {
            return Some(SuggestedFix {
                title: format!(
                    "Use Nokyma square-bracket generics `[{}]` instead of `<{}>`",
                    inner, inner
                ),
                applicability: "machine_applicable",
                span: sp.start..sp.start + close_rel + 1,
                replacement: format!("[{}]", inner),
            });
        }
    }

    // 0e. Python `.append(...)` on List -> Nokyma `.push(...)`
    if fallback_message.contains("does not implement method 'append'")
        && let Some(line_slice) = src.get(sp.start..sp.end)
        && let Some(rel) = line_slice.find(".append(")
    {
        let pos = sp.start + rel;
        return Some(SuggestedFix {
            title: "Use Nokyma `.push(...)` instead of `.append(...)`".into(),
            applicability: "machine_applicable",
            span: pos..pos + ".append(".len(),
            replacement: ".push(".into(),
        });
    }

    // 1. Immutable variable reassignment / mutation (NK1205) -> insert `mut ` after `let `
    if (code == Some("NK1205")
        || fallback_message.contains("inmutable")
        || fallback_message.contains("immutable"))
        && let Some(var_name) = extract_first_quoted(fallback_message)
    {
        let pat = format!("let {}", var_name);
        let search_end = sp.start.min(src.len());
        let pos_opt = src[..search_end].rfind(&pat).or_else(|| src.find(&pat));
        if let Some(pos) = pos_opt {
            let after_pos = pos + pat.len();
            let valid_boundary = src
                .as_bytes()
                .get(after_pos)
                .map(|b| !b.is_ascii_alphanumeric() && *b != b'_')
                .unwrap_or(true);
            if valid_boundary {
                let insert_at = pos + 4; // right after "let "
                return Some(SuggestedFix {
                    title: format!("Declare '{}' as mutable (`let mut {}`)", var_name, var_name),
                    applicability: "machine_applicable",
                    span: insert_at..insert_at,
                    replacement: "mut ".into(),
                });
            }
        }
    }

    // 2. Duplicate symbol collision -> suggest adding `as mod_alias`
    if fallback_message.contains("Colisión de símbolo duplicado")
        && let Some(imp_pos) = src.find("import \"")
        && let Some(line_end) = src[imp_pos..].find('\n')
    {
        let end = imp_pos + line_end;
        return Some(SuggestedFix {
            title: "Add module alias (`as mod_alias`) to resolve symbol collision".into(),
            applicability: "maybe_incorrect",
            span: end..end,
            replacement: " as mod_alias".into(),
        });
    }

    // 3. Type mismatches (NK1001): String <-> Int/Float/Bool and Float <-> Int conversions
    if code == Some("NK1001") || fallback_message.contains("Incompatibilidad de tipos") {
        let expect_str = fallback_message.contains("Esperado: String")
            || fallback_message.contains("esperaba String")
            || fallback_message.contains("esperaba 'String'")
            || fallback_message.contains("expected String");
        let expect_float = fallback_message.contains("Esperado: Float")
            || fallback_message.contains("esperaba Float")
            || fallback_message.contains("expected Float");
        let expect_int = fallback_message.contains("Esperado: Int")
            || fallback_message.contains("esperaba Int")
            || fallback_message.contains("expected Int");
        let found_int = fallback_message.contains("Encontrado: Int")
            || (!expect_int && fallback_message.contains("Int"));
        let found_float = fallback_message.contains("Encontrado: Float")
            || (!expect_float && fallback_message.contains("Float"));
        let found_bool =
            fallback_message.contains("Encontrado: Bool") || fallback_message.contains("Bool");

        let wrapper = if expect_str && (found_int || found_float || found_bool) {
            Some("to_string")
        } else if expect_float && found_int {
            Some("to_float")
        } else if expect_int && found_float {
            Some("to_int")
        } else {
            None
        };

        if let Some(wrap_fn) = wrapper
            && let Some((target_span, expr_text)) = narrow_expr_span(src, sp)
            && !expr_text.starts_with(&format!("{}(", wrap_fn))
        {
            return Some(SuggestedFix {
                title: format!("Convert expression using `{}(...)`", wrap_fn),
                applicability: "machine_applicable",
                span: target_span,
                replacement: format!("{}({})", wrap_fn, expr_text),
            });
        }
    }

    // 4. Unknown variable or function typo (NK1002 / NK1003) -> synonym table (MachineApplicable) then Levenshtein (<= 2)
    let is_undef_var = code == Some("NK1002") || fallback_message.contains("Variable no declarada");
    let is_undef_fn = code == Some("NK1003")
        || fallback_message.contains("Función no declarada")
        || fallback_message.contains("Function not declared");
    if (is_undef_var || is_undef_fn)
        && let Some(bad_name) = extract_first_quoted(fallback_message)
        && bad_name.len() >= 2
        && let Some(slice) = src.get(sp.start..sp.end)
        && let Some(rel) = slice.find(bad_name)
    {
        if is_undef_fn && let Some(canonical) = lookup_stdlib_synonym(bad_name) {
            let repl_start = sp.start + rel;
            let repl_end = repl_start + bad_name.len();
            return Some(SuggestedFix {
                title: format!("Replace '{}' with Nokyma stdlib '{}'", bad_name, canonical),
                applicability: "machine_applicable",
                span: repl_start..repl_end,
                replacement: canonical.to_string(),
            });
        }
        let candidates = collect_declared_identifiers(src, is_undef_fn, is_undef_var);
        let mut best: Vec<(&str, usize)> = candidates
            .iter()
            .filter(|c| c.as_str() != bad_name)
            .filter_map(|c| {
                let d = levenshtein(bad_name, c);
                let max_d = if bad_name.len() <= 3 { 1 } else { 2 };
                (d > 0 && d <= max_d).then_some((c.as_str(), d))
            })
            .collect();
        best.sort_by_key(|&(_, d)| d);
        if let Some(&(cand, dist)) = best.first() {
            let unique_best = best.get(1).map(|&(_, d2)| d2 > dist).unwrap_or(true);
            let repl_start = sp.start + rel;
            let repl_end = repl_start + bad_name.len();
            return Some(SuggestedFix {
                title: format!("Replace unknown identifier '{}' with '{}'", bad_name, cand),
                applicability: if dist == 1 && unique_best {
                    "machine_applicable"
                } else {
                    "maybe_incorrect"
                },
                span: repl_start..repl_end,
                replacement: cand.to_string(),
            });
        }
    }

    None
}

fn lookup_stdlib_synonym(name: &str) -> Option<&'static str> {
    match name {
        "sort" | "sorted" => Some("list_sort"),
        "reverse" | "reversed" => Some("list_reverse"),
        "dedup" | "unique_items" => Some("list_dedup"),
        "range" => Some("list_range"),
        "concat" => Some("list_concat"),
        "slice" => Some("list_slice"),
        "join" => Some("str_join"),
        "split" => Some("str_split"),
        "trim" | "strip" => Some("str_trim"),
        "trim_start" | "lstrip" | "trimLeft" => Some("str_trim_start"),
        "trim_end" | "rstrip" | "trimRight" => Some("str_trim_end"),
        "replace" => Some("str_replace"),
        "upper" | "to_upper" | "toUpperCase" | "uppercase" => Some("str_to_upper"),
        "lower" | "to_lower" | "toLowerCase" | "lowercase" => Some("str_to_lower"),
        "starts_with" | "startsWith" => Some("str_starts_with"),
        "ends_with" | "endsWith" => Some("str_ends_with"),
        "contains" | "includes" => Some("str_contains"),
        "index_of" | "indexOf" => Some("str_index_of"),
        "repeat" => Some("str_repeat"),
        "lines" => Some("str_lines"),
        "chars" => Some("str_chars"),
        "atoi" | "int_parse" | "parseInt" => Some("parse_int"),
        "atof" | "float_parse" | "parseFloat" => Some("parse_float"),
        "bool_parse" | "parseBool" => Some("parse_bool"),
        "uuid" | "uuid4" | "new_uuid" => Some("uuid_v4"),
        "json_dumps" | "json_marshal" => Some("json_encode"),
        "json_loads" | "json_unmarshal" => Some("json_decode"),
        "b64_encode" => Some("base64_encode"),
        "b64_decode" | "base64_decode" => Some("base64_decode_try"),
        "hex_decode" => Some("hex_decode_try"),
        "urlencode" => Some("url_encode"),
        "urldecode" => Some("url_decode"),
        _ => None,
    }
}

impl Diagnostic {
    pub fn ok(file: &str, message: &str) -> Self {
        Self::ok_with_lang(file, message, Lang::En)
    }

    pub fn ok_with_lang(file: &str, message: &str, lang: Lang) -> Self {
        Self {
            ok: true,
            phase: "ok".into(),
            code: None,
            lang: lang.tag().into(),
            file: file.into(),
            message: message.into(),
            message_en: message.into(),
            help: None,
            line: None,
            column: None,
            snippet: None,
            suggested_fix: None,
        }
    }

    pub fn error(
        phase: &str,
        file: &str,
        message: String,
        source: Option<&str>,
        span: Option<&Span>,
    ) -> Self {
        Self::error_localized(
            phase,
            file,
            None,
            &[],
            message,
            None,
            Lang::En,
            source,
            span,
        )
    }

    /// Builds a localized diagnostic with a stable `NKxxxx` code, English fallback, and help text.
    #[allow(clippy::too_many_arguments)]
    pub fn error_localized(
        phase: &str,
        file: &str,
        code: Option<&str>,
        args: &[String],
        fallback_message: String,
        explicit_help: Option<String>,
        lang: Lang,
        source: Option<&str>,
        span: Option<&Span>,
    ) -> Self {
        let refined_span = match (source, span) {
            (Some(src), Some(sp)) => Some(refine_error_span(src, sp, args, &fallback_message)),
            _ => span.cloned(),
        };
        let (line, column, snippet) = match (source, refined_span.as_ref()) {
            (Some(src), Some(sp)) => {
                let (l, c, snip) = span_to_location(src, sp);
                (Some(l), Some(c), Some(snip))
            }
            _ => (None, None, None),
        };
        let suggested_fix = infer_suggested_fix(code, &fallback_message, source, span);
        let (message, message_en, help) = if let Some(c) = code {
            let m = i18n::render(c, args, lang);
            let m_en = i18n::render(c, args, Lang::En);
            let h = explicit_help.or_else(|| i18n::help(c, args, lang));
            (m, m_en, h)
        } else {
            (fallback_message.clone(), fallback_message, explicit_help)
        };
        Self {
            ok: false,
            phase: phase.into(),
            code: code.map(|s| s.to_string()),
            lang: lang.tag().into(),
            file: file.into(),
            message,
            message_en,
            help,
            line,
            column,
            snippet,
            suggested_fix,
        }
    }

    /// Formato legible para humanos con archivo:línea:columna y puntero visual.
    pub fn format_human(&self) -> String {
        if self.ok {
            return format!("✅ {}", self.message);
        }

        let loc = match (self.line, self.column) {
            (Some(l), Some(c)) => format!("{}:{}:{}", self.file, l, c),
            _ => self.file.clone(),
        };
        let code_tag = match &self.code {
            Some(c) => format!("[{}:{}] ", self.phase, c),
            None => format!("[{}] ", self.phase),
        };

        let mut out = format!("❌ {}{} — {}", code_tag, loc, self.message);
        if let (Some(snip), Some(col)) = (&self.snippet, self.column) {
            let caret_pad = " ".repeat(col.saturating_sub(1));
            out.push_str(&format!("\n  |\n  | {}\n  | {}^", snip, caret_pad));
        }
        if let Some(h) = &self.help {
            out.push_str(&format!("\n  = help: {}", h));
        }
        if let Some(f) = &self.suggested_fix {
            out.push_str(&format!("\n  = fix ({}): {}", f.applicability, f.title));
        }
        out
    }

    /// Formato JSON determinista (AI-Ready) sin dependencias externas.
    pub fn to_json(&self) -> String {
        let code_json = match &self.code {
            Some(c) => format!("\"{}\"", escape_json(c)),
            None => "null".into(),
        };
        let help_json = match &self.help {
            Some(h) => format!("\"{}\"", escape_json(h)),
            None => "null".into(),
        };
        let line_json = self
            .line
            .map(|l| l.to_string())
            .unwrap_or_else(|| "null".into());
        let col_json = self
            .column
            .map(|c| c.to_string())
            .unwrap_or_else(|| "null".into());
        let snippet_json = match &self.snippet {
            Some(s) => format!("\"{}\"", escape_json(s)),
            None => "null".into(),
        };
        let fix_json = match &self.suggested_fix {
            Some(f) => format!(
                "{{\"span\":[{},{}],\"replacement\":\"{}\",\"title\":\"{}\",\"applicability\":\"{}\"}}",
                f.span.start,
                f.span.end,
                escape_json(&f.replacement),
                escape_json(&f.title),
                escape_json(f.applicability),
            ),
            None => "null".into(),
        };

        format!(
            "{{\"ok\":{},\"phase\":\"{}\",\"code\":{},\"lang\":\"{}\",\"file\":\"{}\",\"message\":\"{}\",\"message_en\":\"{}\",\"help\":{},\"line\":{},\"column\":{},\"snippet\":{},\"suggested_fix\":{}}}",
            self.ok,
            escape_json(&self.phase),
            code_json,
            escape_json(&self.lang),
            escape_json(&self.file),
            escape_json(&self.message),
            escape_json(&self.message_en),
            help_json,
            line_json,
            col_json,
            snippet_json,
            fix_json,
        )
    }
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Refines a coarse statement span to the exact offending identifier/token when possible.
fn refine_error_span(source: &str, sp: &Span, args: &[String], fallback_message: &str) -> Span {
    let start = sp.start.min(source.len());
    let end = sp.end.min(source.len());
    if start >= end {
        return sp.clone();
    }
    let Some(slice) = source.get(start..end) else {
        return sp.clone();
    };
    let needle = args
        .first()
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty() && s.len() <= 64 && !s.contains(' '))
        .or_else(|| {
            extract_first_quoted(fallback_message)
                .filter(|s| !s.is_empty() && s.len() <= 64 && !s.contains(' '))
        });
    let Some(needle) = needle else {
        return sp.clone();
    };

    // For `let x = ...` or `let mut x = ...`, prefer searching after `=` when the error is not about the LHS binding itself.
    let search_offset = if (slice.trim_start().starts_with("let ")
        || slice.trim_start().starts_with("let\t"))
        && let Some(eq_idx) = slice.find('=')
        && !fallback_message.contains("redefin")
        && !fallback_message.contains("inmutab")
    {
        eq_idx + 1
    } else {
        0
    };

    let bytes = slice.as_bytes();
    let needle_bytes = needle.as_bytes();
    let mut pos = search_offset;
    while pos + needle_bytes.len() <= bytes.len() {
        if &bytes[pos..pos + needle_bytes.len()] == needle_bytes {
            let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
            let right_ok = pos + needle_bytes.len() == bytes.len()
                || !is_ident_byte(bytes[pos + needle_bytes.len()]);
            if left_ok && right_ok {
                return (start + pos)..(start + pos + needle_bytes.len());
            }
        }
        pos += 1;
    }
    sp.clone()
}

/// Convierte un rango de bytes (`Span`) a `(línea 1-based, columna 1-based, línea de texto)`.
pub fn span_to_location(source: &str, span: &Span) -> (usize, usize, String) {
    let mut offset = span.start.min(source.len());
    while offset > 0 && !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let mut line = 1usize;
    let mut line_start = 0usize;

    for (idx, ch) in source.char_indices() {
        if idx >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            line_start = idx + 1;
        }
    }

    let col = source[line_start..offset].chars().count() + 1;
    let line_end = source[line_start..]
        .find('\n')
        .map(|rel| line_start + rel)
        .unwrap_or(source.len());
    let snippet = source[line_start..line_end]
        .trim_end_matches('\r')
        .to_string();

    (line, col, snippet)
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
