//! Syntax tree for CM 0.24. The checker fills in `Expr::ty` and resolves names.

use crate::diag::Span;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Int,
    /// `Int8`, `UInt32`...: the integer types other than `Int`.
    Sized(Width),
    Float,
    /// `Float32`: C's `float`.
    Float32,
    Bool,
    String,
    Void,
    Struct(String),
    Enum(String),
    /// A growable array with value semantics: `T[]`.
    Array(Box<Type>),
    /// A function value: `fn(Int, Int) -> Bool`.
    Fn(Vec<Type>, Box<Type>),
    /// What a `var` parameter takes: a place with a `T`, which the function can change. Only
    /// among the parameters of a function.
    Var(Box<Type>),
    /// A trait used as a type, by its key: a value of any type that has the trait.
    Dyn(String),
    /// A type parameter while a generic body is checked: `T` in `fn f<T>`, or `Self` in a
    /// trait's default method.
    Param(String),
    /// The result of `panic(...)` and `exit(...)`: they never return, so the value fits any type.
    Never,
    /// Produced after an error, compatible with everything to avoid cascades.
    Error,
}

/// The size of an integer type other than `Int`, which is `Int64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Width {
    pub bits: u8,
    pub signed: bool,
}

/// The names of the integer types other than `Int`.
pub const SIZED: &[(&str, Width)] = &[
    ("Int8", Width { bits: 8, signed: true }),
    ("Int16", Width { bits: 16, signed: true }),
    ("Int32", Width { bits: 32, signed: true }),
    ("UInt8", Width { bits: 8, signed: false }),
    ("UInt16", Width { bits: 16, signed: false }),
    ("UInt32", Width { bits: 32, signed: false }),
    ("UInt64", Width { bits: 64, signed: false }),
];

/// Before the name of a type parameter in a key.
pub const PARAM_MARK: &str = "\u{1}";

impl Type {
    /// `Int`, `Float`, `Bool`, `String` or another number type by its name. `Int64` is `Int`, and
    /// `Float64` is `Float`.
    pub fn basic(n: &str) -> Option<Type> {
        Some(match n {
            "Int" | "Int64" => Type::Int,
            "Float" | "Float64" => Type::Float,
            "Float32" => Type::Float32,
            "Bool" => Type::Bool,
            "String" => Type::String,
            n => Type::Sized(SIZED.iter().find(|(s, _)| *s == n)?.1),
        })
    }

    /// The smallest and the largest value of an integer type.
    pub fn int_range(&self) -> Option<(i128, i128)> {
        let w = match self {
            Type::Int => Width { bits: 64, signed: true },
            Type::Sized(w) => *w,
            _ => return None,
        };
        Some(if w.signed { (-(1 << (w.bits - 1)), (1 << (w.bits - 1)) - 1) } else { (0, (1 << w.bits) - 1) })
    }

    pub fn is_int(&self) -> bool {
        matches!(self, Type::Int | Type::Sized(_))
    }

    pub fn is_float(&self) -> bool {
        matches!(self, Type::Float | Type::Float32)
    }

    pub fn name(&self) -> String {
        self.text("")
    }

    /// The name for the key of an instance: a type parameter `T` differs from a type called `T`.
    /// `Diagnostics` takes the mark out of messages.
    pub fn key(&self) -> String {
        self.text(PARAM_MARK)
    }

