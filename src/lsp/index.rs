//! A request uses one immutable snapshot of open buffers and reachable imports.
//! Symbol identity is the defining URI and identifier token, never its spelling.
use super::*;
use crate::frontend::ast::{Span, TypeExpr};
use crate::mcp::introspect::format_type_expr;
use lexer::{SpannedToken, Token};
use std::collections::{BTreeMap, BTreeSet};

type Project = BTreeMap<String, File>;
struct Symbol {
    token: usize,
    kind: u8,
    detail: String,
    scope: Option<Span>,
    members: Vec<(String, String, u8)>,
}
struct File {
    src: String,
    tokens: Vec<SpannedToken>,
    symbols: Vec<Symbol>,
    parameter_owner: BTreeMap<usize, usize>,
    imports: Vec<(Option<String>, String)>,
}
impl File {
    fn word(&self, i: usize) -> &str {
        self.tokens.get(i).map_or("", |t| &self.src[t.span.clone()])
    }
    fn local(&self, name: &str, at: usize) -> Option<&Symbol> {
        self.symbols
            .iter()
            .filter(|s| {
                self.word(s.token) == name && s.scope.as_ref().is_some_and(|r| r.contains(&at))
            })
            .max_by_key(|s| s.token)
    }
    fn parse(
        src: String,
        uri: &str,
        docs: &HashMap<String, String>,
        pending: &mut Vec<(String, String)>,
    ) -> Option<Self> {
        let mut parser = parser::Parser::new(lexer::tokenize(&src).ok()?);
        parser.bindings = Some(vec![]);
        let program = parser.parse_program().ok()?;
        let mut f = File {
            src,
            tokens: parser.tokens,
            symbols: vec![],
            parameter_owner: BTreeMap::new(),
            imports: vec![],
        };
        for decl in program.declarations {
            let start = f.tokens.partition_point(|t| t.span.start < decl.span.start);
            let end = f.tokens.partition_point(|t| t.span.start < decl.span.end);
            let mut members = vec![];
            let mut params = &[][..];
            let (name, kind) = match &decl.node {
                TopLevelDecl::Import(raw) => {
                    let (path, alias) = raw
                        .split_once(" as ")
                        .map_or((raw.as_str(), None), |(p, a)| (p, Some(a.to_owned())));
                    if let Some((target, text)) = resolve_import_source(uri, path, docs) {
                        pending.push((target.clone(), text));
                        f.imports.push((alias.clone(), target));
                    }
                    if let Some(a) = alias {
                        f.symbols.push(Symbol {
                            token: end - 1,
                            kind: 2,
                            scope: None,
                            detail: format!("module {a}"),
                            members,
                        });
                    }
                    continue;
                }
                TopLevelDecl::Fn(d) => {
                    params = &d.params[..];
                    (&d.name, 12)
                }
                TopLevelDecl::Task(d) => {
                    params = &d.params[..];
                    (&d.name, 12)
                }
                TopLevelDecl::Interface(d) => (&d.name, 11),
                TopLevelDecl::Struct(d) => {
                    for field in &d.fields {
                        members.push((field.name.clone(), format_type_expr(&field.type_expr), 5));
                    }
                    (&d.name, 23)
                }
                TopLevelDecl::Type(d) => {
                    if let TypeExpr::Sum(v) = &d.type_expr {
                        for item in v {
                            members.push((
                                item.name.clone(),
                                format!(
                                    "{}::{}({})",
                                    d.name,
                                    item.name,
                                    item.parameters
                                        .iter()
                                        .map(format_type_expr)
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                ),
                                20,
                            ));
                        }
                    }
                    (&d.name, 10)
                }
                _ => continue,
            };
            let token = (start..end).find(|&i| f.word(i) == name)?;
            let header = (token..end)
                .find(|&i| f.word(i) == "{")
                .map_or(decl.span.end, |i| f.tokens[i].span.start);
            f.symbols.push(Symbol {
                token,
                kind,
                scope: None,
                members,
                detail: f.src[decl.span.start..header].trim().to_owned(),
            });
            let mut next = token + 1;
            for param in params {
                let i = (next..end).find(|&i| f.word(i) == param.name && f.word(i + 1) == ":")?;
                next = i + 1;
                f.parameter_owner.insert(i, token);
                f.symbols.push(Symbol {
                    token: i,
                    kind: 13,
                    scope: Some(f.tokens[i].span.end..decl.span.end),
                    members: vec![],
                    detail: format_type_expr(&param.type_expr),
                });
            }
        }
        for (span, name, ty) in parser.bindings? {
            if name == "_" {
                continue;
            }
            let start = f.tokens.partition_point(|t| t.span.start < span.start);
            let token = start + 1 + usize::from(f.word(start + 1) == "mut");
            if f.word(token) != name {
                return None;
            }
            let mut depth = 0;
            let close = (token..f.tokens.len()).find(|&i| {
                match f.word(i) {
                    "{" => depth += 1,
                    "}" if depth == 0 => return true,
                    "}" => depth -= 1,
                    _ => {}
                }
                false
            })?;
            f.symbols.push(Symbol {
                token,
                kind: 13,
                scope: Some(span.end..f.tokens[close].span.start),
                members: vec![],
                detail: ty.unwrap_or_else(|| "local".into()),
            });
        }
        Some(f)
    }
}

