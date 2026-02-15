pub mod ast;

use crate::error::{AxiomError, ErrorKind, Result, Span};
use crate::lexer::token::{Token, TokenKind};
use ast::*;

pub fn parse(tokens: Vec<Token>, file: &str) -> Result<Module> {
    Parser::new(tokens, file).parse_module()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    file: String,
}

impl Parser {
    fn new(tokens: Vec<Token>, file: &str) -> Self {
        Self {
            tokens,
            pos: 0,
            file: file.to_string(),
        }
    }

    fn parse_module(&mut self) -> Result<Module> {
        let name = if self.at(TokenKind::Module) {
            self.advance();
            let name_token = self.expect(TokenKind::Ident)?;
            self.expect(TokenKind::Where)?;
            Some(name_token.lexeme.clone())
        } else {
            None
        };

        let mut declarations = Vec::new();
        while !self.at(TokenKind::Eof) {
            declarations.push(self.parse_decl()?);
        }

        Ok(Module { name, declarations })
    }

    fn parse_decl(&mut self) -> Result<Decl> {
        match self.peek().kind {
            TokenKind::Fn => Ok(Decl::Function(self.parse_fn_decl()?)),
            TokenKind::Type => Ok(Decl::TypeDecl(self.parse_type_decl()?)),
            TokenKind::Capability => Ok(Decl::Capability(self.parse_capability_decl()?)),
            TokenKind::Action => Ok(Decl::Action(self.parse_action_decl()?)),
            TokenKind::Effect => Ok(Decl::EffectDecl(self.parse_effect_decl()?)),
            _ => {
                let token = self.peek();
                Err(AxiomError::parser(
                    ErrorKind::UnexpectedToken,
                    format!("Expected declaration, found {}", token.kind),
                    token.span.clone(),
                ))
            }
        }
    }

    fn parse_fn_decl(&mut self) -> Result<FnDecl> {
        let start = self.expect(TokenKind::Fn)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();

        let mut params = Vec::new();
        while self.at(TokenKind::LParen) {
            params.push(self.parse_param()?);
        }

        self.expect(TokenKind::Arrow)?;
        let return_type = self.parse_type_expr()?;

        let effects = if self.at(TokenKind::LBracket) {
            self.advance();
            let mut effs = Vec::new();
            if !self.at(TokenKind::RBracket) {
                effs.push(self.expect(TokenKind::Ident)?.lexeme.clone());
                while self.match_token(TokenKind::Comma) {
                    effs.push(self.expect(TokenKind::Ident)?.lexeme.clone());
                }
            }
            self.expect(TokenKind::RBracket)?;
            effs
        } else {
            Vec::new()
        };

        self.expect(TokenKind::Where)?;

        // Parse function body (equation form: name patterns = expr)
        let body_name = self.expect(TokenKind::Ident)?;
        if body_name.lexeme != name {
            return Err(AxiomError::parser(
                ErrorKind::UnexpectedToken,
                format!("Expected equation for '{}', found '{}'", name, body_name.lexeme),
                body_name.span,
            ));
        }

        // Parse patterns (parameter names)
        let mut _patterns = Vec::new();
        for param in &params {
            let pat_name = self.expect(TokenKind::Ident)?;
            if pat_name.lexeme != param.name {
                return Err(AxiomError::parser(
                    ErrorKind::UnexpectedToken,
                    format!("Expected parameter '{}', found '{}'", param.name, pat_name.lexeme),
                    pat_name.span,
                ));
            }
            _patterns.push(pat_name);
        }

        self.expect(TokenKind::Eq)?;
        let body = self.parse_expr()?;

        let span = start.merge(body.span());

        Ok(FnDecl {
            name,
            params,
            return_type,
            effects,
            body,
            span,
        })
    }

    fn parse_param(&mut self) -> Result<Param> {
        let start = self.expect(TokenKind::LParen)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();
        self.expect(TokenKind::Colon)?;
        let ty = self.parse_type_expr()?;
        let end = self.expect(TokenKind::RParen)?.span.clone();

        Ok(Param {
            name,
            ty,
            span: start.merge(&end),
        })
    }

