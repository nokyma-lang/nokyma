//! Canonical deterministic source formatter for Nokyma (`nokymac fmt`).
//!
//! Converts any valid `.nk` AST back into canonical source code with zero configuration
//! options, guaranteeing idempotency (`format(format(x)) == format(x)`) and preserving
//! `///` documentation comments.

use crate::frontend::ast::*;
use crate::frontend::{lexer, parser};
use std::fs;
use std::path::{Path, PathBuf};

/// Summary returned by [`format_path`].
#[derive(Debug, Clone)]
pub struct FmtReport {
    pub files_checked: usize,
    pub files_changed: Vec<PathBuf>,
}

/// Formats a Nokyma source string canonically.
pub fn format_source(source: &str) -> Result<String, String> {
    let tokens = lexer::tokenize(source)
        .map_err(|(m, span)| format!("Lex error at {}..{}: {}", span.start, span.end, m))?;
    let program = parser::Parser::new(tokens).parse_program().map_err(|e| {
        format!(
            "Parse error at {}..{}: {}",
            e.span.start, e.span.end, e.message
        )
    })?;
    Ok(format_program(&program))
}

/// Formats a parsed [`Program`] into canonical `.nk` source.
pub fn format_program(program: &Program) -> String {
    let mut f = Formatter::new();
    f.fmt_program(program);
    f.out
}

/// Recursively formats (or checks formatting of) a `.nk` file or directory.
pub fn format_path(path: &Path, check_only: bool) -> Result<FmtReport, String> {
    let mut files = Vec::new();
    collect_nk_files(path, &mut files)?;
    files.sort();

    let mut report = FmtReport {
        files_checked: files.len(),
        files_changed: Vec::new(),
    };

    for file in files {
        let original = fs::read_to_string(&file)
            .map_err(|e| format!("Could not read '{}': {}", file.display(), e))?;
        let formatted =
            format_source(&original).map_err(|e| format!("{}: {}", file.display(), e))?;
        if formatted != original {
            report.files_changed.push(file.clone());
            if !check_only {
                fs::write(&file, formatted)
                    .map_err(|e| format!("Could not write '{}': {}", file.display(), e))?;
            }
        }
    }

    Ok(report)
}

fn collect_nk_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("nk") {
            out.push(path.to_path_buf());
        }
        return Ok(());
    }
    let entries = fs::read_dir(path)
        .map_err(|e| format!("Could not read directory '{}': {}", path.display(), e))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_nk_files(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("nk") {
            out.push(p);
        }
    }
    Ok(())
}

struct Formatter {
    out: String,
    indent: usize,
}

impl Formatter {
    fn new() -> Self {
        Self {
            out: String::with_capacity(4096),
            indent: 0,
        }
    }

    fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn write_docs(&mut self, docs: &[String]) {
        for line in docs {
            self.write_indent();
            if line.is_empty() {
                self.out.push_str("///\n");
            } else {
                self.out.push_str("/// ");
                self.out.push_str(line);
                self.out.push('\n');
            }
        }
    }

