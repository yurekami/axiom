use crate::error::{AxiomError, ErrorKind, Result, Span};
use crate::parser::ast::{BinOp, Decl, Expr, FnDecl, Module, Pattern, TypeExpr, UnaryOp};
use std::collections::HashMap;

/// Type representation
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Int,
    Float,
    Bool,
    String,
    Unit,
    Arrow(Box<Type>, Box<Type>),
    Named(String),
}

impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Type::Int => write!(f, "Int"),
            Type::Float => write!(f, "Float"),
            Type::Bool => write!(f, "Bool"),
            Type::String => write!(f, "String"),
            Type::Unit => write!(f, "Unit"),
            Type::Arrow(a, b) => write!(f, "({} -> {})", a, b),
            Type::Named(name) => write!(f, "{}", name),
        }
    }
}

/// Typed module output
#[derive(Debug, Clone)]
pub struct TypedModule {
    pub name: Option<String>,
    pub functions: Vec<TypedFn>,
}

/// Typed function declaration
#[derive(Debug, Clone)]
pub struct TypedFn {
    pub name: String,
    pub params: Vec<(String, Type)>,
    pub return_type: Type,
    pub body: TypedExpr,
}

/// Typed expression with inferred type
#[derive(Debug, Clone)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum TypedExprKind {
    IntLit(i64),
    FloatLit(f64),
    StringLit(String),
    BoolLit(bool),
    Unit,
    Var(String),
    App(Box<TypedExpr>, Vec<TypedExpr>),
    Lambda(Vec<(String, Type)>, Box<TypedExpr>),
    Let(String, Box<TypedExpr>, Box<TypedExpr>),
    Match(Box<TypedExpr>, Vec<TypedMatchArm>),
    If(Box<TypedExpr>, Box<TypedExpr>, Box<TypedExpr>),
    BinOp(BinOp, Box<TypedExpr>, Box<TypedExpr>),
    UnaryOp(UnaryOp, Box<TypedExpr>),
}

#[derive(Debug, Clone)]
pub struct TypedMatchArm {
    pub pattern: TypedPattern,
    pub body: TypedExpr,
}

#[derive(Debug, Clone)]
pub enum TypedPattern {
    Wildcard,
    Var(String, Type),
    Constructor(String, Vec<TypedPattern>),
    IntLit(i64),
    StringLit(String),
    BoolLit(bool),
}

/// Type checker state
pub struct TypeChecker {
    context: Vec<HashMap<String, Type>>,
    type_defs: HashMap<String, TypeDef>,
}

#[derive(Debug, Clone)]
struct TypeDef {
    constructors: HashMap<String, Vec<Type>>,
}

impl TypeChecker {
    fn new() -> Self {
        Self {
            context: vec![HashMap::new()],
            type_defs: HashMap::new(),
        }
    }

    fn push_scope(&mut self) {
        self.context.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.context.pop();
    }