fn visible<'a>(project: &'a Project, uri: &'a str, alias: Option<&str>) -> Vec<&'a str> {
    let mut result = BTreeSet::new();
    let mut pending = if let Some(a) = alias {
        project[uri]
            .imports
            .iter()
            .filter(|(k, _)| k.as_deref() == Some(a))
            .map(|(_, u)| u.as_str())
            .collect()
    } else {
        vec![uri]
    };
    while let Some(u) = pending.pop() {
        if let Some(f) = project.get(u)
            && result.insert(u)
        {
            pending.extend(
                f.imports
                    .iter()
                    .filter(|(k, _)| k.is_none())
                    .map(|(_, u)| u.as_str()),
            );
        }
    }
    result.into_iter().collect()
}

fn resolve<'a>(project: &'a Project, uri: &'a str, i: usize) -> Option<(&'a str, usize)> {
    let f = &project[uri];
    let name = f.word(i);
    if f.symbols.iter().any(|s| s.token == i) {
        return Some((uri, i));
    }
    let prev = f.word(i.wrapping_sub(1));
    // A named argument refers to a parameter in the callee's module.
    // Stop at a struct boundary so field labels cannot become parameter edits.
    if f.word(i + 1) == ":" {
        let mut depth = 0;
        for j in (0..i).rev() {
            match f.word(j) {
                ")" | "]" | "}" => depth += 1,
                "{" | "[" if depth == 0 => return None,
                "(" if depth == 0 => {
                    let callee = j.checked_sub(1)?;
                    if !matches!(f.tokens[callee].token, Token::Ident(_)) {
                        return None;
                    }
                    let (u, owner) = resolve(project, uri, callee)?;
                    let file = &project[u];
                    return file
                        .parameter_owner
                        .iter()
                        .find(|&(token, parent)| *parent == owner && file.word(*token) == name)
                        .map(|(&token, _)| (u, token));
                }
                "(" | "[" | "{" => depth -= 1,
                _ => {}
            }
        }
        return None;
    }
    if prev == "." {
        return None;
    }
    let alias = (prev == "::").then(|| f.word(i.wrapping_sub(2)));
    if f.word(i + 1) == "::"
        && let Some(s) = f
            .symbols
            .iter()
            .find(|s| s.kind == 2 && f.word(s.token) == name)
    {
        return Some((uri, s.token));
    }
    if alias.is_none()
        && let Some(s) = f.local(name, f.tokens[i].span.start)
    {
        return Some((uri, s.token));
    }
    let mut found = None;
    for u in visible(project, uri, alias) {
        let file = &project[u];
        for s in &file.symbols {
            if s.scope.is_none() && file.word(s.token) == name && s.kind != 2 {
                if found.is_some() {
                    return None;
                }
                found = Some((u, s.token));
            }
        }
    }
    found
}

