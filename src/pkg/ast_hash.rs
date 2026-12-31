//! Hash criptográfico canónico (`SHA-256`) sobre el AST ejecutable de Nokyma.
//!
//! Normaliza y serializa el árbol sintáctico ignorando comentarios (`//` y `///`), espacios en blanco
//! y desplazamientos de línea/columna (`Span`), de modo que cualquier alteración semántica en un
//! operador, literal, tipo, interfaz o contrato invalide instantáneamente el hash `ast_sha256`.

use crate::frontend::ast::*;
use nokyma_sec::{bytes_to_hex, sha256_bytes};
use std::fmt::Write;

pub fn canonical_ast_sha256(prog: &Program) -> String {
    let mut buf = String::with_capacity(4096);
    buf.push_str("NOKYMA-AST-V1\n");
    for decl in &prog.declarations {
        write_top_decl(&mut buf, &decl.node);
        buf.push('\n');
    }
    bytes_to_hex(&sha256_bytes(buf.as_bytes()))
}

fn write_top_decl(out: &mut String, decl: &TopLevelDecl) {
    match decl {
        TopLevelDecl::Import(p) => {
            let _ = write!(out, "IMPORT({:?})", p);
        }
        TopLevelDecl::Type(td) => {
            let _ = write!(out, "TYPE({}", td.name);
            if !td.generics.is_empty() {
                let _ = write!(out, "[{}]", td.generics.join(","));
            }
            out.push('=');
            write_type_expr(out, &td.type_expr);
            if let Some(ref r) = td.refinement {
                out.push_str(" WHERE ");
                write_expr(out, r);
            }
            out.push(')');
        }
        TopLevelDecl::Struct(sd) => {
            let _ = write!(out, "STRUCT({}", sd.name);
            if !sd.generics.is_empty() {
                let _ = write!(out, "[{}]", sd.generics.join(","));
            }
            out.push('{');
            for (i, f) in sd.fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{}:", f.name);
                write_type_expr(out, &f.type_expr);
            }
            out.push_str("})");
        }
        TopLevelDecl::Interface(id) => {
            let _ = write!(out, "INTERFACE({}{{", id.name);
            for m in &id.methods {
                let _ = write!(out, "FN({}(", m.name);
                write_params(out, &m.params);
                out.push_str(")->");
                if let Some(ref rt) = m.return_type {
                    write_type_expr(out, rt);
                } else {
                    out.push_str("Unit");
                }
                write_contracts(out, &m.contracts);
                out.push(')');
            }
            out.push_str("})");
        }
        TopLevelDecl::Impl(imp) => {
            let _ = write!(
                out,
                "IMPL({}=>{}{{",
                imp.interface_name.as_deref().unwrap_or("_"),
                imp.target_type
            );
            for m in &imp.methods {
                write_fn_decl(out, m);
            }
            out.push_str("})");
        }
        TopLevelDecl::Fn(f) => write_fn_decl(out, f),
        TopLevelDecl::Task(t) => {
            let _ = write!(out, "TASK({}(", t.name);
            write_params(out, &t.params);
            out.push(')');
            write_block(out, &t.body);
            out.push(')');
        }
        TopLevelDecl::Test(t) => {
            let _ = write!(out, "TEST({:?}", t.name);
            write_block(out, &t.body);
            out.push(')');
        }
    }
}

fn write_fn_decl(out: &mut String, f: &FnDecl) {
    let _ = write!(out, "FN({}", f.name);
    if !f.generics.is_empty() {
        let _ = write!(out, "[{}]", f.generics.join(","));
    }
    out.push('(');
    write_params(out, &f.params);
    out.push_str(")->");
    if let Some(ref rt) = f.return_type {
        write_type_expr(out, rt);
    } else {
        out.push_str("Unit");
    }
    write_contracts(out, &f.contracts);
    write_block(out, &f.body);
    out.push(')');
}

fn write_params(out: &mut String, params: &[Param]) {
    for (i, p) in params.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if let Some(ref q) = p.qualifier {
            write_qual(out, q);
            out.push(' ');
        }
        let _ = write!(out, "{}:", p.name);
        write_type_expr(out, &p.type_expr);
    }
}

fn write_qual(out: &mut String, q: &LinearQualifier) {
    match q {
        LinearQualifier::Unique => out.push_str("unique"),
        LinearQualifier::Borrow => out.push_str("borrow"),
        LinearQualifier::MutableBorrow => out.push_str("borrow_mut"),
    }
}

