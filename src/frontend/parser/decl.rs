use super::{ParseError, Parser};
use crate::frontend::ast::*;
use crate::frontend::lexer::Token;

type GenericParamsWithBounds = (Vec<String>, Vec<(String, Vec<String>)>);

impl Parser {
    pub(super) fn parse_import_decl(&mut self) -> Result<String, ParseError> {
        self.expect(Token::KwImport)?;
        if let Some(Token::StringLit(path)) = self.peek_token() {
            self.advance();
            if let Some(Token::Ident(kw)) = self.peek_token()
                && kw == "as"
            {
                self.advance();
                let alias = self.expect_identifier()?;
                return Ok(format!("{} as {}", path, alias));
            }
            Ok(path)
        } else {
            Err(ParseError {
                message: "Se esperaba una ruta de archivo entre comillas tras 'import' (ej. import \"utils.nk\")".into(),
                span: self.current_span(),
            })
        }
    }

    fn parse_optional_generic_params(&mut self) -> Result<Vec<String>, ParseError> {
        let (generics, _) = self.parse_optional_generic_params_with_bounds()?;
        Ok(generics)
    }

    fn parse_optional_generic_params_with_bounds(
        &mut self,
    ) -> Result<GenericParamsWithBounds, ParseError> {
        let mut generics = Vec::new();
        let mut bounds = Vec::new();
        if self.match_token(Token::LBracket) {
            while !self.check(Token::RBracket) && !self.is_at_end() {
                let param = self.expect_identifier()?;
                if self.match_token(Token::Colon) {
                    let mut param_bounds = Vec::new();
                    param_bounds.push(self.expect_identifier()?);
                    while self.match_token(Token::Plus) {
                        param_bounds.push(self.expect_identifier()?);
                    }
                    bounds.push((param.clone(), param_bounds));
                }
                generics.push(param);
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RBracket)?;
        }
        Ok((generics, bounds))
    }

    pub(super) fn parse_struct_decl(
        &mut self,
        docs: Vec<String>,
    ) -> Result<StructDecl, ParseError> {
        self.expect(Token::KwStruct)?;
        let name = self.expect_identifier()?;
        let generics = self.parse_optional_generic_params()?;
        self.expect(Token::LBrace)?;

        let mut fields = Vec::new();
        while !self.check(Token::RBrace) && !self.is_at_end() {
            let _ = self.collect_doc_comments();
            if self.check(Token::RBrace) {
                break;
            }
            let field_name = self.expect_identifier()?;
            self.expect(Token::Colon)?;
            let type_expr = self.parse_type_expr()?;
            let constraint = if self.match_token(Token::KwWhere) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            fields.push(FieldDecl {
                name: field_name,
                type_expr,
                constraint,
            });
            if !self.match_token(Token::Comma) {
                break;
            }
        }

        self.expect(Token::RBrace)?;
        Ok(StructDecl {
            docs,
            name,
            generics,
            fields,
            is_newtype: false,
        })
    }

    pub(super) fn parse_newtype_decl(
        &mut self,
        docs: Vec<String>,
    ) -> Result<StructDecl, ParseError> {
        // Consume contextual 'newtype' identifier
        self.advance();
        let name = self.expect_identifier()?;
        let generics = self.parse_optional_generic_params()?;
        self.expect(Token::Assign)?;
        let inner_type = self.parse_type_expr()?;
        Ok(StructDecl {
            docs,
            name,
            generics,
            fields: vec![FieldDecl {
                name: "value".to_string(),
                type_expr: inner_type,
                constraint: None,
            }],
            is_newtype: true,
        })
    }

    pub(super) fn parse_type_decl(&mut self, docs: Vec<String>) -> Result<TypeDecl, ParseError> {
        self.expect(Token::KwType)?;
        let name = self.expect_identifier()?;
        let generics = self.parse_optional_generic_params()?;
        self.expect(Token::Assign)?;
        let type_expr = self.parse_type_expr()?;
        let refinement = if self.match_token(Token::KwWhere) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        Ok(TypeDecl {
            docs,
            name,
            generics,
            type_expr,
            refinement,
        })
    }