    fn parse_type_decl(&mut self) -> Result<TypeDef> {
        let start = self.expect(TokenKind::Type)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();

        let mut params = Vec::new();
        while self.at(TokenKind::LParen) {
            params.push(self.parse_param()?);
        }

        let kind = if self.at(TokenKind::Colon) {
            self.advance();
            Some(self.parse_type_expr()?)
        } else {
            None
        };

        self.expect(TokenKind::Where)?;

        let mut constructors = Vec::new();
        while !self.is_at_next_decl() && !self.at(TokenKind::Eof) {
            constructors.push(self.parse_constructor()?);
        }

        let span = if let Some(last_ctor) = constructors.last() {
            start.merge(&last_ctor.span)
        } else {
            start
        };

        Ok(TypeDef {
            name,
            params,
            kind,
            constructors,
            span,
        })
    }

    fn parse_constructor(&mut self) -> Result<Constructor> {
        // Constructor names can be identifiers or keywords like True/False
        let start_token = if self.at(TokenKind::Ident) {
            self.advance()
        } else if self.at(TokenKind::True) || self.at(TokenKind::False) {
            self.advance()
        } else {
            return Err(AxiomError::parser(
                ErrorKind::ExpectedToken,
                format!("Expected constructor name, found {}", self.peek().kind),
                self.peek().span.clone(),
            ));
        };
        let name = start_token.lexeme.clone();
        self.expect(TokenKind::Colon)?;

        // Parse constructor type (fields are arrow-separated types)
        let mut fields = Vec::new();
        let first_type = self.parse_type_expr_atom()?;
        let first_type_span = first_type.span().clone();

        if self.at(TokenKind::Arrow) {
            // Constructor with fields: Field1 -> Field2 -> ReturnType
            fields.push(first_type);
            while self.at(TokenKind::Arrow) {
                self.advance();
                let next_type = self.parse_type_expr_atom()?;
                if self.at(TokenKind::Arrow) {
                    fields.push(next_type);
                } else {
                    // Last type is the return type (the type being constructed)
                    // We don't include it in fields
                    break;
                }
            }
        }
        // If no arrow, it's a nullary constructor (no fields)

        let end = if let Some(last_field) = fields.last() {
            last_field.span().clone()
        } else {
            first_type_span
        };

        Ok(Constructor {
            name,
            fields,
            span: start_token.span.merge(&end),
        })
    }

