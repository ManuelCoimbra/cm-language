//! Syntax tree for CM 0.2. The checker fills in `Expr::ty` and resolves names.

use crate::diag::Span;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Int,
    Float,
    Bool,
    String,
    Void,
    Struct(String),
    Enum(String),
    /// A growable array with value semantics: `T[]`.
    Array(Box<Type>),
    /// Produced after an error, compatible with everything to avoid cascades.
    Error,
}

impl Type {
    pub fn name(&self) -> String {
        match self {
            Type::Int => "Int".into(),
            Type::Float => "Float".into(),
            Type::Bool => "Bool".into(),
            Type::String => "String".into(),
            Type::Void => "Void".into(),
            Type::Struct(n) | Type::Enum(n) => n.clone(),
            Type::Array(t) => format!("{}[]", t.name()),
            Type::Error => "{error}".into(),
        }
    }
    pub fn is_printable(&self) -> bool {
        matches!(self, Type::Int | Type::Float | Type::Bool | Type::String | Type::Error)
    }
}

#[derive(Clone, Debug)]
pub enum TypeExprKind {
    Named(String),
    Array(Box<TypeExpr>),
}

#[derive(Clone, Debug)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Fn(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    /// A top-level statement, including `let`, `var` and `const`.
    Stmt(Stmt),
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    pub span: Span,
    pub id: usize,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: String,
    pub name_span: Span,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct StructDecl {
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub span: Span,
    pub fields: Vec<TypeExpr>,
}

#[derive(Clone, Debug)]
pub struct EnumDecl {
    pub name: String,
    pub name_span: Span,
    pub variants: Vec<Variant>,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BindKind {
    Let,
    Var,
    Const,
}

#[derive(Clone, Debug)]
pub enum ForIter {
    Range { start: Expr, end: Expr, inclusive: bool },
    Array(Expr),
}

/// One element inside a variant pattern: `Failed(msg)` or `Failed(_)`.
#[derive(Clone, Debug)]
pub enum SubPattern {
    Bind { name: String, span: Span, id: usize },
    #[allow(dead_code)]
    Wildcard(Span),
}

#[derive(Clone, Debug)]
pub enum PatternKind {
    Wildcard,
    /// A bare name: a payload-less variant of the matched enum, or a binding.
    /// The checker turns it into `Bind` or `Variant`.
    Ident(String),
    Bind { name: String, id: usize },
    Variant { enum_name: Option<String>, name: String, subs: Vec<SubPattern>, parens: bool, index: usize },
    Int(i64),
    Str(String),
    Bool(bool),
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Bind {
        kind: BindKind,
        name: String,
        name_span: Span,
        ty: Option<TypeExpr>,
        init: Expr,
        /// Unique id assigned by the checker, used for C names.
        id: usize,
    },
    Assign {
        op: Option<BinOp>,
        target: Expr,
        value: Expr,
        span: Span,
    },
    Expr(Expr),
    If {
        branches: Vec<(Expr, Block)>,
        else_block: Option<Block>,
    },
    While {
        cond: Expr,
        body: Block,
    },
    Loop {
        body: Block,
    },
    For {
        var: String,
        var_span: Span,
        iter: ForIter,
        body: Block,
        id: usize,
    },
    Match {
        scrutinee: Expr,
        arms: Vec<Arm>,
        span: Span,
    },
    Break(Span),
    Continue(Span),
    Return(Option<Expr>, Span),
    /// A nested block `{ ... }` used as a statement.
    Block(Block),
    /// Placeholder after a parse error.
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
    pub fn is_comparison(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Debug)]
pub enum InterpPart {
    Lit(String),
    Expr(Expr),
}

/// What a name refers to, filled in by the checker.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    Unresolved,
    /// A local binding, parameter or loop variable, with its unique id.
    Local(usize),
    /// A constant, inlined by the code generator.
    Const(ConstValue),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConstValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(u64),
    Float(f64),
    Bool(bool),
    Str(Vec<InterpPart>),
    Name(String, Resolved),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call { callee: String, callee_span: Span, args: Vec<Expr> },
    /// `recv.name(args)`; in 0.2 only enum construction `Enum.Variant(args)`.
    MethodCall { recv: Box<Expr>, name: String, name_span: Span, args: Vec<Expr> },
    Field(Box<Expr>, String, Span),
    Index(Box<Expr>, Box<Expr>),
    StructLit { name: String, fields: Vec<(String, Span, Expr)> },
    ArrayLit(Vec<Expr>),
    /// Enum value, produced by the checker from `E.V` or `E.V(args)`.
    Variant { enum_name: String, index: usize, args: Vec<Expr> },
    /// Parenthesised expression, kept for diagnostics only.
    Paren(Box<Expr>),
    #[allow(dead_code)]
    Error,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    pub ty: Type,
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Expr {
        Expr { kind, span, ty: Type::Error }
    }

    /// True for expressions that name existing storage (`x`, `s.f`, `a[i]`). Storing such a
    /// value somewhere new copies it, so arrays keep value semantics.
    pub fn is_place(&self) -> bool {
        match &self.kind {
            ExprKind::Name(_, Resolved::Local(_)) | ExprKind::Field(..) | ExprKind::Index(..) => true,
            ExprKind::Paren(inner) => inner.is_place(),
            _ => false,
        }
    }
}