    pub(super) fn parse_type_expr(&mut self) -> Result<TypeExpr, ParseError> {
        if self.match_token(Token::KwStruct) {
            self.expect(Token::LBrace)?;
            let mut fields = Vec::new();
            while !self.check(Token::RBrace) && !self.is_at_end() {
                let _ = self.collect_doc_comments();
                let name = self.expect_identifier()?;
                self.expect(Token::Colon)?;
                let type_expr = self.parse_type_expr()?;
                fields.push(FieldDecl {
                    name,
                    type_expr,
                    constraint: None,
                });
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RBrace)?;
            return Ok(TypeExpr::Product(fields));
        }

        if self.match_token(Token::KwChannel) {
            self.expect(Token::LBracket)?;
            let inner = self.parse_type_expr()?;
            self.expect(Token::RBracket)?;
            return Ok(TypeExpr::Channel(Box::new(inner)));
        }

        if self.match_token(Token::LParen) {
            let mut elems = Vec::new();
            while !self.check(Token::RParen) && !self.is_at_end() {
                elems.push(self.parse_type_expr()?);
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RParen)?;
            if elems.len() == 1 {
                return Ok(elems.into_iter().next().unwrap());
            }
            return Ok(TypeExpr::Simple {
                qualifier: None,
                name: "Tuple".into(),
                generics: elems,
            });
        }

        let qualifier = if self.match_token(Token::KwUnique) {
            Some(LinearQualifier::Unique)
        } else if self.match_token(Token::KwBorrow) {
            if self.match_token(Token::KwMut) {
                Some(LinearQualifier::MutableBorrow)
            } else {
                Some(LinearQualifier::Borrow)
            }
        } else {
            None
        };

        let name_span = self.current_span();
        let name = self.expect_identifier()?;

        if self.match_token(Token::DoubleColon) {
            let type_name = self.expect_identifier()?;
            let end = self.previous_span().end;
            return Err(ParseError {
                message: format!(
                    "Qualified type '{}::{}' is not valid in Nokyma: imported types are in flat scope, use '{}' directly without a module prefix",
                    name, type_name, type_name
                ),
                span: name_span.start..end,
            });
        }

        // Tipo función tipado `Fn(T1, T2) -> R`
        if qualifier.is_none() && name == "Fn" && self.match_token(Token::LParen) {
            let mut params = Vec::new();
            while !self.check(Token::RParen) && !self.is_at_end() {
                params.push(self.parse_type_expr()?);
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RParen)?;
            let ret = if self.match_token(Token::Arrow) {
                self.parse_type_expr()?
            } else {
                TypeExpr::Simple {
                    qualifier: None,
                    name: "Unit".into(),
                    generics: vec![],
                }
            };
            return Ok(TypeExpr::Fn {
                params,
                ret: Box::new(ret),
            });
        }

        // Si no hay calificador ni genéricos `[T]` y sigue `(` o `|`, es un Tipo Suma (ADT)
        if qualifier.is_none() && (self.check(Token::LParen) || self.check(Token::Bar)) {
            let mut variants = Vec::new();
            variants.push(self.parse_variant_after_name(name)?);

            while self.match_token(Token::Bar) {
                let next_name = self.expect_identifier()?;
                variants.push(self.parse_variant_after_name(next_name)?);
            }

            return Ok(TypeExpr::Sum(variants));
        }

        let mut generics = Vec::new();
        if self.match_token(Token::LBracket) {
            while !self.check(Token::RBracket) && !self.is_at_end() {
                generics.push(self.parse_type_expr()?);
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RBracket)?;
        }

        Ok(TypeExpr::Simple {
            qualifier,
            name,
            generics,
        })
    }