    fn parse_capability_decl(&mut self) -> Result<CapabilityDecl> {
        let start = self.expect(TokenKind::Capability)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();
        self.expect(TokenKind::LBrace)?;

        let mut actions = Vec::new();
        let mut constraints = Vec::new();

        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Action) {
                actions.push(self.parse_action_sig()?);
            } else if self.at(TokenKind::Constraint) {
                constraints.push(self.parse_constraint()?);
            } else {
                let token = self.peek();
                return Err(AxiomError::parser(
                    ErrorKind::UnexpectedToken,
                    format!("Expected 'action' or 'constraint', found {}", token.kind),
                    token.span.clone(),
                ));
            }
        }

        let end = self.expect(TokenKind::RBrace)?.span.clone();

        Ok(CapabilityDecl {
            name,
            actions,
            constraints,
            span: start.merge(&end),
        })
    }

    fn parse_action_sig(&mut self) -> Result<ActionSig> {
        let start = self.expect(TokenKind::Action)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();

        let mut params = Vec::new();
        while self.at(TokenKind::LParen) {
            params.push(self.parse_param()?);
        }

        self.expect(TokenKind::Arrow)?;
        let return_type = self.parse_type_expr()?;

        Ok(ActionSig {
            name,
            params,
            return_type: return_type.clone(),
            span: start.merge(return_type.span()),
        })
    }

    fn parse_action_decl(&mut self) -> Result<ActionDecl> {
        let start = self.expect(TokenKind::Action)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();

        let mut preconditions = Vec::new();
        let mut postconditions = Vec::new();
        let mut effects = Vec::new();

        self.expect(TokenKind::LBrace)?;

        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            match self.peek().kind {
                TokenKind::Pre => {
                    self.advance();
                    self.expect(TokenKind::Colon)?;
                    preconditions.push(self.parse_expr()?);
                }
                TokenKind::Post => {
                    self.advance();
                    self.expect(TokenKind::Colon)?;
                    postconditions.push(self.parse_expr()?);
                }
                TokenKind::Effect => {
                    self.advance();
                    self.expect(TokenKind::Colon)?;
                    effects.push(self.expect(TokenKind::Ident)?.lexeme.clone());
                }
                _ => break,
            }
        }

        self.expect(TokenKind::RBrace)?;

        let mut params = Vec::new();
        while self.at(TokenKind::LParen) {
            params.push(self.parse_param()?);
        }

        self.expect(TokenKind::Arrow)?;
        let return_type = self.parse_type_expr()?;

        let body = if self.at(TokenKind::Where) {
            self.advance();
            Some(self.parse_expr()?)
        } else {
            None
        };

        let end_span = body.as_ref().map(|e| e.span().clone()).unwrap_or_else(|| return_type.span().clone());

        Ok(ActionDecl {
            name,
            preconditions,
            postconditions,
            effects,
            params,
            return_type,
            body,
            span: start.merge(&end_span),
        })
    }

    fn parse_effect_decl(&mut self) -> Result<EffectDef> {
        let start = self.expect(TokenKind::Effect)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();

        Ok(EffectDef {
            name,
            span: start,
        })
    }

    fn parse_constraint(&mut self) -> Result<ConstraintDef> {
        let start = self.expect(TokenKind::Constraint)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();
        self.expect(TokenKind::Colon)?;
        let value = self.parse_expr()?;

        Ok(ConstraintDef {
            name,
            value: value.clone(),
            span: start.merge(value.span()),
        })
    }

    fn parse_type_expr(&mut self) -> Result<TypeExpr> {
        self.parse_type_arrow()
    }

    fn parse_type_arrow(&mut self) -> Result<TypeExpr> {
        let mut left = self.parse_type_app()?;

        while self.at(TokenKind::Arrow) {
            self.advance();
            let right = self.parse_type_app()?;
            let span = left.span().merge(right.span());
            left = TypeExpr::Arrow(Box::new(left), Box::new(right), span);
        }

        Ok(left)
    }

    fn parse_type_app(&mut self) -> Result<TypeExpr> {
        let base = self.parse_type_expr_atom()?;

        let mut args = Vec::new();
        while !self.at_type_terminator() {
            args.push(self.parse_type_expr_atom()?);
        }

        if args.is_empty() {
            Ok(base)
        } else {
            let span = base.span().merge(args.last().unwrap().span());
            Ok(TypeExpr::App(Box::new(base), args, span))
        }
    }

    fn parse_type_expr_atom(&mut self) -> Result<TypeExpr> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Ident => {
                let name = self.advance().lexeme.clone();
                Ok(TypeExpr::Named(name, token.span.clone()))
            }
            TokenKind::LParen => {
                self.advance();

                // Check for Pi type: (x : A) -> B
                if self.at(TokenKind::Ident) {
                    let lookahead_pos = self.pos;
                    let param_name = self.advance().lexeme.clone();

                    if self.at(TokenKind::Colon) {
                        // This is a Pi type
                        self.advance();
                        let param_type = self.parse_type_expr()?;
                        self.expect(TokenKind::RParen)?;
                        self.expect(TokenKind::Arrow)?;
                        let body = self.parse_type_expr()?;
                        let body_span = body.span().clone();
                        let span = token.span.merge(&body_span);
                        return Ok(TypeExpr::Pi(param_name, Box::new(param_type), Box::new(body), span));
                    } else {
                        // Not a Pi type, backtrack
                        self.pos = lookahead_pos;
                    }
                }

                // Regular parenthesized type
                let ty = self.parse_type_expr()?;
                self.expect(TokenKind::RParen)?;
                Ok(ty)
            }
            TokenKind::LBracket => {
                // Effect-annotated type: [E1, E2] T
                self.advance();
                let mut effects = Vec::new();
                if !self.at(TokenKind::RBracket) {
                    effects.push(self.expect(TokenKind::Ident)?.lexeme.clone());
                    while self.match_token(TokenKind::Comma) {
                        effects.push(self.expect(TokenKind::Ident)?.lexeme.clone());
                    }
                }
                self.expect(TokenKind::RBracket)?;
                let ty = self.parse_type_expr_atom()?;
                let ty_span = ty.span().clone();
                let span = token.span.merge(&ty_span);
                Ok(TypeExpr::Effectful(effects, Box::new(ty), span))
            }
            TokenKind::LBrace => {
                // Refinement type: { x : T | pred }
                self.advance();
                let var_name = self.expect(TokenKind::Ident)?.lexeme.clone();
                self.expect(TokenKind::Colon)?;
                let ty = self.parse_type_expr()?;
                self.expect(TokenKind::Pipe)?;
                let pred = self.parse_expr()?;
                let end = self.expect(TokenKind::RBrace)?.span.clone();
                let span = token.span.merge(&end);
                Ok(TypeExpr::Refinement(var_name, Box::new(ty), Box::new(pred), span))
            }
            _ => Err(AxiomError::parser(
                ErrorKind::UnexpectedToken,
                format!("Expected type expression, found {}", token.kind),
                token.span.clone(),
            )),
        }
    }

    fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_expr_prec(0)
    }

    fn parse_expr_prec(&mut self, min_prec: u8) -> Result<Expr> {
        let mut left = self.parse_expr_prefix()?;

        loop {
            let token = self.peek();

            // Check for binary operators
            if let Some((op, prec)) = self.binary_op_prec(token.kind) {
                if prec < min_prec {
                    break;
                }
                self.advance();
                let right = self.parse_expr_prec(prec + 1)?;
                let span = left.span().merge(right.span());
                left = Expr::BinOp(op, Box::new(left), Box::new(right), span);
            } else if self.at(TokenKind::Dot) {
                // Field access
                self.advance();
                let field = self.expect(TokenKind::Ident)?.lexeme.clone();
                let span = left.span().clone();
                left = Expr::Field(Box::new(left), field.clone(), span);
            } else if !self.at_expr_terminator() && self.can_start_expr() {
                // Function application (highest precedence)
                let mut args = vec![self.parse_expr_atom()?];
                while !self.at_expr_terminator() && self.can_start_expr() {
                    args.push(self.parse_expr_atom()?);
                }
                let span = left.span().merge(args.last().unwrap().span());
                left = Expr::App(Box::new(left), args, span);
            } else {
                break;
            }
        }

        Ok(left)
    }

    fn parse_expr_prefix(&mut self) -> Result<Expr> {
        let token = self.peek();
        match token.kind {
            TokenKind::Backslash => self.parse_lambda(),
            TokenKind::Let => self.parse_let(),
            TokenKind::If => self.parse_if(),
            TokenKind::Match => self.parse_match(),
            TokenKind::Minus | TokenKind::Bang => {
                let op_token = self.advance();
                let op = match op_token.kind {
                    TokenKind::Minus => UnaryOp::Neg,
                    TokenKind::Bang => UnaryOp::Not,
                    _ => unreachable!(),
                };
                let expr = self.parse_expr_prec(80)?; // High precedence for unary
                let span = op_token.span.merge(expr.span());
                Ok(Expr::UnaryOp(op, Box::new(expr), span))
            }
            _ => self.parse_expr_postfix(),
        }
    }

    fn parse_expr_postfix(&mut self) -> Result<Expr> {
        let mut expr = self.parse_expr_atom()?;

        // Type annotation
        if self.at(TokenKind::Colon) {
            self.advance();
            let ty = self.parse_type_expr()?;
            let span = expr.span().merge(ty.span());
            expr = Expr::Ann(Box::new(expr), ty, span);
        }

        Ok(expr)
    }

    fn parse_expr_atom(&mut self) -> Result<Expr> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::IntLit => {
                let t = self.advance();
                let val = t.lexeme.parse::<i64>().map_err(|_| {
                    AxiomError::parser(
                        ErrorKind::UnexpectedToken,
                        format!("Invalid integer literal: {}", t.lexeme),
                        t.span.clone(),
                    )
                })?;
                Ok(Expr::IntLit(val, t.span))
            }
            TokenKind::FloatLit => {
                let t = self.advance();
                let val = t.lexeme.parse::<f64>().map_err(|_| {
                    AxiomError::parser(
                        ErrorKind::UnexpectedToken,
                        format!("Invalid float literal: {}", t.lexeme),
                        t.span.clone(),
                    )
                })?;
                Ok(Expr::FloatLit(val, t.span))
            }
            TokenKind::StringLit => {
                let t = self.advance();
                Ok(Expr::StringLit(t.lexeme.clone(), t.span))
            }
            TokenKind::True => {
                let t = self.advance();
                Ok(Expr::BoolLit(true, t.span))
            }
            TokenKind::False => {
                let t = self.advance();
                Ok(Expr::BoolLit(false, t.span))
            }
            TokenKind::Ident => {
                let t = self.advance();
                Ok(Expr::Var(t.lexeme.clone(), t.span))
            }
            TokenKind::LParen => {
                let start_span = token.span.clone();
                self.advance();
                if self.at(TokenKind::RParen) {
                    let end = self.advance().span;
                    return Ok(Expr::Unit(start_span.merge(&end)));
                }
                let expr = self.parse_expr()?;
                self.expect(TokenKind::RParen)?;
                Ok(expr)
            }
            TokenKind::Do => self.parse_do_block(),
            _ => Err(AxiomError::parser(
                ErrorKind::UnexpectedToken,
                format!("Expected expression, found {}", token.kind),
                token.span.clone(),
            )),
        }
    }

    fn parse_lambda(&mut self) -> Result<Expr> {
        let start = self.expect(TokenKind::Backslash)?.span.clone();

        let mut params = Vec::new();
        loop {
            if self.at(TokenKind::Arrow) {
                break;
            }
            let name = self.expect(TokenKind::Ident)?.lexeme.clone();
            // Lambda parameters can optionally have type annotations
            let ty = if self.at(TokenKind::Colon) {
                self.advance();
                self.parse_type_expr()?
            } else {
                // Use a placeholder type
                TypeExpr::Named("_".to_string(), Span::new(0, 0, &self.file))
            };
            params.push(Param {
                name,
                ty,
                span: start.clone(),
            });
        }

        self.expect(TokenKind::Arrow)?;
        let body = self.parse_expr()?;
        let span = start.merge(body.span());

        Ok(Expr::Lambda(params, Box::new(body), span))
    }

    fn parse_let(&mut self) -> Result<Expr> {
        let start = self.expect(TokenKind::Let)?.span.clone();
        let name = self.expect(TokenKind::Ident)?.lexeme.clone();

        let ty = if self.at(TokenKind::Colon) {
            self.advance();
            Some(self.parse_type_expr()?)
        } else {
            None
        };

        self.expect(TokenKind::Eq)?;
        let value = self.parse_expr()?;
        self.expect(TokenKind::In)?;
        let body = self.parse_expr()?;
        let span = start.merge(body.span());

        Ok(Expr::Let(name, ty, Box::new(value), Box::new(body), span))
    }

    fn parse_if(&mut self) -> Result<Expr> {
        let start = self.expect(TokenKind::If)?.span.clone();
        let cond = self.parse_expr()?;
        self.expect(TokenKind::Then)?;
        let then_branch = self.parse_expr()?;
        self.expect(TokenKind::Else)?;
        let else_branch = self.parse_expr()?;
        let span = start.merge(else_branch.span());

        Ok(Expr::If(Box::new(cond), Box::new(then_branch), Box::new(else_branch), span))
    }

    fn parse_match(&mut self) -> Result<Expr> {
        let start = self.expect(TokenKind::Match)?.span.clone();
        let scrutinee = self.parse_expr()?;
        self.expect(TokenKind::With)?;

        let mut arms = Vec::new();
        while !self.is_at_next_decl() && !self.at(TokenKind::Eof) && !self.at(TokenKind::End) {
            arms.push(self.parse_match_arm()?);
        }

        let span = if let Some(last_arm) = arms.last() {
            start.merge(&last_arm.span)
        } else {
            start
        };

        Ok(Expr::Match(Box::new(scrutinee), arms, span))
    }

    fn parse_match_arm(&mut self) -> Result<MatchArm> {
        let pattern = self.parse_pattern()?;
        self.expect(TokenKind::Arrow)?;
        let body = self.parse_expr()?;
        let span = pattern.span().merge(body.span());

        Ok(MatchArm { pattern, body, span })
    }

    fn parse_pattern(&mut self) -> Result<Pattern> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Ident if token.lexeme == "_" => {
                let t = self.advance();
                Ok(Pattern::Wildcard(t.span))
            }
            TokenKind::Ident => {
                let start_token = self.advance();
                let name = start_token.lexeme.clone();
                let start_span = start_token.span.clone();

                // Check if this is a constructor pattern with arguments
                let mut args = Vec::new();
                while !self.at(TokenKind::Arrow) && !self.at(TokenKind::Pipe) && self.can_start_pattern() {
                    args.push(self.parse_pattern_atom()?);
                }

                if args.is_empty() {
                    // Could be either a variable or nullary constructor
                    // For now, treat uppercase as constructor, lowercase as variable
                    if name.chars().next().unwrap().is_uppercase() {
                        Ok(Pattern::Constructor(name, vec![], start_span))
                    } else {
                        Ok(Pattern::Var(name, start_span))
                    }
                } else {
                    let last_span = args.last().unwrap().span().clone();
                    let span = start_span.merge(&last_span);
                    Ok(Pattern::Constructor(name, args, span))
                }
            }
            TokenKind::IntLit => {
                let t = self.advance();
                let val = t.lexeme.parse::<i64>().unwrap();
                Ok(Pattern::IntLit(val, t.span))
            }
            TokenKind::StringLit => {
                let t = self.advance();
                Ok(Pattern::StringLit(t.lexeme.clone(), t.span))
            }
            TokenKind::True => {
                let t = self.advance();
                Ok(Pattern::BoolLit(true, t.span))
            }
            TokenKind::False => {
                let t = self.advance();
                Ok(Pattern::BoolLit(false, t.span))
            }
            TokenKind::LParen => {
                self.advance();
                let pat = self.parse_pattern()?;
                self.expect(TokenKind::RParen)?;
                Ok(pat)
            }
            _ => Err(AxiomError::parser(
                ErrorKind::UnexpectedToken,
                format!("Expected pattern, found {}", token.kind),
                token.span.clone(),
            )),
        }
    }

    fn parse_pattern_atom(&mut self) -> Result<Pattern> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Ident if token.lexeme == "_" => {
                let t = self.advance();
                Ok(Pattern::Wildcard(t.span))
            }
            TokenKind::Ident => {
                let t = self.advance();
                Ok(Pattern::Var(t.lexeme.clone(), t.span))
            }
            TokenKind::IntLit => {
                let t = self.advance();
                let val = t.lexeme.parse::<i64>().unwrap();
                Ok(Pattern::IntLit(val, t.span))
            }
            TokenKind::LParen => {
                self.advance();
                let pat = self.parse_pattern()?;
                self.expect(TokenKind::RParen)?;
                Ok(pat)
            }
            _ => Err(AxiomError::parser(
                ErrorKind::UnexpectedToken,
                format!("Expected pattern atom, found {}", token.kind),
                token.span.clone(),
            )),
        }
    }

    fn parse_do_block(&mut self) -> Result<Expr> {
        let start = self.expect(TokenKind::Do)?.span.clone();
        self.expect(TokenKind::LBrace)?;

        let mut stmts = Vec::new();
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }

        let end = self.expect(TokenKind::RBrace)?.span.clone();
        Ok(Expr::Block(stmts, start.merge(&end)))
    }

    fn parse_stmt(&mut self) -> Result<Stmt> {
        if self.at(TokenKind::Let) {
            let start = self.advance().span.clone();
            let name = self.expect(TokenKind::Ident)?.lexeme.clone();

            let ty = if self.at(TokenKind::Colon) {
                self.advance();
                Some(self.parse_type_expr()?)
            } else {
                None
            };

            self.expect(TokenKind::Eq)?;
            let value = self.parse_expr()?;
            Ok(Stmt::Let(name, ty, value, start))
        } else {
            let expr = self.parse_expr()?;
            let span = expr.span().clone();

            if self.at(TokenKind::LeftArrow) {
                // Monadic bind
                if let Expr::Var(name, _) = expr {
                    self.advance();
                    let value = self.parse_expr()?;
                    Ok(Stmt::Bind(name, value, span))
                } else {
                    Err(AxiomError::parser(
                        ErrorKind::UnexpectedToken,
                        "Left side of '<-' must be a variable",
                        span,
                    ))
                }
            } else {
                Ok(Stmt::Expr(expr, span))
            }
        }
    }

    fn binary_op_prec(&self, kind: TokenKind) -> Option<(BinOp, u8)> {
        match kind {
            TokenKind::Plus => Some((BinOp::Add, 50)),
            TokenKind::Minus => Some((BinOp::Sub, 50)),
            TokenKind::Star => Some((BinOp::Mul, 60)),
            TokenKind::Slash => Some((BinOp::Div, 60)),
            TokenKind::EqEq => Some((BinOp::Eq, 40)),
            TokenKind::NotEq => Some((BinOp::NotEq, 40)),
            TokenKind::Lt => Some((BinOp::Lt, 40)),
            TokenKind::Gt => Some((BinOp::Gt, 40)),
            TokenKind::LtEq => Some((BinOp::LtEq, 40)),
            TokenKind::GtEq => Some((BinOp::GtEq, 40)),
            TokenKind::AndAnd => Some((BinOp::And, 30)),
            _ => None,
        }
    }

    // Helper methods
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        token
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.peek().kind == kind
    }

    fn match_token(&mut self, kind: TokenKind) -> bool {
        if self.at(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: TokenKind) -> Result<Token> {
        let token = self.peek();
        if token.kind == kind {
            Ok(self.advance())
        } else {
            Err(AxiomError::parser(
                ErrorKind::ExpectedToken,
                format!("Expected {}, found {}", kind, token.kind),
                token.span.clone(),
            ))
        }
    }

    fn at_type_terminator(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Arrow
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
                | TokenKind::Comma
                | TokenKind::Where
                | TokenKind::Pipe
                | TokenKind::Eof
        )
    }

    fn at_expr_terminator(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::RParen
                | TokenKind::RBrace
                | TokenKind::RBracket
                | TokenKind::Then
                | TokenKind::Else
                | TokenKind::In
                | TokenKind::Comma
                | TokenKind::Semicolon
                | TokenKind::Arrow
                | TokenKind::Pipe
                | TokenKind::With
                | TokenKind::End
                | TokenKind::Eof
        )
    }

    fn can_start_expr(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::IntLit
                | TokenKind::FloatLit
                | TokenKind::StringLit
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Ident
                | TokenKind::LParen
                | TokenKind::Backslash
                | TokenKind::Let
                | TokenKind::If
                | TokenKind::Match
                | TokenKind::Do
                | TokenKind::Minus
                | TokenKind::Bang
        )
    }

    fn can_start_pattern(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Ident
                | TokenKind::IntLit
                | TokenKind::StringLit
                | TokenKind::True
                | TokenKind::False
                | TokenKind::LParen
        )
    }

    fn is_at_next_decl(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Fn
                | TokenKind::Type
                | TokenKind::Capability
                | TokenKind::Action
                | TokenKind::Effect
        )
    }
}

impl Pattern {
    fn span(&self) -> &Span {
        match self {
            Pattern::Wildcard(s) => s,
            Pattern::Var(_, s) => s,
            Pattern::Constructor(_, _, s) => s,
            Pattern::IntLit(_, s) => s,
            Pattern::StringLit(_, s) => s,
            Pattern::BoolLit(_, s) => s,
        }
    }
}
