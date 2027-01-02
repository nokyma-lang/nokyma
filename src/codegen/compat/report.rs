//! Static application evidence. A successful check alone cannot establish runtime parity.
use super::{BackendTarget, Visit, check_stmts, primitives};
use crate::frontend::{
    ast::Program,
    lexer::{Token, tokenize},
    loader::Origin,
};
use crate::ir::IrModule;
use nokyma_json::escape_json_str as quote;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

fn strings(values: &[String]) -> String {
    values
        .iter()
        .map(|s| quote(s))
        .collect::<Vec<_>>()
        .join(",")
}

// Expressions have no source coordinates in IR. Keep declaration bounds for
// synthesized operations and narrow direct calls using the original token stream.
fn location(origin: &Origin, span: std::ops::Range<usize>, name: &str, item: &str) -> String {
    let (path, text) = origin;
    let file = std::env::current_dir()
        .ok()
        .and_then(|cwd| path.strip_prefix(cwd).ok())
        .unwrap_or(path);
    let mut bounds = span.clone();
    let mut sites = BTreeSet::new();
    if let Some(src) = text.get(span.clone())
        && let Ok(tokens) = tokenize(src)
    {
        let methods: Vec<_> = tokens
            .windows(2)
            .filter_map(|pair| match (&pair[0].token, &pair[1].token) {
                (Token::KwFn, Token::Ident(id)) => Some((id, pair[0].span.start)),
                _ => None,
            })
            .collect();
        if let Some(i) = methods
            .iter()
            .position(|(id, _)| name.ends_with(&format!("__{id}")))
        {
            bounds.start = span.start + methods[i].1;
            if let Some((_, end)) = methods.get(i + 1) {
                bounds.end = span.start + end;
            }
        }
        let needle = item
            .strip_prefix("indirect function call via '")
            .and_then(|s| s.strip_suffix('\''))
            .unwrap_or(item);
        for pair in tokens.windows(2) {
            let start = span.start + pair[0].span.start;
            if bounds.contains(&start)
                && matches!(&pair[0].token,Token::Ident(id) if id==needle)
                && matches!(pair[1].token, Token::LParen)
            {
                sites.insert((start, span.start + pair[0].span.end));
            }
        }
    }
    let kind = if sites.is_empty() {
        sites.insert((bounds.start, bounds.end));
        "declaration"
    } else {
        "callee_tokens"
    };
    let spans = sites
        .iter()
        .map(|(a, b)| format!("[{a},{b}]"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#""file":{},"span_kind":"{kind}","spans":[{spans}]"#,
        quote(&file.to_string_lossy())
    )
}

/// Return JSON and the declared-support check result. Unresolved calls are
/// evidence gaps, separate from explicit backend rejections.
pub fn target_report(
    target: BackendTarget,
    module: &IrModule,
    program: &Program,
    origins: &[Origin],
    indices: &HashMap<String, usize>,
) -> (String, bool) {
    let functions: BTreeMap<_, _> = module
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f))
        .collect();
    let names: HashSet<_> = functions.keys().copied().collect();
    let allowed = primitives(target);
    let roots = if names.contains("main") {
        vec!["main".to_owned()]
    } else {
        functions.keys().map(|n| n.to_string()).collect()
    };
    let mut pending = VecDeque::from(roots.clone());
    let mut parents: BTreeMap<_, Option<String>> =
        roots.iter().map(|n| (n.clone(), None)).collect();
    let mut blockers = BTreeSet::new();
    let mut unknown = BTreeSet::new();
    while let Some(name) = pending.pop_front() {
        let f = functions[name.as_str()];
        let mut locals = f.params.iter().map(|p| p.name.as_str()).collect();
        let mut visit = Visit {
            collect: true,
            ..Visit::default()
        };
        check_stmts(target, &f.body, &names, &mut locals, &allowed, &mut visit)
            .expect("collecting visitor never stops early");
        visit.calls.sort();
        for child in visit.calls {
            if names.contains(child.as_str()) && !parents.contains_key(&child) {
                parents.insert(child.clone(), Some(name.clone()));
                pending.push_back(child);
            }
        }
        let mut path = vec![name.clone()];
        while let Some(parent) = &parents[path.last().unwrap()] {
            path.push(parent.clone());
        }
        path.reverse();
        let record = |code: &str, item: &str| {
            let site = if let Some(&i) = indices.get(&name) {
                location(
                    &origins[i],
                    program.declarations[i].span.clone(),
                    &name,
                    item,
                )
            } else {
                r#""file":null,"span_kind":"generated","spans":[]"#.into()
            };
            format!(
                r#"{{"code":{},"item":{},"path":[{}],{site}}}"#,
                quote(code),
                quote(item),
                strings(&path)
            )
        };
        for call in visit.indirect {
            unknown.insert(record("unresolved", &call));
        }
        if target != BackendTarget::RustEmit || !name.starts_with("__lambda_") {
            for e in visit.errors {
                blockers.insert(record(e.code, &e.item));
            }
        }
    }
    let ok = blockers.is_empty();
    let declared = if !ok {
        "blocked"
    } else if unknown.is_empty() {
        "supported"
    } else {
        "unknown"
    };
    let join = |set: BTreeSet<String>| set.into_iter().collect::<Vec<_>>().join(",");
    (
        format!(
            r#"{{"schema":1,"target":"{}","roots":[{}],"declared_support":"{declared}","link":"not_checked","execution":"not_checked","semantic_parity":"not_checked","blockers":[{}],"unknown_calls":[{}]}}"#,
            target.id(),
            strings(&roots),
            join(blockers),
            join(unknown)
        ),
        ok,
    )
}