fn complete(project: &Project, uri: &str, at: usize) -> String {
    let f = &project[uri];
    let prefix = f.src[..at].trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let owner = |s: &str| {
        s.rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .unwrap_or("")
            .to_string()
    };
    let path = prefix.strip_suffix("::").map(owner);
    let field = prefix.strip_suffix('.').map(owner);
    let receiver = field
        .as_ref()
        .and_then(|n| f.local(n, at))
        .map(|s| s.detail.as_str());
    let alias = path
        .as_deref()
        .filter(|a| f.imports.iter().any(|(k, _)| k.as_deref() == Some(*a)));
    let mut items = BTreeMap::new();
    let mut add = |name: &str, detail: &str, kind: u8| {
        items.insert(
            name.to_string(),
            format!(
                r#"{{"label":{},"detail":{},"kind":{kind}}}"#,
                escape_json_str(name),
                escape_json_str(detail)
            ),
        );
    };
    if path.is_none() && field.is_none() {
        for cat in collect_stdlib_categories() {
            for fun in cat.functions {
                add(
                    &fun.name,
                    &format!("{} {}", fun.signature, fun.linear_note),
                    3,
                )
            }
        }
    }
    for u in visible(project, uri, alias) {
        let file = &project[u];
        for s in &file.symbols {
            let name = file.word(s.token);
            if s.scope.is_some() || s.kind == 2 && u != uri {
                continue;
            }
            if field.is_some() || path.is_some() && alias.is_none() {
                if receiver.or(path.as_deref()) == Some(name) {
                    for (label, detail, k) in &s.members {
                        if (*k == 5) == field.is_some() {
                            add(label, detail, *k)
                        }
                    }
                }
            } else {
                add(
                    name,
                    &s.detail,
                    match s.kind {
                        12 => 3,
                        2 => 9,
                        23 => 22,
                        11 => 8,
                        _ => 13,
                    },
                );
            }
        }
    }
    if path.is_none() && field.is_none() {
        for s in &f.symbols {
            let name = f.word(s.token);
            if f.local(name, at)
                .is_some_and(|local| local.token == s.token)
            {
                add(name, &s.detail, 6)
            }
        }
    }
    format!("[{}]", items.into_values().collect::<Vec<_>>().join(","))
}