    fn fmt_program(&mut self, prog: &Program) {
        let mut prev_was_import = false;
        for (i, decl) in prog.declarations.iter().enumerate() {
            let is_import = matches!(&decl.node, TopLevelDecl::Import(_));
            if i > 0 && !(prev_was_import && is_import) {
                self.out.push('\n');
            }
            self.fmt_top_level(&decl.node);
            prev_was_import = is_import;
        }
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn fmt_top_level(&mut self, decl: &TopLevelDecl) {
        match decl {
            TopLevelDecl::Import(raw) => {
                self.out.push_str("import ");
                if let Some((path, alias)) = raw.split_once(" as ") {
                    self.fmt_string_lit(path.trim());
                    self.out.push_str(" as ");
                    self.out.push_str(alias.trim());
                } else {
                    self.fmt_string_lit(raw);
                }
                self.out.push('\n');
            }
            TopLevelDecl::Interface(iface) => {
                self.write_docs(&iface.docs);
                self.out.push_str("interface ");
                self.out.push_str(&iface.name);
                self.out.push_str(" {\n");
                self.indent += 1;
                for (i, m) in iface.methods.iter().enumerate() {
                    if i > 0 {
                        self.out.push('\n');
                    }
                    self.write_docs(&m.docs);
                    self.write_indent();
                    self.out.push_str("fn ");
                    self.out.push_str(&m.name);
                    self.fmt_params(&m.params);
                    if let Some(rt) = &m.return_type {
                        self.out.push_str(" -> ");
                        self.fmt_type(rt);
                    }
                    self.out.push('\n');
                    self.indent += 1;
                    for c in &m.contracts {
                        self.write_indent();
                        self.fmt_contract(c);
                        self.out.push('\n');
                    }
                    self.indent -= 1;
                }
                self.indent -= 1;
                self.out.push_str("}\n");
            }
            TopLevelDecl::Impl(imp) => {
                self.write_docs(&imp.docs);
                self.out.push_str("impl ");
                if let Some(iface) = &imp.interface_name {
                    self.out.push_str(iface);
                    self.out.push_str(" for ");
                }
                self.out.push_str(&imp.target_type);
                self.out.push_str(" {\n");
                self.indent += 1;
                for (i, m) in imp.methods.iter().enumerate() {
                    if i > 0 {
                        self.out.push('\n');
                    }
                    self.fmt_fn(m);
                }
                self.indent -= 1;
                self.out.push_str("}\n");
            }
            TopLevelDecl::Struct(s) => {
                self.write_docs(&s.docs);
                if s.is_newtype
                    && let Some(inner) = s.fields.first()
                {
                    self.out.push_str("newtype ");
                    self.out.push_str(&s.name);
                    if !s.generics.is_empty() {
                        self.out.push('[');
                        self.out.push_str(&s.generics.join(", "));
                        self.out.push(']');
                    }
                    self.out.push_str(" = ");
                    self.fmt_type(&inner.type_expr);
                    self.out.push('\n');
                    return;
                }
                self.out.push_str("struct ");
                self.out.push_str(&s.name);
                if !s.generics.is_empty() {
                    self.out.push('[');
                    self.out.push_str(&s.generics.join(", "));
                    self.out.push(']');
                }
                if s.fields.is_empty() {
                    self.out.push_str(" {}\n");
                } else {
                    self.out.push_str(" {\n");
                    self.indent += 1;
                    for (i, f) in s.fields.iter().enumerate() {
                        self.write_indent();
                        self.out.push_str(&f.name);
                        self.out.push_str(": ");
                        self.fmt_type(&f.type_expr);
                        if let Some(ref c) = f.constraint {
                            self.out.push_str(" where ");
                            self.fmt_expr(c, 0);
                        }
                        if i + 1 < s.fields.len() {
                            self.out.push(',');
                        }
                        self.out.push('\n');
                    }
                    self.indent -= 1;
                    self.out.push_str("}\n");
                }
            }
            TopLevelDecl::Type(t) => {
                self.write_docs(&t.docs);
                self.out.push_str("type ");
                self.out.push_str(&t.name);
                if !t.generics.is_empty() {
                    self.out.push('[');
                    self.out.push_str(&t.generics.join(", "));
                    self.out.push(']');
                }
                self.out.push_str(" = ");
                self.fmt_type(&t.type_expr);
                if let Some(refinement) = &t.refinement {
                    self.out.push_str(" where ");
                    self.fmt_expr(refinement, 0);
                }
                self.out.push('\n');
            }
            TopLevelDecl::Fn(f) => self.fmt_fn(f),
            TopLevelDecl::Task(t) => {
                self.write_docs(&t.docs);
                self.write_indent();
                self.out.push_str("task ");
                self.out.push_str(&t.name);
                self.fmt_params(&t.params);
                self.out.push(' ');
                self.fmt_block(&t.body);
                self.out.push('\n');
            }
            TopLevelDecl::Test(t) => {
                self.write_docs(&t.docs);
                self.write_indent();
                self.out.push_str("test ");
                self.fmt_string_lit(&t.name);
                self.out.push(' ');
                self.fmt_block(&t.body);
                self.out.push('\n');
            }
        }
    }

    fn fmt_fn(&mut self, f: &FnDecl) {
        self.write_docs(&f.docs);
        self.write_indent();
        self.out.push_str("fn ");
        self.out.push_str(&f.name);
        if !f.generics.is_empty() {
            self.out.push('[');
            let parts: Vec<String> = f
                .generics
                .iter()
                .map(|g| {
                    if let Some((_, bs)) = f.generic_bounds.iter().find(|(gp, _)| gp == g)
                        && !bs.is_empty()
                    {
                        format!("{}: {}", g, bs.join(" + "))
                    } else {
                        g.clone()
                    }
                })
                .collect();
            self.out.push_str(&parts.join(", "));
            self.out.push(']');
        }
        self.fmt_params(&f.params);
        if let Some(rt) = &f.return_type {
            self.out.push_str(" -> ");
            self.fmt_type(rt);
        }
        if !f.contracts.is_empty() {
            self.out.push('\n');
            self.indent += 1;
            for c in &f.contracts {
                self.write_indent();
                self.fmt_contract(c);
                self.out.push('\n');
            }
            self.indent -= 1;
            self.write_indent();
        } else {
            self.out.push(' ');
        }
        self.fmt_block(&f.body);
        self.out.push('\n');
    }

    fn fmt_params(&mut self, params: &[Param]) {
        self.out.push('(');
        for (i, p) in params.iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            self.out.push_str(&p.name);
            self.out.push_str(": ");
            let type_has_qual = matches!(
                &p.type_expr,
                TypeExpr::Simple {
                    qualifier: Some(_),
                    ..
                }
            );
            if let Some(q) = &p.qualifier
                && !type_has_qual
            {
                self.fmt_qualifier(q);
                self.out.push(' ');
            }
            self.fmt_type(&p.type_expr);
            if let Some(def) = &p.default_value {
                self.out.push_str(" = ");
                self.fmt_expr(def, 0);
            }
        }
        self.out.push(')');
    }

