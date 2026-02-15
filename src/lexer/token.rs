use crate::error::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub lexeme: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    // Literals
    IntLit,
    FloatLit,
    StringLit,
    Ident,

    // Keywords - Core
    Fn,
    Type,
    Let,
    In,
    Match,
    With,
    If,
    Then,
    Else,
    Do,
    End,
    Where,
    Module,
    Import,
    True,
    False,

    // Keywords - Agent primitives
    Capability,
    Action,
    Plan,
    Protocol,
    Effect,
    Pre,
    Post,
    Constraint,
    Requires,
    Ensures,
    Verify,
    Against,

    // Keywords - Communication
    Send,
    Recv,
    Close,
    Spawn,
    Scope,
    Await,
    Channel,

    // Keywords - Memory
    Region,

    // Keywords - Types
    Forall,
    Exists,

    // Operators
    Arrow,      // ->
    LeftArrow,  // <-
    Eq,         // =
    EqEq,       // ==
    NotEq,      // !=
    Lt,         // <
    Gt,         // >
    LtEq,       // <=
    GtEq,       // >=
    Plus,       // +
    Minus,      // -
    Star,       // *
    Slash,      // /
    Pipe,       // |
    Ampersand,  // &
    AndAnd,     // &&
    Bang,       // !
    Backslash,  // \  (lambda)
    Tilde,      // ~  (belief/approximation)

    // Delimiters
    LParen,     // (
    RParen,     // )
    LBrace,     // {
    RBrace,     // }
    LBracket,   // [
    RBracket,   // ]

    // Punctuation
    Colon,      // :
    Comma,      // ,
    Dot,        // .
    Semicolon,  // ;

    // Special
    Eof,
}

impl TokenKind {
    pub fn keyword_or_ident(s: &str) -> TokenKind {
        match s {
            "fn" => TokenKind::Fn,
            "type" => TokenKind::Type,
            "let" => TokenKind::Let,
            "in" => TokenKind::In,
            "match" => TokenKind::Match,
            "with" => TokenKind::With,
            "if" => TokenKind::If,
            "then" => TokenKind::Then,
            "else" => TokenKind::Else,
            "do" => TokenKind::Do,
            "end" => TokenKind::End,
            "where" => TokenKind::Where,
            "module" => TokenKind::Module,
            "import" => TokenKind::Import,
            "true" | "True" => TokenKind::True,
            "false" | "False" => TokenKind::False,
            "capability" => TokenKind::Capability,
            "action" => TokenKind::Action,
            "plan" => TokenKind::Plan,
            "protocol" => TokenKind::Protocol,
            "effect" => TokenKind::Effect,
            "pre" => TokenKind::Pre,
            "post" => TokenKind::Post,
            "constraint" => TokenKind::Constraint,
            "requires" => TokenKind::Requires,
            "ensures" => TokenKind::Ensures,
            "verify" => TokenKind::Verify,
            "against" => TokenKind::Against,
            "send" => TokenKind::Send,
            "recv" => TokenKind::Recv,
            "close" => TokenKind::Close,
            "spawn" => TokenKind::Spawn,
            "scope" => TokenKind::Scope,
            "await" => TokenKind::Await,
            "channel" => TokenKind::Channel,
            "region" => TokenKind::Region,
            "forall" => TokenKind::Forall,
            "exists" => TokenKind::Exists,
            _ => TokenKind::Ident,
        }
    }
}

impl std::fmt::Display for TokenKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenKind::IntLit => write!(f, "integer"),
            TokenKind::FloatLit => write!(f, "float"),
            TokenKind::StringLit => write!(f, "string"),
            TokenKind::Ident => write!(f, "identifier"),
            TokenKind::Arrow => write!(f, "'->'"),
            TokenKind::LeftArrow => write!(f, "'<-'"),
            TokenKind::Eq => write!(f, "'='"),
            TokenKind::EqEq => write!(f, "'=='"),
            TokenKind::NotEq => write!(f, "'!='"),
            TokenKind::Colon => write!(f, "':'"),
            TokenKind::Comma => write!(f, "','"),
            TokenKind::LParen => write!(f, "'('"),
            TokenKind::RParen => write!(f, "')'"),
            TokenKind::LBrace => write!(f, "'{{'"),
            TokenKind::RBrace => write!(f, "'}}'"),
            TokenKind::LBracket => write!(f, "'['"),
            TokenKind::RBracket => write!(f, "']'"),
            TokenKind::Eof => write!(f, "end of file"),
            other => write!(f, "'{other:?}'"),
        }
    }
}
