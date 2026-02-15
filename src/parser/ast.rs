use crate::error::Span;

/// A complete Axiom module
#[derive(Debug, Clone)]
pub struct Module {
    pub name: Option<String>,
    pub declarations: Vec<Decl>,
}

/// Top-level declarations
#[derive(Debug, Clone)]
pub enum Decl {
    /// fn name (params) -> ReturnType where name patterns = body
    Function(FnDecl),
    /// type Name (params) : kind where constructors
    TypeDecl(TypeDef),
    /// capability Name { actions, constraints }
    Capability(CapabilityDecl),
    /// action Name { pre, post, effect } (params) -> ReturnType
    Action(ActionDecl),
    /// effect Name
    EffectDecl(EffectDef),
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    pub effects: Vec<String>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TypeDef {
    pub name: String,
    pub params: Vec<Param>,
    pub kind: Option<TypeExpr>,
    pub constructors: Vec<Constructor>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Constructor {
    pub name: String,
    pub fields: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct CapabilityDecl {
    pub name: String,
    pub actions: Vec<ActionSig>,
    pub constraints: Vec<ConstraintDef>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ActionSig {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ActionDecl {
    pub name: String,
    pub preconditions: Vec<Expr>,
    pub postconditions: Vec<Expr>,
    pub effects: Vec<String>,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    pub body: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct EffectDef {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ConstraintDef {
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

/// Type expressions
#[derive(Debug, Clone)]
pub enum TypeExpr {
    /// Named type: Int, Bool, String, etc.
    Named(String, Span),
    /// Type application: Vec Int, Map String Int
    App(Box<TypeExpr>, Vec<TypeExpr>, Span),
    /// Function type: A -> B
    Arrow(Box<TypeExpr>, Box<TypeExpr>, Span),
    /// Dependent function type (Pi): (x : A) -> B(x)
    Pi(String, Box<TypeExpr>, Box<TypeExpr>, Span),
    /// Dependent pair type (Sigma): (x : A, B(x))
    Sigma(String, Box<TypeExpr>, Box<TypeExpr>, Span),
    /// Refinement type: { x : T | predicate }
    Refinement(String, Box<TypeExpr>, Box<Expr>, Span),
    /// Effect-annotated type: [IO, Network] T
    Effectful(Vec<String>, Box<TypeExpr>, Span),
    /// Session type: Send T (Recv U End)
    Session(Box<SessionType>, Span),
    /// Unit type
    Unit(Span),
}

/// Session type constructors
#[derive(Debug, Clone)]
pub enum SessionType {
    Send(Box<TypeExpr>, Box<SessionType>),
    Recv(Box<TypeExpr>, Box<SessionType>),
    End,
}

/// Expressions
#[derive(Debug, Clone)]
pub enum Expr {
    /// Integer literal
    IntLit(i64, Span),
    /// Float literal
    FloatLit(f64, Span),
    /// String literal
    StringLit(String, Span),
    /// Boolean literal
    BoolLit(bool, Span),
    /// Unit value
    Unit(Span),
    /// Variable reference
    Var(String, Span),
    /// Function application: f x y
    App(Box<Expr>, Vec<Expr>, Span),
    /// Lambda: \x -> body
    Lambda(Vec<Param>, Box<Expr>, Span),
    /// Let binding: let x = e1 in e2
    Let(String, Option<TypeExpr>, Box<Expr>, Box<Expr>, Span),
    /// Match expression
    Match(Box<Expr>, Vec<MatchArm>, Span),
    /// If-then-else
    If(Box<Expr>, Box<Expr>, Box<Expr>, Span),
    /// Binary operation
    BinOp(BinOp, Box<Expr>, Box<Expr>, Span),
    /// Unary operation
    UnaryOp(UnaryOp, Box<Expr>, Span),
    /// Field access: expr.field
    Field(Box<Expr>, String, Span),
    /// Type annotation: expr : Type
    Ann(Box<Expr>, TypeExpr, Span),
    /// Do block: do { stmts }
    Block(Vec<Stmt>, Span),
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    /// Wildcard: _
    Wildcard(Span),
    /// Variable binding
    Var(String, Span),
    /// Constructor pattern: Cons x xs
    Constructor(String, Vec<Pattern>, Span),
    /// Literal pattern
    IntLit(i64, Span),
    /// String literal pattern
    StringLit(String, Span),
    /// Boolean literal pattern
    BoolLit(bool, Span),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

/// Statements in do-blocks
#[derive(Debug, Clone)]
pub enum Stmt {
    /// let x = expr
    Let(String, Option<TypeExpr>, Expr, Span),
    /// x <- expr (monadic bind)
    Bind(String, Expr, Span),
    /// expr (execute for side effects)
    Expr(Expr, Span),
}

impl Expr {
    pub fn span(&self) -> &Span {
        match self {
            Expr::IntLit(_, s) => s,
            Expr::FloatLit(_, s) => s,
            Expr::StringLit(_, s) => s,
            Expr::BoolLit(_, s) => s,
            Expr::Unit(s) => s,
            Expr::Var(_, s) => s,
            Expr::App(_, _, s) => s,
            Expr::Lambda(_, _, s) => s,
            Expr::Let(_, _, _, _, s) => s,
            Expr::Match(_, _, s) => s,
            Expr::If(_, _, _, s) => s,
            Expr::BinOp(_, _, _, s) => s,
            Expr::UnaryOp(_, _, s) => s,
            Expr::Field(_, _, s) => s,
            Expr::Ann(_, _, s) => s,
            Expr::Block(_, s) => s,
        }
    }
}

impl TypeExpr {
    pub fn span(&self) -> &Span {
        match self {
            TypeExpr::Named(_, s) => s,
            TypeExpr::App(_, _, s) => s,
            TypeExpr::Arrow(_, _, s) => s,
            TypeExpr::Pi(_, _, _, s) => s,
            TypeExpr::Sigma(_, _, _, s) => s,
            TypeExpr::Refinement(_, _, _, s) => s,
            TypeExpr::Effectful(_, _, s) => s,
            TypeExpr::Session(_, s) => s,
            TypeExpr::Unit(s) => s,
        }
    }
}
