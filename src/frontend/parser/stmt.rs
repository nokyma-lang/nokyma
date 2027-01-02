use super::{ParseError, Parser};
use crate::frontend::ast::*;
use crate::frontend::lexer::Token;

impl Parser {
    pub(super) fn parse_block(&mut self) -> Result<Block, ParseError> {
        self.expect(Token::LBrace)?;
        let mut statements = Vec::new();
        while !self.check(Token::RBrace) && !self.is_at_end() {
            let stmt = self.parse_statement()?;
            // Optional source map for editor clients. A binding becomes visible
            // only after its initializer, including nested block expressions.
            if let Some(map) = &mut self.bindings
                && let Statement::Let {
                    name,
                    type_expr,
                    value,
                    ..
                } = &stmt.node
            {
                let ty =
                    type_expr
                        .as_ref()
                        .map(crate::i18n::type_to_string)
                        .or_else(|| match value {
                            Expr::StructInit { name, .. } => Some(name.clone()),
                            _ => None,
                        });
                map.push((stmt.span.clone(), name.clone(), ty));
            }
            statements.push(stmt);
        }
        self.expect(Token::RBrace)?;
        Ok(Block { statements })
    }

    pub(super) fn parse_statement(&mut self) -> Result<Spanned<Statement>, ParseError> {
        let start = self.current_span().start;

        if self.match_token(Token::KwLet) {
            let mutable = self.match_token(Token::KwMut);
            if self.match_token(Token::LParen) {
                let mut names = Vec::new();
                while !self.check(Token::RParen) && !self.is_at_end() {
                    let elem_name = if self.match_token(Token::Underscore) {
                        "_".to_string()
                    } else {
                        self.expect_identifier()?
                    };
                    names.push(elem_name);
                    if !self.match_token(Token::Comma) {
                        break;
                    }
                }
                self.expect(Token::RParen)?;
                if names.len() < 2 {
                    return Err(ParseError {
                        message: "Tuple destructuring requires at least 2 bindings (e.g. let (a, b) = ...)".into(),
                        span: start..self.previous_span().end,
                    });
                }
                let type_expr = if self.match_token(Token::Colon) {
                    Some(self.parse_type_expr()?)
                } else {
                    None
                };
                self.expect(Token::Assign)?;
                let value = self.parse_expr()?;
                return Ok(Spanned {
                    node: Statement::LetTuple {
                        names,
                        mutable,
                        type_expr,
                        value,
                    },
                    span: start..self.previous_span().end,
                });
            }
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

        if self.match_token(Token::KwFor) {
            let pattern = if self.match_token(Token::LParen) {
                let k = self.expect_identifier()?;
                self.expect(Token::Comma)?;
                let v = self.expect_identifier()?;
                self.expect(Token::RParen)?;
                ForPattern::Tuple(k, v)
            } else {
                ForPattern::Ident(self.expect_identifier()?)
            };
            match self.peek_token() {
                Some(Token::Ident(ref kw)) if kw == "in" => self.advance(),
                other => {
                    return Err(ParseError {
                        message: format!(
                            "Expected 'in' in for loop, found {}",
                            other
                                .map(|t| super::display_token(&t))
                                .unwrap_or_else(|| "end of file".into())
                        ),
                        span: self.current_span(),
                    });
                }
            }
            let first = self.parse_expr()?;
            let iter = if self.match_token(Token::DotDotEq) {
                let end = self.parse_expr()?;
                ForIter::Range {
                    start: first,
                    end,
                    inclusive: true,
                }
            } else if self.match_token(Token::DotDot) {
                let end = self.parse_expr()?;
                ForIter::Range {
                    start: first,
                    end,
                    inclusive: false,
                }
            } else {
                ForIter::Expr(first)
            };
            let body = self.parse_block()?;
            return Ok(Spanned {
                node: Statement::For {
                    pattern,
                    iter,
                    body,
                },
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
        let compound_op = if self.match_token(Token::Assign) {
            Some(None)
        } else if self.match_token(Token::PlusEq) {
            Some(Some(crate::frontend::ast::BinaryOp::Add))
        } else if self.match_token(Token::MinusEq) {
            Some(Some(crate::frontend::ast::BinaryOp::Sub))
        } else if self.match_token(Token::StarEq) {
            Some(Some(crate::frontend::ast::BinaryOp::Mul))
        } else if self.match_token(Token::SlashEq) {
            Some(Some(crate::frontend::ast::BinaryOp::Div))
        } else {
            None
        };
        if let Some(op_opt) = compound_op {
            let rhs = self.parse_expr()?;
            match expr {
                Expr::Variable(target) => {
                    let value = match op_opt {
                        None => rhs,
                        Some(op) => Expr::Binary {
                            op,
                            left: Box::new(Expr::Variable(target.clone())),
                            right: Box::new(rhs),
                        },
                    };
                    return Ok(Spanned {
                        node: Statement::Assignment { target, value },
                        span: start..self.previous_span().end,
                    });
                }
                Expr::Index { base, index } => {
                    if let Expr::Variable(target) = *base {
                        let value = match op_opt {
                            None => rhs,
                            Some(op) => Expr::Binary {
                                op,
                                left: Box::new(Expr::Index {
                                    base: Box::new(Expr::Variable(target.clone())),
                                    index: index.clone(),
                                }),
                                right: Box::new(rhs),
                            },
                        };
                        return Ok(Spanned {
                            node: Statement::IndexAssignment {
                                target,
                                index: *index,
                                value,
                            },
                            span: start..self.previous_span().end,
                        });
                    }
                    return Err(ParseError {
                        message: "Index assignment target must be a mutable variable (e.g. m[k] = v or xs[i] = v)".into(),
                        span: start..self.previous_span().end,
                    });
                }
                Expr::FieldAccess { base, field } => {
                    let example = match base.as_ref() {
                        Expr::Variable(v) => format!("`{v} = {v} with {{ {field}: <value> }}`"),
                        Expr::Index { base: idx_base, .. } => {
                            if let Expr::Variable(v) = idx_base.as_ref() {
                                format!("`{v}[i] = {v}[i] with {{ {field}: <value> }}`")
                            } else {
                                format!("`s = s with {{ {field}: <value> }}`")
                            }
                        }
                        _ => format!("`s = s with {{ {field}: <value> }}`"),
                    };
                    return Err(ParseError {
                        message: format!(
                            "Cannot assign directly to struct field '.{}': Nokyma structs are immutable value types. Use functional struct update instead: {}",
                            field, example
                        ),
                        span: start..self.previous_span().end,
                    });
                }
                _ => {
                    return Err(ParseError {
                        message: "Invalid assignment target (expected mutable variable or index expression)".into(),
                        span: start..self.previous_span().end,
                    });
                }
            }
        }

        Ok(Spanned {
            node: Statement::Expr(expr),
            span: start..self.previous_span().end,
        })
    }
}