    fn text(&self, mark: &str) -> String {
        match self {
            Type::Int => "Int".into(),
            Type::Sized(w) => format!("{}Int{}", if w.signed { "" } else { "U" }, w.bits),
            Type::Float => "Float".into(),
            Type::Float32 => "Float32".into(),
            Type::Bool => "Bool".into(),
            Type::String => "String".into(),
            Type::Void => "Void".into(),
            Type::Struct(n) | Type::Enum(n) | Type::Dyn(n) => n.clone(),
            Type::Array(t) if matches!(**t, Type::Fn(..)) => format!("({})[]", t.text(mark)),
            Type::Array(t) => format!("{}[]", t.text(mark)),
            Type::Fn(ps, r) => {
                let ps: Vec<String> = ps.iter().map(|p| p.text(mark)).collect();
                let ret = if **r == Type::Void { String::new() } else { format!(" -> {}", r.text(mark)) };
                format!("fn({}){ret}", ps.join(", "))
            }
            Type::Var(t) => format!("var {}", t.text(mark)),
            Type::Param(n) => format!("{mark}{n}"),
            Type::Never => "Never".into(),
            Type::Error => "{error}".into(),
        }
    }
    pub fn is_printable(&self) -> bool {
        matches!(self, Type::Int | Type::Sized(_) | Type::Float | Type::Float32 | Type::Bool | Type::String | Type::Error)
    }
}

#[derive(Clone, Debug)]
pub enum TypeExprKind {
    Named(String),
    /// A generic type with arguments: `Box<Int>`, `Result<Int, String>`.
    Applied(String, Vec<TypeExpr>),
    Array(Box<TypeExpr>),
    /// `(Int, String)`.
    Tuple(Vec<TypeExpr>),
    /// `fn(Int) -> Bool`; without a result it is `fn(Int)`.
    Fn(Vec<TypeExpr>, Option<Box<TypeExpr>>),
    /// The type of a `var` parameter.
    Var(Box<TypeExpr>),
}

#[derive(Clone, Debug)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub items: Vec<Item>,
    /// The C libraries that the file's `@link` attributes name.
    pub links: Vec<Link>,
}

/// `@link("sqlite3")`, `@link("GL", on: "linux")`.
#[derive(Clone, Debug)]
pub struct Link {
    /// The name of a library, or a file: C code, or something for the linker.
    pub name: String,
    /// The only systems that it is for. Empty for all.
    pub on: Vec<String>,
    /// Where its compiler looks for headers, besides the folder of the file.
    pub include: Vec<String>,
    pub span: Span,
}

/// What `@extern("C")` says about a function.
#[derive(Clone, Debug)]
pub struct Extern {
    /// Its name in C.
    pub symbol: String,
    /// Whether its parameters end in `...`.
    pub variadic: bool,
    /// The only systems that have it. Empty for all.
    pub on: Vec<String>,
}

/// How a struct is laid out in memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    /// As the compiler likes.
    Cm,
    /// `@repr(C)`: like the same struct in C.
    C,
    /// `@extern("C") struct Name`: a C type of which only pointers exist.
    Opaque,
}

/// One source file. Its name is its path from the main file's folder, with `.` between
/// folders (`shapes/circle.cm` is `shapes.circle`); the main file's name is empty.
#[derive(Clone, Debug)]
pub struct Module {
    pub name: String,
    pub program: Program,
    /// Where the file starts, for diagnostics about the file as a whole.
    pub start: Span,
    /// The built-in prelude (`Option`, `Result`): its items are visible in every module.
    pub prelude: bool,
    /// Whether it is in a package, and so not the program's own.
    pub package: bool,
}

