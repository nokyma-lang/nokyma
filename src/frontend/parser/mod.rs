mod decl;
mod expr;
mod stmt;

use crate::frontend::ast::*;
use crate::frontend::lexer::{SpannedToken, Token};

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

pub struct Parser {
    pub(super) tokens: Vec<SpannedToken>,
    pub(super) cursor: usize,
}

impl Parser {
    pub fn new(tokens: Vec<SpannedToken>) -> Self {
        Self { tokens, cursor: 0 }
    }

    pub fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut declarations = Vec::new();
        while !self.is_at_end() {
            let docs = self.collect_doc_comments();
            if self.is_at_end() {
                break;
            }
            declarations.push(self.parse_top_level_decl(docs)?);
        }
        Ok(Program { declarations })
    }

    pub(super) fn collect_doc_comments(&mut self) -> Vec<String> {
        let mut docs = Vec::new();
        while let Some(Token::DocComment(line)) = self.peek_token() {
            self.advance();
            docs.push(line);
        }
        docs
    }

    fn parse_top_level_decl(
        &mut self,
        docs: Vec<String>,
    ) -> Result<Spanned<TopLevelDecl>, ParseError> {
        let start = self.current_span().start;
        let _is_pub = self.match_token(Token::KwPub);
        match self.peek_token() {
            Some(Token::KwImport) => Ok(Spanned {
                node: TopLevelDecl::Import(self.parse_import_decl()?),
                span: start..self.previous_span().end,
            }),
            Some(Token::KwInterface) => Ok(Spanned {
                node: TopLevelDecl::Interface(self.parse_interface_decl(docs)?),
                span: start..self.previous_span().end,
            }),
            Some(Token::KwImpl) => Ok(Spanned {
                node: TopLevelDecl::Impl(self.parse_impl_decl(docs)?),
                span: start..self.previous_span().end,
            }),
            Some(Token::KwType) => Ok(Spanned {
                node: TopLevelDecl::Type(self.parse_type_decl(docs)?),
                span: start..self.previous_span().end,
            }),
            Some(Token::KwFn) => Ok(Spanned {
                node: TopLevelDecl::Fn(self.parse_fn_decl(docs)?),
                span: start..self.previous_span().end,
            }),
            Some(Token::KwTask) => Ok(Spanned {
                node: TopLevelDecl::Task(self.parse_task_decl(docs)?),
                span: start..self.previous_span().end,
            }),
            Some(Token::KwStruct) => Ok(Spanned {
                node: TopLevelDecl::Struct(self.parse_struct_decl(docs)?),
                span: start..self.previous_span().end,
            }),
            Some(Token::KwTest) => Ok(Spanned {
                node: TopLevelDecl::Test(self.parse_test_decl(docs)?),
                span: start..self.previous_span().end,
            }),
            _ => Err(ParseError {
                message: "Expected 'import', 'interface', 'impl', 'type', 'fn', 'task', 'struct', or 'test'".into(),
                span: self.current_span(),
            }),
        }
    }

    pub(super) fn peek_token(&self) -> Option<Token> {
        self.tokens.get(self.cursor).map(|t| t.token.clone())
    }

    pub(super) fn current_span(&self) -> Span {
        self.tokens
            .get(self.cursor)
            .map(|t| t.span.clone())
            .unwrap_or_else(|| self.previous_span())
    }

    pub(super) fn previous_span(&self) -> Span {
        if self.cursor == 0 {
            0..0
        } else {
            self.tokens[self.cursor - 1].span.clone()
        }
    }

    pub(super) fn is_at_end(&self) -> bool {
        self.cursor >= self.tokens.len()
    }

    pub(super) fn advance(&mut self) {
        if !self.is_at_end() {
            self.cursor += 1;
        }
    }

    pub(super) fn check(&self, token: Token) -> bool {
        self.peek_token() == Some(token)
    }

    pub(super) fn match_token(&mut self, token: Token) -> bool {
        if self.check(token) {
            self.advance();
            true
        } else {
            false
        }
    }

    pub(super) fn expect(&mut self, token: Token) -> Result<(), ParseError> {
        if self.check(token.clone()) {
            self.advance();
            Ok(())
        } else {
            Err(ParseError {
                message: format!("Se esperaba {:?}", token),
                span: self.current_span(),
            })
        }
    }

    pub(super) fn expect_identifier(&mut self) -> Result<String, ParseError> {
        if let Some(Token::Ident(id)) = self.peek_token() {
            self.advance();
            Ok(id)
        } else {
            Err(ParseError {
                message: "Se esperaba un identificador".into(),
                span: self.current_span(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::lexer;

    #[test]
    fn unit_parser_handles_malformed_inputs_without_panicking() {
        let malformed_cases = [
            "",
            "fn",
            "fn f(",
            "fn f(x: Fn(",
            "struct S { a: ",
            "match x { A =>",
            "let x = [1, 2,",
            "((((((((",
            "}}}}}",
            "import",
        ];
        for src in malformed_cases {
            if let Ok(tokens) = lexer::tokenize(src) {
                let _ = Parser::new(tokens).parse_program();
            }
        }
    }
}