    fn parse_variant_after_name(&mut self, name: String) -> Result<Variant, ParseError> {
        let mut parameters = Vec::new();
        if self.match_token(Token::LParen) {
            while !self.check(Token::RParen) && !self.is_at_end() {
                parameters.push(self.parse_type_expr()?);
                if !self.match_token(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::RParen)?;
        }
        Ok(Variant { name, parameters })
    }

    pub(super) fn parse_interface_decl(
        &mut self,
        docs: Vec<String>,
    ) -> Result<InterfaceDecl, ParseError> {
        self.expect(Token::KwInterface)?;
        let name = self.expect_identifier()?;
        self.expect(Token::LBrace)?;

        let mut methods = Vec::new();
        while !self.check(Token::RBrace) && !self.is_at_end() {
            let m_docs = self.collect_doc_comments();
            if self.check(Token::RBrace) {
                break;
            }
            methods.push(self.parse_interface_method(m_docs)?);
        }

        self.expect(Token::RBrace)?;
        Ok(InterfaceDecl {
            docs,
            name,
            methods,
        })
    }

    fn parse_interface_method(&mut self, docs: Vec<String>) -> Result<InterfaceMethod, ParseError> {
        self.expect(Token::KwFn)?;
        let name = self.expect_identifier()?;
        self.expect(Token::LParen)?;
        let mut params = Vec::new();
        while !self.check(Token::RParen) && !self.is_at_end() {
            params.push(self.parse_param()?);
            if !self.match_token(Token::Comma) {
                break;
            }
        }
        self.expect(Token::RParen)?;

        let return_type = if self.match_token(Token::Arrow) {
            Some(self.parse_type_expr()?)
        } else {
            None
        };

        let mut contracts = Vec::new();
        while self.check(Token::KwRequires) || self.check(Token::KwEnsures) {
            if self.match_token(Token::KwRequires) {
                contracts.push(ContractClause::Requires(self.parse_expr()?));
            } else if self.match_token(Token::KwEnsures) {
                contracts.push(ContractClause::Ensures(self.parse_expr()?));
            }
        }

        Ok(InterfaceMethod {
            docs,
            name,
            params,
            return_type,
            contracts,
        })
    }

    pub(super) fn parse_impl_decl(&mut self, docs: Vec<String>) -> Result<ImplDecl, ParseError> {
        self.expect(Token::KwImpl)?;
        let first_ident = self.expect_identifier()?;
        let (interface_name, target_type) = if self.match_token(Token::KwFor) {
            let target = self.expect_identifier()?;
            (Some(first_ident), target)
        } else {
            (None, first_ident)
        };

        self.expect(Token::LBrace)?;
        let mut methods = Vec::new();
        while !self.check(Token::RBrace) && !self.is_at_end() {
            let m_docs = self.collect_doc_comments();
            if self.check(Token::RBrace) {
                break;
            }
            methods.push(self.parse_fn_decl(m_docs)?);
        }
        self.expect(Token::RBrace)?;

        Ok(ImplDecl {
            docs,
            interface_name,
            target_type,
            methods,
        })
    }

    pub(super) fn parse_fn_decl(&mut self, docs: Vec<String>) -> Result<FnDecl, ParseError> {
        self.expect(Token::KwFn)?;
        let name = self.expect_identifier()?;
        let (generics, generic_bounds) = self.parse_optional_generic_params_with_bounds()?;
        self.expect(Token::LParen)?;
        let mut params = Vec::new();
        while !self.check(Token::RParen) && !self.is_at_end() {
            params.push(self.parse_param()?);
            if !self.match_token(Token::Comma) {
                break;
            }
        }
        self.expect(Token::RParen)?;

        let return_type = if self.match_token(Token::Arrow) {
            Some(self.parse_type_expr()?)
        } else {
            None
        };

        let mut contracts = Vec::new();
        while self.check(Token::KwRequires) || self.check(Token::KwEnsures) {
            if self.match_token(Token::KwRequires) {
                contracts.push(ContractClause::Requires(self.parse_expr()?));
            } else if self.match_token(Token::KwEnsures) {
                contracts.push(ContractClause::Ensures(self.parse_expr()?));
            }
        }

        Ok(FnDecl {
            docs,
            name,
            generics,
            generic_bounds,
            params,
            return_type,
            contracts,
            body: self.parse_block()?,
        })
    }

    pub(super) fn parse_task_decl(&mut self, docs: Vec<String>) -> Result<TaskDecl, ParseError> {
        self.expect(Token::KwTask)?;
        let name = self.expect_identifier()?;
        self.expect(Token::LParen)?;
        let mut params = Vec::new();
        while !self.check(Token::RParen) && !self.is_at_end() {
            params.push(self.parse_param()?);
            if !self.match_token(Token::Comma) {
                break;
            }
        }
        self.expect(Token::RParen)?;
        Ok(TaskDecl {
            docs,
            name,
            params,
            body: self.parse_block()?,
        })
    }

    pub(super) fn parse_test_decl(&mut self, docs: Vec<String>) -> Result<TestDecl, ParseError> {
        self.expect(Token::KwTest)?;
        let name = match self.peek_token() {
            Some(Token::StringLit(s)) => {
                self.advance();
                s
            }
            _ => {
                return Err(ParseError {
                    message: "Expected string literal test name after 'test'".into(),
                    span: self.current_span(),
                });
            }
        };
        Ok(TestDecl {
            docs,
            name,
            body: self.parse_block()?,
        })
    }

    fn parse_param(&mut self) -> Result<Param, ParseError> {
        let qualifier = if self.match_token(Token::KwUnique) {
            Some(LinearQualifier::Unique)
        } else if self.match_token(Token::KwBorrow) {
            if self.match_token(Token::KwMut) {
                Some(LinearQualifier::MutableBorrow)
            } else {
                Some(LinearQualifier::Borrow)
            }
        } else {
            None
        };

        let name = self.expect_identifier()?;
        self.expect(Token::Colon)?;
        let type_expr = self.parse_type_expr()?;
        let default_value = if self.match_token(Token::Assign) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        Ok(Param {
            qualifier,
            name,
            type_expr,
            default_value,
        })
    }
}