#[derive(Clone, Debug)]
pub enum Item {
    Fn(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    /// `impl Type { fn ... }`: methods and associated functions of a type in this module.
    Impl(ImplDecl),
    Trait(TraitDecl),
    /// `type Name = Type`: another name for a type.
    Alias(AliasDecl),
    /// `import a.b [as c]`.
    Import(ImportDecl),
    /// A top-level statement, including `let`, `var` and `const`.
    Stmt(Stmt),
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    /// The value of an argument that is left out. The checker takes it away.
    pub default: Option<Expr>,
    pub span: Span,
    pub id: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Receiver {
    /// No `self`: a plain function, or an associated function like `Rect.new()`.
    None,
    /// `self`: an immutable view of the value the method is called on.
    Value,
    /// `var self`: the method may change the value it is called on.
    Var,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: String,
    pub name_span: Span,
    pub public: bool,
    /// `fn f<T: Bound>`: type parameters.
    pub tparams: Vec<TypeParam>,
    pub receiver: Receiver,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub body: Block,
    /// `@extern("C")`: a function written in C, without a body here.
    pub external: Option<Extern>,
    /// `@export("C")`: C programs can call it, by this name.
    pub export: Option<String>,
    /// `test "name" { ... }`: a function without parameters that only `cm test` calls.
    pub test: Option<TestInfo>,
    /// Set by the checker once the function has a signature, with its key as the name. Without one
    /// (its name was taken, or its `impl` block is wrong) its body is not checked.
    pub declared: bool,
}

#[derive(Clone, Debug)]
pub struct TestInfo {
    pub title: String,
    /// `test "name" panics "text"`: it has to panic, with a message that has this text in it.
    pub panics: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    /// `pub name: T`: visible outside the struct's module.
    pub public: bool,
    pub ty: TypeExpr,
    /// `name: T = value`: for struct literals that leave it out.
    pub default: Option<Expr>,
    /// `@name("...")`: its name outside the program, as in JSON.
    pub outside: Option<String>,
    /// `@flatten`: what it holds is written beside the other fields.
    pub flat: bool,
    /// `@skip`: it is not written or read.
    pub skipped: bool,
    pub span: Span,
}

/// `@names("kebab-case")`, `@tag("kind")` and `@strict` before a type: how its values are in JSON.
#[derive(Clone, Debug, Default)]
pub struct Form {
    pub names: Option<String>,
    pub tag: Option<String>,
    pub strict: bool,
}

/// A type parameter: `T`, `T: Describe + Show`.
#[derive(Clone, Debug)]
pub struct TypeParam {
    pub name: String,
    pub span: Span,
    /// Traits as written (`Describe`, `geo.Describe`).
    pub bounds: Vec<(String, Span)>,
}

#[derive(Clone, Debug)]
pub struct StructDecl {
    pub name: String,
    pub name_span: Span,
    pub public: bool,
    pub tparams: Vec<TypeParam>,
    pub fields: Vec<Field>,
    pub layout: Layout,
    pub form: Form,
}

#[derive(Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub span: Span,
    pub fields: Vec<TypeExpr>,
    /// `Rect { w: Float, h: Float }`: the names of the fields. Empty for `Rect(Float, Float)`.
    pub names: Vec<String>,
    pub name_spans: Vec<Span>,
    /// `@name("...")`: its name outside the program, as in JSON.
    pub outside: Option<String>,
}

#[derive(Clone, Debug)]
pub struct EnumDecl {
    pub name: String,
    pub name_span: Span,
    pub public: bool,
    pub tparams: Vec<TypeParam>,
    pub variants: Vec<Variant>,
    pub form: Form,
}

/// `type Pair<T> = (T, T)`.
#[derive(Clone, Debug)]
pub struct AliasDecl {
    pub name: String,
    pub name_span: Span,
    pub public: bool,
    pub tparams: Vec<TypeParam>,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug)]
pub struct ImplDecl {
    pub type_name: String,
    pub type_span: Span,
    /// `impl Trait for Type`: the trait as written (`Describe`, `geo.Describe`).
    pub trait_name: Option<(String, Span)>,
    /// `impl<T> Box<T>`: the block's type parameters (the type takes them in the same order).
    pub tparams: Vec<TypeParam>,
    /// Where the type takes them.
    pub targ_spans: Vec<Span>,
    pub methods: Vec<FnDecl>,
}

/// `trait Name { fn m(self) -> T; fn d(self) -> T { default } }`.
#[derive(Clone, Debug)]
pub struct TraitDecl {
    pub name: String,
    pub name_span: Span,
    pub public: bool,
    /// `trait Pet: Named`: the traits its types must have too.
    pub supers: Vec<(String, Span)>,
    pub methods: Vec<TraitMethod>,
}