fn write_contracts(out: &mut String, contracts: &[ContractClause]) {
    for c in contracts {
        match c {
            ContractClause::Requires(e) => {
                out.push_str("[REQ:");
                write_expr(out, e);
                out.push(']');
            }
            ContractClause::Ensures(e) => {
                out.push_str("[ENS:");
                write_expr(out, e);
                out.push(']');
            }
        }
    }
}

fn write_type_expr(out: &mut String, ty: &TypeExpr) {
    match ty {
        TypeExpr::Simple {
            qualifier,
            name,
            generics,
        } => {
            if let Some(q) = qualifier {
                write_qual(out, q);
                out.push(' ');
            }
            out.push_str(name);
            if !generics.is_empty() {
                out.push('[');
                for (i, g) in generics.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_type_expr(out, g);
                }
                out.push(']');
            }
        }
        TypeExpr::Sum(vars) => {
            out.push_str("SUM(");
            for (i, v) in vars.iter().enumerate() {
                if i > 0 {
                    out.push('|');
                }
                out.push_str(&v.name);
                if !v.parameters.is_empty() {
                    out.push('(');
                    for (j, p) in v.parameters.iter().enumerate() {
                        if j > 0 {
                            out.push(',');
                        }
                        write_type_expr(out, p);
                    }
                    out.push(')');
                }
            }
            out.push(')');
        }
        TypeExpr::Product(fields) => {
            out.push_str("PROD(");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{}:", f.name);
                write_type_expr(out, &f.type_expr);
            }
            out.push(')');
        }
        TypeExpr::Channel(inner) => {
            out.push_str("Channel[");
            write_type_expr(out, inner);
            out.push(']');
        }
        TypeExpr::Fn { params, ret } => {
            out.push_str("Fn(");
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_type_expr(out, p);
            }
            out.push_str(")->");
            write_type_expr(out, ret);
        }
    }
}

fn write_block(out: &mut String, b: &Block) {
    out.push('{');
    for st in &b.statements {
        write_stmt(out, &st.node);
        out.push(';');
    }
    out.push('}');
}

fn write_stmt(out: &mut String, st: &Statement) {
    match st {
        Statement::Let {
            name,
            mutable,
            type_expr,
            value,
        } => {
            let _ = write!(out, "LET(mut={},{}", mutable, name);
            if let Some(te) = type_expr {
                out.push(':');
                write_type_expr(out, te);
            }
            out.push('=');
            write_expr(out, value);
            out.push(')');
        }
        Statement::LetTuple {
            names,
            mutable,
            type_expr,
            value,
        } => {
            let _ = write!(out, "LETTUPLE(mut={},({})", mutable, names.join(","));
            if let Some(te) = type_expr {
                out.push(':');
                write_type_expr(out, te);
            }
            out.push('=');
            write_expr(out, value);
            out.push(')');
        }
        Statement::Assignment { target, value } => {
            let _ = write!(out, "SET({}=", target);
            write_expr(out, value);
            out.push(')');
        }
        Statement::IndexAssignment {
            target,
            index,
            value,
        } => {
            let _ = write!(out, "SETIDX({}[", target);
            write_expr(out, index);
            out.push_str("]=");
            write_expr(out, value);
            out.push(')');
        }
        Statement::While { condition, body } => {
            out.push_str("WHILE(");
            write_expr(out, condition);
            write_block(out, body);
            out.push(')');
        }
        Statement::For {
            pattern,
            iter,
            body,
        } => {
            out.push_str("FOR(");
            match pattern {
                ForPattern::Ident(n) => out.push_str(n),
                ForPattern::Tuple(k, v) => {
                    let _ = write!(out, "({},{})", k, v);
                }
            }
            out.push(':');
            match iter {
                ForIter::Expr(e) => write_expr(out, e),
                ForIter::Range {
                    start,
                    end,
                    inclusive,
                } => {
                    write_expr(out, start);
                    out.push_str(if *inclusive { "..=" } else { ".." });
                    write_expr(out, end);
                }
            }
            write_block(out, body);
            out.push(')');
        }
        Statement::Break => out.push_str("BREAK"),
        Statement::Continue => out.push_str("CONTINUE"),
        Statement::Return(opt) => {
            out.push_str("RET(");
            if let Some(e) = opt {
                write_expr(out, e);
            }
            out.push(')');
        }
        Statement::Spawn(e) => {
            out.push_str("SPAWN(");
            write_expr(out, e);
            out.push(')');
        }
        Statement::Sync(b) => {
            out.push_str("SYNC");
            write_block(out, b);
        }
        Statement::Expr(e) => {
            out.push_str("EXPR(");
            write_expr(out, e);
            out.push(')');
        }
    }
}