    fn fmt_qualifier(&mut self, q: &LinearQualifier) {
        match q {
            LinearQualifier::Unique => self.out.push_str("unique"),
            LinearQualifier::Borrow => self.out.push_str("borrow"),
            LinearQualifier::MutableBorrow => self.out.push_str("borrow mut"),
        }
    }

    fn fmt_contract(&mut self, c: &ContractClause) {
        match c {
            ContractClause::Requires(e) => {
                self.out.push_str("requires ");
                self.fmt_expr(e, 0);
            }
            ContractClause::Ensures(e) => {
                self.out.push_str("ensures ");
                self.fmt_expr(e, 0);
            }
        }
    }

    fn fmt_type(&mut self, ty: &TypeExpr) {
        match ty {
            TypeExpr::Simple {
                qualifier,
                name,
                generics,
            } => {
                if let Some(q) = qualifier {
                    self.fmt_qualifier(q);
                    self.out.push(' ');
                }
                if name == "Tuple" && !generics.is_empty() {
                    self.out.push('(');
                    for (i, g) in generics.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str(", ");
                        }
                        self.fmt_type(g);
                    }
                    self.out.push(')');
                    return;
                }
                self.out.push_str(name);
                if !generics.is_empty() {
                    self.out.push('[');
                    for (i, g) in generics.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str(", ");
                        }
                        self.fmt_type(g);
                    }
                    self.out.push(']');
                }
            }
            TypeExpr::Sum(variants) => {
                for (i, v) in variants.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(" | ");
                    }
                    self.out.push_str(&v.name);
                    if !v.parameters.is_empty() {
                        self.out.push('(');
                        for (j, p) in v.parameters.iter().enumerate() {
                            if j > 0 {
                                self.out.push_str(", ");
                            }
                            self.fmt_type(p);
                        }
                        self.out.push(')');
                    }
                }
            }
            TypeExpr::Product(fields) => {
                self.out.push_str("{ ");
                for (i, f) in fields.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.out.push_str(&f.name);
                    self.out.push_str(": ");
                    self.fmt_type(&f.type_expr);
                }
                self.out.push_str(" }");
            }
            TypeExpr::Channel(inner) => {
                self.out.push_str("Channel[");
                self.fmt_type(inner);
                self.out.push(']');
            }
            TypeExpr::Fn { params, ret } => {
                self.out.push_str("Fn(");
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.fmt_type(p);
                }
                self.out.push_str(") -> ");
                self.fmt_type(ret);
            }
        }
    }

    fn fmt_block(&mut self, block: &Block) {
        if block.statements.is_empty() {
            self.out.push_str("{}");
            return;
        }
        self.out.push_str("{\n");
        self.indent += 1;
        for stmt in &block.statements {
            self.write_indent();
            self.fmt_stmt(&stmt.node);
            self.out.push('\n');
        }
        self.indent -= 1;
        self.write_indent();
        self.out.push('}');
    }

    fn fmt_stmt(&mut self, stmt: &Statement) {
        match stmt {
            Statement::Let {
                name,
                mutable,
                type_expr,
                value,
            } => {
                self.out.push_str("let ");
                if *mutable {
                    self.out.push_str("mut ");
                }
                self.out.push_str(name);
                if let Some(ty) = type_expr {
                    self.out.push_str(": ");
                    self.fmt_type(ty);
                }
                self.out.push_str(" = ");
                self.fmt_expr(value, 0);
            }
            Statement::LetTuple {
                names,
                mutable,
                type_expr,
                value,
            } => {
                self.out.push_str("let ");
                if *mutable {
                    self.out.push_str("mut ");
                }
                self.out.push('(');
                self.out.push_str(&names.join(", "));
                self.out.push(')');
                if let Some(ty) = type_expr {
                    self.out.push_str(": ");
                    self.fmt_type(ty);
                }
                self.out.push_str(" = ");
                self.fmt_expr(value, 0);
            }
            Statement::Assignment { target, value } => {
                self.out.push_str(target);
                self.out.push_str(" = ");
                self.fmt_expr(value, 0);
            }
            Statement::IndexAssignment {
                target,
                index,
                value,
            } => {
                self.out.push_str(target);
                self.out.push('[');
                self.fmt_expr(index, 0);
                self.out.push_str("] = ");
                self.fmt_expr(value, 0);
            }
            Statement::While { condition, body } => {
                self.out.push_str("while ");
                self.fmt_expr(condition, 0);
                self.out.push(' ');
                self.fmt_block(body);
            }
            Statement::For {
                pattern,
                iter,
                body,
            } => {
                self.out.push_str("for ");
                match pattern {
                    ForPattern::Ident(n) => self.out.push_str(n),
                    ForPattern::Tuple(k, v) => {
                        self.out.push('(');
                        self.out.push_str(k);
                        self.out.push_str(", ");
                        self.out.push_str(v);
                        self.out.push(')');
                    }
                }
                self.out.push_str(" in ");
                match iter {
                    ForIter::Expr(e) => self.fmt_expr(e, 0),
                    ForIter::Range {
                        start,
                        end,
                        inclusive,
                    } => {
                        self.fmt_expr(start, 0);
                        self.out.push_str(if *inclusive { "..=" } else { ".." });
                        self.fmt_expr(end, 0);
                    }
                }
                self.out.push(' ');
                self.fmt_block(body);
            }
            Statement::Break => self.out.push_str("break"),
            Statement::Continue => self.out.push_str("continue"),
            Statement::Expr(e) => self.fmt_expr(e, 0),
            Statement::Sync(b) => {
                self.out.push_str("sync ");
                self.fmt_block(b);
            }
            Statement::Return(None) => self.out.push_str("return"),
            Statement::Return(Some(e)) => {
                self.out.push_str("return ");
                self.fmt_expr(e, 0);
            }
            Statement::Spawn(e) => {
                self.out.push_str("spawn ");
                self.fmt_expr(e, 0);
            }
        }
    }

    fn prec(op: &BinaryOp) -> u8 {
        match op {
            BinaryOp::Or => 2,
            BinaryOp::And => 3,
            BinaryOp::Eq | BinaryOp::Neq => 4,
            BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte => 5,
            BinaryOp::Add | BinaryOp::Sub => 6,
            BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => 7,
        }
    }

    fn fmt_expr(&mut self, expr: &Expr, min_prec: u8) {
        match expr {
            Expr::Literal(lit) => self.fmt_literal(lit),
            Expr::Variable(v) => self.out.push_str(v),
            Expr::Tuple(elems) => {
                self.out.push('(');
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.fmt_expr(e, 0);
                }
                self.out.push(')');
            }
            Expr::NamedArg { name, value } => {
                self.out.push_str(name);
                self.out.push_str(": ");
                self.fmt_expr(value, 0);
            }
            Expr::Call {
                callee,
                type_args,
                args,
            } => {
                // Canonical normalization: `x.len()` -> `x.length`
                if type_args.is_empty()
                    && args.is_empty()
                    && let Expr::FieldAccess { base, field } = callee.as_ref()
                    && field == "len"
                {
                    self.fmt_expr(base, 9);
                    self.out.push_str(".length");
                    return;
                }
                self.fmt_expr(callee, 9);
                if !type_args.is_empty() {
                    self.out.push('[');
                    for (i, t) in type_args.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str(", ");
                        }
                        self.fmt_type(t);
                    }
                    self.out.push(']');
                }
                self.out.push('(');
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.fmt_expr(a, 0);
                }
                self.out.push(')');
            }
            Expr::FieldAccess { base, field } => {
                self.fmt_expr(base, 9);
                self.out.push('.');
                self.out.push_str(field);
            }
            Expr::Pipeline { left, right } => {
                let need_parens = min_prec > 1;
                if need_parens {
                    self.out.push('(');
                }
                self.fmt_expr(left, 1);
                self.out.push_str(" |> ");
                self.fmt_expr(right, 2);
                if need_parens {
                    self.out.push(')');
                }
            }
            Expr::Binary { op, left, right } => {
                let p = Self::prec(op);
                let need_parens = p < min_prec;
                if need_parens {
                    self.out.push('(');
                }
                self.fmt_expr(left, p);
                self.out.push(' ');
                self.out.push_str(match op {
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Mod => "%",
                    BinaryOp::Eq => "==",
                    BinaryOp::Neq => "!=",
                    BinaryOp::Lt => "<",
                    BinaryOp::Lte => "<=",
                    BinaryOp::Gt => ">",
                    BinaryOp::Gte => ">=",
                    BinaryOp::And => "and",
                    BinaryOp::Or => "or",
                });
                self.out.push(' ');
                self.fmt_expr(right, p + 1);
                if need_parens {
                    self.out.push(')');
                }
            }
            Expr::Unary { op, operand } => {
                match op {
                    UnaryOp::Not => self.out.push_str("not "),
                    UnaryOp::Neg => self.out.push('-'),
                }
                self.fmt_expr(operand, 8);
            }
            Expr::Block(b) => self.fmt_block(b),
            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.out.push_str("if ");
                self.fmt_expr(condition, 0);
                self.out.push(' ');
                self.fmt_block(then_branch);
                if let Some(eb) = else_branch {
                    self.out.push_str(" else ");
                    self.fmt_block(eb);
                }
            }
            Expr::Match { target, arms } => {
                self.out.push_str("match ");
                self.fmt_expr(target, 0);
                self.out.push_str(" {\n");
                self.indent += 1;
                for (i, arm) in arms.iter().enumerate() {
                    self.write_indent();
                    self.fmt_pattern(&arm.pattern);
                    self.out.push_str(" => ");
                    self.fmt_expr(&arm.body, 0);
                    if i + 1 < arms.len() {
                        self.out.push(',');
                    }
                    self.out.push('\n');
                }
                self.indent -= 1;
                self.write_indent();
                self.out.push('}');
            }
            Expr::StructInit { name, fields } => {
                self.out.push_str(name);
                if fields.is_empty() {
                    self.out.push_str(" {}");
                } else {
                    self.out.push_str(" { ");
                    for (i, (k, v)) in fields.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str(", ");
                        }
                        self.out.push_str(k);
                        self.out.push_str(": ");
                        self.fmt_expr(v, 0);
                    }
                    self.out.push_str(" }");
                }
            }
            Expr::StructUpdate { base, updates } => {
                self.fmt_expr(base, 8);
                if updates.is_empty() {
                    self.out.push_str(" with {}");
                } else {
                    self.out.push_str(" with { ");
                    for (i, (k, v)) in updates.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str(", ");
                        }
                        self.out.push_str(k);
                        self.out.push_str(": ");
                        self.fmt_expr(v, 0);
                    }
                    self.out.push_str(" }");
                }
            }
            Expr::ListLiteral(items) => {
                self.out.push('[');
                for (i, it) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.fmt_expr(it, 0);
                }
                self.out.push(']');
            }
            Expr::Index { base, index } => {
                self.fmt_expr(base, 9);
                self.out.push('[');
                self.fmt_expr(index, 0);
                self.out.push(']');
            }
            Expr::Path {
                type_name,
                member,
                args,
            } => {
                self.out.push_str(type_name);
                self.out.push_str("::");
                self.out.push_str(member);
                if let Some(arg_list) = args {
                    self.out.push('(');
                    for (i, a) in arg_list.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str(", ");
                        }
                        self.fmt_expr(a, 0);
                    }
                    self.out.push(')');
                }
            }
            Expr::Try(inner) => {
                self.fmt_expr(inner, 9);
                self.out.push('?');
            }
            Expr::Lambda { params, body } => {
                self.out.push('(');
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.out.push_str(&p.name);
                    let is_inferred = matches!(
                        &p.type_expr,
                        TypeExpr::Simple {
                            qualifier: None,
                            name,
                            generics
                        } if name == "Unknown" && generics.is_empty()
                    );
                    if !is_inferred {
                        self.out.push_str(": ");
                        self.fmt_type(&p.type_expr);
                    }
                }
                self.out.push_str(") => ");
                self.fmt_expr(body, 0);
            }
        }
    }

    fn fmt_pattern(&mut self, pat: &Pattern) {
        match pat {
            Pattern::Wildcard => self.out.push('_'),
            Pattern::Literal(l) => self.fmt_literal(l),
            Pattern::Variable(v) => self.out.push_str(v),
            Pattern::Variant {
                enum_name,
                name,
                subpatterns,
            } => {
                if let Some(en) = enum_name {
                    self.out.push_str(en);
                    self.out.push_str("::");
                }
                self.out.push_str(name);
                if !subpatterns.is_empty() {
                    self.out.push('(');
                    for (i, sp) in subpatterns.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str(", ");
                        }
                        self.fmt_pattern(sp);
                    }
                    self.out.push(')');
                }
            }
        }
    }

    fn fmt_literal(&mut self, lit: &Literal) {
        match lit {
            Literal::Int(i) => self.out.push_str(&i.to_string()),
            Literal::Float(f) => {
                let s = f.to_string();
                self.out.push_str(&s);
                if !s.contains('.') {
                    self.out.push_str(".0");
                }
            }
            Literal::Bool(b) => self.out.push_str(if *b { "true" } else { "false" }),
            Literal::String(s) => self.fmt_string_lit(s),
        }
    }

    fn fmt_string_lit(&mut self, s: &str) {
        self.out.push('"');
        for ch in s.chars() {
            match ch {
                '\\' => self.out.push_str("\\\\"),
                '"' => self.out.push_str("\\\""),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }
}
