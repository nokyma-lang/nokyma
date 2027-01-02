use logos::{Logos, Span};

#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(skip r"[ \t\r\n\f]+")]
#[logos(skip r"////+[^\n]*")]
#[logos(skip r"//([^/\n][^\n]*)?")]
#[logos(skip r"/\*([^*]|\*[^/])*\*/")]
pub enum Token {
    /// Comentario de documentación estructurado (`/// ...`) asociado a declaraciones del AST.
    #[regex(r"///([^/\n][^\n]*)?", |lex| {
        let s = lex.slice();
        let body = &s[3..];
        body.strip_prefix(' ').unwrap_or(body).trim_end_matches('\r').to_string()
    })]
    DocComment(String),

    // Palabras clave
    #[token("pub")]
    KwPub,
    #[token("import")]
    KwImport,
    #[token("interface")]
    KwInterface,
    #[token("impl")]
    KwImpl,
    #[token("for")]
    KwFor,
    #[token("type")]
    KwType,
    #[token("where")]
    KwWhere,
    #[token("struct")]
    KwStruct,
    #[token("Channel")]
    KwChannel,
    #[token("fn")]
    KwFn,
    #[token("task")]
    KwTask,
    #[token("test")]
    KwTest,
    #[token("let")]
    KwLet,
    #[token("mut")]
    KwMut,
    #[token("if")]
    KwIf,
    #[token("else")]
    KwElse,
    #[token("while")]
    KwWhile,
    #[token("break")]
    KwBreak,
    #[token("continue")]
    KwContinue,
    #[token("sync")]
    KwSync,
    #[token("spawn")]
    KwSpawn,
    #[token("return")]
    KwReturn,
    #[token("match")]
    KwMatch,
    #[token("arena")]
    KwArena,
    #[token("requires")]
    KwRequires,
    #[token("ensures")]
    KwEnsures,
    #[token("unique")]
    KwUnique,
    #[token("borrow")]
    KwBorrow,

    // Operadores
    #[token("|>")]
    Pipe,
    #[token("|")]
    Bar,
    #[token("->")]
    Arrow,
    #[token("=>")]
    FatArrow,
    #[token("::")]
    DoubleColon,
    #[token("=")]
    Assign,
    #[token(":")]
    Colon,
    #[token(",")]
    Comma,
    #[token("..=")]
    DotDotEq,
    #[token("..")]
    DotDot,
    #[token(".")]
    Dot,
    #[token("?")]
    Question,
    #[token("_", priority = 10)]
    Underscore,

    // Agrupación
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,

    // Matemáticas y Lógica
    #[token("+=")]
    PlusEq,
    #[token("-=")]
    MinusEq,
    #[token("*=")]
    StarEq,
    #[token("/=")]
    SlashEq,
    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("/")]
    Slash,
    #[token("%")]
    Percent,
    #[token("==")]
    Eq,
    #[token("!=")]
    Neq,
    #[token("<=")]
    Lte,
    #[token(">=")]
    Gte,
    #[token("<")]
    Lt,
    #[token(">")]
    Gt,
    #[token("and")]
    KwAnd,
    #[token("or")]
    KwOr,
    #[token("not")]
    KwNot,

    // Identificadores y Literales
    #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    Ident(String),
    #[regex(r"[0-9]+\.[0-9]+", |lex| lex.slice().parse::<f64>().ok())]
    FloatLit(f64),
    #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().ok())]
    IntLit(i64),
    #[regex(r#""([^"\\]|\\.)*""#, |lex| {
        let s = lex.slice();
        unescape_string_literal(&s[1..s.len() - 1])
    })]
    StringLit(String),
    #[token("true")]
    BoolTrue,
    #[token("false")]
    BoolFalse,
}

fn unescape_string_literal(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub struct SpannedToken {
    pub token: Token,
    pub span: Span,
}

pub fn tokenize(source: &str) -> Result<Vec<SpannedToken>, (String, Span)> {
    let mut lexer = Token::lexer(source);
    let mut tokens = Vec::new();

    while let Some(res) = lexer.next() {
        match res {
            Ok(token) => tokens.push(SpannedToken {
                token,
                span: lexer.span(),
            }),
            Err(_) => {
                return Err((
                    format!("Token no reconocido: '{}'", lexer.slice()),
                    lexer.span(),
                ));
            }
        }
    }
    Ok(tokens)
}