    fn bind(&mut self, name: String, ty: Type) {
        if let Some(scope) = self.context.last_mut() {
            scope.insert(name, ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<Type> {
        for scope in self.context.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }

    /// Convert TypeExpr from AST to Type
    fn resolve_type_expr(&self, ty_expr: &TypeExpr) -> Result<Type> {
        match ty_expr {
            TypeExpr::Named(name, _) => match name.as_str() {
                "Int" => Ok(Type::Int),
                "Float" => Ok(Type::Float),
                "Bool" => Ok(Type::Bool),
                "String" => Ok(Type::String),
                "Unit" => Ok(Type::Unit),
                _ => Ok(Type::Named(name.clone())),
            },
            TypeExpr::Arrow(from, to, _) => {
                let from_ty = self.resolve_type_expr(from)?;
                let to_ty = self.resolve_type_expr(to)?;
                Ok(Type::Arrow(Box::new(from_ty), Box::new(to_ty)))
            }
            TypeExpr::Unit(_) => Ok(Type::Unit),
            _ => Err(AxiomError::type_error(
                ErrorKind::TypeMismatch,
                "Unsupported type expression",
                Some(ty_expr.span().clone()),
            )),
        }
    }

    /// Synthesize type (inference mode)
    fn synth(&mut self, expr: &Expr) -> Result<TypedExpr> {
        let span = expr.span().clone();

        match expr {
            Expr::IntLit(n, _) => Ok(TypedExpr {
                kind: TypedExprKind::IntLit(*n),
                ty: Type::Int,
                span,
            }),

            Expr::FloatLit(f, _) => Ok(TypedExpr {
                kind: TypedExprKind::FloatLit(*f),
                ty: Type::Float,
                span,
            }),

            Expr::StringLit(s, _) => Ok(TypedExpr {
                kind: TypedExprKind::StringLit(s.clone()),
                ty: Type::String,
                span,
            }),

            Expr::BoolLit(b, _) => Ok(TypedExpr {
                kind: TypedExprKind::BoolLit(*b),
                ty: Type::Bool,
                span,
            }),

            Expr::Unit(_) => Ok(TypedExpr {
                kind: TypedExprKind::Unit,
                ty: Type::Unit,
                span,
            }),

            Expr::Var(name, _) => {
                let ty = self.lookup(name).ok_or_else(|| {
                    AxiomError::type_error(
                        ErrorKind::UnboundVariable,
                        format!("Unbound variable: {}", name),
                        Some(span.clone()),
                    )
                })?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Var(name.clone()),
                    ty,
                    span,
                })
            }

            Expr::App(func, args, _) => {
                let typed_func = self.synth(func)?;
                let mut func_ty = typed_func.ty.clone();
                let mut typed_args = Vec::new();

                for arg in args {
                    match &func_ty {
                        Type::Arrow(from, to) => {
                            let typed_arg = self.check(arg, from)?;
                            typed_args.push(typed_arg);
                            func_ty = (**to).clone();
                        }
                        _ => {
                            return Err(AxiomError::type_error(
                                ErrorKind::NotAFunction,
                                format!("Expected function type, got {}", func_ty),
                                Some(span.clone()),
                            ));
                        }
                    }
                }

                Ok(TypedExpr {
                    kind: TypedExprKind::App(Box::new(typed_func), typed_args),
                    ty: func_ty,
                    span,
                })
            }

            Expr::Lambda(params, body, _) => {
                self.push_scope();
                let mut param_types = Vec::new();

                for param in params {
                    let ty = self.resolve_type_expr(&param.ty)?;
                    self.bind(param.name.clone(), ty.clone());
                    param_types.push((param.name.clone(), ty));
                }

                let typed_body = self.synth(body)?;
                let body_ty = typed_body.ty.clone();
                self.pop_scope();

                let lambda_ty = param_types.iter().rev().fold(body_ty, |acc, (_, ty)| {
                    Type::Arrow(Box::new(ty.clone()), Box::new(acc))
                });

                Ok(TypedExpr {
                    kind: TypedExprKind::Lambda(param_types, Box::new(typed_body)),
                    ty: lambda_ty,
                    span,
                })
            }

            Expr::Let(name, ty_ann, value, body, _) => {
                let typed_value = if let Some(ty_expr) = ty_ann {
                    let expected_ty = self.resolve_type_expr(ty_expr)?;
                    self.check(value, &expected_ty)?
                } else {
                    self.synth(value)?
                };

                let value_ty = typed_value.ty.clone();
                self.push_scope();
                self.bind(name.clone(), value_ty);
                let typed_body = self.synth(body)?;
                let body_ty = typed_body.ty.clone();
                self.pop_scope();

                Ok(TypedExpr {
                    kind: TypedExprKind::Let(name.clone(), Box::new(typed_value), Box::new(typed_body)),
                    ty: body_ty,
                    span,
                })
            }

            Expr::If(cond, then_br, else_br, _) => {
                let typed_cond = self.check(cond, &Type::Bool)?;
                let typed_then = self.synth(then_br)?;
                let then_ty = typed_then.ty.clone();
                let typed_else = self.check(else_br, &then_ty)?;

                Ok(TypedExpr {
                    kind: TypedExprKind::If(Box::new(typed_cond), Box::new(typed_then), Box::new(typed_else)),
                    ty: then_ty,
                    span,
                })
            }

            Expr::BinOp(op, left, right, _) => {
                use BinOp::*;
                match op {
                    Add | Sub | Mul | Div => {
                        let typed_left = self.synth(left)?;
                        let ty = typed_left.ty.clone();

                        match &ty {
                            Type::Int | Type::Float => {
                                let typed_right = self.check(right, &ty)?;
                                Ok(TypedExpr {
                                    kind: TypedExprKind::BinOp(*op, Box::new(typed_left), Box::new(typed_right)),
                                    ty,
                                    span,
                                })
                            }
                            _ => Err(AxiomError::type_error(
                                ErrorKind::TypeMismatch,
                                format!("Arithmetic operation requires Int or Float, got {}", ty),
                                Some(span.clone()),
                            )),
                        }
                    }
                    Eq | NotEq | Lt | Gt | LtEq | GtEq => {
                        let typed_left = self.synth(left)?;
                        let ty = typed_left.ty.clone();
                        let typed_right = self.check(right, &ty)?;

                        Ok(TypedExpr {
                            kind: TypedExprKind::BinOp(*op, Box::new(typed_left), Box::new(typed_right)),
                            ty: Type::Bool,
                            span,
                        })
                    }
                    And => {
                        let typed_left = self.check(left, &Type::Bool)?;
                        let typed_right = self.check(right, &Type::Bool)?;

                        Ok(TypedExpr {
                            kind: TypedExprKind::BinOp(*op, Box::new(typed_left), Box::new(typed_right)),
                            ty: Type::Bool,
                            span,
                        })
                    }
                }
            }

            Expr::UnaryOp(op, operand, _) => {
                use UnaryOp::*;
                match op {
                    Neg => {
                        let typed_operand = self.synth(operand)?;
                        let ty = typed_operand.ty.clone();

                        match &ty {
                            Type::Int | Type::Float => {
                                Ok(TypedExpr {
                                    kind: TypedExprKind::UnaryOp(*op, Box::new(typed_operand)),
                                    ty,
                                    span,
                                })
                            }
                            _ => Err(AxiomError::type_error(
                                ErrorKind::TypeMismatch,
                                format!("Negation requires Int or Float, got {}", ty),
                                Some(span.clone()),
                            )),
                        }
                    }
                    Not => {
                        let typed_operand = self.check(operand, &Type::Bool)?;
                        Ok(TypedExpr {
                            kind: TypedExprKind::UnaryOp(*op, Box::new(typed_operand)),
                            ty: Type::Bool,
                            span,
                        })
                    }
                }
            }

            Expr::Match(scrutinee, arms, _) => {
                let typed_scrutinee = self.synth(scrutinee)?;
                let scrutinee_ty = typed_scrutinee.ty.clone();

                if arms.is_empty() {
                    return Err(AxiomError::type_error(
                        ErrorKind::NonExhaustiveMatch,
                        "Match expression must have at least one arm",
                        Some(span.clone()),
                    ));
                }

                let mut typed_arms = Vec::new();
                let mut result_ty = None;

                for arm in arms {
                    self.push_scope();
                    let typed_pattern = self.check_pattern(&arm.pattern, &scrutinee_ty)?;
                    let typed_body = self.synth(&arm.body)?;

                    if let Some(expected_ty) = &result_ty {
                        if &typed_body.ty != expected_ty {
                            return Err(AxiomError::type_error(
                                ErrorKind::TypeMismatch,
                                format!("Match arm returns {}, expected {}", typed_body.ty, expected_ty),
                                Some(arm.span.clone()),
                            ));
                        }
                    } else {
                        result_ty = Some(typed_body.ty.clone());
                    }

                    typed_arms.push(TypedMatchArm {
                        pattern: typed_pattern,
                        body: typed_body,
                    });

                    self.pop_scope();
                }

                let ty = result_ty.unwrap();

                Ok(TypedExpr {
                    kind: TypedExprKind::Match(Box::new(typed_scrutinee), typed_arms),
                    ty,
                    span,
                })
            }

            Expr::Ann(expr, ty_expr, _) => {
                let expected_ty = self.resolve_type_expr(ty_expr)?;
                self.check(expr, &expected_ty)
            }

            _ => Err(AxiomError::type_error(
                ErrorKind::TypeMismatch,
                "Unsupported expression form",
                Some(span.clone()),
            )),
        }
    }

    /// Check expression against expected type
    fn check(&mut self, expr: &Expr, expected_ty: &Type) -> Result<TypedExpr> {
        let typed = self.synth(expr)?;

        if &typed.ty == expected_ty {
            Ok(typed)
        } else {
            Err(AxiomError::type_error(
                ErrorKind::TypeMismatch,
                format!("Expected type {}, got {}", expected_ty, typed.ty),
                Some(expr.span().clone()),
            ))
        }
    }

    /// Check pattern against expected type and bind variables
    fn check_pattern(&mut self, pattern: &Pattern, expected_ty: &Type) -> Result<TypedPattern> {
        match pattern {
            Pattern::Wildcard(_) => Ok(TypedPattern::Wildcard),

            Pattern::Var(name, _) => {
                self.bind(name.clone(), expected_ty.clone());
                Ok(TypedPattern::Var(name.clone(), expected_ty.clone()))
            }

            Pattern::IntLit(n, span) => {
                if expected_ty != &Type::Int {
                    return Err(AxiomError::type_error(
                        ErrorKind::PatternMismatch,
                        format!("Pattern expects Int, scrutinee has type {}", expected_ty),
                        Some(span.clone()),
                    ));
                }
                Ok(TypedPattern::IntLit(*n))
            }

            Pattern::StringLit(s, span) => {
                if expected_ty != &Type::String {
                    return Err(AxiomError::type_error(
                        ErrorKind::PatternMismatch,
                        format!("Pattern expects String, scrutinee has type {}", expected_ty),
                        Some(span.clone()),
                    ));
                }
                Ok(TypedPattern::StringLit(s.clone()))
            }

            Pattern::BoolLit(b, span) => {
                if expected_ty != &Type::Bool {
                    return Err(AxiomError::type_error(
                        ErrorKind::PatternMismatch,
                        format!("Pattern expects Bool, scrutinee has type {}", expected_ty),
                        Some(span.clone()),
                    ));
                }
                Ok(TypedPattern::BoolLit(*b))
            }

            Pattern::Constructor(name, args, span) => {
                // For MVP, just check if constructor exists in type_defs
                // Full implementation would check field types
                if let Type::Named(type_name) = expected_ty {
                    // Clone field_types to avoid borrow conflict
                    let field_types_opt = self.type_defs
                        .get(type_name)
                        .and_then(|def| def.constructors.get(name))
                        .cloned();

                    if let Some(field_types) = field_types_opt {
                        if args.len() != field_types.len() {
                            return Err(AxiomError::type_error(
                                ErrorKind::PatternMismatch,
                                format!("Constructor {} expects {} arguments, got {}",
                                        name, field_types.len(), args.len()),
                                Some(span.clone()),
                            ));
                        }

                        let mut typed_args = Vec::new();
                        for (arg, field_ty) in args.iter().zip(field_types.iter()) {
                            typed_args.push(self.check_pattern(arg, field_ty)?);
                        }

                        return Ok(TypedPattern::Constructor(name.clone(), typed_args));
                    }
                }

                Err(AxiomError::type_error(
                    ErrorKind::PatternMismatch,
                    format!("Unknown constructor: {}", name),
                    Some(span.clone()),
                ))
            }
        }
    }

    /// Check function declaration
    fn check_function(&mut self, func: &FnDecl) -> Result<TypedFn> {
        self.push_scope();

        let mut param_types = Vec::new();
        for param in &func.params {
            let ty = self.resolve_type_expr(&param.ty)?;
            self.bind(param.name.clone(), ty.clone());
            param_types.push((param.name.clone(), ty));
        }

        let return_type = self.resolve_type_expr(&func.return_type)?;
        let typed_body = self.check(&func.body, &return_type)?;

        self.pop_scope();

        Ok(TypedFn {
            name: func.name.clone(),
            params: param_types,
            return_type,
            body: typed_body,
        })
    }
}

/// Main entry point: type check a module
pub fn check_module(module: &Module) -> Result<TypedModule> {
    let mut checker = TypeChecker::new();

    // First pass: collect all function signatures
    for decl in &module.declarations {
        if let Decl::Function(func) = decl {
            let mut func_ty = checker.resolve_type_expr(&func.return_type)?;

            // Build function type from params (right to left)
            for param in func.params.iter().rev() {
                let param_ty = checker.resolve_type_expr(&param.ty)?;
                func_ty = Type::Arrow(Box::new(param_ty), Box::new(func_ty));
            }

            checker.bind(func.name.clone(), func_ty);
        }
    }

    // Second pass: type check each function body
    let mut typed_functions = Vec::new();
    for decl in &module.declarations {
        if let Decl::Function(func) = decl {
            let typed_fn = checker.check_function(func)?;
            typed_functions.push(typed_fn);
        }
    }

    Ok(TypedModule {
        name: module.name.clone(),
        functions: typed_functions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_type_checking() {
        // This would require setting up a proper AST
        // For now, just ensure the module compiles
        assert_eq!(Type::Int, Type::Int);
    }
}