pub(super) fn request(
    method: &str,
    params: Option<&JsonVal>,
    docs: &HashMap<String, String>,
    session: &Session,
) -> Option<String> {
    let p = get_obj(params)?;
    let uri = extract_doc_uri(params).unwrap_or_default();
    let mut pending: Vec<_> = docs.clone().into_iter().collect();
    let mut project = Project::new();
    let mut seen = BTreeSet::new();
    let mut incomplete = false;
    while let Some((u, mut text)) = pending.pop() {
        if !seen.insert(u.clone()) {
            continue;
        }
        if method == "textDocument/completion" && uri == u {
            let at = offset(&text, p.get("position"))?;
            if text[..at].ends_with("::") || text[..at].ends_with('.') {
                text.insert_str(at, "placeholder");
            }
        }
        if let Some(file) = File::parse(text, &u, docs, &mut pending) {
            project.insert(u, file);
        } else {
            incomplete = true
        }
    }
    let mut out = vec![];
    let list = |v: Vec<String>| format!("[{}]", v.join(","));
    if matches!(method, "workspace/symbol" | "textDocument/documentSymbol") {
        let q = get_str(p, "query").unwrap_or("").to_lowercase();
        for (u, f) in &project {
            if method != "workspace/symbol" && u != &uri {
                continue;
            }
            for s in &f.symbols {
                let name = f.word(s.token);
                if s.scope.is_none() && name.to_lowercase().contains(&q) {
                    out.push(format!(
                        r#"{{"name":{},"kind":{},"location":{{"uri":{},"range":{}}}}}"#,
                        escape_json_str(name),
                        s.kind,
                        escape_json_str(u),
                        range(&f.src, f.tokens[s.token].span.clone())
                    ));
                }
            }
        }
        return Some(list(out));
    }
    let file = project.get(&uri)?;
    let at = offset(&file.src, p.get("position"))?;
    if method == "textDocument/completion" {
        return Some(complete(&project, &uri, at));
    }
    let i = file
        .tokens
        .iter()
        .position(|t| t.span.contains(&at) && matches!(t.token, Token::Ident(_)))?;
    let target = resolve(&project, &uri, i)?;
    let def = &project[target.0];
    let symbol = def.symbols.iter().find(|s| s.token == target.1)?;
    if !matches!(symbol.kind, 2 | 12 | 13) {
        return None;
    }
    let name = file.word(i);
    let include = get_obj(p.get("context"))
        .is_some_and(|c| matches!(c.get("includeDeclaration"), Some(JsonVal::Bool(true))));
    let rename = method == "textDocument/rename";
    let new = if rename {
        let new = get_str(p, "newName")?;
        if incomplete
            || matches!(new, "as" | "newtype")
            || !matches!(lexer::tokenize(new).ok()?.as_slice(),[SpannedToken{token:Token::Ident(n),..}] if n==new)
        {
            return None;
        }
        Some(new)
    } else {
        None
    };
    let mut changes = BTreeMap::new();
    let mut replacements = HashMap::new();
    for (u, f) in &project {
        if ((symbol.scope.is_some() && !def.parameter_owner.contains_key(&target.1))
            || symbol.kind == 2)
            && u != target.0
        {
            continue;
        }
        // Interpolations are desugared by the parser, with no individual
        // identifier spans. A caller may use the symbol only in a string.
        let possible_interpolation = f.tokens.iter().any(|t| {
            let Token::StringLit(text) = &t.token else {
                return false;
            };
            text.contains('{')
                && text
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .any(|word| word == name)
        });
        if possible_interpolation
            && (visible(&project, u, None).contains(&target.0)
                || f.imports
                    .iter()
                    .filter_map(|(a, _)| a.as_deref())
                    .any(|a| visible(&project, u, Some(a)).contains(&target.0)))
        {
            return None;
        }
        let mut spans = vec![];
        let before = out.len();
        let mut edits = vec![];
        for (j, t) in f.tokens.iter().enumerate() {
            if !matches!(t.token, Token::Ident(_))
                || f.word(j) != name
                || resolve(&project, u, j) != Some(target)
            {
                continue;
            }
            let r = range(&f.src, t.span.clone());
            if let Some(new) = new {
                spans.push(t.span.clone());
                edits.push(format!(
                    r#"{{"range":{r},"newText":{}}}"#,
                    escape_json_str(new)
                ));
            } else if include || (u.as_str(), j) != target {
                out.push(format!(r#"{{"uri":{},"range":{r}}}"#, escape_json_str(u)));
            }
        }
        if (!edits.is_empty() || out.len() > before)
            && f.tokens.iter().enumerate().any(|(i, _)| {
                matches!(f.word(i), "for" | "=>" | "impl")
                    || f.word(i) == "let" && matches!(f.word(i + 1), "(" | "[")
            })
        {
            return None;
        }
        if !edits.is_empty() {
            // Refuse captures and unmodelled binding constructs rather than emitting partial edits.
            if f.tokens
                .iter()
                .enumerate()
                .any(|(i, _)| Some(f.word(i)) == new)
                || visible(&project, u, None).iter().any(|v| {
                    project[*v]
                        .symbols
                        .iter()
                        .any(|s| s.scope.is_none() && Some(project[*v].word(s.token)) == new)
                })
            {
                return None;
            }
            let mut updated = f.src.clone();
            for span in spans.into_iter().rev() {
                updated.replace_range(span, new?);
            }
            replacements.insert(u.clone(), updated);
            changes.insert(u.as_str(), edits);
        }
    }
    Some(if rename {
        // Check the whole proposed edit in memory, including consumers.
        // Never introduce a compiler error into a previously clean root.
        let original: HashMap<_, _> = project
            .iter()
            .map(|(u, f)| (u.clone(), f.src.clone()))
            .collect();
        let mut updated = original.clone();
        updated.extend(replacements);
        for u in docs.keys() {
            let valid = |snapshot: &HashMap<String, String>| {
                load_lsp_program(true, u, &snapshot[u], snapshot, Lang::En)
                    .is_ok_and(|(program, _)| TypeChecker::new().check_program(&program).is_ok())
            };
            if !valid(&updated) && valid(&original) {
                return None;
            }
        }
        session.edit(changes)
    } else {
        list(out)
    })
}
