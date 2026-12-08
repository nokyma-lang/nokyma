use super::{ParseError, Parser};
use crate::frontend::ast::*;
use crate::frontend::lexer::Token;

impl Parser {
    pub(super) fn parse_block(&mut self) -> Result<Block, ParseError> {
        self.expect(Token::LBrace)?;
        let mut statements = Vec::new();
        while !self.check(Token::RBrace) && !self.is_at_end() {
            statements.push(self.parse_statement()?);
        }
        self.expect(Token::RBrace)?;
        Ok(Block { statements })
    }

    pub(super) fn parse_statement(&mut self) -> Result<Spanned<Statement>, ParseError> {
        let start = self.current_span().start;

        if self.match_token(Token::KwLet) {
            let mutable = self.match_token(Token::KwMut);
            let name = if !mutable && self.match_token(Token::Underscore) {
                "_".to_string()
            } else {
                self.expect_identifier()?
            };
            let type_expr = if self.match_token(Token::Colon) {
                Some(self.parse_type_expr()?)
            } else {
                None
            };
            self.expect(Token::Assign)?;
            let value = self.parse_expr()?;
            return Ok(Spanned {
                node: Statement::Let {
                    name,
                    mutable,
                    type_expr,
                    value,
                },
                span: start..self.previous_span().end,
            });
        }

        if self.match_token(Token::KwWhile) {
            let condition = self.parse_expr()?;
            let body = self.parse_block()?;
            return Ok(Spanned {
                node: Statement::While { condition, body },
                span: start..self.previous_span().end,
            });
        }

        if self.match_token(Token::KwBreak) {
            return Ok(Spanned {
                node: Statement::Break,
                span: start..self.previous_span().end,
            });
        }

        if self.match_token(Token::KwContinue) {
            return Ok(Spanned {
                node: Statement::Continue,
                span: start..self.previous_span().end,
            });
        }

        if self.match_token(Token::KwSync) {
            return Ok(Spanned {
                node: Statement::Sync(self.parse_block()?),
                span: start..self.previous_span().end,
            });
        }

        if self.match_token(Token::KwReturn) {
            let value = if !self.check(Token::RBrace) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            return Ok(Spanned {
                node: Statement::Return(value),
                span: start..self.previous_span().end,
            });
        }

        if self.match_token(Token::KwSpawn) {
            return Ok(Spanned {
                node: Statement::Spawn(self.parse_expr()?),
                span: start..self.previous_span().end,
            });
        }

        let expr = self.parse_expr()?;
        if self.match_token(Token::Assign) {
            let value = self.parse_expr()?;
            let target = match expr {
                Expr::Variable(name) => name,
                Expr::FieldAccess { .. } => format!("{:?}", expr),
                _ => {
                    return Err(ParseError {
                        message: "LValue inválido".into(),
                        span: start..self.previous_span().end,
                    });
                }
            };
            return Ok(Spanned {
                node: Statement::Assignment { target, value },
                span: start..self.previous_span().end,
            });
        }

        Ok(Spanned {
            node: Statement::Expr(expr),
            span: start..self.previous_span().end,
        })
    }
}
