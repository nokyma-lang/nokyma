use super::{ParseError, Parser};
use crate::frontend::ast::*;
use crate::frontend::lexer::Token;

impl Parser {
    pub fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_pipeline()
    }

    fn parse_pipeline(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_or()?;
        while self.match_token(Token::Pipe) {
            let name = self.expect_identifier()?;
            let callee_name = if self.match_token(Token::DoubleColon) {
                let member = self.expect_identifier()?;
                format!("{}__{}", name, member)
            } else {
                name
            };
            let type_args = if self.check(Token::LBracket) {
                self.try_parse_call_type_args(true)?.unwrap_or_default()
            } else {
                Vec::new()
            };
            let args = if self.match_token(Token::LParen) {
                self.parse_arg_list()?
            } else {
                Vec::new()
            };
            expr = Expr::Pipeline {
                left: Box::new(expr),
                right: Box::new(Expr::Call {
                    callee: Box::new(Expr::Variable(callee_name)),
                    type_args,
                    args,
                }),
            };
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_and()?;
        while self.match_token(Token::KwOr) {
            left = Expr::Binary {
                op: BinaryOp::Or,
                left: Box::new(left),
                right: Box::new(self.parse_and()?),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_comparison()?;
        while self.match_token(Token::KwAnd) {
            left = Expr::Binary {
                op: BinaryOp::And,
                left: Box::new(left),
                right: Box::new(self.parse_comparison()?),
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_term()?;
        while let Some(op) = self.match_comparison_op() {
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(self.parse_term()?),
            };
        }
        Ok(left)
    }

    fn match_comparison_op(&mut self) -> Option<BinaryOp> {
        if self.match_token(Token::Eq) {
            Some(BinaryOp::Eq)
        } else if self.match_token(Token::Neq) {
            Some(BinaryOp::Neq)
        } else if self.match_token(Token::Lte) {
            Some(BinaryOp::Lte)
        } else if self.match_token(Token::Gte) {
            Some(BinaryOp::Gte)
        } else if self.match_token(Token::Lt) {
            Some(BinaryOp::Lt)
        } else if self.match_token(Token::Gt) {
            Some(BinaryOp::Gt)
        } else {
            None
        }
    }

    fn parse_term(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_factor()?;
        while let Some(op) = self.match_additive_op() {
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(self.parse_factor()?),
            };
        }
        Ok(left)
    }

    fn match_additive_op(&mut self) -> Option<BinaryOp> {
        if self.match_token(Token::Plus) {
            Some(BinaryOp::Add)
        } else if self.match_token(Token::Minus) {
            Some(BinaryOp::Sub)
        } else {
            None
        }
    }

    fn parse_factor(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.match_multiplicative_op() {
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(self.parse_unary()?),
            };
        }
        Ok(left)
    }

    fn match_multiplicative_op(&mut self) -> Option<BinaryOp> {
        if self.match_token(Token::Star) {
            Some(BinaryOp::Mul)
        } else if self.match_token(Token::Slash) {
            Some(BinaryOp::Div)
        } else if self.match_token(Token::Percent) {
            Some(BinaryOp::Mod)
        } else {
            None
        }
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.match_token(Token::KwNot) {
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(self.parse_unary()?),
            });
        }
        if self.match_token(Token::Minus) {
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(self.parse_unary()?),
            });
        }
        self.parse_primary()
    }

    fn parse_if_expr(&mut self) -> Result<Expr, ParseError> {
        self.expect(Token::KwIf)?;
        let condition = Box::new(self.parse_expr()?);
        let then_branch = self.parse_block()?;
        let else_branch = if self.match_token(Token::KwElse) {
            if self.check(Token::KwIf) {
                let elif_start = self.current_span().start;
                let elif_expr = self.parse_if_expr()?;
                let elif_span = elif_start..self.previous_span().end;
                Some(Block {
                    statements: vec![Spanned {
                        node: Statement::Expr(elif_expr),
                        span: elif_span,
                    }],
                })
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };
        Ok(Expr::If {
            condition,
            then_branch,
            else_branch,
        })
    }

    fn parse_match_expr(&mut self) -> Result<Expr, ParseError> {
        self.expect(Token::KwMatch)?;
        let target = Box::new(self.parse_expr()?);
        self.expect(Token::LBrace)?;
        let mut arms = Vec::new();
        while !self.check(Token::RBrace) && !self.is_at_end() {
            let pattern = self.parse_pattern()?;
            self.expect(Token::FatArrow)?;
            let is_block = self.check(Token::LBrace);
            let body = if is_block {
                Expr::Block(self.parse_block()?)
            } else {
                self.parse_expr()?
            };
            arms.push(MatchArm { pattern, body });
            if !self.match_token(Token::Comma) && !is_block {
                break;
            }
        }
        self.expect(Token::RBrace)?;
        Ok(Expr::Match { target, arms })
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        if self.check(Token::KwIf) {
            return self.parse_if_expr();
        }

        if self.check(Token::KwMatch) {
            return self.parse_match_expr();
        }

        if self.match_token(Token::LBracket) {
            let mut elements = Vec::new();
            while !self.check(Token::RBracket) && !self.is_at_end() {
                elements.push(self.parse_expr()?);
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RBracket)?;
            return self.parse_postfix(Expr::ListLiteral(elements));
        }

        if let Some(Token::IntLit(val)) = self.peek_token() {
            self.advance();
            return Ok(Expr::Literal(Literal::Int(val)));
        }
        if let Some(Token::FloatLit(val)) = self.peek_token() {
            self.advance();
            return Ok(Expr::Literal(Literal::Float(val)));
        }
        if let Some(Token::StringLit(val)) = self.peek_token() {
            self.advance();
            return self.parse_postfix(Expr::Literal(Literal::String(val)));
        }
        if self.match_token(Token::BoolTrue) {
            return Ok(Expr::Literal(Literal::Bool(true)));
        }
        if self.match_token(Token::BoolFalse) {
            return Ok(Expr::Literal(Literal::Bool(false)));
        }

        if self.check(Token::LParen) && self.is_lambda_ahead() {
            self.advance(); // consume '('
            let mut params = Vec::new();
            while !self.check(Token::RParen) && !self.is_at_end() {
                let pname = self.expect_identifier()?;
                let pty = if self.match_token(Token::Colon) {
                    self.parse_type_expr()?
                } else {
                    TypeExpr::Simple {
                        qualifier: None,
                        name: "Unknown".into(),
                        generics: vec![],
                    }
                };
                params.push(Param {
                    qualifier: None,
                    name: pname,
                    type_expr: pty,
                });
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RParen)?;
            self.expect(Token::FatArrow)?;
            let body = if self.check(Token::LBrace) {
                Expr::Block(self.parse_block()?)
            } else {
                self.parse_expr()?
            };
            return Ok(Expr::Lambda {
                params,
                body: Box::new(body),
            });
        }

        if self.match_token(Token::LParen) {
            let expr = self.parse_expr()?;
            self.expect(Token::RParen)?;
            return self.parse_postfix(expr);
        }

        if let Some(Token::Ident(name)) = self.peek_token() {
            self.advance();

            if self.match_token(Token::DoubleColon) {
                let member = self.expect_identifier()?;
                let args = if self.match_token(Token::LParen) {
                    Some(self.parse_arg_list()?)
                } else {
                    None
                };
                return self.parse_postfix(Expr::Path {
                    type_name: name,
                    member,
                    args,
                });
            }

            let is_struct_init = self.check(Token::LBrace)
                && matches!(
                    (
                        self.tokens.get(self.cursor + 1).map(|t| &t.token),
                        self.tokens.get(self.cursor + 2).map(|t| &t.token)
                    ),
                    (Some(Token::Ident(_)), Some(Token::Colon)) | (Some(Token::RBrace), _)
                );

            if is_struct_init {
                self.expect(Token::LBrace)?;
                let mut fields = Vec::new();
                while !self.check(Token::RBrace) && !self.is_at_end() {
                    let field_name = self.expect_identifier()?;
                    self.expect(Token::Colon)?;
                    let field_val = self.parse_expr()?;
                    fields.push((field_name, field_val));
                    if !self.match_token(Token::Comma) {
                        break;
                    }
                }
                self.expect(Token::RBrace)?;
                return Ok(Expr::StructInit { name, fields });
            }

            return self.parse_postfix(Expr::Variable(name));
        }

        Err(ParseError {
            message: format!("Token inesperado: {:?}", self.peek_token()),
            span: self.current_span(),
        })
    }

    fn parse_postfix(&mut self, mut expr: Expr) -> Result<Expr, ParseError> {
        loop {
            if self.match_token(Token::LParen) {
                expr = Expr::Call {
                    callee: Box::new(expr),
                    type_args: Vec::new(),
                    args: self.parse_arg_list()?,
                };
            } else if self.match_token(Token::Dot) {
                expr = Expr::FieldAccess {
                    base: Box::new(expr),
                    field: self.expect_identifier()?,
                };
            } else if self.check(Token::LBracket) {
                if let Some(type_args) = self.try_parse_call_type_args(false)? {
                    self.expect(Token::LParen)?;
                    expr = Expr::Call {
                        callee: Box::new(expr),
                        type_args,
                        args: self.parse_arg_list()?,
                    };
                } else {
                    self.expect(Token::LBracket)?;
                    let index = self.parse_expr()?;
                    self.expect(Token::RBracket)?;
                    expr = Expr::Index {
                        base: Box::new(expr),
                        index: Box::new(index),
                    };
                }
            } else if self.match_token(Token::Question) {
                expr = Expr::Try(Box::new(expr));
            } else {
                break;
            }
        }
        Ok(expr)
    }

    /// Speculatively parses `[T1, T2, ...]`. In normal postfix calls (`allow_without_lparen = false`),
    /// succeeds only when `]` is immediately followed by `(`, restoring `self.cursor` otherwise so
    /// list/map indexing `xs[i]` never collides with generic call syntax.
    fn try_parse_call_type_args(
        &mut self,
        allow_without_lparen: bool,
    ) -> Result<Option<Vec<TypeExpr>>, ParseError> {
        let saved = self.cursor;
        if !self.match_token(Token::LBracket) {
            return Ok(None);
        }
        let mut tys = Vec::new();
        while !self.check(Token::RBracket) && !self.is_at_end() {
            match self.parse_type_expr() {
                Ok(ty) => tys.push(ty),
                Err(_) => {
                    self.cursor = saved;
                    return Ok(None);
                }
            }
            if !self.match_token(Token::Comma) {
                break;
            }
        }
        if tys.is_empty() || !self.match_token(Token::RBracket) {
            self.cursor = saved;
            return Ok(None);
        }
        if !allow_without_lparen && !self.check(Token::LParen) {
            self.cursor = saved;
            return Ok(None);
        }
        Ok(Some(tys))
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        while !self.check(Token::RParen) && !self.is_at_end() {
            args.push(self.parse_expr()?);
            if !self.match_token(Token::Comma) {
                break;
            }
        }
        self.expect(Token::RParen)?;
        Ok(args)
    }

    fn parse_pattern(&mut self) -> Result<Pattern, ParseError> {
        if self.match_token(Token::Underscore) {
            return Ok(Pattern::Wildcard);
        }

        if self.match_token(Token::Minus) {
            if let Some(Token::IntLit(v)) = self.peek_token() {
                self.advance();
                return Ok(Pattern::Literal(Literal::Int(-v)));
            }
            if let Some(Token::FloatLit(v)) = self.peek_token() {
                self.advance();
                return Ok(Pattern::Literal(Literal::Float(-v)));
            }
            return Err(ParseError {
                message: "Se esperaba un literal numérico tras '-' en el patrón".into(),
                span: self.current_span(),
            });
        }

        if let Some(Token::IntLit(v)) = self.peek_token() {
            self.advance();
            return Ok(Pattern::Literal(Literal::Int(v)));
        }
        if let Some(Token::FloatLit(v)) = self.peek_token() {
            self.advance();
            return Ok(Pattern::Literal(Literal::Float(v)));
        }
        if let Some(Token::StringLit(v)) = self.peek_token() {
            self.advance();
            return Ok(Pattern::Literal(Literal::String(v)));
        }
        if self.match_token(Token::BoolTrue) {
            return Ok(Pattern::Literal(Literal::Bool(true)));
        }
        if self.match_token(Token::BoolFalse) {
            return Ok(Pattern::Literal(Literal::Bool(false)));
        }

        let name = self.expect_identifier()?;

        if self.match_token(Token::DoubleColon) {
            let variant_name = self.expect_identifier()?;
            let subpatterns = if self.match_token(Token::LParen) {
                self.parse_subpattern_list()?
            } else {
                Vec::new()
            };
            return Ok(Pattern::Variant {
                enum_name: Some(name),
                name: variant_name,
                subpatterns,
            });
        }

        if self.match_token(Token::LParen) {
            let subpatterns = self.parse_subpattern_list()?;
            return Ok(Pattern::Variant {
                enum_name: None,
                name,
                subpatterns,
            });
        }

        Ok(Pattern::Variable(name))
    }

    fn parse_subpattern_list(&mut self) -> Result<Vec<Pattern>, ParseError> {
        let mut subpatterns = Vec::new();
        while !self.check(Token::RParen) && !self.is_at_end() {
            subpatterns.push(self.parse_pattern()?);
            if !self.match_token(Token::Comma) {
                break;
            }
        }
        self.expect(Token::RParen)?;
        Ok(subpatterns)
    }

    fn is_lambda_ahead(&self) -> bool {
        if !matches!(
            self.tokens.get(self.cursor).map(|t| &t.token),
            Some(Token::LParen)
        ) {
            return false;
        }
        let mut depth = 0usize;
        let mut idx = self.cursor;
        while let Some(tok) = self.tokens.get(idx).map(|t| &t.token) {
            match tok {
                Token::LParen => depth += 1,
                Token::RParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(idx + 1).map(|t| &t.token),
                            Some(Token::FatArrow)
                        );
                    }
                }
                _ => {}
            }
            idx += 1;
        }
        false
    }
}