#[derive(Clone, Debug)]
pub struct TraitMethod {
    pub decl: FnDecl,
    /// Whether the trait gives a default body.
    pub has_body: bool,
}

#[derive(Clone, Debug)]
pub struct ImportDecl {
    /// `["shapes", "circle"]` for `import shapes.circle`.
    pub path: Vec<String>,
    /// The name used in this file: the alias, or the last path part.
    pub alias: String,
    /// Where the alias is written.
    pub alias_span: Option<Span>,
    /// `import shapes.{Circle, area as size}`: the names taken; then there is no alias.
    pub names: Vec<ImportName>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ImportName {
    pub name: String,
    /// What it is called in this file, and where that is written.
    pub local: String,
    pub local_span: Option<Span>,
    pub span: Span,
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

#[derive(Clone, Debug)]
pub enum PatternKind {
    Wildcard,
    /// A bare name: a payload-less variant of the matched enum, or a binding.
    /// The checker turns it into `Bind` or `Variant`.
    Ident(String),
    Bind { name: String, id: usize },
    Variant { enum_name: Option<String>, name: String, subs: Vec<Pattern>, parens: bool, index: usize },
    /// `(a, _)`.
    Tuple(Vec<Pattern>),
    /// `Point { x, y: 0, .. }`, or a variant with named fields, which the checker turns into
    /// `Variant`.
    Struct { name: String, fields: Vec<(String, Span, Pattern)>, rest: bool },
    /// `1 | 2`, `Some(0) | None`: every alternative binds the same names.
    Or(Vec<Pattern>),
    /// `1..=9`; `1..10` is stored the same way.
    Range(i128, i128),
    /// A range with a constant at an end, `0..=MAX`, until the checker finds its value. A missing
    /// end is the smallest or the largest `Int`.
    RangeOf { lo: Option<Box<Pattern>>, hi: Option<Box<Pattern>>, inclusive: bool },
    /// `n @ 1..=9`: binds the whole value too.
    At { name: String, id: usize, sub: Box<Pattern> },
    /// `[first, .., last]`, `[first, ..rest]`.
    Array { before: Vec<Pattern>, rest: Option<Rest>, after: Vec<Pattern> },
    Float(f64),
    Int(i128),
    Str(String),
    Bool(bool),
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

/// The `..` or `..rest` of an array pattern.
#[derive(Clone, Debug)]
pub struct Rest {
    /// The name the elements in between are bound to, with its span and id.
    pub bind: Option<(String, Span, usize)>,
}

/// One condition of a guard, an `if let` or a `while let`.
#[derive(Clone, Debug)]
pub enum Guard {
    Cond(Expr),
    Let(Pattern, Expr),
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub pattern: Pattern,
    /// The conditions after `if`, which all must hold. Empty without a guard.
    pub guard: Vec<Guard>,
    pub body: Block,
    /// The `_` arm of the `match` that an `if let` or `while let` stands for.
    pub implied: bool,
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
        /// `pub const` at the top level of a module.
        public: bool,
    },
    /// `let (a, b) = pair`, `let Some(x) = found else { return }`; `var` with `mutable`.
    BindPattern {
        pattern: Pattern,
        mutable: bool,
        ty: Option<TypeExpr>,
        init: Expr,
        else_block: Option<Block>,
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
    /// `break outer`: the label, and how many loops are between the statement and its loop.
    Break(Span, Option<String>, usize),
    Continue(Span, Option<String>, usize),
    /// `outer: loop { ... }`.
    Labeled(String, Span, Box<Stmt>),
    Return(Option<Expr>, Span),
    /// `defer { ... }`: what to do when the block around it ends.
    Defer(Block, Span),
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
    Int(i128),
    Float(f64),
    Bool(bool),
    Str(String),
    /// An array, a struct, a tuple or an enum value, by its id in `Checked::statics`: made once,
    /// when the program starts.
    Static(usize),
    /// What only the running program can calculate, by its id in `Checked::statics`: made once, when
    /// it is first used.
    Lazy(usize),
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
    /// `name: value` in a call. The checker puts the value in its place.
    Named(String, Box<Expr>),
    /// `var place` in a call: the function can change the place. Its type is `Type::Var`.
    VarArg(Box<Expr>),
    /// `recv.name(args)`: a method call, an associated function (`Rect.new()`), a function
    /// of an imported module (`geometry.area(r)`) or enum construction (`Shape.Circle(1.0)`).
    /// The checker rewrites it into `Call` or `Variant`.
    MethodCall { recv: Box<Expr>, name: String, name_span: Span, args: Vec<Expr> },
    /// A call of a function value: `make_adder(1)(2)`, or `f(x)` where `f` is a local.
    CallValue { callee: Box<Expr>, args: Vec<Expr> },
    /// `|x| x * 2`: a closure.
    Lambda(Box<Lambda>),
    /// A named function used as a value, by its key. Made by the checker.
    FnRef(String),
    Field(Box<Expr>, String, Span),
    Index(Box<Expr>, Box<Expr>),
    StructLit { name: String, fields: Vec<(String, Span, Expr)> },
    ArrayLit(Vec<Expr>),
    /// `[value; count]`. The checker turns it into a call of a function of the prelude.
    ArrayFill(Box<Expr>, Box<Expr>),
    /// `(a, b)`. The checker turns it into a `StructLit` of the tuple's type, whose fields are
    /// `0`, `1`...
    Tuple(Vec<Expr>),
    /// Enum value, produced by the checker from `E.V`, `E.V(args)` or `E.V { field: value }`.
    /// The arguments are in the order they were written; `slots` says which field of the variant
    /// each one is, and is empty when that is the same order.
    Variant { enum_name: String, index: usize, args: Vec<Expr>, slots: Vec<usize> },
    /// `match x { p => value, ... }` used as a value. Each arm's body is a block whose last
    /// statement is an expression (its value), or a block that never finishes (`return`).
    Match { scrutinee: Box<Expr>, arms: Vec<Arm> },
    /// `if c { a } else { b }` used as a value; the `else` is required.
    If { branches: Vec<(Expr, Block)>, else_block: Block },
    /// `e?`: the value inside an `Option` or `Result`, or return the `None` / `Err` early.
    Try(Box<Expr>),
    /// A value turned into one of the type of a trait it has. Made by the checker.
    ToTrait(Box<Expr>),
    /// Parenthesised expression, kept for diagnostics only.
    Paren(Box<Expr>),
    #[allow(dead_code)]
    Error,
}

/// `|a, b: Int| -> T { body }`. An expression body is a block holding that one expression.
#[derive(Clone, Debug)]
pub struct Lambda {
    pub params: Vec<LambdaParam>,
    pub ret: Option<TypeExpr>,
    pub body: Block,
    /// Outer locals the body uses, filled in by the checker. Each is copied into the closure
    /// when the closure is made.
    pub captures: Vec<Capture>,
}

#[derive(Clone, Debug)]
pub struct LambdaParam {
    pub name: String,
    pub span: Span,
    /// `|var x|`: the closure can change what it is given.
    pub var: bool,
    pub ty: Option<TypeExpr>,
    pub id: usize,
}

#[derive(Clone, Debug)]
pub struct Capture {
    pub name: String,
    /// Id of the local outside, and of the copy inside.
    pub outer: usize,
    pub inner: usize,
    pub ty: Type,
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
}

/// How the `format` of a `{value:format}` writes the value. The lowest two bits are the side the
/// value is on: 0 if none is given, 1 for `<`, 2 for `>`, 3 for `^`. `runtime.h` has the same.
pub mod form {
    pub const ZEROS: u64 = 4;
    pub const HEX: u64 = 8;
    pub const CAPITALS: u64 = 16;
    pub const DIGITS: u64 = 32;
}
