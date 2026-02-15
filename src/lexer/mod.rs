pub mod token;

use crate::error::{AxiomError, ErrorKind, Span};
use token::{Token, TokenKind};

pub fn lex(source: &str, file: &str) -> crate::error::Result<Vec<Token>> {
    Lexer::new(source, file).lex_all()
}

struct Lexer<'a> {
    source: &'a str,
    chars: Vec<char>,
    pos: usize,
    file: String,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str, file: &str) -> Self {
        Self {
            source,
            chars: source.chars().collect(),
            pos: 0,
            file: file.to_string(),
        }
    }

    fn lex_all(&mut self) -> crate::error::Result<Vec<Token>> {
        let mut tokens = Vec::new();
        while self.pos < self.chars.len() {
            self.skip_whitespace();
            if self.pos >= self.chars.len() {
                break;
            }
            if self.current() == '-' && self.peek() == Some('-') {
                self.skip_line_comment();
                continue;
            }
            tokens.push(self.lex_token()?);
        }
        tokens.push(Token {
            kind: TokenKind::Eof,
            lexeme: String::new(),
            span: Span::new(self.pos, self.pos, &self.file),
        });
        Ok(tokens)
    }

    fn current(&self) -> char {
        self.chars[self.pos]
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> char {
        let ch = self.chars[self.pos];
        self.pos += 1;
        ch
    }

    fn skip_whitespace(&mut self) {
        while self.pos < self.chars.len() && self.current().is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn skip_line_comment(&mut self) {
        while self.pos < self.chars.len() && self.current() != '\n' {
            self.pos += 1;
        }
    }

    fn single_char(&mut self, kind: TokenKind) -> crate::error::Result<Token> {
        let start = self.pos;
        let ch = self.advance();
        Ok(Token {
            kind,
            lexeme: ch.to_string(),
            span: Span::new(start, self.pos, &self.file),
        })
    }

    fn double_char(&mut self, kind: TokenKind) -> crate::error::Result<Token> {
        let start = self.pos;
        let c1 = self.advance();
        let c2 = self.advance();
        Ok(Token {
            kind,
            lexeme: format!("{c1}{c2}"),
            span: Span::new(start, self.pos, &self.file),
        })
    }

    fn lex_token(&mut self) -> crate::error::Result<Token> {
        let start = self.pos;
        let ch = self.current();

        match ch {
            '"' => self.lex_string(),
            '0'..='9' => self.lex_number(),
            'a'..='z' | 'A'..='Z' | '_' => self.lex_identifier(),
            '(' => self.single_char(TokenKind::LParen),
            ')' => self.single_char(TokenKind::RParen),
            '{' => self.single_char(TokenKind::LBrace),
            '}' => self.single_char(TokenKind::RBrace),
            '[' => self.single_char(TokenKind::LBracket),
            ']' => self.single_char(TokenKind::RBracket),
            ':' => self.single_char(TokenKind::Colon),
            ',' => self.single_char(TokenKind::Comma),
            '.' => self.single_char(TokenKind::Dot),
            ';' => self.single_char(TokenKind::Semicolon),
            '+' => self.single_char(TokenKind::Plus),
            '*' => self.single_char(TokenKind::Star),
            '/' => self.single_char(TokenKind::Slash),
            '|' => self.single_char(TokenKind::Pipe),
            '\\' => self.single_char(TokenKind::Backslash),
            '~' => self.single_char(TokenKind::Tilde),
            '=' => {
                if self.peek() == Some('=') {
                    self.double_char(TokenKind::EqEq)
                } else {
                    self.single_char(TokenKind::Eq)
                }
            }
            '!' => {
                if self.peek() == Some('=') {
                    self.double_char(TokenKind::NotEq)
                } else {
                    self.single_char(TokenKind::Bang)
                }
            }
            '<' => {
                if self.peek() == Some('=') {
                    self.double_char(TokenKind::LtEq)
                } else if self.peek() == Some('-') {
                    self.double_char(TokenKind::LeftArrow)
                } else {
                    self.single_char(TokenKind::Lt)
                }
            }
            '>' => {
                if self.peek() == Some('=') {
                    self.double_char(TokenKind::GtEq)
                } else {
                    self.single_char(TokenKind::Gt)
                }
            }
            '-' => {
                if self.peek() == Some('>') {
                    self.double_char(TokenKind::Arrow)
                } else {
                    self.single_char(TokenKind::Minus)
                }
            }
            '&' => {
                if self.peek() == Some('&') {
                    self.double_char(TokenKind::AndAnd)
                } else {
                    self.single_char(TokenKind::Ampersand)
                }
            }
            _ => Err(AxiomError::lexer(
                ErrorKind::UnexpectedCharacter,
                format!("unexpected character: '{ch}'"),
                Span::new(start, start + 1, &self.file),
            )),
        }
    }

    fn lex_string(&mut self) -> crate::error::Result<Token> {
        let start = self.pos;
        self.advance(); // skip opening "
        let mut value = String::new();
        while self.pos < self.chars.len() && self.current() != '"' {
            if self.current() == '\\' {
                self.advance();
                if self.pos >= self.chars.len() {
                    return Err(AxiomError::lexer(
                        ErrorKind::UnterminatedString,
                        "unterminated string literal",
                        Span::new(start, self.pos, &self.file),
                    ));
                }
                match self.current() {
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    'r' => value.push('\r'),
                    '\\' => value.push('\\'),
                    '"' => value.push('"'),
                    other => value.push(other),
                }
            } else {
                value.push(self.current());
            }
            self.advance();
        }
        if self.pos >= self.chars.len() {
            return Err(AxiomError::lexer(
                ErrorKind::UnterminatedString,
                "unterminated string literal",
                Span::new(start, self.pos, &self.file),
            ));
        }
        self.advance(); // skip closing "
        Ok(Token {
            kind: TokenKind::StringLit,
            lexeme: value,
            span: Span::new(start, self.pos, &self.file),
        })
    }

    fn lex_number(&mut self) -> crate::error::Result<Token> {
        let start = self.pos;
        let mut has_dot = false;
        while self.pos < self.chars.len()
            && (self.current().is_ascii_digit() || self.current() == '.')
        {
            if self.current() == '.' {
                if has_dot {
                    break;
                }
                has_dot = true;
            }
            self.advance();
        }
        let lexeme: String = self.chars[start..self.pos].iter().collect();
        let kind = if has_dot {
            TokenKind::FloatLit
        } else {
            TokenKind::IntLit
        };
        Ok(Token {
            kind,
            lexeme,
            span: Span::new(start, self.pos, &self.file),
        })
    }

    fn lex_identifier(&mut self) -> crate::error::Result<Token> {
        let start = self.pos;
        while self.pos < self.chars.len()
            && (self.current().is_alphanumeric() || self.current() == '_')
        {
            self.advance();
        }
        let lexeme: String = self.chars[start..self.pos].iter().collect();
        let kind = TokenKind::keyword_or_ident(&lexeme);
        Ok(Token {
            kind,
            lexeme,
            span: Span::new(start, self.pos, &self.file),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lex_simple_fn() {
        let tokens = lex("fn main -> Int", "test.ax").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Fn);
        assert_eq!(tokens[1].kind, TokenKind::Ident);
        assert_eq!(tokens[1].lexeme, "main");
        assert_eq!(tokens[2].kind, TokenKind::Arrow);
        assert_eq!(tokens[3].kind, TokenKind::Ident);
        assert_eq!(tokens[4].kind, TokenKind::Eof);
    }

    #[test]
    fn lex_string_literal() {
        let tokens = lex(r#""hello world""#, "test.ax").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::StringLit);
        assert_eq!(tokens[0].lexeme, "hello world");
    }

    #[test]
    fn lex_numbers() {
        let tokens = lex("42 3.14", "test.ax").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::IntLit);
        assert_eq!(tokens[1].kind, TokenKind::FloatLit);
    }

    #[test]
    fn lex_comment_skipped() {
        let tokens = lex("fn -- comment\nmain", "test.ax").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Fn);
        assert_eq!(tokens[1].kind, TokenKind::Ident);
        assert_eq!(tokens[1].lexeme, "main");
    }

    #[test]
    fn lex_agent_keywords() {
        let tokens = lex("capability action plan protocol effect", "test.ax").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Capability);
        assert_eq!(tokens[1].kind, TokenKind::Action);
        assert_eq!(tokens[2].kind, TokenKind::Plan);
        assert_eq!(tokens[3].kind, TokenKind::Protocol);
        assert_eq!(tokens[4].kind, TokenKind::Effect);
    }

    #[test]
    fn lex_operators() {
        let tokens = lex("-> <- == != <= >=", "test.ax").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Arrow);
        assert_eq!(tokens[1].kind, TokenKind::LeftArrow);
        assert_eq!(tokens[2].kind, TokenKind::EqEq);
        assert_eq!(tokens[3].kind, TokenKind::NotEq);
        assert_eq!(tokens[4].kind, TokenKind::LtEq);
        assert_eq!(tokens[5].kind, TokenKind::GtEq);
    }
}