fn write_pattern(out: &mut String, pat: &Pattern) {
    match pat {
        Pattern::Wildcard => out.push('_'),
        Pattern::Literal(lit) => write_lit(out, lit),
        Pattern::Variable(id) => out.push_str(id),
        Pattern::Variant {
            enum_name,
            name,
            subpatterns,
        } => {
            let _ = write!(out, "{}::{}", enum_name.as_deref().unwrap_or("_"), name);
            if !subpatterns.is_empty() {
                out.push('(');
                for (i, sp) in subpatterns.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_pattern(out, sp);
                }
                out.push(')');
            }
        }
    }
}

fn write_lit(out: &mut String, lit: &Literal) {
    match lit {
        Literal::Int(i) => {
            let _ = write!(out, "I({})", i);
        }
        Literal::Float(f) => {
            let _ = write!(out, "F({:.17e})", f);
        }
        Literal::Bool(b) => {
            let _ = write!(out, "B({})", b);
        }
        Literal::String(s) => {
            let _ = write!(out, "S({:?})", s);
        }
    }
}

fn write_expr(out: &mut String, expr: &Expr) {
    match expr {
        Expr::Literal(lit) => write_lit(out, lit),
        Expr::Tuple(elems) => {
            out.push_str("TUP(");
            for (i, e) in elems.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_expr(out, e);
            }
            out.push(')');
        }
        Expr::Variable(id) => {
            let _ = write!(out, "ID({})", id);
        }
        Expr::NamedArg { name, value } => {
            let _ = write!(out, "NARG({}=", name);
            write_expr(out, value);
            out.push(')');
        }
        Expr::Binary { left, op, right } => {
            let _ = write!(out, "BIN({:?},", op);
            write_expr(out, left);
            out.push(',');
            write_expr(out, right);
            out.push(')');
        }
        Expr::Unary { op, operand } => {
            let _ = write!(out, "UN({:?},", op);
            write_expr(out, operand);
            out.push(')');
        }
        Expr::Pipeline { left, right } => {
            out.push_str("PIPE(");
            write_expr(out, left);
            out.push(',');
            write_expr(out, right);
            out.push(')');
        }
        Expr::Call {
            callee,
            type_args,
            args,
        } => {
            out.push_str("CALL(");
            write_expr(out, callee);
            if !type_args.is_empty() {
                out.push('[');
                for (i, t) in type_args.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_type_expr(out, t);
                }
                out.push(']');
            }
            for a in args {
                out.push(',');
                write_expr(out, a);
            }
            out.push(')');
        }
        Expr::FieldAccess { base, field } => {
            out.push_str("FLD(");
            write_expr(out, base);
            let _ = write!(out, ".{})", field);
        }
        Expr::Index { base, index } => {
            out.push_str("IDX(");
            write_expr(out, base);
            out.push('[');
            write_expr(out, index);
            out.push_str("])");
        }
        Expr::ListLiteral(items) => {
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_expr(out, it);
            }
            out.push(']');
        }
        Expr::StructInit { name, fields } => {
            let _ = write!(out, "NEW({}{{", name);
            for (i, (k, v)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{}:", k);
                write_expr(out, v);
            }
            out.push_str("})");
        }
        Expr::StructUpdate { base, updates } => {
            out.push_str("WITH(");
            write_expr(out, base);
            out.push('{');
            for (i, (k, v)) in updates.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{}:", k);
                write_expr(out, v);
            }
            out.push_str("})");
        }
        Expr::Path {
            type_name,
            member,
            args,
        } => {
            let _ = write!(out, "PATH({}::{}", type_name, member);
            if let Some(arg_list) = args {
                out.push('(');
                for (i, a) in arg_list.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_expr(out, a);
                }
                out.push(')');
            }
            out.push(')');
        }
        Expr::Try(inner) => {
            out.push_str("TRY(");
            write_expr(out, inner);
            out.push(')');
        }
        Expr::Block(b) => write_block(out, b),
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            out.push_str("IF(");
            write_expr(out, condition);
            write_block(out, then_branch);
            if let Some(eb) = else_branch {
                out.push_str("ELSE");
                write_block(out, eb);
            }
            out.push(')');
        }
        Expr::Match { target, arms } => {
            out.push_str("MATCH(");
            write_expr(out, target);
            out.push('{');
            for arm in arms {
                write_pattern(out, &arm.pattern);
                out.push_str("=>");
                write_expr(out, &arm.body);
                out.push(',');
            }
            out.push_str("})");
        }
        Expr::Lambda { params, body } => {
            out.push_str("LAMBDA(");
            write_params(out, params);
            out.push_str(")=>");
            write_expr(out, body);
        }
    }
}
