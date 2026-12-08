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

///// Machine-applicable source patch emitted in `--json` diagnostics and LSP quick-fixes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestedFix {
    pub span: Span,
    pub replacement: String,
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

fn infer_suggested_fix(
    code: Option<&str>,
    fallback_message: &str,
    source: Option<&str>,
    span: Option<&Span>,
) -> Option<SuggestedFix> {
    let src = source?;
    let sp = span?;
    // 1. Immutable variable reassignment -> suggest inserting `mut ` after `let `
    if (code == Some("NK1201")
        || fallback_message.contains("inmutable")
        || fallback_message.contains("immutable"))
        && let Some(first_quote) = fallback_message.find('\'')
        && let Some(rest) = fallback_message.get(first_quote + 1..)
        && let Some(end_quote) = rest.find('\'')
    {
        let var_name = &rest[..end_quote];
        let pat = format!("let {}", var_name);
        if let Some(pos) = src.find(&pat) {
            let insert_at = pos + 4; // right after "let "
            return Some(SuggestedFix {
                span: insert_at..insert_at,
                replacement: "mut ".into(),
            });
        }
    }
    // 2. Duplicate symbol collision -> suggest adding `as mod_alias`
    if fallback_message.contains("Colisión de símbolo duplicado")
        && let Some(imp_pos) = src.find("import \"")
        && let Some(line_end) = src[imp_pos..].find('\n')
    {
        let end = imp_pos + line_end;
        return Some(SuggestedFix {
            span: end..end,
            replacement: " as mod_alias".into(),
        });
    }
    // 3. Type mismatch expecting String when Int/Float/Bool was passed -> suggest `to_string(...)`
    if (code == Some("NK1001") || fallback_message.contains("Incompatibilidad de tipos"))
        && (fallback_message.contains("esperaba String")
            || fallback_message.contains("esperaba 'String'")
            || fallback_message.contains("expected String"))
        && (fallback_message.contains("Int")
            || fallback_message.contains("Float")
            || fallback_message.contains("Bool"))
        && let Some(expr_slice) = src.get(sp.start..sp.end)
    {
        let trimmed = expr_slice.trim();
        if !trimmed.is_empty() && !trimmed.contains('\n') && !trimmed.starts_with("to_string(") {
            return Some(SuggestedFix {
                span: sp.clone(),
                replacement: format!("to_string({})", trimmed),
            });
        }
    }
    None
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
        let (line, column, snippet) = match (source, span) {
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
                "{{\"span\":[{},{}],\"replacement\":\"{}\"}}",
                f.span.start,
                f.span.end,
                escape_json(&f.replacement)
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
