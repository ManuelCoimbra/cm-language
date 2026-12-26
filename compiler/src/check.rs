//! Name resolution, type checking and constant evaluation for CM 0.24.
//!
//! Items are keyed by their *qualified name*: the module name, a `.`, then the item name
//! (`shapes.circle.Circle`); items of the main file use their bare name. Methods are functions
//! keyed `Type.method` (`shapes.circle.Circle.area`). The checker rewrites names in the tree to
//! these keys, and rewrites method calls into plain calls, so the code generator sees one
//! flat program.
//!
//! Generics are compiled by *monomorphization*. A generic function is checked once with its type
//! parameters as abstract `Type::Param`s, which may only use the methods of their trait bounds.
//! Each set of concrete type arguments it is called with makes an *instance*: a copy of the
//! function keyed `f<Int>` and checked with the parameters replaced. Generic structs and enums
//! work the same way: `Box<Int>` is a struct of its own, made the first time it is named.

use crate::maps::{HashMap, HashSet};
use std::collections::VecDeque;
use std::rc::Rc;

use crate::ast::*;
use crate::data;
use crate::diag::{Diagnostics, Span};
use crate::pattern::{Pat, Space};

#[path = "decls.rs"]
pub mod decls;
#[path = "typed.rs"]
pub mod typed;
#[path = "keeps.rs"]
pub mod keeps;
#[path = "look.rs"]
pub mod look;

pub const BUILTINS: &[&str] = &[
    "print", "input", "len", "exit", "panic", "assert", "push", "pop", "embed", "Int", "Float", "String",
    "Int8", "Int16", "Int32", "Int64", "UInt8", "UInt16", "UInt32", "UInt64", "Float32", "Float64",
    // Written in CM, in the prelude:
    "read_file", "write_file", "append_file", "file_exists", "read_bytes", "write_bytes", "remove_file", "rename_file",
    "list_dir", "create_dir", "remove_dir", "is_dir", "args",
];

/// Traits that allow the language's own operations (`==`, `<`, map keys, `"{x}"`). The compiler
/// implements them for the built-in types; a program's type opts in with an `impl` block, which
/// is empty (the operation goes through its fields) except for `Printable` (`to_string`).
/// They are declared in the prelude.
/// `Native` is different: it is for the types that C has too, and no `impl` gives it.
const BUILTIN_TRAITS: &[&str] = &["Equal", "Ordered", "Key", "Printable", "Native"];

/// The type of `*T`.
const POINTER: &str = "Pointer";

/// Functions of the C runtime that only the prelude may call: name, parameters, result.
fn intrinsics() -> Vec<(&'static str, Vec<Type>, Type)> {
    use Type::{Bool, Int, String};
    let strings = Type::Array(Box::new(String));
    let control = Type::Fn(vec![Int, Int], Box::new(Int));
    vec![
        ("__str_slice", vec![String, Int, Int], String),
        ("__str_boundary", vec![String, Int], Bool),
        ("__str_find", vec![String, String, Int], Int),
        ("__str_byte", vec![String, Int], Int),
        ("__str_char_len", vec![String, Int], Int),
        ("__str_upper", vec![String], String),
        ("__str_lower", vec![String], String),
        ("__str_concat", vec![strings], String),
        ("__str_is_int", vec![String], Bool),
        ("__str_is_float", vec![String], Bool),
        ("__io_read", vec![String], Bool),
        ("__io_read_raw", vec![String], Bool),
        ("__io_write", vec![String, String, Bool], Bool),
        ("__io_is_dir", vec![String], Bool),
        ("__io_make_dir", vec![String], Bool),
        ("__io_remove", vec![String, Bool], Bool),
        ("__io_rename", vec![String, String], Bool),
        ("__io_list", vec![String], Bool),
        ("__io_separator", vec![Int], Bool),
        ("__buf_push", vec![Int], Type::Void),
        ("__sleep", vec![Int], Type::Void),
        ("__cores", vec![], Int),
        ("__file", vec![String, Int], Type::Fn(vec![Int, String], Box::new(Int))),
        ("__resource", vec![Type::Fn(vec![], Box::new(Type::Void))], Type::Fn(vec![Int], Box::new(Bool))),
        ("__text_bytes", vec![String], Type::Array(Box::new(Type::Sized(Width { bits: 8, signed: false })))),
        ("__bytes_text", vec![Type::Array(Box::new(Type::Sized(Width { bits: 8, signed: false })))], String),
        ("__process", vec![String, String, String, String, Bool], Int),
        ("__sys_start", vec![String, String, String, Int, Int], control.clone()),
        ("__sys_part", vec![control.clone(), Int], Type::Fn(vec![Int, String], Box::new(Int))),
        ("__sys_socket", vec![String, Int, Bool, Int], control.clone()),
        ("__sys_accept", vec![control.clone()], control.clone()),
        ("__sys_watch", vec![String], control),
        ("__sys_info", vec![String, Bool], Bool),
        ("__sys_change", vec![String, Int, Int], Bool),
        ("__sys_copy", vec![String, String], Bool),
        ("__sys_link", vec![String, String, Bool], Bool),
        ("__sys_real", vec![String], Bool),
        ("__io_extra", vec![], String),
        ("__env", vec![String], Bool),
        ("__current_dir", vec![], Bool),
        ("__os", vec![], String),
        ("__program_path", vec![], Bool),
        ("__text_at", vec![Type::Sized(Width { bits: 64, signed: false })], String),
        ("__time", vec![Bool], Int),
        ("__buf_take", vec![], String),
        ("__str_valid", vec![String], Bool),
        ("__io_text", vec![], String),
        ("__io_exists", vec![String], Bool),
        ("__arg_count", vec![], Int),
        ("__arg", vec![Int], String),
    ]
}

/// Deepest nesting of type arguments and arrays, and longest name, an instance may have. A generic
/// definition that makes new instances without end (`f<T>` calling `f<T[]>`) reaches these.
const MAX_TYPE_DEPTH: usize = 32;
/// One that grows in two ways would make billions before that. So there is a limit for instances
/// that are nested deeper than people write them. The others can be as many as a program needs.
const DEEP: usize = 6;
const MAX_DEEP_INSTANCES: usize = 2000;
/// How many aliases can stand for each other in a row, and how many parts the type of one can have.
const MAX_ALIASES: usize = 100;
const MAX_ALIAS_PARTS: usize = 200;
const MAX_TYPE_NAME: usize = 4000;

#[derive(Clone)]
pub struct FnSig {
    /// Parameter types; for a method, the first one is `self`.
    pub params: Vec<Type>,
    pub ret: Type,
    pub receiver: Receiver,
}

/// A function written in C.
#[derive(Clone)]
pub struct ExternFn {
    pub symbol: String,
    pub variadic: bool,
    pub on: Vec<String>,
    /// Where it is declared.
    pub span: Span,
}

#[derive(Clone)]
pub struct StructInfo {
    pub fields: Vec<(String, Type)>,
}

#[derive(Clone, Default)]
pub struct EnumInfo {
    pub variants: Vec<(String, Vec<Type>)>,
    /// The field names of each variant, in order; empty for a variant without named fields.
    pub names: Vec<Vec<String>>,
    /// For each variant, whether each of its values is kept in a box of its own: it can hold
    /// another value of this same enum. Known once every type is.
    pub boxed: Vec<Vec<bool>>,
}

/// A loop around the code being checked.
struct LoopCtx {
    label: Option<String>,
    has_break: bool,
}

/// A name that a pattern binds.
struct PatBind {
    name: String,
    span: Span,
    ty: Type,
    id: usize,
}

/// What tuple types are instances of, in `inst_of`.
/// How the name starts that stands for the tuples of one size, like the name of a generic type: `(2`.
const TUPLE: &str = "(";

/// A user-defined type, in an order where every by-value dependency comes first.
pub enum TypeDecl {
    Struct(String, StructInfo),
    Enum(String, EnumInfo),
}

/// What the code generator needs besides the annotated tree.
/// A type whose values the program uses as values of a trait's type.
#[derive(Clone, PartialEq)]
pub struct DynImpl {
    pub tk: String,
    pub ty: Type,
    /// The function of `ty` for each of the trait's methods, in the order of `Checked::dyn_traits`.
    pub methods: Vec<String>,
}

pub struct Checked {
    pub types: Vec<TypeDecl>,
    /// For each trait: the methods that a value of the trait's type has, its own and those of the
    /// traits it needs. Their signatures are in `fns`, as `Trait.method`.
    pub dyn_traits: HashMap<String, Vec<String>>,
    pub dyn_impls: Vec<DynImpl>,
    /// Every array type used by the program (as `Type::Array`).
    pub arrays: Vec<Type>,
    pub fns: HashMap<String, FnSig>,
    /// The functions among them that are written in C.
    pub externs: HashMap<String, ExternFn>,
    /// The functions for C, in the order of the program, and the structs that C has too, with their fields.
    pub exports: Vec<Export>,
    pub c_structs: HashSet<String>,
    /// The lists, `Option`s and `Result`s that functions for C take and give, with their names in C after `cm_`.
    pub c_shapes: HashMap<Type, String>,
    /// What each type `*T` points to, by its key.
    pub pointers: HashMap<String, Type>,
    /// True if the program runs top-level statements instead of `main`.
    pub script: bool,
    /// Result type of `main` in main form.
    pub main_ret: Option<Type>,
    /// Instances of generic functions, checked, keyed `f<Int>` (their signatures are in `fns`).
    pub instances: Vec<FnDecl>,
    /// The constants that are arrays, structs, tuples or enum values, by id, in the order in which
    /// they are made when the program starts.
    pub statics: Vec<Static>,
    pub shared: keeps::Shared,
    /// Where names are used and declared, if `check_looking` made it.
    pub look: Option<look::Look>,
}

/// A function of the program that C can call.
pub struct Export {
    pub key: String,
    /// Its name in C.
    pub symbol: String,
    pub params: Vec<String>,
    pub span: Span,
}

/// A change of a variable that is outside the closure that makes it.
pub struct Change {
    place: Place,
    /// The start of the message if it is not possible.
    what: String,
    span: Span,
}

#[derive(Clone)]
enum Binding {
    Local { id: usize, ty: Type, kind: LocalKind },
    Const(ConstValue, Type),
}

#[derive(Clone, Copy, PartialEq)]
enum LocalKind {
    Let,
    Var,
    Param,
    LoopVar,
    MatchBind,
    /// `self` in a method declared with `self`.
    SelfValue,
    /// `self` in a method declared with `var self`.
    SelfVar,
    /// A parameter declared with `var`.
    VarParam,
}

struct Checker<'d> {
    diags: &'d mut Diagnostics,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    type_order: Vec<String>,
    arrays: Vec<Type>,
    /// The same, to find one.
    known_arrays: HashSet<Type>,
    fns: HashMap<String, FnSig>,
    externs: HashMap<String, ExternFn>,
    exports: Vec<Export>,
    c_shapes: HashMap<Type, String>,
    /// Whether the program is a library for C.
    library: bool,
    /// The names that functions for C and their types take in C, and what has each.
    c_names: HashMap<String, String>,
    /// The structs with `@repr(C)`, and those of which only C knows the fields.
    c_structs: HashSet<String>,
    opaque: HashSet<String>,
    globals: HashMap<String, (ConstValue, Type)>,
    statics: Vec<Static>,
    /// The constants of the modules, and the places of those that are still to be calculated.
    consts: Vec<Constant>,
    waiting: HashMap<String, usize>,
    /// In the value of a constant: the first id of the locals that are inside it.
    const_from: Option<usize>,
    scopes: Vec<HashMap<String, Binding>>,
    next_id: usize,
    /// Result type of the function being checked; `None` in the script body.
    ret: Option<Type>,
    /// One entry per enclosing loop: whether it contains a `break`.
    loops: Vec<LoopCtx>,
    /// The label written before the loop about to be checked.
    next_label: Option<String>,
    /// Traits of generic types, by type and trait: the bounds that the type arguments need.
    generic_impls: HashMap<(String, String), Vec<Vec<String>>>,
    /// The keys of all traits, known before the traits themselves.
    trait_names: HashSet<String>,
    dyn_traits: HashMap<String, Vec<String>>,
    dyn_impls: Vec<DynImpl>,
    /// Names of top-level `let`/`var`, for a hint when a function uses one.
    script_names: HashSet<String>,
    /// The module being checked (empty for the main file).
    module: String,
    /// Import aliases of the module being checked: alias -> module name.
    imports: Rc<HashMap<String, String>>,
    /// Names the module being checked takes out of others (`import geometry.{Point}`), with the
    /// keys of what they name; and those of every module.
    selected: Rc<HashMap<String, String>>,
    all_selected: HashMap<String, Rc<HashMap<String, String>>>,
    /// The parameters of every function and method that the program declares, without `self`:
    /// their names, and the key of the function that makes the value of a missing argument.
    param_info: HashMap<String, Vec<(String, Option<String>)>>,
    /// Import aliases of every module.
    all_imports: HashMap<String, Rc<HashMap<String, String>>>,
    /// Module that declares each qualified item (types, functions, methods, constants).
    owner: HashMap<String, String>,
    /// Qualified items declared `pub`.
    public: HashSet<String>,
    /// Fields not declared `pub`, as `TypeKey.field`.
    private_fields: HashSet<String>,
    traits: HashMap<String, TraitInfo>,
    /// (type key, trait key) for every `impl Trait for Type`.
    impls: HashSet<(String, String)>,
    /// `impl` blocks of `Equal`, `Ordered` and `Key` whose fields are still to be checked.
    derived: Vec<(String, String, Span, Vec<String>)>,
    /// Functions of `impl Data` blocks that the compiler wrote, for types that cannot have them: not checked.
    unmade: HashSet<String>,
    /// Where the names of the default methods are that have an error. It would be the same in each type
    /// that has the trait.
    wrong_defaults: HashSet<usize>,
    /// The type parameters of the next generic call that are known already: `T.f()` says what `Self` is.
    preset: HashMap<String, Type>,
    /// Traits each type parameter must implement, while a generic body is checked.
    param_bounds: HashMap<String, Vec<String>>,
    /// The module whose names a function body uses, when it is not the module of its `impl`:
    /// a trait's default method copied into an `impl` in another file.
    fn_module: HashMap<String, String>,
    /// Generic structs and enums, by key.
    templates: HashMap<String, Rc<Template>>,
    aliases: HashMap<String, Alias>,
    /// The aliases whose types are being looked up, to find one that refers to itself.
    open_aliases: Vec<String>,
    /// Instances of generic types: key (`Box<Int>`) -> (template key, type arguments).
    inst_of: HashMap<String, (String, Vec<Type>)>,
    /// Instance keys whose type arguments mention a type parameter: only used while generic
    /// code is checked, never emitted.
    abstract_keys: HashSet<String>,
    /// Generic functions and methods, by key.
    generics: HashMap<String, Rc<GenericFn>>,
    /// What each type parameter in scope stands for: itself (`Type::Param`) while a generic
    /// declaration or body is checked, a concrete type while an instance is.
    subst: HashMap<String, Type>,
    /// What `Self` stands for here.
    self_type: Option<Type>,
    /// For each function of an `impl` block: the type of the block.
    self_types: HashMap<String, Type>,
    /// Types that implement a trait that needs others, checked once all `impl` blocks are known:
    /// the type, the trait, where, and the bounds of the type parameters.
    super_checks: Vec<SuperCheck>,
    /// Function instances still to check: (instance key, template key, type arguments).
    pending: VecDeque<(String, String, Vec<Type>)>,
    instances: Vec<FnDecl>,
    /// The modules of `std` that the program uses.
    built_in: HashSet<String>,
    /// Items of the prelude: visible in every module by their bare name.
    prelude: HashSet<String>,
    /// Where each struct, enum and generic type is declared.
    type_spans: HashMap<String, Span>,
    /// Whether prelude code is being checked. It shares the main file's names, so it must not
    /// see a main-file function that happens to be called `Some` or `Err`.
    in_prelude: bool,
    /// What the prelude declares, without type arguments. The main program is a module without a name too, and must
    /// not see what is private in the prelude.
    prelude_owned: HashSet<String>,
    /// The type of the value that the next method is called on, if it is checked already.
    checked: Option<Type>,
    /// Whether the last pattern met a value whose type is unknown after an error, so nobody can tell
    /// what it matches.
    unsure: bool,
    /// What `cm lsp` asks to keep: see `look`.
    look: Option<look::Look>,
    /// Closures being checked, outermost first.
    lambdas: Vec<LambdaCtx>,
    changes: Vec<Change>,
    /// Set while a closure's result type is inferred: the type its `return`s gave so far.
    infer_ret: Option<Option<Type>>,
    /// Inside the code of a `defer`, which nothing may leave.
    in_defer: bool,
    /// Set once the instance limit is hit, so it is reported once.
    too_many: bool,
    /// How many instances are nested deeper than `DEEP`.
    deep: usize,
    /// The last tuple written, to report one whose type grows without end.
    tuple_at: Span,
}

/// The value of a constant that is in a variable of its own.
pub struct Static {
    pub id: usize,
    pub name: String,
    pub value: Expr,
    /// Whether it is made when it is first used, and not when the program starts.
    pub lazy: bool,
}

/// A constant of a module.
struct Constant {
    module: String,
    ty: Option<TypeExpr>,
    value: Expr,
    /// Set while it is calculated, to find one that needs itself.
    open: bool,
}

/// Why a constant is not calculated now.
enum NotNow {
    Wrong(Span, String),
    /// Only the running program can.
    Later,
}

struct LambdaCtx {
    /// Number of scopes outside the closure: names found below it are captured.
    base: usize,
    captures: Vec<Capture>,
}

/// `type Pair<T> = (T, T)`.
#[derive(Clone)]
struct Alias {
    module: String,
    tparams: Vec<String>,
    ty: TypeExpr,
    span: Span,
    /// The struct, enum or generic type that it is another name for.
    names: Option<String>,
    /// Its type has an error, which is reported.
    broken: bool,
}

/// A generic struct or enum.
struct Template {
    module: String,
    tparams: Vec<String>,
    decl: TemplateDecl,
}

enum TemplateDecl {
    Struct(StructDecl),
    Enum(EnumDecl),
}

/// A type, a trait it must have because another one asks for it, where, and the bounds in force.
type SuperCheck = (Type, String, Span, HashMap<String, Vec<String>>);

/// A generic function or method.
struct GenericFn {
    /// Declared in the prelude.
    prelude: bool,
    /// The module whose names its body uses.
    module: String,
    /// Type parameters: those of its `impl` block, then its own.
    tparams: Vec<String>,
    /// Trait keys each type parameter must implement.
    bounds: Vec<Vec<String>>,
    /// The signature, with the type parameters as `Type::Param`.
    sig: FnSig,
    /// The declaration as written (renamed to its key, `self` added), copied for each instance.
    decl: FnDecl,
}

#[derive(Clone)]
struct TraitInfo {
    module: String,
    /// The traits that its types must have too, with the ones that those need.
    supers: Vec<String>,
    methods: Vec<TraitMethodInfo>,
}

#[derive(Clone)]
struct TraitMethodInfo {
    name: String,
    /// Its own type parameters, and the traits each one must implement.
    tparams: Vec<String>,
    bounds: Vec<Vec<String>>,
    receiver: Receiver,
    /// Parameter types after `self`.
    params: Vec<Type>,
    ret: Type,
    /// The default body, unchecked, copied into each `impl` that does not give its own.
    default: Option<FnDecl>,
}

fn checker(diags: &mut Diagnostics) -> Checker<'_> {
    Checker {
        diags,
        structs: HashMap::default(),
        enums: HashMap::default(),
        type_order: Vec::new(),
        arrays: Vec::new(),
        known_arrays: HashSet::default(),
        fns: HashMap::default(),
        externs: HashMap::default(),
        exports: Vec::new(),
        c_shapes: HashMap::default(),
        library: false,
        c_names: HashMap::default(),
        c_structs: HashSet::default(),
        opaque: HashSet::default(),
        globals: HashMap::default(),
        statics: Vec::new(),
        consts: Vec::new(),
        waiting: HashMap::default(),
        const_from: None,
        scopes: Vec::new(),
        next_id: 1,
        ret: None,
        loops: Vec::new(),
        next_label: None,
        generic_impls: HashMap::default(),
        trait_names: HashSet::default(),
        dyn_traits: HashMap::default(),
        dyn_impls: Vec::new(),
        self_type: None,
        self_types: HashMap::default(),
        super_checks: Vec::new(),
        script_names: HashSet::default(),
        module: String::new(),
        imports: Rc::default(),
        selected: Rc::default(),
        all_selected: HashMap::default(),
        param_info: HashMap::default(),
        all_imports: HashMap::default(),
        owner: HashMap::default(),
        public: HashSet::default(),
        private_fields: HashSet::default(),
        traits: HashMap::default(),
        impls: HashSet::default(),
        derived: Vec::new(),
        preset: HashMap::default(),
        unmade: HashSet::default(),
        wrong_defaults: HashSet::default(),
        param_bounds: HashMap::default(),
        fn_module: HashMap::default(),
        templates: HashMap::default(),
        aliases: HashMap::default(),
        open_aliases: Vec::new(),
        inst_of: HashMap::default(),
        abstract_keys: HashSet::default(),
        generics: HashMap::default(),
        subst: HashMap::default(),
        pending: VecDeque::new(),
        instances: Vec::new(),
        built_in: HashSet::default(),
        prelude: HashSet::default(),
        type_spans: HashMap::default(),
        in_prelude: false,
        prelude_owned: HashSet::default(),
        checked: None,
        unsure: false,
        look: None,
        changes: Vec::new(),
        lambdas: Vec::new(),
        infer_ret: None,
        in_defer: false,
        too_many: false,
        deep: 0,
        tuple_at: Span::new(0, 0),
    }
}

/// Without `need_entry` the main file may have only functions and the like. A `library` for C has no
/// statements, but functions for C.
pub fn check(modules: &mut [Module], diags: &mut Diagnostics, need_entry: bool, library: bool) -> Checked {
    check_with(modules, diags, need_entry, library, None)
}

/// `check`, which also keeps where each name is used and declared, for an editor.
/// Checks for `cm lsp`, and keeps where each name is used. `want` is where the editor asks what can be written.
/// `selfs` is where the files have `Self`.
pub fn check_looking(modules: &mut [Module], diags: &mut Diagnostics, need_entry: bool, library: bool, want: Option<(usize, usize)>, selfs: std::collections::HashSet<usize>) -> Checked {
    let mut look = look::Look::default();
    look.want = want;
    look.selfs = selfs;
    check_with(modules, diags, need_entry, library, Some(look))
}

fn check_with(modules: &mut [Module], diags: &mut Diagnostics, need_entry: bool, library: bool, looking: Option<look::Look>) -> Checked {
    let mut c = checker(diags);
    c.library = library;
    c.look = looking;
    if c.look.is_some() {
        c.look_tparams(modules);
    }
    c.declarations(modules);
    if c.look.is_some() {
        c.look_places(modules);
        if let Some((m, written)) = c.look.as_mut().and_then(|l| l.late.take()) {
            c.enter(&m);
            c.offer_path(&written);
        }
    }
    c.check_trait_defaults();
    c.collect_consts(modules);
    c.check_selected(modules);

    // Only the main file may run statements; the others only declare things.
    let entry = modules.len() - 1;
    if library && c.exports.is_empty() {
        c.diags.error_note(modules[entry].start, "this library has no function for C", "write `@export(\"C\")` before the functions that C can call");
    }
    for m in modules[..entry].iter() {
        for it in &m.program.items {
            if let Item::Stmt(s) = it {
                if !matches!(s, Stmt::Bind { kind: BindKind::Const, .. } | Stmt::Error) {
                    c.diags.error_note(
                        stmt_span(s).unwrap_or(m.start),
                        "an imported file cannot run statements",
                        "only the main file has top-level statements; put this code in a function",
                    );
                }
            }
        }
    }

    // Entry point (spec §1.1).
    c.enter("");
    let program = &modules[entry].program;
    let has_stmts = program.items.iter().any(|it| {
        matches!(it, Item::Stmt(s) if !matches!(s, Stmt::Bind { kind: BindKind::Const, .. } | Stmt::Error))
    });
    if library {
        if let Some(Item::Stmt(first)) = program.items.iter().find(|it| matches!(it, Item::Stmt(s) if !matches!(s, Stmt::Bind { kind: BindKind::Const, .. } | Stmt::Error))) {
            c.diags.error_note(stmt_span(first).unwrap_or(modules[entry].start), "a library cannot run statements", "nothing starts it: put this code in a function");
        }
    }
    let main = program.items.iter().find_map(|it| match it {
        Item::Fn(f) if f.name == "main" => Some(f.name_span),
        _ => None,
    });
    if let Some(main_span) = main {
        if has_stmts {
            c.diags.error_note(
                main_span,
                "a file with top-level statements cannot also declare `fn main`",
                "either move the top-level statements into `main`, or remove `main`",
            );
        }
        if let Some(sig) = c.fns.get("main").cloned() {
            if !sig.params.is_empty() || !matches!(sig.ret, Type::Void | Type::Int | Type::Error) {
                c.diags.error_note(
                    main_span,
                    "`main` must take no parameters and return `Void` or `Int`",
                    "write `fn main()`, `fn main() -> Void` or `fn main() -> Int`",
                );
            }
        }
    } else if !has_stmts && need_entry && !library {
        c.diags.error_note(
            modules[entry].start,
            "this program has no entry point",
            "add top-level statements, or declare `fn main()`",
        );
    }

    for item in modules[entry].program.items.iter() {
        match item {
            Item::Stmt(Stmt::Bind { kind: BindKind::Let | BindKind::Var, name, .. }) => {
                c.script_names.insert(name.clone());
            }
            Item::Stmt(Stmt::BindPattern { pattern, .. }) => pattern_names(pattern, &mut c.script_names),
            _ => {}
        }
    }

    for m in modules.iter_mut() {
        c.enter(&m.name);
        c.in_prelude = m.prelude;
        for item in m.program.items.iter_mut() {
            match item {
                Item::Fn(f) => c.check_fn(f),
                Item::Impl(imp) => {
                    for f in imp.methods.iter_mut() {
                        // A default method copied from a trait uses the trait's module names.
                        let home = c.fn_module.get(&f.name).cloned();
                        if let Some(h) = &home {
                            c.enter(h);
                        }
                        c.check_fn(f);
                        if home.is_some() {
                            c.enter(&m.name);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // Script body: one scope holding top-level `let`/`var`.
    c.enter("");
    c.in_prelude = false;
    c.ret = None;
    c.scopes.push(HashMap::default());
    let (mut diverges, mut told) = (false, false);
    for item in modules[entry].program.items.iter_mut() {
        if let Item::Stmt(s) = item {
            if matches!(s, Stmt::Bind { kind: BindKind::Const, .. }) {
                continue; // evaluated in `collect_consts`
            }
            if diverges && !told {
                told = true;
                c.look_dead(s);
            }
            diverges |= c.check_stmt(s);
        }
    }
    c.scopes.pop();

    c.check_instances();
    c.finish_types();

    // What has errors is not whole.
    let shared = if c.diags.has_errors() { keeps::Shared::default() } else { keeps::find(modules, &c.instances, &c.statics, &c.fns, &c.changes, c.diags) };
    let main_ret = if main.is_some() && !has_stmts { c.fns.get("main").map(|s| s.ret.clone()) } else { None };
    let types = c
        .type_order
        .iter()
        .map(|n| match c.structs.get(n) {
            Some(s) => TypeDecl::Struct(n.clone(), s.clone()),
            None => TypeDecl::Enum(n.clone(), c.enums[n].clone()),
        })
        .collect();
    let pointers = c.inst_of.iter().filter(|(_, (b, _))| b == POINTER).map(|(k, (_, a))| (k.clone(), a[0].clone())).collect();
    Checked { types, pointers, dyn_traits: c.dyn_traits, dyn_impls: c.dyn_impls, arrays: c.arrays, fns: c.fns, externs: c.externs, exports: c.exports, c_structs: c.c_structs, c_shapes: c.c_shapes, script: has_stmts, main_ret, instances: c.instances, statics: c.statics, shared, look: c.look }
}

/// A position to report a statement at, if it has one.
fn stmt_span(s: &Stmt) -> Option<Span> {
    match s {
        Stmt::Bind { name_span, .. } => Some(*name_span),
        Stmt::BindPattern { pattern, .. } => Some(pattern.span),
        Stmt::Assign { span, .. } | Stmt::Match { span, .. } => Some(*span),
        Stmt::Expr(e) => Some(e.span),
        Stmt::If { branches, .. } => branches.first().map(|(c, _)| c.span),
        Stmt::While { cond, .. } => Some(cond.span),
        Stmt::For { var_span, .. } => Some(*var_span),
        Stmt::Break(sp, ..) | Stmt::Continue(sp, ..) | Stmt::Return(_, sp) | Stmt::Labeled(_, sp, _) | Stmt::Defer(_, sp) => Some(*sp),
        Stmt::Loop { body } | Stmt::Block(body) => Some(body.span),
        Stmt::Error => None,
    }
}

/// The names a pattern binds, as far as they are known before it is checked.
fn pattern_names(p: &Pattern, out: &mut HashSet<String>) {
    match &p.kind {
        PatternKind::Ident(n) | PatternKind::Bind { name: n, .. } => {
            out.insert(n.clone());
        }
        PatternKind::Variant { subs, .. } | PatternKind::Tuple(subs) | PatternKind::Or(subs) => {
            subs.iter().for_each(|s| pattern_names(s, out))
        }
        PatternKind::Struct { fields, .. } => fields.iter().for_each(|(_, _, s)| pattern_names(s, out)),
        PatternKind::At { name, sub, .. } => {
            out.insert(name.clone());
            pattern_names(sub, out);
        }
        PatternKind::Array { before, rest, after } => {
            before.iter().chain(after).for_each(|s| pattern_names(s, out));
            if let Some(Rest { bind: Some((n, ..)) }) = rest {
                out.insert(n.clone());
            }
        }
        _ => {}
    }
}

/// Whether these are the arms of an `if let` without an `else`.
fn no_else(arms: &[Arm]) -> bool {
    arms.last().is_some_and(|a| {
        a.implied
            && match a.body.stmts.as_slice() {
                [] => true,
                [Stmt::Match { arms, .. }] => no_else(arms),
                [Stmt::If { else_block: None, .. }] => true,
                _ => false,
            }
    })
}

/// Whether a block ends in a value: an expression, or an `if`/`match` with a branch that does.
fn ends_with_value(b: &Block) -> bool {
    match b.stmts.last() {
        Some(Stmt::Expr(_)) => true,
        Some(Stmt::Match { arms, .. }) if no_else(arms) => false,
        Some(Stmt::If { else_block: Some(e), .. }) if matches!(e.stmts.as_slice(), [Stmt::Match { arms, .. }] if no_else(arms)) => false,
        Some(Stmt::If { branches, else_block: Some(e) }) => {
            branches.iter().any(|(_, b)| ends_with_value(b)) || ends_with_value(e)
        }
        Some(Stmt::Match { arms, .. }) => arms.iter().any(|a| ends_with_value(&a.body)),
        _ => false,
    }
}

/// Turns a block's trailing `if`/`match` statement into an expression when one of its branches
/// ends in a value, so it gives the block its value (`fn f() -> Int { if c { 1 } else { 2 } }`).
fn promote_trailing(b: &mut Block) {
    let promote = match b.stmts.last() {
        Some(Stmt::If { else_block: Some(_), .. } | Stmt::Match { .. }) => {
            ends_with_value(&Block { stmts: vec![b.stmts.last().unwrap().clone()], span: b.span })
        }
        _ => false,
    };
    if !promote {
        return;
    }
    let e = match b.stmts.pop() {
        Some(Stmt::If { branches, else_block: Some(else_block) }) => {
            let span = branches[0].0.span.to(else_block.span);
            Expr::new(ExprKind::If { branches, else_block }, span)
        }
        Some(Stmt::Match { scrutinee, arms, span }) => Expr::new(ExprKind::Match { scrutinee: Box::new(scrutinee), arms }, span),
        _ => unreachable!(),
    };
    b.stmts.push(Stmt::Expr(e));
}

fn compatible(a: &Type, b: &Type) -> bool {
    match (a, b) {
        (Type::Error, _) | (_, Type::Error) => true,
        (Type::Array(x), Type::Array(y)) | (Type::Var(x), Type::Var(y)) => compatible(x, y),
        (Type::Fn(ps, r), Type::Fn(qs, s)) => {
            ps.len() == qs.len() && ps.iter().zip(qs).all(|(p, q)| compatible(p, q)) && compatible(r, s)
        }
        _ => a == b,
    }
}

fn article(t: &Type) -> String {
    let n = t.name();
    let an = n.starts_with(['A', 'E', 'I', 'O', 'U']);
    format!("{} `{n}`", if an { "an" } else { "a" })
}

/// Words that C or C++ has.
const C_WORDS: &str = " alignas alignof and and_eq asm auto bitand bitor bool break case catch char class compl concept const constexpr \
    const_cast continue decltype default delete do double dynamic_cast else enum explicit export extern false float for friend goto if \
    inline int long mutable namespace new noexcept not not_eq nullptr operator or or_eq private protected public register \
    reinterpret_cast requires restrict return short signed sizeof static static_assert static_cast struct switch template this \
    thread_local throw true try typedef typeid typename typeof union unsigned using virtual void volatile wchar_t while xor xor_eq ";

pub fn is_c_word(name: &str) -> bool {
    C_WORDS.contains(&format!(" {name} "))
}

/// Whether a function for C or its types can have this name.
fn is_name_for_c(name: &str) -> bool {
    crate::parser::is_c_name(name) && !is_c_word(name) && name != "main" && !name.starts_with("cm_")
        && !["_text_free", "_catch_panics", "_take_panic"].iter().any(|end| name.ends_with(end))
        && !(name.contains("_list_") && name.ends_with("_free"))
}

fn is_builtin_type(n: &str) -> bool {
    matches!(n, "Void" | "Self") || Type::basic(n).is_some()
}

/// A variable or a part of it: the fields on the way to it, and `None` for each index.
#[derive(Clone)]
pub struct Place {
    name: String,
    id: usize,
    path: Vec<Option<String>>,
}

impl Place {
    /// Whether one is the other or is inside it. Only different fields are surely apart.
    fn overlaps(&self, other: &Place) -> bool {
        self.id == other.id && self.path.iter().zip(&other.path).all(|(a, b)| a == b)
    }
}

/// The variable that a checked place is in, and the way to it. None if a pointer, which is a struct,
/// leads there.
fn place_of(e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Name(name, Resolved::Local(id)) => Some(Place { name: name.clone(), id: *id, path: Vec::new() }),
        ExprKind::Paren(x) => place_of(x),
        ExprKind::Field(base, f, _) => {
            let mut p = place_of(base)?;
            p.path.push(Some(f.clone()));
            Some(p)
        }
        ExprKind::Index(base, _) if matches!(base.ty, Type::Array(_)) => {
            let mut p = place_of(base)?;
            p.path.push(None);
            Some(p)
        }
        _ => None,
    }
}

/// Whether values of type `t` are, or are arrays of, values of a trait's type.
fn has_trait_type(t: &Type) -> bool {
    match t {
        Type::Dyn(_) => true,
        Type::Array(x) => has_trait_type(x),
        _ => false,
    }
}

/// Whether the name `n` is in the type as written.
fn type_mentions(t: &TypeExpr, n: &str) -> bool {
    match &t.kind {
        TypeExprKind::Named(x) => x == n,
        TypeExprKind::Applied(_, xs) | TypeExprKind::Tuple(xs) => xs.iter().any(|x| type_mentions(x, n)),
        TypeExprKind::Array(x) | TypeExprKind::Var(x) => type_mentions(x, n),
        TypeExprKind::Fn(ps, r) => ps.iter().any(|x| type_mentions(x, n)) || r.as_ref().is_some_and(|r| type_mentions(r, n)),
    }
}

/// `e` without the parentheses around it.
pub fn bare(e: &Expr) -> &Expr {
    if let ExprKind::Paren(x) = &e.kind { bare(x) } else { e }
}

/// Whether `e` is made of integer literals only, so its type can be the one its place asks for.
fn is_int_literal(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) => true,
        ExprKind::Paren(x) | ExprKind::Unary(UnOp::Neg | UnOp::BitNot, x) => is_int_literal(x),
        ExprKind::Binary(op, l, r) => {
            !op.is_comparison() && !matches!(op, BinOp::And | BinOp::Or) && is_int_literal(l) && is_int_literal(r)
        }
        _ => false,
    }
}

/// Whether `e` is made of literals with a fraction only, so its type can be `Float32`.
fn is_float_literal(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Float(_) => true,
        ExprKind::Paren(x) | ExprKind::Unary(UnOp::Neg, x) => is_float_literal(x),
        ExprKind::Binary(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem, l, r) => is_float_literal(l) && is_float_literal(r),
        _ => false,
    }
}

/// Whether `e` is a closure, perhaps in parentheses.
fn is_lambda(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lambda(_) => true,
        ExprKind::Paren(x) => is_lambda(x),
        _ => false,
    }
}

/// A checked expression without a value (`Void`), as a statement.
fn void_stmt(e: Expr) -> Stmt {
    let span = e.span;
    match e.kind {
        ExprKind::Match { scrutinee, arms } => Stmt::Match { scrutinee: *scrutinee, arms, span },
        ExprKind::If { branches, else_block } => Stmt::If { branches, else_block: Some(else_block) },
        ExprKind::Paren(inner) => void_stmt(*inner),
        _ => Stmt::Expr(e),
    }
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// The part of a qualified name after the module: `shapes.Circle` -> `Circle`.
fn short(q: &str) -> &str {
    q.rsplit('.').next().unwrap_or(q)
}

/// The key of the item `name` of a module.
fn in_module(module: &str, name: &str) -> String {
    if module.is_empty() { name.to_string() } else { format!("{module}.{name}") }
}

impl Checker<'_> {
    fn fresh_id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Records array types so the code generator can emit their C support code.
    fn note(&mut self, t: &Type) {
        if let Type::Fn(ps, r) = t {
            for p in ps {
                self.note(p);
            }
            self.note(r);
        }
        if let Type::Var(of) = t {
            self.note(of);
        }
        if let Type::Array(inner) = t {
            if inner.as_ref() == &Type::Error || !self.is_concrete(t) {
                return;
            }
            self.note(inner);
            if !self.known_arrays.contains(t) {
                self.known_arrays.insert(t.clone());
                self.arrays.push(t.clone());
            }
        }
    }

    // ---- modules and names ------------------------------------------------

    /// Makes `module` the one whose names are being resolved.
    fn enter(&mut self, module: &str) {
        self.module = module.to_string();
        self.imports = self.all_imports.get(module).cloned().unwrap_or_default();
        self.selected = self.all_selected.get(module).cloned().unwrap_or_default();
    }

    /// The qualified name of an item declared in the current module, or taken into it by name.
    fn qualify(&self, name: &str) -> String {
        if let Some(key) = self.selected.get(name) {
            return key.clone();
        }
        in_module(&self.module, name)
    }

    /// The key of the type that an `impl` block of the current module is for.
    fn impl_key(&self, name: &str) -> String {
        match name.split_once('.') {
            Some((alias, rest)) => self.imports.get(alias).map_or_else(|| name.to_string(), |m| in_module(m, rest)),
            None => self.local_key(name),
        }
    }

    /// Whether `imp` is for a trait that the current module declares. It can be for any type then, built in or not.
    fn own_trait(&self, imp: &ImplDecl) -> bool {
        let key = imp.trait_name.as_ref().and_then(|(n, _)| self.trait_named(n));
        key.is_some_and(|k| !self.is_builtin_trait(&k) && self.owner.get(&k) == Some(&self.module))
    }

    /// Whether the current module can have an `impl` block for the type `key`, which another one may
    /// declare. Reports why not.
    fn can_extend(&mut self, imp: &ImplDecl, key: &str) -> bool {
        match self.owner.get(key) {
            Some(home) if *home != self.module => {
                if self.built_in.contains(home) && !self.own_trait(imp) {
                    self.diags.error_note(
                        imp.type_span,
                        format!("`{}` is a type of `{home}`, so it cannot be given methods", imp.type_name),
                        "write a function that takes it, or a struct that holds it",
                    );
                    return false;
                }
                self.check_visible(key, &imp.type_name, imp.type_span);
                true
            }
            _ => true,
        }
    }

    /// Whether the current module may use the qualified item `q`.
    fn visible(&self, q: &str) -> bool {
        (self.owner.get(q).is_none_or(|m| *m == self.module) && !self.in_other_prelude(q)) || self.public.contains(q)
    }

    /// The module an import alias names, unless a local value shadows it.
    fn module_alias(&self, e: &Expr) -> Option<(String, String)> {
        let ExprKind::Name(alias, _) = &e.kind else { return None };
        if self.scopes.iter().any(|s| s.contains_key(alias)) {
            return None;
        }
        self.imports.get(alias).map(|m| (alias.clone(), m.clone()))
    }

    /// Reports that `q` (reached as `alias.name`) is private, if it is.
    /// The key of the trait that `n` names in the current module, if it is one.
    fn trait_named(&self, n: &str) -> Option<String> {
        let key = match n.split_once('.') {
            Some((alias, rest)) => in_module(self.imports.get(alias)?, rest),
            None => self.qualify(n),
        };
        if self.trait_names.contains(&key) {
            return Some(key);
        }
        (self.prelude.contains(n) && self.trait_names.contains(n) && !self.is_type(&key)).then(|| n.to_string())
    }

    fn check_visible(&mut self, q: &str, shown: &str, span: Span) {
        if !self.visible(q) && !shown.starts_with(data::JSON) {
            self.diags.error_note(
                span,
                format!("`{shown}` is private to its module"),
                "mark it `pub` in its file to use it from other files",
            );
        }
    }

    /// Takes the default values out of the parameters and the fields of structs. Each becomes a function of its module that
    /// makes the value, and a call or a struct literal that leaves it out calls that.
    fn default_values(&mut self, modules: &mut [Module]) {
        for m in modules.iter_mut() {
            let mut made = Vec::new();
            self.enter(&m.name);
            let key_of = |name: &str| in_module(&m.name, name);
            for item in m.program.items.iter_mut() {
                match item {
                    Item::Fn(f) => self.default_values_of(f, "", &key_of(&f.name.clone()), &[], &key_of, &mut made),
                    Item::Impl(imp) => {
                        let of_trait = imp.trait_name.is_some();
                        let basic = matches!(imp.type_name.as_str(), "Array" | "String") && m.prelude || Type::basic(&imp.type_name).is_some();
                        let ty = if basic { imp.type_name.clone() } else { self.impl_key(&imp.type_name) };
                        let owner = imp.type_name.replace('.', "'");
                        for f in imp.methods.iter_mut() {
                            if of_trait {
                                self.no_defaults(f);
                            }
                            let key = format!("{ty}.{}", f.name);
                            self.default_values_of(f, &owner, &key, &imp.tparams, &key_of, &mut made);
                        }
                    }
                    Item::Struct(s) if s.fields.iter().any(|f| f.default.is_some()) => {
                        let key = format!("struct:{}", key_of(&s.name));
                        if self.param_info.contains_key(&key) {
                            continue; // declared twice, which is reported later
                        }
                        let mut info = Vec::new();
                        for f in s.fields.iter_mut() {
                            let name = format!("'default_{}'{}", s.name, f.name);
                            info.push((f.name.clone(), f.default.is_some().then(|| key_of(&name))));
                            made.extend(f.default.take().map(|value| default_fn(name, value, &f.ty, s.tparams.iter())));
                        }
                        self.param_info.insert(key, info);
                    }
                    Item::Trait(t) => {
                        for tm in t.methods.iter_mut() {
                            self.no_defaults(&mut tm.decl);
                            let names: Vec<_> = tm.decl.params.iter().map(|p| (p.name.clone(), None)).collect();
                            let key = format!("{}.{}", key_of(&t.name), tm.decl.name);
                            self.param_info.insert(format!("trait:{key}"), names.clone());
                            self.param_info.insert(key, names);
                        }
                    }
                    _ => {}
                }
            }
            m.program.items.extend(made);
        }
    }

    /// Gives each empty `impl Data for Config {}` its functions, from the fields of the type.
    fn write_data(&mut self, modules: &mut [Module]) {
        for m in modules.iter_mut() {
            self.enter(&m.name);
            let mut done: HashSet<String> = HashSet::default();
            for i in 0..m.program.items.len() {
                let Item::Impl(imp) = &m.program.items[i] else { continue };
                let Some((tn, tspan)) = &imp.trait_name else { continue };
                if !imp.methods.is_empty() || self.impl_key(tn) != data::TRAIT || !done.insert(imp.type_name.clone()) {
                    continue;
                }
                let (name, span, tspan) = (imp.type_name.clone(), imp.type_span, *tspan);
                let key = self.impl_key(&name);
                let defaults = self.param_info.get(&format!("struct:{key}")).cloned().unwrap_or_default();
                let written = m.program.items.iter().find_map(|it| match it {
                    Item::Struct(s) if s.name == name && s.layout != Layout::Opaque => Some(data::of_struct(s, &imp.tparams, &defaults, span, self.diags)),
                    Item::Enum(e) if e.name == name => Some(data::of_enum(e, &imp.tparams, span, self.diags)),
                    _ => None,
                });
                let skipped = m.program.items.iter().find_map(|it| match it {
                    Item::Struct(s) if s.name == name => Some(s.fields.iter().filter(|f| f.skipped).map(|f| f.name.clone()).collect()),
                    _ => None,
                });
                let skipped: Vec<String> = skipped.unwrap_or_default();
                // Without a default value, which is reported, the struct cannot be made.
                if skipped.iter().any(|n| !defaults.iter().any(|(d, v)| d == n && v.is_some())) {
                    self.unmade.extend(data::FUNCTIONS.map(|f| format!("{key}.{f}")));
                }
                let Some(methods) = written else {
                    if name.contains('.') || self.selected.contains_key(&name) {
                        self.diags.error_note(span, format!("an empty `impl {tn}` goes in the file that declares `{name}`"), "or write `to_json` and `from_json` here");
                    }
                    continue;
                };
                let Item::Impl(imp) = &mut m.program.items[i] else { unreachable!() };
                imp.methods = methods;
                if let Some(look) = &mut self.look {
                    look.made.extend(data::FUNCTIONS.map(|f| format!("{key}.{f}")));
                }
                self.derived.push((key, data::TRAIT.to_string(), tspan, skipped));
                Rc::make_mut(self.all_imports.get_mut(&m.name).unwrap()).insert(data::JSON.to_string(), "std.json".to_string());
            }
        }
    }

    fn no_defaults(&mut self, f: &mut FnDecl) {
        for p in f.params.iter_mut() {
            if let Some(d) = p.default.take() {
                self.diags.error_note(
                    d.span,
                    "the methods of a trait cannot have default values",
                    "which value applies would depend on how the method is called; write a second method instead",
                );
            }
        }
    }

    fn default_values_of(
        &mut self,
        f: &mut FnDecl,
        owner: &str,
        key: &str,
        outer: &[TypeParam],
        key_of: &dyn Fn(&str) -> String,
        made: &mut Vec<Item>,
    ) {
        let mut info = Vec::new();
        for p in f.params.iter_mut() {
            let Some(value) = p.default.take() else {
                info.push((p.name.clone(), None));
                continue;
            };
            let name = format!("'default_{owner}'{}'{}", f.name, p.name);
            info.push((p.name.clone(), Some(key_of(&name))));
            made.push(default_fn(name, value, &p.ty, outer.iter().chain(&f.tparams)));
        }
        self.param_info.entry(key.to_string()).or_insert(info);
    }

    /// Puts the arguments of a call in the places of the parameters: takes the names off, and adds
    /// the default values that are left out. False if that cannot be done, which it reports.
    fn fit_args(&mut self, key: &str, shown: &str, args: &mut Vec<Expr>, skip: usize, span: Span) -> bool {
        let info = self.param_info.get(key).cloned().unwrap_or_default();
        if self.look.is_some() {
            self.look_want_param(key, &info, &args[skip.min(args.len())..]);
        }
        let named = args.iter().any(|a| matches!(a.kind, ExprKind::Named(..)));
        if !named && (args.len() >= skip + info.len() || info.iter().all(|(_, d)| d.is_none())) {
            return true;
        }
        let given = args.split_off(skip.min(args.len()));
        let mut ok = true;
        let mut after_name = false;
        let mut at = 0; // the next parameter
        let default = |d: &String| Expr::new(ExprKind::Call { callee: d.clone(), callee_span: span, args: Vec::new() }, span);
        for a in given {
            let asp = a.span;
            let ExprKind::Named(name, value) = a.kind else {
                if after_name && ok {
                    self.diags.error(asp, "an argument after a named one needs its name too");
                    ok = false;
                }
                args.push(a);
                at += 1;
                continue;
            };
            after_name = true;
            if self.look.is_some() {
                self.look_item(look::start(asp, name.len()), "param", &format!("{key}.{name}"));
            }
            if ok {
                match info.iter().position(|(n, _)| *n == name) {
                    None if info.is_empty() => {
                        self.diags.error(asp, format!("the arguments of `{shown}` have no names"));
                        ok = false;
                    }
                    None => {
                        let names: Vec<String> = info.iter().map(|(n, _)| format!("`{n}`")).collect();
                        self.diags.error_note(asp, format!("`{shown}` has no parameter `{name}`"), format!("its parameters are: {}", names.join(", ")));
                        ok = false;
                    }
                    Some(i) if i < at => {
                        self.diags.error_note(
                            asp,
                            format!("the argument `{name}` is out of place"),
                            "every parameter is given once, in the order in which the function declares them",
                        );
                        ok = false;
                    }
                    Some(i) => {
                        for (n, d) in &info[at..i] {
                            match d {
                                Some(d) => args.push(default(d)),
                                None => {
                                    self.diags.error(asp, format!("the argument `{n}` of `{shown}` is missing"));
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        at = i + 1;
                    }
                }
            }
            args.push(*value);
        }
        if ok {
            for (n, d) in info.iter().skip(at) {
                match d {
                    Some(d) => args.push(default(d)),
                    None => {
                        self.diags.error(span, format!("the argument `{n}` of `{shown}` is missing"));
                        ok = false;
                        break;
                    }
                }
            }
        }
        if !ok {
            for a in args.iter_mut().skip(skip) {
                if !matches!(&a.kind, ExprKind::Call { callee, .. } if callee.contains("'default_")) {
                    self.surplus(a);
                }
            }
        }
        ok
    }

    /// Reports names in `import m.{a}` that `m` does not have, or keeps to itself.
    fn check_selected(&mut self, modules: &[Module]) {
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Import(imp) = it else { continue };
                let target = imp.path.join(".");
                for n in &imp.names {
                    if self.wanted(look::start(n.span, n.name.len())) {
                        self.offer_module(&target);
                    }
                    let key = in_module(&target, &n.name);
                    let known = self.is_type_name(&key)
                        || self.fns.contains_key(&key)
                        || self.generics.contains_key(&key)
                        || self.trait_names.contains(&key)
                        || self.globals.contains_key(&key);
                    if known {
                        self.check_visible(&key, &n.name, n.span);
                        if self.look.is_some() {
                            let kind = if self.is_type_name(&key) {
                                "type"
                            } else if self.trait_names.contains(&key) {
                                "trait"
                            } else if self.globals.contains_key(&key) {
                                "const"
                            } else {
                                "fn"
                            };
                            self.look_item(look::start(n.span, n.name.len()), kind, &key);
                            self.look_alias(n.local_span, kind, &key);
                        }
                    } else if self.all_imports.contains_key(&target) {
                        self.diags.error(n.span, format!("module `{}` has no item `{}`", if target.is_empty() { &imp.alias } else { &target }, n.name));
                    }
                }
            }
        }
    }

    fn collect_imports(&mut self, modules: &[Module]) {
        let names: HashSet<&str> = modules.iter().map(|m| m.name.as_str()).collect();
        for m in modules {
            let mut map = HashMap::default();
            let mut selected = HashMap::default();
            for it in &m.program.items {
                let Item::Import(imp) = it else { continue };
                let target = imp.path.join(".");
                if !names.contains(target.as_str()) {
                    continue; // the loader already reported it
                }
                if !imp.names.is_empty() {
                    for n in &imp.names {
                        if BUILTINS.contains(&n.local.as_str()) || is_builtin_type(&n.local) {
                            self.diags.error_note(n.span, format!("`{}` is a built-in name", n.local), format!("give it another one: `{} as other`", n.name));
                        } else if selected.insert(n.local.clone(), in_module(&target, &n.name)).is_some() {
                            self.diags.error_note(
                                n.span,
                                format!("the name `{}` is already used by another import", n.local),
                                format!("give one of them another name: `{} as other`", n.name),
                            );
                        }
                    }
                    continue;
                }
                if map.insert(imp.alias.clone(), target).is_some() {
                    self.diags.error_note(
                        imp.span,
                        format!("the name `{}` is already used by another import", imp.alias),
                        format!("give one of them another name: `import {} as other`", imp.path.join(".")),
                    );
                }
            }
            for it in &m.program.items {
                let (name, span) = match it {
                    Item::Fn(f) => (&f.name, f.name_span),
                    Item::Struct(s) => (&s.name, s.name_span),
                    Item::Enum(e) => (&e.name, e.name_span),
                    Item::Alias(a) => (&a.name, a.name_span),
                    Item::Trait(t) => (&t.name, t.name_span),
                    Item::Stmt(Stmt::Bind { name, name_span, .. }) => (name, *name_span),
                    _ => continue,
                };
                if selected.remove(name).is_some() {
                    self.diags.error_note(
                        span,
                        format!("`{name}` is already the name of something imported"),
                        format!("give the import another name: `{name} as other`"),
                    );
                }
            }
            self.all_selected.insert(m.name.clone(), Rc::new(selected));
            self.all_imports.insert(m.name.clone(), Rc::new(map));
        }
    }

    /// Resolves a type name written in the current module (`Point` or `geo.Point`) to the
    /// qualified key of a struct or enum. Reports unknown and private types.
    fn type_key(&mut self, n: &str, span: Span) -> Option<String> {
        let key = match n.split_once('.') {
            Some((alias, rest)) => {
                let Some(m) = self.imports.get(alias).cloned() else {
                    self.diags.error_note(
                        span,
                        format!("unknown type `{n}`"),
                        format!("`{alias}` is not an imported module; add `import {alias}` at the top of the file"),
                    );
                    return None;
                };
                let key = in_module(&m, rest);
                if self.is_type_name(&key) {
                    self.check_visible(&key, n, span);
                }
                key
            }
            None => self.local_key(n),
        };
        let key = self.behind_alias(key);
        if self.is_type(&key) { Some(key) } else { None }
    }

    /// Whether `key` names a struct, an enum or a generic type.
    fn is_type(&self, key: &str) -> bool {
        self.structs.contains_key(key) || self.enums.contains_key(key) || self.templates.contains_key(key)
    }

    /// The same, or an alias.
    fn is_type_name(&self, key: &str) -> bool {
        self.is_type(key) || self.aliases.contains_key(key)
    }

    /// The struct, enum or generic type that the alias `key` is another name for. Other keys stay.
    fn behind_alias(&self, key: String) -> String {
        match self.aliases.get(&key) {
            Some(a) => a.names.clone().unwrap_or(key),
            None => key,
        }
    }

    /// The key of the alias that `n` names in the current module.
    fn alias_key(&self, n: &str) -> Option<String> {
        let key = match n.split_once('.') {
            Some((alias, rest)) => in_module(self.imports.get(alias)?, rest),
            None => self.local_key(n),
        };
        self.aliases.contains_key(&key).then_some(key)
    }

    /// The type that the alias `key`, written `n`, stands for with the type arguments `args`.
    fn alias_type(&mut self, key: &str, n: &str, args: Vec<Type>, span: Span) -> Type {
        self.check_visible(key, n, span);
        let a = self.aliases[key].clone();
        if args.len() != a.tparams.len() {
            if a.tparams.is_empty() {
                self.diags.error(span, format!("`{n}` is not generic, so it takes no type arguments"));
            } else if args.is_empty() {
                self.diags.error_note(
                    span,
                    format!("`{n}` is generic, so it needs type arguments"),
                    format!("write `{n}<{}>` with the types it holds, like `{n}<Int>`", a.tparams.join(", ")),
                );
            } else {
                self.diags.error(span, format!("`{n}` takes {}, but {} given", plural(a.tparams.len(), "type argument"), args.len()));
            }
            return Type::Error;
        }
        if a.broken || args.contains(&Type::Error) {
            return Type::Error;
        }
        if self.open_aliases.iter().any(|k| k == key) {
            for k in std::mem::take(&mut self.open_aliases) {
                self.aliases.get_mut(&k).unwrap().broken = true;
            }
            self.diags.error_note(a.span, format!("the type alias `{}` refers to itself", short(key)), "a struct or an enum can hold values of its own type");
            return Type::Error;
        }
        if self.open_aliases.len() >= MAX_ALIASES {
            self.alias_too_big(key, a.span);
            return Type::Error;
        }
        self.open_aliases.push(key.to_string());
        let saved_module = self.module.clone();
        let saved = std::mem::replace(&mut self.subst, a.tparams.iter().cloned().zip(args).collect());
        let saved_self = self.self_type.take();
        self.enter(&a.module);
        let ty = self.resolve_type(&a.ty);
        self.enter(&saved_module);
        self.subst = saved;
        self.self_type = saved_self;
        self.open_aliases.pop();
        if self.type_parts(&ty) > MAX_ALIAS_PARTS {
            self.alias_too_big(key, a.span);
            return Type::Error;
        }
        if ty == Type::Error {
            // What is wrong is reported, and looking again could take very long.
            self.aliases.get_mut(key).unwrap().broken = true;
        }
        ty
    }

    fn alias_too_big(&mut self, key: &str, span: Span) {
        self.aliases.get_mut(key).unwrap().broken = true;
        self.diags.error_note(
            span,
            format!("the type alias `{}` stands for a type that is too large", short(key)),
            "make a struct of a part of it",
        );
    }

    /// How many types a type is made of.
    fn type_parts(&self, t: &Type) -> usize {
        match t {
            Type::Array(x) => 1 + self.type_parts(x),
            Type::Var(x) => self.type_parts(x),
            Type::Fn(ps, r) => 1 + ps.iter().chain([&**r]).map(|p| self.type_parts(p)).sum::<usize>(),
            Type::Struct(k) | Type::Enum(k) => match self.inst_of.get(k) {
                Some((_, args)) => 1 + args.iter().map(|a| self.type_parts(a)).sum::<usize>(),
                None => 1,
            },
            _ => 1,
        }
    }

    /// The key a bare item name has in the current module: its own item, else a prelude item.
    fn local_key(&self, n: &str) -> String {
        let q = self.qualify(n);
        let own = self.is_type_name(&q) || self.fns.contains_key(&q) || self.generics.contains_key(&q);
        if !own && self.prelude.contains(n) { n.to_string() } else { q }
    }

    fn resolve_type(&mut self, t: &TypeExpr) -> Type {
        let ty = match &t.kind {
            TypeExprKind::Array(inner) => {
                let it = self.resolve_type(inner);
                match it {
                    Type::Error => Type::Error,
                    Type::Void => {
                        self.diags.error(inner.span, "an array cannot hold `Void`");
                        Type::Error
                    }
                    it => Type::Array(Box::new(it)),
                }
            }
            TypeExprKind::Tuple(parts) => {
                let mut tys = Vec::new();
                for p in parts {
                    let ty = self.resolve_type(p);
                    if ty == Type::Void {
                        self.diags.error(p.span, "a tuple cannot hold `Void`");
                        tys.push(Type::Error);
                    } else {
                        tys.push(ty);
                    }
                }
                self.tuple_at = t.span;
                self.tuple_type(tys)
            }
            TypeExprKind::Var(of) => match self.resolve_type(of) {
                // The caller reports these.
                t @ (Type::Error | Type::Void) => t,
                t => Type::Var(Box::new(t)),
            },
            TypeExprKind::Fn(params, ret) => {
                let mut ps = Vec::new();
                for p in params {
                    let ty = self.resolve_type(p);
                    if ty == Type::Void {
                        self.diags.error(p.span, "a parameter cannot have type `Void`");
                    }
                    ps.push(ty);
                }
                let ret = ret.as_ref().map_or(Type::Void, |r| self.resolve_type(r));
                Type::Fn(ps, Box::new(ret))
            }
            TypeExprKind::Named(n) if self.subst.contains_key(n) => self.subst[n].clone(),
            TypeExprKind::Named(n) if self.trait_named(n).is_some() => {
                let k = self.trait_named(n).unwrap();
                self.check_visible(&k, n, t.span);
                if self.is_builtin_trait(&k) && k != "Printable" {
                    self.diags.error_note(
                        t.span,
                        format!("the trait `{n}` cannot be used as a type"),
                        "two values of it could have different types, so they could not be compared; use a type parameter: `fn f<T: ...>(x: T)`",
                    );
                    Type::Error
                } else {
                    Type::Dyn(k)
                }
            }
            TypeExprKind::Named(n) if n == "Self" => match &self.self_type {
                Some(t) => t.clone(),
                None => {
                    self.diags.error(t.span, "`Self` is only available in a trait or an `impl` block");
                    Type::Error
                }
            },
            TypeExprKind::Named(n) if self.alias_key(n).is_some() => {
                let k = self.alias_key(n).unwrap();
                self.alias_type(&k, n, Vec::new(), t.span)
            }
            TypeExprKind::Applied(n, args) if self.alias_key(n).is_some() => {
                let k = self.alias_key(n).unwrap();
                let args: Vec<Type> = args.iter().map(|a| self.resolve_type(a)).collect();
                self.alias_type(&k, n, args, t.span)
            }
            TypeExprKind::Applied(n, args) => {
                let errors = self.diags.items.len();
                let args: Vec<Type> = args.iter().map(|a| self.resolve_type(a)).collect();
                match self.type_key(n, t.span) {
                    Some(k) if self.templates.contains_key(&k) => {
                        let want = self.templates[&k].tparams.len();
                        if args.len() != want {
                            self.diags.error(
                                t.span,
                                format!("`{n}` takes {}, but {} given", plural(want, "type argument"), args.len()),
                            );
                            Type::Error
                        } else if args.contains(&Type::Void) && !self.void_ok(&k, &args) {
                            self.diags.error_note(
                                t.span,
                                "`Void` cannot be a type argument here",
                                "only an `Option<Void>`, a `Result<Void, E>` and a `Task<Void>` can hold no value",
                            );
                            Type::Error
                        } else {
                            self.instantiate(&k, args)
                        }
                    }
                    Some(_) => {
                        self.diags.error(t.span, format!("`{n}` is not generic, so it takes no type arguments"));
                        Type::Error
                    }
                    None if self.diags.items.len() > errors => Type::Error,
                    None if is_builtin_type(n) || self.subst.contains_key(n) => {
                        self.diags.error(t.span, format!("`{n}` is not generic, so it takes no type arguments"));
                        Type::Error
                    }
                    None => {
                        self.diags.error(t.span, format!("unknown type `{n}`"));
                        Type::Error
                    }
                }
            }
            TypeExprKind::Named(n) => match n.as_str() {
                "Void" => Type::Void,
                n if Type::basic(n).is_some() => Type::basic(n).unwrap(),
                n => {
                    let errors = self.diags.items.len();
                    match self.type_key(n, t.span) {
                        Some(k) if self.templates.contains_key(&k) => {
                            let ps = self.templates[&k].tparams.join(", ");
                            self.diags.error_note(
                                t.span,
                                format!("`{n}` is generic, so it needs type arguments"),
                                format!("write `{n}<{ps}>` with the types it holds, like `{n}<Int>`"),
                            );
                            Type::Error
                        }
                        Some(k) if self.structs.contains_key(&k) => Type::Struct(k),
                        Some(k) => Type::Enum(k),
                        None if self.diags.items.len() > errors => Type::Error,
                        None => {
                            let hint = match n {
                                "int" | "i64" | "Integer" | "long" => Some("Int"),
                                "i8" => Some("Int8"),
                                "i16" | "short" => Some("Int16"),
                                "i32" => Some("Int32"),
                                "u8" | "byte" | "Byte" => Some("UInt8"),
                                "u16" => Some("UInt16"),
                                "u32" | "uint" | "UInt" => Some("UInt32"),
                                "u64" => Some("UInt64"),
                                "float" | "f64" | "double" => Some("Float"),
                                "f32" => Some("Float32"),
                                "bool" | "Boolean" => Some("Bool"),
                                "string" | "str" | "Str" => Some("String"),
                                "void" | "Unit" => Some("Void"),
                                _ => None,
                            };
                            match hint {
                                Some(h) => self.diags.error_note(t.span, format!("unknown type `{n}`"), format!("did you mean `{h}`?")),
                                None => self.diags.error(t.span, format!("unknown type `{n}`")),
                            }
                            Type::Error
                        }
                    }
                }
            },
        };
        self.note(&ty);
        if self.look.is_some() {
            self.look_type(t, &ty);
        }
        ty
    }

    // ---- declarations -----------------------------------------------------

    /// Everything that the modules declare, except for constants: all that is known before any
    /// expression is checked.
    fn declarations(&mut self, modules: &mut [Module]) {
        self.built_in = modules.iter().filter(|m| m.name.starts_with("std.")).map(|m| m.name.clone()).collect();
        self.collect_imports(modules);
        self.default_values(modules);
        self.write_data(modules);
        self.collect_types(modules);
        self.collect_traits(modules);
        self.collect_fns(modules);
        self.check_derived();
        self.check_supers();
        for m in modules.iter().filter(|m| m.prelude && m.name.is_empty()) {
            for item in &m.program.items {
                match item {
                    Item::Fn(f) => {
                        self.prelude_owned.insert(f.name.clone());
                    }
                    Item::Struct(s) => {
                        self.prelude_owned.insert(s.name.clone());
                    }
                    Item::Enum(e) => {
                        self.prelude_owned.insert(e.name.clone());
                    }
                    Item::Alias(a) => {
                        self.prelude_owned.insert(a.name.clone());
                    }
                    Item::Trait(t) => {
                        self.prelude_owned.insert(t.name.clone());
                    }
                    Item::Impl(i) => {
                        let key = look::plain(&self.impl_key(&i.type_name));
                        for f in &i.methods {
                            self.prelude_owned.insert(if f.declared { look::plain(&f.name) } else { format!("{key}.{}", f.name) });
                        }
                    }
                    Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, .. }) => {
                        self.prelude_owned.insert(name.clone());
                    }
                    _ => {}
                }
            }
        }
    }

    /// Whether `key` is private to the prelude, seen from the main program, which is a module without a name too.
    fn in_other_prelude(&self, key: &str) -> bool {
        !self.in_prelude && self.module.is_empty() && self.prelude_owned.contains(&look::plain(key))
    }

    fn collect_types(&mut self, modules: &[Module]) {
        let mut order = Vec::new();
        let mut spans = HashMap::default();
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Trait(t) = it else { continue };
                let key = self.qualify(&t.name);
                if m.prelude {
                    self.prelude.insert(key.clone());
                } else if self.prelude.contains(&key) || is_builtin_type(&t.name) {
                    continue; // `collect_traits` reports it
                }
                if t.public {
                    self.public.insert(key.clone());
                }
                self.owner.entry(key.clone()).or_insert_with(|| m.name.clone());
                self.trait_names.insert(key);
            }
        }
        // Pass 1: names.
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let (name, span, is_enum, public, tparams) = match it {
                    Item::Struct(s) => (&s.name, s.name_span, false, s.public, &s.tparams),
                    Item::Enum(e) => (&e.name, e.name_span, true, e.public, &e.tparams),
                    Item::Alias(a) => (&a.name, a.name_span, false, a.public, &a.tparams),
                    _ => continue,
                };
                let key = self.qualify(name);
                if self.prelude.contains(&key) {
                    self.diags.error_note(
                        span,
                        format!("the type `{name}` is built in and cannot be redefined"),
                        "give your type another name",
                    );
                    continue;
                }
                if self.is_type_name(&key) || is_builtin_type(name) {
                    self.diags.error(span, format!("the type `{name}` is already defined"));
                    continue;
                }
                if m.prelude {
                    self.prelude.insert(key.clone());
                }
                if let Item::Alias(a) = it {
                    let Some(tparams) = self.tparam_names(tparams, false) else { continue };
                    let alias = Alias { module: m.name.clone(), tparams, ty: a.ty.clone(), span, names: None, broken: false };
                    self.aliases.insert(key.clone(), alias);
                    self.owner.insert(key.clone(), m.name.clone());
                    if public {
                        self.public.insert(key);
                    }
                    continue;
                }
                self.type_spans.insert(key.clone(), span);
                if !tparams.is_empty() {
                    let Some(names) = self.tparam_names(tparams, false) else { continue };
                    let decl = match it {
                        Item::Struct(s) => TemplateDecl::Struct(s.clone()),
                        Item::Enum(e) => TemplateDecl::Enum(e.clone()),
                        _ => unreachable!(),
                    };
                    self.templates.insert(key.clone(), Rc::new(Template { module: m.name.clone(), tparams: names, decl }));
                    self.owner.insert(key.clone(), m.name.clone());
                    if public {
                        self.public.insert(key.clone());
                    }
                    continue;
                }
                if is_enum {
                    self.enums.insert(key.clone(), EnumInfo::default());
                } else {
                    self.structs.insert(key.clone(), StructInfo { fields: Vec::new() });
                    if let Item::Struct(s) = it {
                        match s.layout {
                            Layout::Cm => {}
                            Layout::C => drop(self.c_structs.insert(key.clone())),
                            Layout::Opaque => drop(self.opaque.insert(key.clone())),
                        }
                    }
                }
                self.owner.insert(key.clone(), m.name.clone());
                if public {
                    self.public.insert(key.clone());
                }
                spans.insert(key.clone(), span);
                order.push(key);
            }
        }
        // Each alias once with its own parameters, which reports what is wrong in it.
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Alias(a) = it else { continue };
                let key = self.qualify(&a.name);
                if self.aliases.get(&key).is_none_or(|x| x.span != a.name_span || x.broken) {
                    continue;
                }
                let args = self.aliases[&key].tparams.iter().map(|p| Type::Param(p.clone())).collect();
                let names = match self.alias_type(&key, &a.name, args, a.name_span) {
                    Type::Struct(k) | Type::Enum(k) => match self.inst_of.get(&k) {
                        Some((b, _)) if b.starts_with(TUPLE) => None,
                        Some((b, _)) => Some(b.clone()),
                        None => Some(k),
                    },
                    Type::Error => {
                        self.aliases.get_mut(&key).unwrap().broken = true;
                        None
                    }
                    _ => None,
                };
                self.aliases.get_mut(&key).unwrap().names = names;
            }
        }
        // Pass 2: members.
        let mut done = HashSet::default();
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                match it {
                    Item::Struct(s) => {
                        let key = self.qualify(&s.name);
                        if done.contains(&key) || spans.get(&key) != Some(&s.name_span) {
                            continue;
                        }
                        done.insert(key.clone());
                        let mut fields: Vec<(String, Type)> = Vec::new();
                        for f in &s.fields {
                            let ty = self.resolve_type(&f.ty);
                            if ty == Type::Void {
                                self.diags.error(f.ty.span, "a field cannot have type `Void`");
                            }
                            if fields.iter().any(|(n, _)| *n == f.name) {
                                self.diags.error(f.span, format!("field `{}` is declared twice", f.name));
                                continue;
                            }
                            if !f.public {
                                self.private_fields.insert(format!("{key}.{}", f.name));
                            }
                            fields.push((f.name.clone(), ty));
                        }
                        self.structs.get_mut(&key).unwrap().fields = fields;
                    }
                    Item::Enum(e) => {
                        let key = self.qualify(&e.name);
                        if done.contains(&key) || spans.get(&key) != Some(&e.name_span) {
                            continue;
                        }
                        done.insert(key.clone());
                        let mut variants: Vec<(String, Vec<Type>)> = Vec::new();
                        let mut names = Vec::new();
                        for v in &e.variants {
                            let tys: Vec<Type> = v
                                .fields
                                .iter()
                                .map(|t| {
                                    let ty = self.resolve_type(t);
                                    if ty == Type::Void {
                                        self.diags.error(t.span, "a variant value cannot have type `Void`");
                                    }
                                    ty
                                })
                                .collect();
                            if variants.iter().any(|(n, _)| *n == v.name) {
                                self.diags.error(v.span, format!("variant `{}` is declared twice", v.name));
                                continue;
                            }
                            variants.push((v.name.clone(), tys));
                            names.push(v.names.clone());
                        }
                        if variants.is_empty() {
                            self.diags.error(e.name_span, format!("enum `{}` needs at least one variant", e.name));
                        }
                        *self.enums.get_mut(&key).unwrap() = EnumInfo { variants, names, boxed: Vec::new() };
                    }
                    _ => {}
                }
            }
        }
        // Each generic type once with its own parameters: this reports errors in its members,
        // and gives the type that its generic `impl` blocks and functions use.
        let mut keys: Vec<String> = self.templates.keys().cloned().collect();
        keys.sort();
        for k in &keys {
            let args = self.templates[k].tparams.iter().map(|p| Type::Param(p.clone())).collect();
            if let Type::Struct(a) | Type::Enum(a) = self.instantiate(k, args) {
                order.push(a.clone());
                spans.insert(a, self.type_spans[k]);
            }
        }
        // The structs that C code can use hold only what C has too.
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Struct(s) = it else { continue };
                let key = self.qualify(&s.name);
                if s.layout != Layout::C || spans.get(&key) != Some(&s.name_span) {
                    if s.layout == Layout::C && !s.tparams.is_empty() {
                        self.diags.error(s.name_span, "a struct with `@repr(C)` cannot have type parameters");
                    }
                    continue;
                }
                if s.fields.is_empty() {
                    self.diags.error(s.name_span, "a struct with `@repr(C)` needs at least one field");
                }
                let fields = self.structs[&key].fields.clone();
                for f in &s.fields {
                    let Some((_, ty)) = fields.iter().find(|(n, _)| *n == f.name) else { continue };
                    if *ty != Type::Void && !self.satisfies(ty, "Native") {
                        self.not_native(ty, f.ty.span, "a field of a struct with `@repr(C)`");
                    }
                }
            }
        }
        // A struct may not contain itself by value. Through an enum it can: the enum keeps such
        // values in boxes (and arrays are on the heap already).
        for n in &order {
            if self.contains_itself(n) {
                self.diags.error_note(
                    spans[n],
                    format!("type `{n}` contains itself"),
                    "such a value could never end; use `Option<T>`, an enum or an array (`T[]`) for recursive data",
                );
            }
        }
    }

    /// Whether `t` is `*T`, and of what.
    fn pointed(&self, t: &Type) -> Option<Type> {
        let Type::Struct(k) = t else { return None };
        self.inst_of.get(k).filter(|(b, _)| b == POINTER).map(|(_, a)| a[0].clone())
    }

    /// Reports a type that C does not have.
    fn not_native(&mut self, t: &Type, span: Span, place: &str) {
        let note = match t {
            Type::String => "text can only be given to a C function or be its result; keep a `*UInt8` instead, made with `copy_text` of `std.c`",
            Type::Struct(k) if self.opaque.contains(k) => "only pointers to it exist, because its fields are not known: write `*` before it",
            Type::Struct(k) if !self.inst_of.contains_key(k) && !self.prelude.contains(k) => "write `@repr(C)` before the struct, to lay it out like the same struct in C",
            Type::Enum(_) => "use an integer type, like `Int32` for a C `enum`, and constants for its values",
            Type::Array(_) => "use a pointer, made with `copy_array` or `alloc` of `std.c`",
            _ => "C knows numbers, `Bool`, pointers (`*T`) and structs with `@repr(C)`",
        };
        self.diags.error_note(span, format!("{} cannot be {place}", article(t)), note);
    }

    /// Whether C code can be given `t` as text: `String`, or `Option<String>` for text that may be
    /// missing.
    fn is_c_text(&self, t: &Type) -> bool {
        *t == Type::String || self.base_of(t).is_some_and(|(b, a)| b == "Option" && a == [Type::String])
    }

    /// Checks the types in the signature of the C function `f`.
    fn check_extern(&mut self, f: &FnDecl, sig: &FnSig) {
        for (p, t) in f.params.iter().zip(&sig.params) {
            match t {
                Type::Void | Type::Error => {}
                Type::Var(_) => self.diags.error_note(
                    p.ty.span,
                    "a C function cannot have a `var` parameter",
                    "C takes the address of a value: use a pointer, like `*Int32`",
                ),
                Type::Array(of) if self.satisfies(of, "Native") => {}
                Type::Fn(ps, r) => {
                    for t in ps {
                        if matches!(t, Type::Var(_)) {
                            self.diags.error_note(
                                p.ty.span,
                                "a function that C calls cannot have a `var` parameter",
                                "C gives the address of a value: use a pointer, like `*Int32`",
                            );
                        } else if *t != Type::Void && !self.is_c_text(t) && !self.satisfies(t, "Native") {
                            self.not_native(t, p.ty.span, "a parameter of a function that C calls");
                        }
                    }
                    if **r != Type::Void && !self.satisfies(r, "Native") {
                        self.not_native(r, p.ty.span, "the result of a function that C calls");
                    }
                }
                t if self.is_c_text(t) || self.satisfies(t, "Native") => {}
                t => self.not_native(t, p.ty.span, "a parameter of a C function"),
            }
        }
        if let Some(r) = &f.ret {
            if sig.ret != Type::Void && !self.is_c_text(&sig.ret) && !self.satisfies(&sig.ret, "Native") {
                self.not_native(&sig.ret, r.span, "the result of a C function");
            }
        }
    }

    /// Whether C gets `t` as a pointer to something that only CM knows: a struct or an enum of the program.
    fn is_handle(&self, t: &Type) -> bool {
        let (Type::Struct(k) | Type::Enum(k)) = t else { return false };
        !self.inst_of.contains_key(k) && !self.prelude.contains(k) && !self.opaque.contains(k) && !self.c_structs.contains(k)
    }

    /// Takes a name in C for `what`, which nothing else may have.
    fn take_c_name(&mut self, name: &str, what: &str, span: Span) {
        if !is_name_for_c(name) {
            self.diags.error_note(span, format!("`{name}` cannot be a name in C"), "C or CM has another use for it; a function can have a name for C only, with `symbol`");
        } else if self.c_names.entry(name.to_string()).or_insert_with(|| what.to_string()) != what {
            self.diags.error_note(span, format!("C would get two things called `{name}`"), "give one of them another name; a function can have one for C only, with `symbol`");
        }
    }

    /// What a list, an `Option` or a `Result` is made of. `Void` is a part too.
    fn shape_parts(&self, t: &Type) -> Option<(&'static str, Vec<Type>)> {
        match t {
            Type::Array(of) => Some(("list", vec![(**of).clone()])),
            Type::Enum(k) => match self.inst_of.get(k) {
                Some((base, args)) if base == "Option" => Some(("option", args.clone())),
                Some((base, args)) if base == "Result" => Some(("result", args.clone())),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a function for C can take and give `t`.
    fn crosses(&self, t: &Type) -> bool {
        if *t == Type::String || self.is_handle(t) || self.satisfies(t, "Native") {
            return true;
        }
        self.shape_parts(t).is_some_and(|(_, parts)| parts.iter().all(|p| *p == Type::Void || self.crosses(p)))
    }

    /// The name of `t` as a part of a longer name in C: `list_Int` in `cm_option_list_Int`.
    fn shape_name(&self, t: &Type) -> String {
        if let Some(of) = self.pointed(t) {
            return format!("pointer_{}", self.shape_name(&of));
        }
        match (self.shape_parts(t), t) {
            (Some((kind, parts)), _) => parts.iter().fold(kind.to_string(), |name, p| format!("{name}_{}", self.shape_name(p))),
            (_, Type::Struct(k) | Type::Enum(k)) => short(k).to_string(),
            _ => t.name(),
        }
    }

    /// Takes the names that `t` needs in C.
    fn take_c_type(&mut self, t: &Type, span: Span) {
        if let Some(of) = self.pointed(t) {
            return self.take_c_type(&of, span);
        }
        if let Some((_, parts)) = self.shape_parts(t) {
            parts.iter().for_each(|p| self.take_c_type(p, span));
            let name = self.shape_name(t);
            let what = format!("type {}", t.name());
            if *self.c_names.entry(format!("cm_{name}")).or_insert_with(|| what.clone()) != what {
                self.diags.error_note(span, format!("C would get two things called `cm_{name}`"), "give one of the types in it another name");
            }
            self.c_shapes.insert(t.clone(), name);
            return;
        }
        let (Type::Struct(k) | Type::Enum(k)) = t else { return };
        let name = short(k).to_string();
        if self.is_handle(t) {
            self.take_c_name(&name, k, span);
            self.take_c_name(&format!("{name}_free"), &format!("free {k}"), span);
        } else if self.c_structs.contains(k) && self.c_names.get(&name) != Some(k) {
            self.take_c_name(&name, k, span);
            let fields = self.structs[k].fields.clone();
            fields.iter().for_each(|(_, f)| self.take_c_type(f, span));
        }
    }

    /// Checks the signature and the name of a function for C.
    fn check_export(&mut self, f: &FnDecl, sig: &FnSig, key: &str, symbol: &str) {
        self.take_c_name(symbol, &format!("fn {key}"), f.name_span);
        let types = f.params.iter().map(|p| p.ty.span).zip(&sig.params).map(|(s, t)| (s, t, "a parameter"));
        for (span, t, place) in types.chain(f.ret.iter().map(|r| (r.span, &sig.ret, "the result"))) {
            let (inner, changes) = if let Type::Var(t) = t { (&**t, true) } else { (t, false) };
            if matches!(inner, Type::Void | Type::Error) {
                continue;
            }
            let pointer = self.pointed(inner).is_some();
            if self.crosses(inner) && (!changes || self.is_handle(inner) || self.satisfies(inner, "Native") && !pointer) {
                self.take_c_type(inner, span);
                continue;
            }
            let note = match inner {
                _ if pointer => "C cannot give a pointer to change: return the new one",
                Type::String => "C cannot give text to change: return the new text",
                Type::Array(_) if self.crosses(inner) => "C cannot give a list to change: return the new list",
                _ if self.crosses(inner) => "C cannot give this to change: return the new value",
                Type::Struct(k) if self.opaque.contains(k) => "only pointers to it exist, because its fields are not known: write `*` before it",
                _ => "C gets numbers, `Bool`, text, pointers (`*T`), the structs and enums of the program that have no type parameters, and lists, `Option` and `Result` of these",
            };
            self.diags.error_note(span, format!("{} cannot be {place} of a function for C", article(inner)), note);
        }
    }

    /// The type `(a, b, ...)`. It is a struct with fields `0`, `1`, ...
    fn tuple_type(&mut self, parts: Vec<Type>) -> Type {
        if parts.contains(&Type::Error) {
            return Type::Error;
        }
        let names: Vec<String> = parts.iter().map(Type::key).collect();
        let key = format!("({})", names.join(", "));
        if !self.structs.contains_key(&key) {
            if !self.instance_room(self.tuple_at, "a tuple", &key, &parts) {
                return Type::Error;
            }
            for p in &parts {
                self.note(p);
            }
            if !parts.iter().all(|p| self.is_concrete(p)) {
                self.abstract_keys.insert(key.clone());
            }
            let fields = parts.iter().enumerate().map(|(i, t)| (i.to_string(), t.clone())).collect();
            self.structs.insert(key.clone(), StructInfo { fields });
            self.inst_of.insert(key.clone(), (format!("{TUPLE}{}", parts.len()), parts));
        }
        Type::Struct(key)
    }

    /// Whether `t` is a tuple.
    fn is_tuple(&self, t: &Type) -> bool {
        matches!(t, Type::Struct(k) if self.inst_of.get(k).is_some_and(|(b, _)| b.starts_with(TUPLE)))
    }

    /// The names of a declaration's type parameters, after checking them. Bounds are only
    /// allowed on functions and `impl` blocks (`with_bounds`).
    fn tparam_names(&mut self, tparams: &[TypeParam], with_bounds: bool) -> Option<Vec<String>> {
        let mut names: Vec<String> = Vec::new();
        let mut ok = true;
        for p in tparams {
            if names.contains(&p.name) {
                self.diags.error(p.span, format!("type parameter `{}` is declared twice", p.name));
                ok = false;
            } else if is_builtin_type(&p.name) || self.subst.contains_key(&p.name) {
                self.diags.error(p.span, format!("`{}` cannot be the name of a type parameter here: it is already a type", p.name));
                ok = false;
            }
            if !with_bounds {
                if let Some((_, sp)) = p.bounds.first() {
                    self.diags.error_note(
                        *sp,
                        "type parameters of a struct or enum cannot have trait bounds",
                        "put the bound on the functions or the `impl` block that need it",
                    );
                    ok = false;
                }
            }
            names.push(p.name.clone());
        }
        ok.then_some(names)
    }

    /// Whether `Void` may appear in the type arguments of `base`: as the value of an
    /// `Option` or a `Result`, for functions that can fail but return nothing, and as the result of
    /// a task.
    fn void_ok(&self, base: &str, args: &[Type]) -> bool {
        self.prelude.contains(base)
            && (base == POINTER || (base == "Result" && args.len() == 2 && args[1] != Type::Void) || base == "Option" || base == "std.thread.Task")
    }

    /// Whether `t` is `Result<Void, E>` or `Option<Void>`.
    fn is_void_result(&self, t: &Type) -> bool {
        self.base_of(t)
            .is_some_and(|(b, a)| matches!(b.as_str(), "Result" | "Option") && a.first() == Some(&Type::Void) && self.void_ok(&b, &a))
    }

    /// Whether a type mentions no type parameter.
    fn is_concrete(&self, t: &Type) -> bool {
        match t {
            Type::Param(_) => false,
            Type::Array(x) | Type::Var(x) => self.is_concrete(x),
            Type::Fn(ps, r) => ps.iter().all(|p| self.is_concrete(p)) && self.is_concrete(r),
            Type::Struct(k) | Type::Enum(k) => !self.abstract_keys.contains(k),
            _ => true,
        }
    }

    /// Makes (once) the instance of generic type `base` for `args`, and returns its type.
    fn instantiate(&mut self, base: &str, args: Vec<Type>) -> Type {
        if args.contains(&Type::Error) {
            return Type::Error;
        }
        if base.starts_with(TUPLE) {
            return self.tuple_type(args);
        }
        let names: Vec<String> = args.iter().map(Type::key).collect();
        let key = format!("{base}<{}>", names.join(", "));
        let t = self.templates[base].clone();
        let is_enum = matches!(t.decl, TemplateDecl::Enum(_));
        let ty = if is_enum { Type::Enum(key.clone()) } else { Type::Struct(key.clone()) };
        if self.inst_of.contains_key(&key) {
            return ty;
        }
        if !self.instance_room(self.type_spans[base], base, &key, &args) {
            return Type::Error;
        }
        if !args.iter().all(|a| self.is_concrete(a)) {
            self.abstract_keys.insert(key.clone());
        }
        self.inst_of.insert(key.clone(), (base.to_string(), args.clone()));
        if let Some(o) = self.owner.get(base).cloned() {
            self.owner.insert(key.clone(), o);
        }
        if self.public.contains(base) {
            self.public.insert(key.clone());
        }
        if self.prelude.contains(base) {
            self.prelude.insert(key.clone());
        }
        // Registered before its members are resolved, so it may hold arrays of itself.
        if is_enum {
            self.enums.insert(key.clone(), EnumInfo::default());
        } else {
            self.structs.insert(key.clone(), StructInfo { fields: Vec::new() });
        }
        let saved_module = self.module.clone();
        let saved = std::mem::replace(&mut self.subst, t.tparams.iter().cloned().zip(args).collect());
        let saved_self = self.self_type.take();
        self.enter(&t.module);
        match &t.decl {
            TemplateDecl::Struct(s) => {
                let mut fields: Vec<(String, Type)> = Vec::new();
                for f in &s.fields {
                    let ty = self.resolve_type(&f.ty);
                    if ty == Type::Void {
                        self.diags.error(f.ty.span, "a field cannot have type `Void`");
                    }
                    if fields.iter().any(|(n, _)| *n == f.name) {
                        self.diags.error(f.span, format!("field `{}` is declared twice", f.name));
                        continue;
                    }
                    if !f.public {
                        self.private_fields.insert(format!("{key}.{}", f.name));
                    }
                    fields.push((f.name.clone(), ty));
                }
                self.structs.get_mut(&key).unwrap().fields = fields;
            }
            TemplateDecl::Enum(e) => {
                let mut variants: Vec<(String, Vec<Type>)> = Vec::new();
                let mut names = Vec::new();
                for v in &e.variants {
                    let tys: Vec<Type> = v
                        .fields
                        .iter()
                        .filter_map(|t| {
                            let ty = self.resolve_type(t);
                            if ty == Type::Void {
                                // `Ok` of a `Result<Void, E>` holds nothing.
                                if matches!(&t.kind, TypeExprKind::Named(n) if self.subst.contains_key(n)) {
                                    return None;
                                }
                                self.diags.error(t.span, "a variant value cannot have type `Void`");
                            }
                            Some(ty)
                        })
                        .collect();
                    if variants.iter().any(|(n, _)| *n == v.name) {
                        self.diags.error(v.span, format!("variant `{}` is declared twice", v.name));
                        continue;
                    }
                    variants.push((v.name.clone(), tys));
                    names.push(v.names.clone());
                }
                if variants.is_empty() {
                    self.diags.error(e.name_span, format!("enum `{}` needs at least one variant", e.name));
                }
                *self.enums.get_mut(&key).unwrap() = EnumInfo { variants, names, boxed: Vec::new() };
            }
        }
        self.subst = saved;
        self.self_type = saved_self;
        self.enter(&saved_module);
        self.note_members(&ty);
        ty
    }

    /// Records the array types a struct or enum holds, for the code generator.
    fn note_members(&mut self, t: &Type) {
        if let Type::Struct(k) | Type::Enum(k) = t {
            for m in self.members(k) {
                self.note(&m);
            }
        }
    }

    /// False (once reported) when the program makes generic instances without end.
    fn instance_room(&mut self, span: Span, what: &str, key: &str, args: &[Type]) -> bool {
        let depth = args.iter().map(|a| self.type_depth(a)).max().unwrap_or(0);
        if depth > DEEP {
            self.deep += 1;
        }
        if depth <= MAX_TYPE_DEPTH && self.deep <= MAX_DEEP_INSTANCES && key.len() <= MAX_TYPE_NAME {
            return true;
        }
        if !self.too_many {
            self.too_many = true;
            self.diags.error_note(
                span,
                format!("{} makes new generic instances without end", if what == "a tuple" { "this tuple".to_string() } else { format!("`{what}`") }),
                "a type argument grows at every step, like `f<T>` calling `f<T[]>` or `f<(T, T)>`, or `S<T>` holding `S<T[]>`",
            );
        }
        false
    }

    /// How deeply arrays and type arguments are nested in a type.
    fn type_depth(&self, t: &Type) -> usize {
        match t {
            Type::Array(x) => 1 + self.type_depth(x),
            Type::Var(x) => self.type_depth(x),
            Type::Fn(ps, r) => 1 + ps.iter().chain([&**r]).map(|p| self.type_depth(p)).max().unwrap_or(0),
            Type::Struct(k) | Type::Enum(k) => match self.inst_of.get(k) {
                Some((_, args)) => 1 + args.iter().map(|a| self.type_depth(a)).max().unwrap_or(0),
                None => 0,
            },
            _ => 0,
        }
    }

    /// The template key and type arguments of a generic type instance.
    fn base_of(&self, t: &Type) -> Option<(String, Vec<Type>)> {
        match t {
            Type::Struct(k) | Type::Enum(k) => self.inst_of.get(k).cloned(),
            _ => None,
        }
    }

    /// Replaces the type parameters in `t` by what `map` binds them to.
    fn subst_type(&mut self, t: &Type, map: &HashMap<String, Type>) -> Type {
        let r = match t {
            Type::Param(n) => map.get(n).cloned().unwrap_or_else(|| t.clone()),
            Type::Array(x) => match self.subst_type(x, map) {
                Type::Error => Type::Error,
                s => Type::Array(Box::new(s)),
            },
            Type::Var(x) => match self.subst_type(x, map) {
                Type::Error => Type::Error,
                s => Type::Var(Box::new(s)),
            },
            Type::Fn(ps, r) => {
                let ps = ps.iter().map(|p| self.subst_type(p, map)).collect();
                Type::Fn(ps, Box::new(self.subst_type(r, map)))
            }
            Type::Struct(k) | Type::Enum(k) => match self.inst_of.get(k).cloned() {
                Some((base, args)) => {
                    let args = args.iter().map(|a| self.subst_type(a, map)).collect();
                    self.instantiate(&base, args)
                }
                None => t.clone(),
            },
            _ => t.clone(),
        };
        self.note(&r);
        r
    }

    /// The type parameters among `tps` that `t` mentions.
    fn params_in(&self, t: &Type, tps: &HashSet<String>, out: &mut Vec<String>) {
        match t {
            Type::Param(n) if tps.contains(n) => out.push(n.clone()),
            Type::Array(x) | Type::Var(x) => self.params_in(x, tps, out),
            Type::Fn(ps, r) => {
                for p in ps.iter().chain([&**r]) {
                    self.params_in(p, tps, out);
                }
            }
            Type::Struct(k) | Type::Enum(k) => {
                if let Some((_, args)) = self.inst_of.get(k) {
                    for a in args {
                        self.params_in(a, tps, out);
                    }
                }
            }
            _ => {}
        }
    }

    /// Binds the type parameters (among `tps`) in `pattern` by matching it with `actual`.
    fn unify(&self, pattern: &Type, actual: &Type, tps: &HashSet<String>, map: &mut HashMap<String, Type>) {
        // `Void` is only bound inside a type (`Result<Void, E>`), never from an argument that has
        // no value.
        if *actual != Type::Void {
            self.unify_in(pattern, actual, tps, map);
        }
    }

    fn unify_in(&self, pattern: &Type, actual: &Type, tps: &HashSet<String>, map: &mut HashMap<String, Type>) {
        match (pattern, actual) {
            (Type::Param(n), _) if tps.contains(n) => {
                if !map.contains_key(n) && !matches!(actual, Type::Never | Type::Var(_)) {
                    map.insert(n.clone(), actual.clone());
                }
            }
            (Type::Array(x), Type::Array(y)) | (Type::Var(x), Type::Var(y)) => self.unify_in(x, y, tps, map),
            (Type::Fn(ps, r), Type::Fn(qs, s)) if ps.len() == qs.len() => {
                for (p, q) in ps.iter().zip(qs) {
                    self.unify_in(p, q, tps, map);
                }
                self.unify_in(r, s, tps, map);
            }
            (Type::Struct(a), Type::Struct(b)) | (Type::Enum(a), Type::Enum(b)) => {
                if let (Some((ba, xa)), Some((bb, xb))) = (self.inst_of.get(a), self.inst_of.get(b)) {
                    if ba == bb {
                        for (x, y) in xa.iter().zip(xb) {
                            self.unify_in(x, y, tps, map);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether type `t` implements trait `tk` (for a type parameter: whether it is a bound).
    fn satisfies(&self, t: &Type, tk: &str) -> bool {
        if tk == "Native" && self.is_builtin_trait(tk) {
            return match t {
                Type::Param(p) => self.param_bounds.get(p).is_some_and(|b| b.iter().any(|x| x == tk)),
                Type::Struct(k) => self.c_structs.contains(k) || self.pointed(t).is_some(),
                Type::Error | Type::Int | Type::Sized(_) | Type::Float | Type::Float32 | Type::Bool => true,
                _ => false,
            };
        }
        if self.is_builtin_trait(tk) {
            return match t {
                Type::Param(p) => self.param_bounds.get(p).is_some_and(|b| {
                    b.iter().any(|x| x == tk || (tk == "Equal" && self.is_builtin_trait(x) && matches!(x.as_str(), "Ordered" | "Key")))
                }),
                Type::Error | Type::Int | Type::Sized(_) | Type::String => true,
                Type::Float | Type::Float32 => tk != "Key",
                // Two values of a trait's type can have different types: they are not compared.
                Type::Dyn(k) => tk == "Printable" && self.dyn_is(k, tk),
                Type::Bool => tk != "Ordered",
                Type::Array(t) => matches!(tk, "Equal" | "Key") && self.satisfies(t, tk),
                Type::Struct(k) | Type::Enum(k) if self.implements_builtin(k, tk) => true,
                // A tuple does what all its values do.
                Type::Struct(k) if self.is_tuple(t) => self.structs[k].fields.iter().all(|(_, t)| self.satisfies(t, tk) || (tk == "Printable" && t.is_printable())),
                // An enum whose variants hold no values is compared by its variant, and an
                // `Option` or a `Result` by what it holds.
                Type::Enum(k) => {
                    let of_prelude = self.inst_of.get(k).is_some_and(|(b, _)| matches!(b.as_str(), "Option" | "Result"));
                    let fields: Vec<&Type> = self.enums[k].variants.iter().flat_map(|(_, f)| f).collect();
                    matches!(tk, "Equal" | "Key")
                        && (fields.is_empty() || (of_prelude && fields.iter().all(|t| self.satisfies(t, tk))))
                }
                _ => false,
            };
        }
        match t {
            Type::Param(p) => self.param_bounds.get(p).is_some_and(|b| b.iter().any(|x| x == tk)),
            Type::Struct(k) | Type::Enum(k) => self.has_impl(k, tk),
            Type::Array(of) => {
                let bounds = self.generic_impls.get(&("Array".to_string(), tk.to_string()));
                bounds.is_some_and(|b| b[0].iter().all(|b| self.satisfies(of, b)))
            }
            Type::Int | Type::Sized(_) | Type::Float | Type::Float32 | Type::Bool | Type::String => self.has_impl(&t.name(), tk),
            // Only if every method can be called on such a value.
            Type::Dyn(k) => {
                self.dyn_is(k, tk) && self.traits[tk].methods.iter().all(|m| self.dyn_traits[tk].contains(&m.name))
            }
            Type::Error => true,
            _ => false,
        }
    }

    /// Whether a value of the type of trait `k` also has trait `tk`.
    fn dyn_is(&self, k: &str, tk: &str) -> bool {
        k == tk || self.traits.get(k).is_some_and(|t| t.supers.iter().any(|s| s == tk))
    }

    /// Whether the program wrote `impl tk for key`, or an `impl` that includes `tk`.
    fn implements_builtin(&self, key: &str, tk: &str) -> bool {
        let has = |t: &str| self.has_impl(key, t);
        has(tk) || (tk == "Equal" && (has("Ordered") || has("Key")))
    }

    /// Whether there is an `impl tk for key`. For an instance of a generic type, its type
    /// arguments must have the traits that the `impl` asks for.
    fn has_impl(&self, key: &str, tk: &str) -> bool {
        if self.impls.contains(&(key.to_string(), tk.to_string())) {
            return true;
        }
        let Some((base, args)) = self.inst_of.get(key) else { return false };
        let Some(bounds) = self.generic_impls.get(&(base.clone(), tk.to_string())) else { return false };
        args.iter().zip(bounds).all(|(a, bs)| bs.iter().all(|b| self.satisfies(a, b)))
    }

    /// `impl Equal for T {}` and the like: no method of the program's is needed, except for
    /// `Printable`. What the fields must satisfy is checked later, by `check_derived`.
    fn implement_builtin(&mut self, imp: &ImplDecl, key: &str, tk: &str, tspan: Span) {
        if tk == "Native" {
            self.diags.error_note(tspan, "`Native` cannot be implemented", "a struct has it when `@repr(C)` is written before it");
            return;
        }
        if is_builtin_type(key) {
            self.diags.error(tspan, format!("`{key}` is built in, so whether it has `{tk}` cannot be changed"));
            return;
        }
        if !self.impls.insert((key.to_string(), tk.to_string())) {
            self.diags.error(imp.type_span, format!("`{key}` already implements `{tk}`"));
            return;
        }
        if tk != "Printable" {
            if let Some(f) = imp.methods.first() {
                self.diags.error_note(
                    f.name_span,
                    format!("`{tk}` goes through the fields of `{key}`, so its `impl` block must be empty"),
                    format!("write `impl {tk} for {} {{}}`", imp.type_name),
                );
            }
            self.derived.push((key.to_string(), tk.to_string(), tspan, Vec::new()));
            return;
        }
        let mkey = format!("{key}.to_string");
        let sig = self.fns.get(&mkey).or_else(|| self.generics.get(&mkey).map(|g| &g.sig));
        let plain = self.generics.get(&mkey).is_none_or(|g| g.tparams.len() == imp.tparams.len());
        let ok = plain && sig.is_some_and(|s| s.receiver == Receiver::Value && s.params.len() == 1 && s.ret == Type::String);
        if !ok || imp.methods.len() != 1 {
            self.diags.error_note(
                imp.type_span,
                format!("`impl Printable for {}` must have one method, `to_string`", imp.type_name),
                "write `fn to_string(self) -> String { ... }`",
            );
        }
    }

    /// Every field of a type with `impl Equal`, `Ordered` or `Key` must allow the same.
    fn check_derived(&mut self) {
        for (key, tk, span, skipped) in std::mem::take(&mut self.derived) {
            // A generic type is checked with its own parameters, and the bounds of the `impl`.
            let mut shown = key.clone();
            let mut key = key;
            let own = key.clone();
            if !self.is_type(&key) {
                continue;
            }
            if let Some(t) = self.templates.get(&key).cloned() {
                let bounds = self.generic_impls.get(&(key.clone(), tk.clone())).cloned().unwrap_or_default();
                self.param_bounds = t.tparams.iter().cloned().zip(bounds).collect();
                let args = t.tparams.iter().map(|p| Type::Param(p.clone())).collect();
                let (Type::Struct(k) | Type::Enum(k)) = self.instantiate(&key, args) else { continue };
                shown = k.clone();
                key = k;
            }
            let fields: Vec<(String, Type)> = match self.structs.get(&key) {
                Some(s) => s.fields.iter().filter(|(n, _)| !skipped.contains(n)).map(|(n, t)| (format!("field `{n}`"), t.clone())).collect(),
                None => self.enums[&key]
                    .variants
                    .iter()
                    .flat_map(|(v, ts)| ts.iter().map(move |t| (format!("a value of `{v}`"), t.clone())))
                    .collect(),
            };
            for (what, t) in fields {
                if !self.satisfies(&t, &tk) {
                    if tk == data::TRAIT {
                        self.unmade.extend(data::FUNCTIONS.map(|f| format!("{own}.{f}")));
                    }
                    let msg = format!("`{shown}` cannot implement `{tk}`: {what} has type `{}`, which does not", t.name());
                    match &t {
                        Type::Param(p) => self.diags.error_note(span, msg, format!("ask for it: `impl<{p}: {tk}> {tk} for ...`")),
                        _ => self.diags.error(span, msg),
                    }
                }
            }
            self.param_bounds.clear();
        }
    }

    /// Checks the value of a `{...}` in a string, and makes it one that can be printed.
    fn text_part(&mut self, x: &mut Expr) -> Type {
        let t = self.expr(x);
        if !self.printable(&t) {
            let msg = format!("a `{}` cannot be interpolated into a string", t.name());
            match t {
                Type::Struct(_) | Type::Enum(_) => self.diags.error_note(x.span, msg, "implement `Printable` for it, with `fn to_string(self) -> String`"),
                _ => self.diags.error(x.span, msg),
            }
        }
        self.textify(x);
        t
    }

    /// The value of a `{value:format}`, its form, width and digits. What is not a number becomes
    /// its text.
    fn format_args(&mut self, args: &mut [Expr]) {
        let t = self.text_part(&mut args[0]);
        let ExprKind::Int(form) = args[1].kind else { return };
        let whole = t.is_int();
        let float = matches!(t, Type::Float | Type::Float32);
        let wrong = if t == Type::Error {
            None
        } else if form & form::DIGITS != 0 && !float {
            Some("digits after the point are for a `Float`")
        } else if form & (form::HEX | form::CAPITALS) != 0 && !whole {
            Some("hexadecimal is for whole numbers")
        } else if form & form::ZEROS != 0 && !float && !whole {
            Some("zeros before the value are for numbers")
        } else {
            None
        };
        if let Some(rule) = wrong {
            self.diags.error(args[1].span, format!("{rule}, found `{}`", t.name()));
        }
        if !whole && !float && t != Type::String {
            let (span, ty) = (args[0].span, Type::String);
            let value = std::mem::replace(&mut args[0], Expr { kind: ExprKind::Error, span, ty: Type::Error });
            args[0] = Expr { kind: ExprKind::Str(vec![InterpPart::Expr(value)]), span, ty };
        }
        for a in args[1..].iter_mut() {
            let t = self.expr(a);
            if t != Type::Int && t != Type::Error {
                self.diags.error(a.span, format!("a number in a format is an `Int`, found `{}`", t.name()));
            }
        }
    }

    /// A value about to become text: one of the program's `Printable` types is replaced by a call
    /// of its `to_string`.
    fn textify(&mut self, e: &mut Expr) {
        if self.is_tuple(&e.ty) {
            // `match e { (a, b) => "({a}, {b})" }`
            let (ty, span) = (e.ty.clone(), e.span);
            let Type::Struct(k) = &ty else { return };
            let names: Vec<String> = (0..self.structs[k].fields.len()).map(|i| format!("'part{i}")).collect();
            let mut parts = Vec::new();
            for (i, n) in names.iter().enumerate() {
                parts.push(InterpPart::Lit(if i == 0 { "(" } else { ", " }.to_string()));
                parts.push(InterpPart::Expr(Expr::new(ExprKind::Name(n.clone(), Resolved::Unresolved), span)));
            }
            parts.push(InterpPart::Lit(")".to_string()));
            let subs = names.into_iter().map(|name| Pattern { kind: PatternKind::Bind { name, id: 0 }, span }).collect();
            let mut arms = vec![Arm {
                pattern: Pattern { kind: PatternKind::Tuple(subs), span },
                guard: Vec::new(),
                body: Block { stmts: vec![Stmt::Expr(Expr::new(ExprKind::Str(parts), span))], span },
                implied: false,
            }];
            let mut value = std::mem::replace(e, Expr { kind: ExprKind::Error, span, ty: Type::Error });
            self.check_match(&mut value, &mut arms, span, Some(&mut None), Some(ty), None);
            *e = Expr { kind: ExprKind::Match { scrutinee: Box::new(value), arms }, span, ty: Type::String };
            return;
        }
        let (Type::Struct(k) | Type::Enum(k) | Type::Dyn(k)) = &e.ty else { return };
        if !matches!(e.ty, Type::Dyn(_)) && !self.implements_builtin(k, "Printable") {
            return;
        }
        let span = e.span;
        let callee = match self.inst_of.get(k).cloned() {
            // A generic type: the instance of its method, once the type is known.
            Some((base, args)) => {
                if !args.iter().all(|a| self.is_concrete(a)) {
                    return;
                }
                let Some(key) = self.instantiate_fn(&format!("{base}.to_string"), args, span) else { return };
                key
            }
            None => format!("{k}.to_string"),
        };
        let value = std::mem::replace(e, Expr { kind: ExprKind::Error, span, ty: Type::Error });
        *e = Expr { kind: ExprKind::Call { callee, callee_span: span, args: vec![value] }, span, ty: Type::String };
    }

    fn is_builtin_trait(&self, tk: &str) -> bool {
        BUILTIN_TRAITS.contains(&tk) && self.prelude.contains(tk)
    }

    /// Whether a value can be printed, interpolated and converted with `String(x)`.
    fn printable(&self, t: &Type) -> bool {
        t.is_printable() || (matches!(t, Type::Param(_) | Type::Struct(_) | Type::Enum(_) | Type::Dyn(_)) && self.satisfies(t, "Printable"))
    }

    /// Final order of the concrete types, after every instance is made: each type after the
    /// types it holds by value.
    fn finish_types(&mut self) {
        let mut keys: Vec<String> = self
            .structs
            .keys()
            .chain(self.enums.keys())
            .filter(|k| !self.abstract_keys.contains(*k))
            .cloned()
            .collect();
        keys.sort();
        for n in &keys {
            if !self.diags.has_errors() && self.contains_itself(n) {
                // A tuple has no declaration; the struct it goes through is reported.
                if let Some(span) = self.inst_of.get(n).and_then(|(base, _)| self.type_spans.get(base)) {
                    self.diags.error_note(
                        *span,
                        format!("type `{n}` contains itself"),
                        "such a value could never end; use `Option<T>`, an enum or an array (`T[]`) for recursive data",
                    );
                }
            }
        }
        if self.diags.has_errors() {
            return;
        }
        // An enum's value that can hold the same enum again goes into a box.
        for n in &keys {
            let Some(e) = self.enums.get(n) else { continue };
            let boxed = e
                .variants
                .iter()
                .map(|(_, ts)| ts.iter().map(|t| matches!(t, Type::Struct(m) | Type::Enum(m) if self.reaches(m, n))).collect())
                .collect();
            self.enums.get_mut(n).unwrap().boxed = boxed;
        }
        let mut seen = HashSet::default();
        let mut ordered = Vec::new();
        for n in &keys {
            self.order_type(n, &mut seen, &mut ordered);
        }
        self.type_order = ordered;
    }

    /// Whether a value of type `from` can hold one of type `to` without an array in between.
    fn reaches(&self, from: &str, to: &str) -> bool {
        let mut seen = HashSet::default();
        let mut todo = vec![from.to_string()];
        while let Some(n) = todo.pop() {
            if n == to {
                return true;
            }
            if seen.insert(n.clone()) {
                todo.extend(self.members(&n).into_iter().filter_map(|t| match t {
                    Type::Struct(m) | Type::Enum(m) => Some(m),
                    _ => None,
                }));
            }
        }
        false
    }

    /// Types held by value inside the named struct or enum.
    fn members(&self, name: &str) -> Vec<Type> {
        if let Some(s) = self.structs.get(name) {
            s.fields.iter().map(|(_, t)| t.clone()).collect()
        } else if let Some(e) = self.enums.get(name) {
            e.variants.iter().flat_map(|(_, ts)| ts.iter().cloned()).collect()
        } else {
            Vec::new()
        }
    }

    /// Whether a struct holds itself through structs and tuples only.
    fn contains_itself(&self, n: &str) -> bool {
        let mut seen = HashSet::default();
        let mut todo = vec![n.to_string()];
        while let Some(cur) = todo.pop() {
            for (_, t) in self.structs.get(&cur).map_or(&[][..], |s| &s.fields) {
                if let Type::Struct(m) = t {
                    if m == n {
                        return true;
                    }
                    if seen.insert(m.clone()) {
                        todo.push(m.clone());
                    }
                }
            }
        }
        false
    }

    fn order_type(&self, n: &str, seen: &mut HashSet<String>, out: &mut Vec<String>) {
        if !seen.insert(n.to_string()) {
            return;
        }
        let boxed: Vec<bool> = self.enums.get(n).map_or(Vec::new(), |e| e.boxed.iter().flatten().copied().collect());
        for (i, t) in self.members(n).into_iter().enumerate() {
            if boxed.get(i) == Some(&true) {
                continue;
            }
            if let Type::Struct(m) | Type::Enum(m) = t {
                self.order_type(&m, seen, out);
            }
        }
        out.push(n.to_string());
    }

    /// Records the signatures of all functions and methods, and renames each `FnDecl` to its
    /// qualified key. A method gets its `self` parameter added in front.
    fn collect_fns(&mut self, modules: &mut [Module]) {
        for (name, params, ret) in intrinsics() {
            for t in params.iter().chain([&ret]) {
                self.note(t);
            }
            self.fns.insert(name.to_string(), FnSig { params, ret, receiver: Receiver::None });
        }
        for m in modules.iter_mut() {
            self.enter(&m.name);
            self.in_prelude = m.prelude;
            let module = m.name.clone();
            for item in m.program.items.iter_mut() {
                match item {
                    Item::Fn(f) => {
                        if BUILTINS.contains(&f.name.as_str()) && !m.prelude {
                            self.diags.error(f.name_span, format!("`{}` is a built-in function and cannot be redefined", f.name));
                            continue;
                        }
                        let key = self.qualify(&f.name);
                        if self.is_type_name(&key) || self.trait_names.contains(&key) {
                            self.diags.error(f.name_span, format!("the name `{}` is already defined", f.name));
                            continue;
                        }
                        if m.prelude {
                            self.prelude.insert(key.clone());
                        }
                        if f.tparams.is_empty() {
                            self.declare_fn(f, key, &module, None);
                        } else {
                            let tps = f.tparams.clone();
                            self.declare_generic(f, key, &module, None, &tps);
                        }
                    }
                    // Methods of the built-in types: `impl<T> Array<T>` and `impl String`.
                    Item::Impl(imp) if m.prelude && imp.trait_name.is_none() && matches!(imp.type_name.as_str(), "Array" | "String") => {
                        let key = imp.type_name.clone();
                        let ty = match imp.tparams.first() {
                            Some(p) => Type::Array(Box::new(Type::Param(p.name.clone()))),
                            None => Type::String,
                        };
                        for f in imp.methods.iter_mut() {
                            let mkey = format!("{key}.{}", f.name);
                            let mut tps = imp.tparams.clone();
                            tps.extend(f.tparams.iter().cloned());
                            if tps.is_empty() {
                                self.declare_fn(f, mkey, &module, Some((&ty, imp.type_span)));
                            } else {
                                self.declare_generic(f, mkey, &module, Some((&ty, imp.type_span)), &tps);
                            }
                        }
                    }
                    Item::Impl(imp) if self.aliases.contains_key(&self.impl_key(&imp.type_name)) => {
                        self.diags.error_note(
                            imp.type_span,
                            format!("`{}` is another name for a type", imp.type_name),
                            "write the `impl` block for the type itself",
                        );
                    }
                    Item::Impl(imp) if imp.type_name == "[]" || imp.type_name.starts_with(TUPLE) || self.templates.contains_key(&self.impl_key(&imp.type_name)) => {
                        let array = imp.type_name == "[]";
                        let tuple = imp.type_name.starts_with(TUPLE);
                        let key = if array {
                            "Array".to_string()
                        } else if tuple {
                            imp.type_name.clone()
                        } else {
                            self.impl_key(&imp.type_name)
                        };
                        if (array || tuple || self.prelude.contains(&key)) && !m.prelude && !self.own_trait(imp) {
                            let what = if array { "an array".to_string() } else if tuple { "a tuple".to_string() } else { format!("`{key}`") };
                            self.diags.error_note(
                                imp.type_span,
                                format!("{what} is built in, so it cannot be given methods"),
                                if imp.trait_name.is_some() {
                                    "only the file that declares a trait can implement it for a built-in type"
                                } else {
                                    "write a function that takes it instead"
                                },
                            );
                            continue;
                        }
                        if !array && !tuple && !self.can_extend(imp, &key) {
                            continue;
                        }
                        let want = if array || tuple { imp.tparams.len() } else { self.templates[&key].tparams.len() };
                        if imp.tparams.len() != want {
                            let ps = self.templates[&key].tparams.join(", ");
                            self.diags.error_note(
                                imp.type_span,
                                format!("`{}` is generic, so its `impl` block needs type parameters", imp.type_name),
                                format!("write `impl<{ps}> {}<{ps}>`", imp.type_name),
                            );
                            continue;
                        }
                        let Some(names) = self.tparam_names(&imp.tparams, true) else { continue };
                        let ty = if array {
                            Type::Array(Box::new(Type::Param(names[0].clone())))
                        } else {
                            self.instantiate(&key, names.iter().map(|n| Type::Param(n.clone())).collect())
                        };
                        for f in imp.methods.iter_mut() {
                            let mkey = format!("{key}.{}", f.name);
                            let is_variant = matches!(self.templates.get(&key).map(|t| &t.decl),
                                Some(TemplateDecl::Enum(e)) if e.variants.iter().any(|v| v.name == f.name));
                            if is_variant {
                                self.diags.error(
                                    f.name_span,
                                    format!("`{}` is already a variant of `{key}`; a method cannot have the same name", f.name),
                                );
                                continue;
                            }
                            let mut tps = imp.tparams.clone();
                            tps.extend(f.tparams.iter().cloned());
                            self.declare_generic(f, mkey, &module, Some((&ty, imp.type_span)), &tps);
                        }
                        let Some((tn, tsp)) = imp.trait_name.clone() else { continue };
                        let Some(tk) = self.trait_key(&tn, tsp) else { continue };
                        let bounds: Vec<Vec<String>> = imp
                            .tparams
                            .iter()
                            .map(|p| self.bound_keys(&p.bounds))
                            .collect();
                        self.generic_impls.entry((key.clone(), tk.clone())).or_insert(bounds);
                        if self.is_builtin_trait(&tk) {
                            self.implement_builtin(imp, &key, &tk, tsp);
                            continue;
                        }
                        for f in &imp.methods {
                            if f.declared {
                                self.conform(&tk, &f.name, f.name_span, &ty, imp.tparams.len());
                            }
                        }
                        self.complete_impl(imp, &ty, &key, &tk, &module);
                    }
                    Item::Impl(imp) => {
                        // `impl Trait for Int`: the built-in types can have the program's traits.
                        let basic = imp.trait_name.as_ref().and_then(|_| Type::basic(&imp.type_name));
                        let key = basic.as_ref().map_or_else(|| self.impl_key(&imp.type_name), Type::name);
                        if !imp.tparams.is_empty() {
                            self.diags.error(imp.type_span, format!("`{}` is not a generic type", imp.type_name));
                            continue;
                        }
                        let ty = if let Some(t) = basic {
                            t
                        } else if self.structs.contains_key(&key) {
                            Type::Struct(key.clone())
                        } else if self.enums.contains_key(&key) {
                            Type::Enum(key.clone())
                        } else {
                            let note = if is_builtin_type(&imp.type_name) {
                                "methods can only be added to structs and enums; a built-in type can implement a trait"
                            } else {
                                "declare the struct or enum, or import the file that does"
                            };
                            self.diags.error_note(imp.type_span, format!("unknown type `{}`", imp.type_name), note);
                            continue;
                        };
                        if !self.can_extend(imp, &key) {
                            continue;
                        }
                        let mut builtin = None;
                        let trait_key = match &imp.trait_name {
                            Some((tn, tsp)) => match self.trait_key(tn, *tsp) {
                                Some(k) if self.is_builtin_trait(&k) => {
                                    builtin = Some((k, *tsp));
                                    None
                                }
                                Some(k) => Some(k),
                                None => continue,
                            },
                            None => None,
                        };
                        for f in imp.methods.iter_mut() {
                            let mkey = format!("{key}.{}", f.name);
                            if let Some(e) = self.enums.get(&key) {
                                if e.variants.iter().any(|(v, _)| *v == f.name) {
                                    self.diags.error(
                                        f.name_span,
                                        format!("`{}` is already a variant of `{key}`; a method cannot have the same name", f.name),
                                    );
                                    continue;
                                }
                            }
                            if !f.tparams.is_empty() {
                                let tps = f.tparams.clone();
                                self.declare_generic(f, mkey.clone(), &module, Some((&ty, imp.type_span)), &tps);
                                if let (Some(tk), true) = (&trait_key, f.declared) {
                                    self.conform(tk, &mkey, f.name_span, &ty, 0);
                                }
                                continue;
                            }
                            let declared = self.declare_fn(f, mkey.clone(), &module, Some((&ty, imp.type_span)));
                            if let (Some(tk), true) = (&trait_key, declared) {
                                self.conform(tk, &mkey, f.name_span, &ty, 0);
                            }
                        }
                        if let Some(tk) = trait_key {
                            self.complete_impl(imp, &ty, &key, &tk, &module);
                        }
                        if let Some((tk, tsp)) = builtin {
                            self.implement_builtin(imp, &key, &tk, tsp);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Records a function's signature under `key`; returns false if `key` was taken.
    fn declare_fn(&mut self, f: &mut FnDecl, key: String, module: &str, self_ty: Option<(&Type, Span)>) -> bool {
        if self.fns.contains_key(&key) || self.generics.contains_key(&key) {
            // A default value: what it belongs to is declared twice, which is reported there.
            if f.name.starts_with("'default_") {
                return false;
            }
            let (what, note) = match self_ty {
                Some(_) => ("method", "a type cannot have two methods with the same name, even from different traits"),
                None => ("function", "CM has no overloading"),
            };
            self.diags.error_note(f.name_span, format!("{what} `{}` is already defined", f.name), note);
            return false;
        }
        self.self_type = self_ty.map(|(t, _)| t.clone());
        if let Some((t, _)) = self_ty {
            self.self_types.insert(key.clone(), t.clone());
        }
        let mut params = Vec::new();
        let mut seen = HashSet::default();
        if f.receiver != Receiver::None {
            let (ty, span) = self_ty.expect("receivers are only parsed in `impl` blocks");
            params.push(ty.clone());
            let te = TypeExpr { kind: TypeExprKind::Named(short(&ty.name()).to_string()), span };
            f.params.insert(0, Param { name: "self".into(), default: None, ty: te, span: f.name_span, id: 0 });
            seen.insert("self".to_string());
        }
        let skip = params.len();
        for p in f.params.iter_mut().skip(skip) {
            let ty = self.resolve_type(&p.ty);
            if ty == Type::Void {
                self.diags.error(p.ty.span, "a parameter cannot have type `Void`");
            }
            if !seen.insert(p.name.clone()) {
                self.diags.error(p.span, format!("parameter `{}` is declared twice", p.name));
            }
            params.push(ty);
        }
        let ret = match &f.ret {
            Some(t) => self.resolve_type(t),
            None => Type::Void,
        };
        self.self_type = None;
        self.owner.insert(key.clone(), module.to_string());
        if f.public {
            self.public.insert(key.clone());
        }
        let sig = FnSig { params, ret, receiver: f.receiver };
        if let Some(x) = &f.external {
            self.check_extern(f, &sig);
            self.externs.insert(key.clone(), ExternFn { symbol: x.symbol.clone(), variadic: x.variadic, on: x.on.clone(), span: f.name_span });
        }
        if let Some(symbol) = f.export.clone() {
            self.check_export(f, &sig, &key, &symbol);
            let params = f.params.iter().map(|p| p.name.clone()).collect();
            self.exports.push(Export { key: key.clone(), symbol, params, span: f.name_span });
        }
        self.fns.insert(key.clone(), sig);
        f.name = key;
        f.declared = true;
        true
    }

    /// Records a generic function or method: its signature uses `Type::Param` for `tparams`.
    fn declare_generic(&mut self, f: &mut FnDecl, key: String, module: &str, self_ty: Option<(&Type, Span)>, tparams: &[TypeParam]) {
        let Some(names) = self.tparam_names(tparams, true) else { return };
        let bounds: Vec<Vec<String>> = tparams
            .iter()
            .map(|p| self.bound_keys(&p.bounds))
            .collect();
        self.declare_generic_as(f, key, module, self_ty, names, bounds);
    }

    fn declare_generic_as(
        &mut self,
        f: &mut FnDecl,
        key: String,
        module: &str,
        self_ty: Option<(&Type, Span)>,
        names: Vec<String>,
        bounds: Vec<Vec<String>>,
    ) {
        self.subst = names.iter().map(|n| (n.clone(), Type::Param(n.clone()))).collect();
        let ok = self.declare_fn(f, key.clone(), module, self_ty);
        self.subst.clear();
        if !ok {
            return;
        }
        let sig = self.fns.remove(&key).unwrap();
        let g = GenericFn { prelude: self.in_prelude, module: self.module.clone(), tparams: names, bounds, sig, decl: f.clone() };
        self.generics.insert(key, Rc::new(g));
    }

    /// Checks the instances of generic functions, including those that checking them asks for.
    fn check_instances(&mut self) {
        while let Some((ikey, key, targs)) = self.pending.pop_front() {
            if self.diags.has_errors() {
                return; // the generic code itself has errors: they are reported already
            }
            let g = self.generics[&key].clone();
            let mut f = g.decl.clone();
            f.name = ikey.clone();
            self.enter(&g.module);
            self.in_prelude = g.prelude;
            self.subst = g.tparams.iter().cloned().zip(targs).collect();
            self.param_bounds.clear();
            let sig = self.fns[&ikey].clone();
            let map = self.subst.clone();
            self.self_type = self.self_types.get(&key).cloned().map(|t| self.subst_type(&t, &map));
            self.check_body(&mut f, sig);
            self.self_type = None;
            self.subst.clear();
            self.instances.push(f);
        }
    }

    /// Makes (once) the instance of generic function `key` for `targs`; returns its key.
    fn instantiate_fn(&mut self, key: &str, targs: Vec<Type>, span: Span) -> Option<String> {
        let names: Vec<String> = targs.iter().map(Type::key).collect();
        let ikey = format!("{key}<{}>", names.join(", "));
        if self.fns.contains_key(&ikey) {
            return Some(ikey);
        }
        // An `impl` without one of its methods is reported already.
        let g = self.generics.get(key)?.clone();
        if !self.instance_room(span, key, &ikey, &targs) {
            return None;
        }
        let map: HashMap<String, Type> = g.tparams.iter().cloned().zip(targs.iter().cloned()).collect();
        let params = g.sig.params.iter().map(|p| self.subst_type(p, &map)).collect();
        let ret = self.subst_type(&g.sig.ret, &map);
        self.fns.insert(ikey.clone(), FnSig { params, ret, receiver: g.sig.receiver });
        if let Some(o) = self.owner.get(key).cloned() {
            self.owner.insert(ikey.clone(), o);
        }
        if self.public.contains(key) {
            self.public.insert(ikey.clone());
        }
        self.pending.push_back((ikey.clone(), key.to_string(), targs));
        Some(ikey)
    }

    /// Checks a call of the generic function `key` (shown as `shown`). Its type arguments are
    /// inferred from the arguments, then from `hint` (the type the caller expects). Returns the
    /// result type, and the instance to call once every type argument is concrete. The first
    /// `skip` arguments (the receiver) are already checked.
    fn generic_call(&mut self, key: &str, shown: &str, args: &mut Vec<Expr>, skip: usize, span: Span, hint: Option<&Type>) -> (Type, Option<String>) {
        let preset = std::mem::take(&mut self.preset);
        if !self.fit_args(key, shown, args, skip, span) {
            return (Type::Error, None);
        }
        let g = self.generics[key].clone();
        let tps: HashSet<String> = g.tparams.iter().cloned().collect();
        let mut map = preset;
        // Closures come last: the other arguments may tell the types of their parameters.
        let mut order: Vec<usize> = (0..args.len()).collect();
        order.sort_by_key(|i| *i >= skip && is_lambda(&args[*i]));
        // What the expected result says about the type parameters, for arguments that take their
        // type from their place.
        let mut hinted = HashMap::default();
        if let Some(h) = hint {
            self.unify(&g.sig.ret, h, &tps, &mut hinted);
        }
        for i in order {
            let a = &mut args[i];
            let Some(p) = g.sig.params.get(i) else {
                if i >= skip {
                    self.surplus(a);
                }
                continue;
            };
            let t = if i >= skip && self.var_argument(a, p, shown) {
                a.ty.clone()
            } else if i >= skip && is_lambda(a) {
                // What is still unknown in the expected type becomes `Error`: the closure's
                // parameter needs a type then, and its result is inferred.
                let mut known = map.clone();
                for t in &g.tparams {
                    known.entry(t.clone()).or_insert(Type::Error);
                }
                let pt = self.subst_type(p, &known);
                self.expr_expect(a, &pt)
            } else if i < skip {
                a.ty.clone()
            } else {
                let mut used = Vec::new();
                self.params_in(p, &tps, &mut used);
                let by_place = is_int_literal(a)
                    || is_float_literal(a)
                    || matches!(&a.kind, ExprKind::Call { callee, .. } if callee.contains("'default_"))
                    || matches!(&bare(a).kind, ExprKind::ArrayLit(xs) if xs.is_empty())
                    || used.iter().any(|u| hinted.get(u).is_some_and(has_trait_type));
                if by_place {
                    for u in &used {
                        if let (false, Some(t)) = (map.contains_key(u), hinted.get(u)) {
                            map.insert(u.clone(), t.clone());
                        }
                    }
                }
                if used.iter().all(|u| map.contains_key(u)) {
                    let pt = self.subst_type(p, &map);
                    self.expr_expect(a, &pt)
                } else {
                    self.expr(a)
                }
            };
            self.unify(p, &t, &tps, &mut map);
        }
        if let Some(h) = hint {
            self.unify(&g.sig.ret, h, &tps, &mut map);
        }
        if args.len() != g.sig.params.len() {
            self.arity_error(shown, g.sig.params.len() - skip, args.len().saturating_sub(skip), span);
            return (Type::Error, None);
        }
        if let Some(p) = g.tparams.iter().find(|p| !map.contains_key(*p)) {
            if hint == Some(&Type::Error) || args.iter().any(|a| a.ty == Type::Error) {
                return (Type::Error, None); // the cause is already reported
            }
            self.diags.error_note(
                span,
                format!("cannot infer the type parameter `{p}` of `{shown}`"),
                "give the result a type, like `let x: Option<Int> = ...`",
            );
            return (Type::Error, None);
        }
        for (i, a) in args.iter().enumerate() {
            let pt = self.subst_type(&g.sig.params[i], &map);
            self.mismatch(a.span, &pt, &a.ty);
        }
        self.check_overlaps(args, g.sig.receiver);
        let targs: Vec<Type> = g.tparams.iter().map(|p| map[p].clone()).collect();
        if targs.contains(&Type::Error) {
            return (Type::Error, None);
        }
        // `Void` only fits the methods of `Result<Void, E>` that do not use the value.
        if let Some(i) = targs.iter().position(|t| *t == Type::Void) {
            if !matches!(key, "Result.is_ok" | "Result.is_err" | "Result.err" | "Result.unwrap_err" | "Option.is_some" | "Option.is_none" | "Option.or" | "std.thread.spawn" | "std.thread.Task.join" | "Pointer.is_null" | "Pointer.cast" | "__null" | "std.c.free" | "std.c.null_pointer") {
                let holder = key.split('.').next().unwrap_or("");
                let note = if matches!(holder, "Result" | "Option") && i == 0 {
                    format!("this `{holder}` holds no value; use `match` or `?`")
                } else {
                    format!("`{}` would be `Void`; what is given to `{shown}` must return a value", g.tparams[i])
                };
                self.diags.error_note(span, format!("`{shown}` needs a value here, but there is none"), note);
                return (Type::Error, None);
            }
        }
        for ((p, bounds), t) in g.tparams.iter().zip(&g.bounds).zip(&targs) {
            for b in bounds {
                if !self.satisfies(t, b) {
                    self.diags.error_note(
                        span,
                        format!("`{}` does not implement trait `{b}`", t.name()),
                        format!("`{shown}` needs `{p}: {b}`"),
                    );
                }
            }
        }
        let ret = self.subst_type(&g.sig.ret, &map);
        if targs.iter().all(|t| self.is_concrete(t)) {
            let inst = self.instantiate_fn(key, targs, span);
            if inst.is_none() {
                return (Type::Error, None);
            }
            (ret, inst)
        } else {
            (ret, None)
        }
    }

    // ---- traits -----------------------------------------------------------

    /// Resolves a trait name written in the current module (`Describe`, `geo.Describe`).
    fn trait_key(&mut self, n: &str, span: Span) -> Option<String> {
        self.look_want_type(span, n);
        let key = match n.split_once('.') {
            Some((alias, rest)) => match self.imports.get(alias) {
                Some(m) => in_module(m, rest),
                None => {
                    self.diags.error_note(span, format!("unknown trait `{n}`"), format!("`{alias}` is not an imported module"));
                    return None;
                }
            },
            None => match self.qualify(n) {
                q if !self.traits.contains_key(&q) && self.traits.contains_key(n) && self.prelude.contains(n) => n.to_string(),
                q => q,
            },
        };
        if self.traits.contains_key(&key) {
            self.check_visible(&key, n, span);
            if self.look.is_some() {
                self.look_path(span, n, "trait", &key);
            }
            return Some(key);
        }
        if self.structs.contains_key(&key) || self.enums.contains_key(&key) {
            self.diags.error_note(
                span,
                format!("`{n}` is a type, not a trait"),
                format!("methods of `{n}` itself go in `impl {n} {{ ... }}`"),
            );
        } else {
            self.diags.error(span, format!("unknown trait `{n}`"));
        }
        None
    }

    /// The keys of the traits in a list of bounds, with the traits that those need.
    fn bound_keys(&mut self, bounds: &[(String, Span)]) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for (b, sp) in bounds {
            let Some(k) = self.trait_key(b, *sp) else { continue };
            let supers = self.traits[&k].supers.clone();
            for k in std::iter::once(k).chain(supers) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        keys
    }

    /// What traits say about other traits, after all of them are known: the ones a trait needs,
    /// and the bounds of its methods' type parameters.
    fn link_traits(&mut self, modules: &[Module]) {
        let mut direct: HashMap<String, Vec<String>> = HashMap::default();
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Trait(t) = it else { continue };
                let key = self.qualify(&t.name);
                let supers = t.supers.iter().filter_map(|(b, sp)| self.trait_key(b, *sp)).collect();
                direct.entry(key).or_insert(supers);
            }
        }
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Trait(t) = it else { continue };
                let key = self.qualify(&t.name);
                let mut all: Vec<String> = direct[&key].clone();
                let mut i = 0;
                while i < all.len() {
                    for s in direct.get(&all[i]).cloned().unwrap_or_default() {
                        if !all.contains(&s) {
                            all.push(s);
                        }
                    }
                    i += 1;
                }
                if all.contains(&key) {
                    self.diags.error(t.name_span, format!("the trait `{key}` needs itself"));
                    all.retain(|s| *s != key);
                }
                if !self.traits.contains_key(&key) {
                    continue;
                }
                for s in &all {
                    for tm in &self.traits[s].methods {
                        if let Some(own) = t.methods.iter().find(|o| o.decl.name == tm.name) {
                            self.diags.error(own.decl.name_span, format!("method `{}` is already in the trait `{s}`, which `{key}` needs", tm.name));
                        }
                    }
                }
                self.traits.get_mut(&key).unwrap().supers = all;
            }
        }
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Trait(t) = it else { continue };
                let key = self.qualify(&t.name);
                let Some(mut info) = self.traits.get(&key).cloned() else { continue };
                for tm in info.methods.iter_mut() {
                    let Some(d) = t.methods.iter().map(|x| &x.decl).find(|d| d.name == tm.name) else { continue };
                    tm.bounds = d.tparams.iter().map(|p| self.bound_keys(&p.bounds)).collect();
                    // A call on a value whose type is a type parameter is a call of a function
                    // that has `Self` as its first type parameter.
                    let mut tparams = vec!["Self".to_string()];
                    tparams.extend(tm.tparams.iter().cloned());
                    let mut bounds = vec![vec![key.clone()]];
                    bounds.extend(tm.bounds.iter().cloned());
                    let sig = tm.own_sig();
                    let g = GenericFn { prelude: m.prelude, module: m.name.clone(), tparams, bounds, sig, decl: d.clone() };
                    self.generics.insert(format!("trait:{key}.{}", tm.name), Rc::new(g));
                }
                self.traits.insert(key, info);
            }
        }
    }

    /// `impl Pet for Dog` needs `impl Named for Dog` too when `trait Pet: Named`.
    fn check_supers(&mut self) {
        for (ty, tk, span, bounds) in std::mem::take(&mut self.super_checks) {
            self.param_bounds = bounds;
            for s in self.traits[&tk].supers.clone() {
                if !self.satisfies(&ty, &s) {
                    self.diags.error_note(
                        span,
                        format!("`{}` implements `{tk}`, so it must implement `{s}` too", ty.name()),
                        format!("write `impl {s} for ...`"),
                    );
                }
            }
            self.param_bounds.clear();
        }
    }

    fn collect_traits(&mut self, modules: &[Module]) {
        self.self_type = Some(Type::Param("Self".into()));
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Trait(t) = it else { continue };
                let key = self.qualify(&t.name);
                if m.prelude {
                    self.prelude.insert(key.clone());
                } else if self.is_builtin_trait(&key) {
                    self.diags.error_note(
                        t.name_span,
                        format!("the trait `{key}` is built in and cannot be redefined"),
                        "give your trait another name",
                    );
                    continue;
                }
                let taken = self.traits.contains_key(&key) || self.is_type_name(&key);
                if taken || is_builtin_type(&t.name) {
                    self.diags.error(t.name_span, format!("the name `{}` is already defined", t.name));
                    continue;
                }
                let mut methods: Vec<TraitMethodInfo> = Vec::new();
                for tm in &t.methods {
                    let d = &tm.decl;
                    if methods.iter().any(|x| x.name == d.name) {
                        self.diags.error(d.name_span, format!("method `{}` is declared twice in this trait", d.name));
                        continue;
                    }
                    let Some(tparams) = self.tparam_names(&d.tparams, true) else { continue };
                    self.subst = tparams.iter().map(|n| (n.clone(), Type::Param(n.clone()))).collect();
                    let params = d.params.iter().map(|p| self.resolve_type(&p.ty)).collect();
                    let ret = d.ret.as_ref().map_or(Type::Void, |t| self.resolve_type(t));
                    self.subst.clear();
                    let default = tm.has_body.then(|| d.clone());
                    let bounds = vec![Vec::new(); tparams.len()];
                    methods.push(TraitMethodInfo { name: d.name.clone(), tparams, bounds, receiver: d.receiver, params, ret, default });
                }
                self.owner.insert(key.clone(), m.name.clone());
                if t.public {
                    self.public.insert(key.clone());
                }
                self.traits.insert(key, TraitInfo { module: m.name.clone(), supers: Vec::new(), methods });
            }
        }
        self.self_type = None;
        self.link_traits(modules);
        self.dyn_methods();
    }

    /// The methods that a value of each trait's type has: all but those with type parameters or
    /// with `Self` among their types, because the type of the value is not known.
    fn dyn_methods(&mut self) {
        let own = HashSet::from_iter(["Self".to_string()]);
        for k in self.traits.keys().cloned().collect::<Vec<_>>() {
            let mut names = Vec::new();
            for s in std::iter::once(k.clone()).chain(self.traits[&k].supers.clone()) {
                let Some(mut info) = self.traits.get(&s).cloned() else { continue };
                if s == "Printable" && self.is_builtin_trait(&s) {
                    info.methods.push(TraitMethodInfo {
                        name: "to_string".into(),
                        tparams: Vec::new(),
                        bounds: Vec::new(),
                        receiver: Receiver::Value,
                        params: Vec::new(),
                        ret: Type::String,
                        default: None,
                    });
                }
                for tm in &info.methods {
                    let mut used = Vec::new();
                    for t in tm.params.iter().chain([&tm.ret]) {
                        self.params_in(t, &own, &mut used);
                    }
                    if tm.receiver == Receiver::None || !tm.tparams.is_empty() || !used.is_empty() || names.contains(&tm.name) {
                        continue;
                    }
                    names.push(tm.name.clone());
                    let mut params = vec![Type::Dyn(k.clone())];
                    params.extend(tm.params.iter().cloned());
                    let key = format!("{k}.{}", tm.name);
                    self.owner.insert(key.clone(), self.traits[&k].module.clone());
                    if self.public.contains(&k) {
                        self.public.insert(key.clone());
                    }
                    self.fns.insert(key, FnSig { params, ret: tm.ret.clone(), receiver: tm.receiver });
                }
            }
            self.dyn_traits.insert(k, names);
        }
    }

    /// `let s: Shape = circle`: turns the checked expression `e` into a value of the type of trait
    /// `tk`, if its type has that trait.
    fn make_trait_value(&mut self, e: &mut Expr, tk: &str) -> Option<Type> {
        let t = e.ty.clone();
        let ok = match &t {
            Type::Error | Type::Never | Type::Void => false,
            Type::Dyn(k) => self.dyn_is(k, tk),
            _ => self.satisfies(&t, tk),
        };
        if !ok {
            return None;
        }
        if tk == "Printable" && self.is_tuple(&t) {
            self.textify(e); // a tuple has no method of its own: its text is kept
        }
        let t = e.ty.clone();
        if self.is_concrete(&t) {
            let mut methods = Vec::new();
            for m in self.dyn_traits[tk].clone() {
                let key = match &t {
                    Type::Struct(k) | Type::Enum(k) => match self.inst_of.get(k).cloned() {
                        Some((base, args)) => self.instantiate_fn(&format!("{base}.{m}"), args, e.span)?,
                        None => format!("{k}.{m}"),
                    },
                    Type::Dyn(k) => format!("{k}.{m}"),
                    Type::Array(of) => self.instantiate_fn(&format!("Array.{m}"), vec![(**of).clone()], e.span)?,
                    t => format!("{}.{m}", t.name()),
                };
                methods.push(key);
            }
            let d = DynImpl { tk: tk.to_string(), ty: t, methods };
            if !self.dyn_impls.contains(&d) {
                self.dyn_impls.push(d);
            }
        }
        let span = e.span;
        let value = std::mem::replace(e, Expr::new(ExprKind::Error, span));
        let ty = Type::Dyn(tk.to_string());
        *e = Expr { kind: ExprKind::ToTrait(Box::new(value)), span, ty: ty.clone() };
        Some(ty)
    }

    /// How a trait method is written, for error notes.
    fn trait_sig(tm: &TraitMethodInfo) -> String {
        let mut parts = match tm.receiver {
            Receiver::None => Vec::new(),
            Receiver::Value => vec!["self".to_string()],
            Receiver::Var => vec!["var self".to_string()],
        };
        parts.extend(tm.params.iter().map(|t| t.name()));
        let ret = if tm.ret == Type::Void { String::new() } else { format!(" -> {}", tm.ret.name()) };
        let mut tps = Vec::new();
        for (p, b) in tm.tparams.iter().zip(&tm.bounds) {
            tps.push(if b.is_empty() { p.clone() } else { format!("{p}: {}", b.join(" + ")) });
        }
        let tps = if tps.is_empty() { String::new() } else { format!("<{}>", tps.join(", ")) };
        format!("fn {}{tps}({}){ret}", tm.name, parts.join(", "))
    }

    /// Checks that method `mkey` of an `impl Trait for Type` matches the trait's declaration.
    /// `outer` is how many type parameters the `impl` block has.
    fn conform(&mut self, tk: &str, mkey: &str, span: Span, ty: &Type, outer: usize) {
        let name = short(mkey);
        let Some(tm) = self.traits[tk].methods.iter().find(|m| m.name == name).cloned() else {
            let names: Vec<String> = self.traits[tk].methods.iter().map(|m| format!("`{}`", m.name)).collect();
            self.diags.error_note(
                span,
                format!("`{name}` is not a method of trait `{tk}`"),
                format!("its methods are: {}; put other methods in a plain `impl` block", names.join(", ")),
            );
            return;
        };
        let (sig, names, bounds) = match self.fns.get(mkey) {
            Some(s) => (s.clone(), Vec::new(), Vec::new()),
            None => {
                let g = &self.generics[mkey];
                (g.sig.clone(), g.tparams[outer..].to_vec(), g.bounds[outer..].to_vec())
            }
        };
        // The trait's declaration, with the names that this method gives to the type parameters.
        let mut map: HashMap<String, Type> = tm.tparams.iter().cloned().zip(names.iter().map(|n| Type::Param(n.clone()))).collect();
        map.insert("Self".into(), ty.clone());
        let params: Vec<Type> = tm.params.iter().map(|t| self.subst_type(t, &map)).collect();
        let ret = self.subst_type(&tm.ret, &map);
        let skip = usize::from(tm.receiver != Receiver::None);
        let same = sig.receiver == tm.receiver
            && names.len() == tm.tparams.len()
            && bounds.iter().zip(&tm.bounds).all(|(a, b)| a.iter().all(|x| b.contains(x)))
            && sig.params.len() == params.len() + skip
            && sig.params[skip..].iter().zip(&params).all(|(a, b)| compatible(a, b))
            && compatible(&sig.ret, &ret);
        if !same {
            self.diags.error_note(
                span,
                format!("method `{name}` does not match its declaration in trait `{tk}`"),
                format!("the trait declares `{}`", Self::trait_sig(&tm)),
            );
        }
        if self.public.contains(tk) {
            self.public.insert(mkey.to_string());
        }
    }

    /// After the methods of `impl Trait for Type` are declared: copies the trait's default
    /// methods the `impl` does not give, and reports required methods it is missing.
    fn complete_impl(&mut self, imp: &mut ImplDecl, ty: &Type, key: &str, tk: &str, module: &str) {
        let shown = if key.starts_with(TUPLE) { ty.name() } else { key.to_string() };
        if !self.impls.insert((key.to_string(), tk.to_string())) {
            self.diags.error(imp.type_span, format!("`{shown}` already implements `{tk}`"));
            return;
        }
        let info = self.traits[tk].clone();
        let outer: Vec<String> = imp.tparams.iter().map(|p| p.name.clone()).collect();
        let outer_bounds = self.generic_impls.get(&(key.to_string(), tk.to_string())).cloned().unwrap_or_default();
        if !info.supers.is_empty() {
            let bounds = outer.iter().cloned().zip(outer_bounds.iter().cloned()).collect();
            self.super_checks.push((ty.clone(), tk.to_string(), imp.type_span, bounds));
        }
        let mut missing = Vec::new();
        for tm in &info.methods {
            let mkey = format!("{key}.{}", tm.name);
            // A method whose declaration failed keeps its short name: it was still written.
            if imp.methods.iter().any(|f| f.name == mkey || f.name == tm.name) {
                continue;
            }
            let Some(default) = &tm.default else {
                missing.push(format!("`{}`", Self::trait_sig(tm)));
                continue;
            };
            let mut f = default.clone();
            self.enter(&info.module);
            let ok = if outer.is_empty() && tm.tparams.is_empty() {
                self.declare_fn(&mut f, mkey.clone(), module, Some((ty, imp.type_span)))
            } else {
                // The body uses the names of the trait: a type parameter of the `impl` block with
                // the same name gets one that nobody can write.
                let mut names: Vec<String> =
                    outer.iter().map(|n| if tm.tparams.contains(n) { format!("{n}'") } else { n.clone() }).collect();
                let map = outer.iter().cloned().zip(names.iter().map(|n| Type::Param(n.clone()))).collect();
                let ty = self.subst_type(ty, &map);
                names.extend(tm.tparams.iter().cloned());
                let mut bounds = outer_bounds.clone();
                bounds.extend(tm.bounds.iter().cloned());
                self.declare_generic_as(&mut f, mkey.clone(), module, Some((&ty, imp.type_span)), names, bounds);
                f.declared
            };
            self.enter(module);
            if ok {
                self.fn_module.insert(mkey.clone(), info.module.clone());
                if self.public.contains(tk) {
                    self.public.insert(mkey);
                }
                imp.methods.push(f);
            }
        }
        if !missing.is_empty() {
            self.diags.error_note(
                imp.type_span,
                format!("`{shown}` does not implement every method of trait `{tk}`"),
                format!("missing: {}", missing.join(", ")),
            );
        }
    }

    /// Checks each default method once, with `self` of the abstract type `Self`: a default
    /// body may only use the trait's own methods on `self`, whatever type implements it.
    fn check_trait_defaults(&mut self) {
        let mut keys: Vec<String> = self.traits.keys().cloned().collect();
        keys.sort();
        for tk in keys {
            let info = self.traits[&tk].clone();
            for tm in &info.methods {
                let Some(default) = &tm.default else { continue };
                self.enter(&info.module);
                let mut f = default.clone();
                if tm.receiver != Receiver::None {
                    let te = TypeExpr { kind: TypeExprKind::Named("Self".into()), span: f.name_span };
                    f.params.insert(0, Param { name: "self".into(), default: None, ty: te, span: f.name_span, id: 0 });
                }
                let sig = tm.own_sig();
                self.subst = tm.tparams.iter().map(|n| (n.clone(), Type::Param(n.clone()))).collect();
                self.param_bounds = tm.tparams.iter().cloned().zip(tm.bounds.iter().cloned()).collect();
                let own = std::iter::once(tk.clone()).chain(info.supers.iter().cloned()).collect();
                self.param_bounds.insert("Self".into(), own);
                self.self_type = Some(Type::Param("Self".into()));
                let errors = self.diags.items.len();
                self.check_body(&mut f, sig);
                if self.diags.items.len() > errors {
                    self.wrong_defaults.insert(f.name_span.lo);
                }
                self.self_type = None;
                self.subst.clear();
                self.param_bounds.clear();
            }
        }
    }

    /// `x.m(args)` where `x` has a type parameter's type: a method of one of its traits.
    #[allow(clippy::too_many_arguments)]
    fn param_method(&mut self, p: &str, recv: &mut Expr, name: &str, name_span: Span, args: &mut Vec<Expr>, span: Span, hint: Option<&Type>) -> Type {
        let bounds = self.param_bounds.get(p).cloned().unwrap_or_default();
        let found = bounds
            .iter()
            .find(|tk| self.traits.get(*tk).is_some_and(|t| t.methods.iter().any(|m| m.name == name)))
            .map(|tk| format!("trait:{tk}.{name}"));
        let Some(key) = found else {
            for a in args.iter_mut() {
                self.surplus(a);
            }
            let traits: Vec<String> = bounds.iter().map(|b| format!("`{b}`")).collect();
            let note = if traits.is_empty() {
                format!("`{p}` has no trait bounds, so it has no methods")
            } else {
                format!("only the methods of {} can be used on it", traits.join(", "))
            };
            self.diags.error_note(name_span, format!("`{p}` has no method `{name}`"), note);
            return Type::Error;
        };
        if self.look.is_some() {
            self.look_item(name_span, "fn", &key);
        }
        match self.generics[&key].sig.receiver {
            Receiver::None => {
                for a in args.iter_mut() {
                    self.surplus(a);
                }
                self.diags.error_note(
                    name_span,
                    format!("`{p}.{name}` has no `self`, so it is called on the type"),
                    format!("write `{p}.{name}(...)`"),
                );
                return Type::Error;
            }
            Receiver::Var => self.check_mutable_place(recv, &format!("call `{name}` (a `var self` method) on")),
            _ => {}
        }
        args.insert(0, recv.clone());
        self.generic_call(&key, name, args, 1, span, hint).0
    }

    /// Calculates the constants of all modules, each after those that it needs.
    fn collect_consts(&mut self, modules: &mut [Module]) {
        let mut places = Vec::new();
        for (i, m) in modules.iter_mut().enumerate() {
            self.enter(&m.name);
            for (j, item) in m.program.items.iter_mut().enumerate() {
                let Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, name_span, ty, init, public, .. }) = item else {
                    continue;
                };
                let key = self.qualify(name);
                if self.globals.contains_key(key.as_str()) {
                    self.diags.error(*name_span, format!("constant `{name}` is already defined"));
                    continue;
                }
                let taken = self.is_type_name(&key) || self.fns.contains_key(&key) || self.generics.contains_key(&key);
                if taken || self.trait_names.contains(&key) {
                    self.diags.error(*name_span, format!("the name `{name}` is already defined"));
                    continue;
                }
                self.owner.insert(key.clone(), self.module.clone());
                if *public {
                    self.public.insert(key.clone());
                }
                self.globals.insert(key.clone(), (ConstValue::Int(0), Type::Error));
                self.waiting.insert(key.clone(), self.consts.len());
                let span = init.span;
                let value = std::mem::replace(init, Expr::new(ExprKind::Error, span));
                self.consts.push(Constant { module: m.name.clone(), ty: ty.clone(), value, open: false });
                places.push((i, j, key));
            }
        }
        for (_, _, key) in &places {
            self.constant(key, Span::default());
        }
        for (c, (i, j, _)) in std::mem::take(&mut self.consts).into_iter().zip(places) {
            if let Item::Stmt(Stmt::Bind { init, .. }) = &mut modules[i].program.items[j] {
                *init = c.value;
            }
        }
    }

    /// Calculates the constant `key`, if that is still to be done. `span` is where it is needed.
    fn constant(&mut self, key: &str, span: Span) {
        let Some(&at) = self.waiting.get(key) else { return };
        if self.consts[at].open {
            self.diags.error_note(span, format!("the constant `{}` needs its own value", short(key)), "its value must be made of other things");
            return;
        }
        self.consts[at].open = true;
        let ty = self.consts[at].ty.clone();
        let mut value = std::mem::replace(&mut self.consts[at].value, Expr::new(ExprKind::Error, Span::default()));
        let outside = self.module.clone();
        self.enter(&self.consts[at].module.clone());
        let scopes = std::mem::replace(&mut self.scopes, vec![HashMap::default()]);
        let lambdas = std::mem::take(&mut self.lambdas);
        let before = self.checked.take();
        let (v, t) = self.const_bind(key, ty.as_ref(), &mut value);
        self.checked = before;
        self.lambdas = lambdas;
        self.scopes = scopes;
        self.enter(&outside);
        self.consts[at].value = value;
        self.waiting.remove(key);
        self.globals.insert(key.to_string(), (v, t));
    }

    /// The value of a constant and its type. Both are of no use after an error.
    fn const_bind(&mut self, name: &str, ty: Option<&TypeExpr>, init: &mut Expr) -> (ConstValue, Type) {
        let declared = ty.map(|t| self.resolve_type(t));
        // Nothing can leave the value, and nothing outside it can be used.
        let saved = (
            self.const_from.replace(self.next_id),
            std::mem::replace(&mut self.in_defer, true),
            std::mem::take(&mut self.loops),
            self.infer_ret.take(),
        );
        let found = match &declared {
            Some(d) => self.expr_expect(init, d),
            None => self.expr(init),
        };
        (self.const_from, self.in_defer, self.loops, self.infer_ret) = saved;
        if found == Type::Void {
            self.diags.error(init.span, "this expression has no value (`Void`)");
            return (ConstValue::Int(0), Type::Error);
        }
        if found == Type::Never && declared.is_none() {
            self.mismatch(init.span, &Type::Error, &found);
            return (ConstValue::Int(0), Type::Error);
        }
        if let Some(d) = &declared {
            self.mismatch(init.span, d, &found);
        }
        match self.const_value(name, init) {
            Some(v) => (v, declared.unwrap_or(found)),
            None => (ConstValue::Int(0), Type::Error),
        }
    }

    fn check_fn(&mut self, f: &mut FnDecl) {
        if !f.declared || f.external.is_some() || self.unmade.contains(&f.name) || self.wrong_defaults.contains(&f.name_span.lo) {
            return;
        }
        // It names the types of the fields again, so their mistakes would be reported twice.
        if f.name.ends_with(".__read") && self.diags.has_errors() {
            return;
        }
        self.self_type = self.self_types.get(&f.name).cloned();
        if let Some(sig) = self.fns.get(&f.name).cloned() {
            self.check_body(f, sig);
            self.self_type = None;
            return;
        }
        // A generic function: checked once with abstract type parameters. Its instances are
        // checked from pristine copies, so this copy is never compiled.
        let Some(g) = self.generics.get(&f.name).cloned() else { return };
        self.subst = g.tparams.iter().map(|n| (n.clone(), Type::Param(n.clone()))).collect();
        self.param_bounds = g.tparams.iter().cloned().zip(g.bounds.iter().cloned()).collect();
        self.check_body(f, g.sig.clone());
        self.self_type = None;
        self.subst.clear();
        self.param_bounds.clear();
    }

    /// Checks a function body against its signature (`self` already among the parameters).
    fn check_body(&mut self, f: &mut FnDecl, sig: FnSig) {
        let made = self.look.as_ref().is_some_and(|l| l.made.contains(&look::plain(&f.name)));
        let look = if made { self.look.take() } else { None };
        self.check_written(f, sig);
        if made {
            self.look = look;
        }
    }

    fn check_written(&mut self, f: &mut FnDecl, sig: FnSig) {
        // A trailing expression is the function's result (spec §9), and so is a trailing `if` or
        // `match` whose branches end in values.
        if sig.ret != Type::Void {
            promote_trailing(&mut f.body);
            if let Some(Stmt::Expr(_)) = f.body.stmts.last() {
                let Some(Stmt::Expr(e)) = f.body.stmts.pop() else { unreachable!() };
                let sp = e.span;
                f.body.stmts.push(Stmt::Return(Some(e), sp));
            }
        }
        self.ret = Some(sig.ret.clone());
        self.scopes.push(HashMap::default());
        for (i, (p, ty)) in f.params.iter_mut().zip(sig.params.iter()).enumerate() {
            p.id = self.fresh_id();
            let kind = match (i, sig.receiver) {
                (0, Receiver::Value) => LocalKind::SelfValue,
                (0, Receiver::Var) => LocalKind::SelfVar,
                _ if matches!(ty, Type::Var(_)) => LocalKind::VarParam,
                _ => LocalKind::Param,
            };
            let ty = if let Type::Var(of) = ty { of } else { ty };
            let b = Binding::Local { id: p.id, ty: ty.clone(), kind };
            if self.look.is_some() {
                self.look_local(&p.name, p.span, &b);
            }
            self.scopes.last_mut().unwrap().insert(p.name.clone(), b);
        }
        let diverges = self.block_stmts(&mut f.body);
        self.scopes.pop();
        if sig.ret != Type::Void && sig.ret != Type::Error && !diverges {
            let close = Span::new(f.body.span.hi.saturating_sub(1), f.body.span.hi);
            self.diags.error_note(
                close,
                format!("function `{}` may end without returning {}", f.name, article(&sig.ret)),
                "add a `return` on every path",
            );
        }
        self.ret = None;
    }

    // ---- statements -------------------------------------------------------

    fn declare(&mut self, name: &str, span: Span, b: Binding) {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(name) {
            self.diags.error_note(
                span,
                format!("`{name}` is already declared in this scope"),
                "use a different name, or assign to the existing `var`",
            );
        }
        if self.look.is_some() {
            self.look_local(name, span, &b);
        }
        self.scopes.last_mut().unwrap().insert(name.to_string(), b);
    }

    /// Checks a block in a new scope. Returns true if control never reaches its end.
    fn block(&mut self, b: &mut Block) -> bool {
        self.scopes.push(HashMap::default());
        let d = self.block_stmts(b);
        self.scopes.pop();
        d
    }

    /// Checks a block whose value is its last expression (an arm or branch of a `match` or `if`
    /// used as a value). The value's type is unified with `found`. Returns whether the block
    /// never finishes (it ends in `return`, `break`, ...): such a block needs no value.
    fn value_block(&mut self, b: &mut Block, found: &mut Option<Type>, hint: Option<&Type>) -> bool {
        promote_trailing(b);
        self.scopes.push(HashMap::default());
        let Some(Stmt::Expr(_)) = b.stmts.last() else {
            let d = self.block_stmts(b);
            self.scopes.pop();
            if !d {
                let close = Span::new(b.span.hi.saturating_sub(1), b.span.hi);
                let what = found.as_ref().map_or("a value".to_string(), article);
                self.diags.error_note(
                    close,
                    format!("this branch must end with {what}"),
                    "the last line of each branch of a `match` or `if` used as a value is its value",
                );
            }
            return true;
        };
        let Some(Stmt::Expr(mut e)) = b.stmts.pop() else { unreachable!() };
        let diverges = self.block_stmts(b);
        let t = match found.clone() {
            Some(f) => {
                let t = self.expr_expect(&mut e, &f);
                if t == Type::Never {
                    b.stmts.push(Stmt::Expr(e));
                    self.scopes.pop();
                    return true;
                }
                if !compatible(&f, &t) {
                    self.diags.error_note(
                        e.span,
                        format!("this branch has type `{}`, but the earlier ones have `{}`", t.name(), f.name()),
                        "every branch of a `match` or `if` used as a value must have the same type",
                    );
                }
                t
            }
            None => match hint {
                Some(h) => self.expr_expect(&mut e, h),
                None => self.expr(&mut e),
            },
        };
        if t == Type::Never {
            // `panic(...)`: the branch never finishes, so it needs no value.
            b.stmts.push(Stmt::Expr(e));
            self.scopes.pop();
            return true;
        }
        if t == Type::Void {
            self.diags.error(e.span, "this branch has no value: the call returns `Void`");
        } else if found.is_none() && t != Type::Error {
            *found = Some(t);
        }
        b.stmts.push(Stmt::Expr(e));
        self.scopes.pop();
        diverges
    }

    fn block_stmts(&mut self, b: &mut Block) -> bool {
        let mut diverges = false;
        let mut told = false;
        for s in b.stmts.iter_mut() {
            if diverges && !told {
                told = true;
                self.look_dead(s);
            }
            if self.check_stmt(s) {
                diverges = true;
            }
        }
        diverges
    }

    fn cond(&mut self, e: &mut Expr, what: &str) {
        let t = self.expr(e);
        if !compatible(&t, &Type::Bool) {
            self.diags.error_note(
                e.span,
                format!("{what} must be a `Bool`, found `{}`", t.name()),
                "CM has no implicit conversion to `Bool`; compare explicitly, e.g. `x != 0`",
            );
        }
    }

    fn mismatch(&mut self, span: Span, expected: &Type, found: &Type) {
        if *found == Type::Never {
            self.diags.error_note(span, "this call never returns, so it has no value", "call it on a line of its own");
        } else if !compatible(expected, found) {
            let msg = format!("expected `{}`, found `{}`", expected.name(), found.name());
            match expected {
                Type::Dyn(k) => self.diags.error_note(span, msg, format!("`{}` does not implement the trait `{k}`", found.name())),
                _ => self.diags.error(span, msg),
            }
        }
    }

    fn check_stmt(&mut self, s: &mut Stmt) -> bool {
        match s {
            Stmt::Bind { kind: BindKind::Const, name, name_span, ty, init, .. } => {
                let (v, t) = self.const_bind(name, ty.as_ref(), init);
                let (name, sp) = (name.clone(), *name_span);
                self.declare(&name, sp, Binding::Const(v, t));
                false
            }
            Stmt::Bind { kind, name, name_span, ty, init, id, .. } => {
                let declared = ty.as_ref().map(|t| self.resolve_type(t));
                let found = match &declared {
                    Some(d) => self.expr_expect(init, d),
                    None => self.expr(init),
                };
                if found == Type::Void {
                    self.diags.error(init.span, "this expression has no value (`Void`)");
                } else if found == Type::Never && declared.is_none() {
                    self.mismatch(init.span, &Type::Error, &found);
                }
                if let Some(d) = &declared {
                    self.mismatch(init.span, d, &found);
                }
                let ty = declared.unwrap_or(found);
                *id = self.fresh_id();
                let kind = if *kind == BindKind::Let { LocalKind::Let } else { LocalKind::Var };
                let binding = Binding::Local { id: *id, ty, kind };
                let (name, sp) = (name.clone(), *name_span);
                self.declare(&name, sp, binding);
                false
            }
            Stmt::BindPattern { pattern, mutable, ty, init, else_block } => {
                let declared = ty.as_ref().map(|t| self.resolve_type(t));
                let found = match &declared {
                    Some(d) => self.expr_expect(init, d),
                    None => self.expr(init),
                };
                if found == Type::Void {
                    self.diags.error(init.span, "this expression has no value (`Void`)");
                } else if found == Type::Never && declared.is_none() {
                    self.mismatch(init.span, &Type::Error, &found);
                }
                if let Some(d) = &declared {
                    self.mismatch(init.span, d, &found);
                }
                let st = match declared.unwrap_or(found) {
                    Type::Void | Type::Never => Type::Error,
                    t => t,
                };
                let errors = self.diags.items.len();
                let mut binds = Vec::new();
                self.unsure = false;
                self.check_pattern(pattern, &st, &mut binds, &HashMap::default());
                if self.diags.items.len() == errors && !self.unsure {
                    let space = self.space();
                    let missing = space.missing(&[space.lower(pattern, &st)], &st);
                    match (missing, &else_block) {
                        (Some(w), None) => self.diags.error_note(
                            pattern.span,
                            format!("this pattern does not match every `{}`: missing `{w}`", st.name()),
                            "say what happens then: `let ... = value else { return }`, or use `if let` or `match`",
                        ),
                        (None, Some(_)) => self.diags.error_note(
                            pattern.span,
                            "this pattern always matches, so its `else` would never run",
                            "remove the `else` block",
                        ),
                        _ => {}
                    }
                }
                if let Some(b) = else_block {
                    if !self.block(b) {
                        let close = Span::new(b.span.hi.saturating_sub(1), b.span.hi);
                        self.diags.error_note(
                            close,
                            "the `else` of a `let` cannot run to its end",
                            "the names of the pattern would have no values; leave with `return`, `break`, `continue` or `panic(...)`",
                        );
                    }
                }
                let kind = if *mutable { LocalKind::Var } else { LocalKind::Let };
                self.declare_all(binds, kind);
                false
            }
            Stmt::Assign { op, target, value, span } => {
                let tt = self.expr(target);
                let vt = self.expr_expect(value, &tt);
                self.check_mutable_place(target, "assign to");
                match op {
                    None => self.mismatch(value.span, &tt, &vt),
                    Some(op) => {
                        let r = self.binary_type(*op, &tt, &vt, *span);
                        if !compatible(&r, &tt) {
                            self.diags.error(
                                *span,
                                format!("`{}=` produces `{}`, but the target is `{}`", op.symbol(), r.name(), tt.name()),
                            );
                        }
                    }
                }
                false
            }
            Stmt::Expr(e) => {
                // `save()?` and `assert(...)`: an expression that becomes a statement.
                let is_try = match &e.kind {
                    ExprKind::Try(_) => true,
                    ExprKind::Call { callee, .. } => callee == "assert",
                    _ => false,
                };
                let t = self.expr(e);
                if is_try {
                    if t == Type::Void {
                        *s = void_stmt(std::mem::replace(e, Expr::new(ExprKind::Error, e.span)));
                    }
                    return false;
                }
                if t != Type::Error && !matches!(
                    e.kind,
                    ExprKind::Call { .. } | ExprKind::CallValue { .. } | ExprKind::MethodCall { .. } | ExprKind::Error
                ) {
                    self.diags.error_note(
                        e.span,
                        "this expression's value is not used",
                        "only function calls can stand alone as statements",
                    );
                }
                // `exit(...)` and `panic(...)` never return.
                e.ty == Type::Never
            }
            Stmt::If { branches, else_block } => {
                let mut all = true;
                for (c, b) in branches.iter_mut() {
                    self.cond(c, "the `if` condition");
                    if !self.block(b) {
                        all = false;
                    }
                }
                match else_block {
                    Some(b) => self.block(b) && all,
                    None => false,
                }
            }
            Stmt::Labeled(label, span, body) => {
                if self.loops.iter().any(|l| l.label.as_ref() == Some(label)) {
                    self.diags.error(*span, format!("the label `{label}` is already used by a loop around this one"));
                }
                // A `while let` is a `loop`, and `for` may hold its body in a block: the label is
                // for the loop itself, which is the next one checked.
                self.next_label = Some(label.clone());
                let (label, span) = (label.clone(), *span);
                self.look_label(&label, span);
                let ends = self.check_stmt(body);
                self.look_label_end();
                ends
            }
            Stmt::While { cond, body } => {
                let label = self.next_label.take();
                self.cond(cond, "the `while` condition");
                self.loops.push(LoopCtx { label, has_break: false });
                self.block(body);
                self.loops.pop();
                false
            }
            Stmt::Loop { body } => {
                let label = self.next_label.take();
                self.loops.push(LoopCtx { label, has_break: false });
                self.block(body);
                let has_break = self.loops.pop().unwrap().has_break;
                !has_break
            }
            Stmt::For { var, var_span, iter, body, id } => {
                let label = self.next_label.take();
                let elem = match iter {
                    ForIter::Range { start, end, .. } => {
                        // `0..n`: a literal takes the type of the other end.
                        let (first, last) = if is_int_literal(start) { (end, start) } else { (start, end) };
                        let t = self.expr(first);
                        let u = self.expr_hint(last, Some(&t));
                        for (span, t) in [(first.span, &t), (last.span, &u)] {
                            if !t.is_int() && *t != Type::Error {
                                self.diags.error(span, format!("range bounds must be integers, found `{}`", t.name()));
                            }
                        }
                        if t.is_int() && u.is_int() && t != u {
                            self.diags.error(last.span, format!("the ends of a range must have one type, found `{}` and `{}`", t.name(), u.name()));
                        }
                        if t.is_int() { t } else { Type::Int }
                    }
                    ForIter::Array(e) => match self.iterated(e) {
                        Type::Array(t) => *t,
                        Type::Error => Type::Error,
                        t => {
                            self.diags.error_note(
                                e.span,
                                format!("cannot iterate over `{}`", t.name()),
                                "`for` iterates over an array (`for x in items`), a range (`for i in 0..n`), a `Map` or a `Set`",
                            );
                            Type::Error
                        }
                    },
                };
                *id = self.fresh_id();
                self.scopes.push(HashMap::default());
                let b = Binding::Local { id: *id, ty: elem, kind: LocalKind::LoopVar };
                let (var, sp) = (var.clone(), *var_span);
                self.declare(&var, sp, b);
                self.loops.push(LoopCtx { label, has_break: false });
                self.block(body);
                self.loops.pop();
                self.scopes.pop();
                false
            }
            Stmt::Match { scrutinee, arms, span } => self.check_match(scrutinee, arms, *span, None, None, None),
            Stmt::Break(..) | Stmt::Continue(..) => {
                let is_break = matches!(s, Stmt::Break(..));
                let (Stmt::Break(sp, label, depth) | Stmt::Continue(sp, label, depth)) = s else { unreachable!() };
                if let (Some(l), false) = (&label, self.loops.is_empty()) {
                    match self.loops.iter().rev().position(|c| c.label.as_ref() == Some(l)) {
                        Some(d) => {
                            *depth = d;
                            self.look_label_use(*sp, l);
                        }
                        None => {
                            self.diags.error_note(
                                *sp,
                                format!("no loop around this has the label `{l}`"),
                                format!("a label is written before its loop: `{l}: for ...`"),
                            );
                            return true;
                        }
                    }
                }
                let at = self.loops.len().wrapping_sub(1 + *depth);
                match self.loops.get_mut(at) {
                    Some(l) => {
                        if is_break {
                            l.has_break = true;
                        }
                    }
                    None => {
                        let kw = if is_break { "break" } else { "continue" };
                        if self.in_defer {
                            self.leaves_defer(*sp, kw);
                        } else {
                            self.diags.error(*sp, format!("`{kw}` outside of a loop"));
                        }
                    }
                }
                true
            }
            Stmt::Return(_, sp) if self.in_defer => {
                self.leaves_defer(*sp, "return");
                true
            }
            Stmt::Defer(body, _) => {
                let loops = std::mem::take(&mut self.loops);
                let saved = std::mem::replace(&mut self.in_defer, true);
                self.block(body);
                self.in_defer = saved;
                self.loops = loops;
                false
            }
            Stmt::Return(value, sp) if self.infer_ret.is_some() => {
                // A closure whose result type is not written: the first `return` decides it.
                let known = self.infer_ret.clone().flatten();
                let (t, at) = match value {
                    Some(v) => {
                        let t = match &known {
                            Some(k) => self.expr_expect(v, k),
                            None => self.expr(v),
                        };
                        if t == Type::Void {
                            self.diags.error(v.span, "this expression has no value (`Void`)");
                        }
                        (t, v.span)
                    }
                    None => (Type::Void, *sp),
                };
                match known {
                    Some(k) if t != Type::Never => self.mismatch(at, &k, &t),
                    None if t != Type::Never => self.infer_ret = Some(Some(t)),
                    _ => {}
                }
                true
            }
            Stmt::Return(value, sp) => {
                let Some(ret) = self.ret.clone() else {
                    self.diags.error_note(*sp, "`return` outside of a function", "use `exit(code)` to end a script early");
                    return true;
                };
                match value {
                    Some(v) => {
                        let t = self.expr_expect(v, &ret);
                        if t == Type::Never {
                            // `fn f() -> Int { panic("...") }`: nothing is returned.
                        } else if ret == Type::Void {
                            if t != Type::Error {
                                self.diags.error(v.span, "this function returns `Void`, so `return` cannot have a value");
                            }
                        } else {
                            self.mismatch(v.span, &ret, &t);
                        }
                    }
                    None => {
                        if ret != Type::Void && ret != Type::Error {
                            self.diags.error(*sp, format!("this function must return {}", article(&ret)));
                        }
                    }
                }
                true
            }
            Stmt::Block(b) => self.block(b),
            Stmt::Error => false,
        }
    }

    fn leaves_defer(&mut self, span: Span, what: &str) {
        self.diags.error_note(
            span,
            format!("`{what}` cannot leave a `{}`", if self.const_from.is_some() { "const" } else { "defer" }),
            if self.const_from.is_some() { "its value is made apart from the code around it" } else { "its code runs when the block around it is already ending" },
        );
    }

    // ---- match --------------------------------------------------------------

    /// Checks a `match`. With `value`, it is used as a value and each arm's type is unified there.
    /// Checks a `match`. With `value`, it is used as a value whose type is unified there (`hint`
    /// is the type the context expects). `checked` is the scrutinee's type when it is already
    /// checked.
    fn check_match(
        &mut self,
        scrutinee: &mut Expr,
        arms: &mut [Arm],
        span: Span,
        mut value: Option<&mut Option<Type>>,
        checked: Option<Type>,
        hint: Option<&Type>,
    ) -> bool {
        let st = match checked {
            Some(t) => t,
            None => self.expr(scrutinee),
        };
        let if_let = arms.last().is_some_and(|a| a.implied);
        match &st {
            Type::Int | Type::Sized(_) | Type::Float | Type::Float32 | Type::String | Type::Bool | Type::Dyn(_) | Type::Enum(_) | Type::Struct(_) | Type::Array(_) | Type::Error => {}
            t if if_let && !matches!(t, Type::Void | Type::Never) => {}
            t => {
                self.diags.error(
                    scrutinee.span,
                    format!("cannot `match` on `{}`", t.name()),
                );
            }
        }
        // The patterns of the arms without a guard so far. Unknown after an error in a pattern.
        let mut rows: Option<Vec<Pat>> = (st != Type::Error).then(Vec::new);
        let mut all_diverge = true;
        let mut always = None;

        for arm in arms.iter_mut() {
            self.scopes.push(HashMap::default());
            let errors = self.diags.items.len();
            let mut binds = Vec::new();
            self.unsure = false;
            self.check_pattern(&mut arm.pattern, &st, &mut binds, &HashMap::default());
            if self.diags.items.len() > errors || self.unsure {
                rows = None;
            }
            self.declare_all(binds, LocalKind::MatchBind);
            let mut extra_scopes = 0;
            for g in arm.guard.iter_mut() {
                match g {
                    Guard::Cond(c) => self.cond(c, if if_let { "a condition" } else { "a match guard" }),
                    Guard::Let(p, value) => {
                        let mut t = self.expr(value);
                        if t == Type::Void {
                            self.diags.error(value.span, "this expression has no value (`Void`)");
                        } else if t == Type::Never {
                            self.mismatch(value.span, &Type::Error, &t);
                        }
                        if matches!(t, Type::Void | Type::Never) {
                            t = Type::Error;
                        }
                        let mut binds = Vec::new();
                        self.check_pattern(p, &t, &mut binds, &HashMap::default());
                        // A scope of its own, so it may hide the names of earlier conditions.
                        self.scopes.push(HashMap::default());
                        extra_scopes += 1;
                        self.declare_all(binds, LocalKind::MatchBind);
                    }
                }
            }
            if let Some(done) = &mut rows {
                let space = self.space();
                let p = space.lower(&arm.pattern, &st);
                let useful = space.useful_after(done, &p, &st).is_some();
                if arm.guard.is_empty() {
                    done.push(p);
                }
                if !useful && arm.implied {
                    self.diags.error_note(
                        always.unwrap_or(arm.pattern.span),
                        "this pattern always matches, so it is not a condition",
                        "use a plain `let`, inside a `loop` if it was a `while let`",
                    );
                } else if !useful {
                    self.diags.error_note(
                        arm.pattern.span,
                        "this arm can never run",
                        "earlier arms without a guard already match every value it matches",
                    );
                }
            }
            always = Some(arm.pattern.span);
            let d = match value.as_deref_mut() {
                Some(found) => self.value_block(&mut arm.body, found, hint),
                None => self.block_stmts(&mut arm.body),
            };
            if !d {
                all_diverge = false;
            }
            for _ in 0..extra_scopes {
                self.scopes.pop();
            }
            self.scopes.pop();
        }

        let mut exhaustive = true;
        if let Some(rows) = &rows {
            let space = self.space();
            match (&st, space.missing(rows, &st)) {
                (_, None) => {}
                (Type::Enum(n), Some(_)) => {
                    exhaustive = false;
                    let missing: Vec<String> = space.missing_variants(rows, n).iter().map(|v| format!("`{v}`")).collect();
                    self.diags.error_note(
                        span,
                        format!("`match` does not cover every `{n}`: missing {}", missing.join(", ")),
                        "add arms for them, or a `_ => ...` arm",
                    );
                }
                (t, Some(w)) => {
                    exhaustive = false;
                    let missing = if w == "_" { String::new() } else { format!(": missing `{w}`") };
                    self.diags.error_note(
                        span,
                        format!("`match` on `{}` does not cover every value{missing}", t.name()),
                        "add a `_ => ...` arm",
                    );
                }
            }
        }
        exhaustive && all_diverge && !arms.is_empty()
    }

    fn space(&self) -> Space<'_> {
        Space { structs: &self.structs, enums: &self.enums, steps: Default::default() }
    }

    /// Checks what a `for` goes over. A `Map` gives its entries, as tuples, and a `Set` its items.
    fn iterated(&mut self, e: &mut Expr) -> Type {
        let t = self.expr(e);
        let method = match self.base_of(&t) {
            Some((b, _)) if b == "Map" && self.prelude.contains(&b) => "entries",
            Some((b, _)) if b == "Set" && self.prelude.contains(&b) => "items",
            _ => return t,
        };
        let span = e.span;
        self.look_skip(span); // nobody wrote the name of the method
        let value = std::mem::replace(e, Expr::new(ExprKind::Error, span));
        self.checked = Some(t);
        let call = ExprKind::MethodCall { recv: Box::new(value), name: method.to_string(), name_span: span, args: Vec::new() };
        *e = Expr::new(call, span);
        self.expr(e)
    }

    fn declare_all(&mut self, binds: Vec<PatBind>, kind: LocalKind) {
        for b in binds {
            self.declare(&b.name, b.span, Binding::Local { id: b.id, ty: b.ty, kind });
        }
    }

    /// The fields of a variant that `{ field: ... }` names, as their positions, after checking
    /// that each is there once. With `partial`, some may be left out.
    fn field_slots(&mut self, shown: &str, fields: &[String], given: &[(String, Span)], partial: bool, span: Span) -> Option<Vec<usize>> {
        let mut slots = Vec::new();
        for (f, sp) in given {
            let Some(i) = fields.iter().position(|n| n == f) else {
                self.diags.error_note(*sp, format!("`{shown}` has no field `{f}`"), format!("its fields are: {}", fields.join(", ")));
                return None;
            };
            if slots.contains(&i) {
                self.diags.error(*sp, format!("field `{f}` is given twice"));
                return None;
            }
            slots.push(i);
        }
        let missing: Vec<String> = (0..fields.len()).filter(|i| !slots.contains(i)).map(|i| format!("`{}`", fields[i])).collect();
        if !partial && !missing.is_empty() {
            let s = if missing.len() > 1 { "s" } else { "" };
            self.diags.error(span, format!("missing field{s} {} in `{shown}`", missing.join(", ")));
            return None;
        }
        Some(slots)
    }

    /// Checks a pattern against the type `st` of the values it is for. The names it binds are added
    /// to `binds`; those in `shared` are already bound by an earlier alternative, whose variables
    /// they use.
    fn check_pattern(&mut self, p: &mut Pattern, st: &Type, binds: &mut Vec<PatBind>, shared: &HashMap<String, usize>) {
        if self.look.is_some() {
            self.look_want_pattern(p, st);
        }
        self.check_pattern_inner(p, st, binds, shared);
        if self.look.is_some() {
            self.look_pattern(p, st);
        }
    }

    fn check_pattern_inner(&mut self, p: &mut Pattern, st: &Type, binds: &mut Vec<PatBind>, shared: &HashMap<String, usize>) {
        let span = p.span;
        self.unsure |= *st == Type::Error;
        // `Rect { w, h }` for an enum: the fields in the order of the variant.
        let mut named = false;
        if let (PatternKind::Struct { name, fields, rest }, Type::Enum(en)) = (&mut p.kind, st) {
            let (enum_name, vname) = match name.rsplit_once('.') {
                Some((e, v)) => (Some(e.to_string()), v.to_string()),
                None => (None, name.clone()),
            };
            let info = &self.enums[en];
            let names = info.variants.iter().position(|(v, _)| *v == vname).map(|i| info.names[i].clone());
            let mut subs = Vec::new();
            if let Some(names) = names {
                if names.is_empty() {
                    self.diags.error(span, format!("variant `{vname}` has no named fields"));
                    return;
                }
                let given: Vec<(String, Span)> = fields.iter().map(|(f, sp, _)| (f.clone(), *sp)).collect();
                let Some(slots) = self.pattern_slots(&vname, &names, &given, *rest, span) else { return };
                if self.look.is_some() {
                    let values: Vec<Span> = fields.iter().map(|(_, _, sub)| sub.span).collect();
                    self.look_fields(&format!("{en}.{vname}"), &given, &values);
                }
                subs = vec![Pattern { kind: PatternKind::Wildcard, span }; names.len()];
                for (i, (_, _, sub)) in slots.into_iter().zip(std::mem::take(fields)) {
                    subs[i] = sub;
                }
                named = true;
            }
            p.kind = PatternKind::Variant { enum_name, name: vname, subs, parens: true, index: 0 };
        }
        // Resolve a bare name: a variant of the matched enum, a constant, otherwise a new binding.
        if let PatternKind::Ident(name) = &p.kind {
            let name = name.clone();
            let is_variant = matches!(st, Type::Enum(e) if self.enums[e].variants.iter().any(|(v, _)| *v == name));
            p.kind = if is_variant {
                PatternKind::Variant { enum_name: None, name, subs: Vec::new(), parens: false, index: 0 }
            } else if let Some(k) = self.const_pattern(p) {
                k
            } else {
                PatternKind::Bind { name, id: 0 }
            };
        } else if let Some(k) = self.const_pattern(p) {
            p.kind = k;
        }
        if let PatternKind::RangeOf { lo, hi, inclusive } = &p.kind {
            let (lo, hi, inclusive) = (lo.clone(), hi.clone(), *inclusive);
            let (least, most) = st.int_range().unwrap_or((i64::MIN as i128, i64::MAX as i128));
            let mut ends = [least, most];
            for (e, p) in ends.iter_mut().zip([&lo, &hi]) {
                let Some(p) = p else { continue };
                match self.const_pattern(p).unwrap_or(p.kind.clone()) {
                    PatternKind::Int(v) => *e = v,
                    _ => {
                        self.diags.error_note(
                            p.span,
                            "the end of a range pattern must be an `Int` constant",
                            "write a number or the name of a `const`; compare other values in a guard: `n if n < limit => ...`",
                        );
                        return;
                    }
                }
            }
            let last = if inclusive || hi.is_none() { Some(ends[1]) } else { ends[1].checked_sub(1) };
            match last.filter(|h| *h >= ends[0]) {
                Some(h) => p.kind = PatternKind::Range(ends[0], h),
                None => {
                    self.diags.error(span, "this range has no values");
                    return;
                }
            }
        }
        let type_err = |c: &mut Self, what: &str| {
            if *st != Type::Error {
                c.diags.error(span, format!("{what} pattern cannot match a value of type `{}`", st.name()));
            }
        };
        match &mut p.kind {
            PatternKind::Wildcard | PatternKind::Ident(_) => {}
            PatternKind::Bind { name, id } => {
                *id = match shared.get(name) {
                    Some(id) => *id,
                    None => self.fresh_id(),
                };
                binds.push(PatBind { name: name.clone(), span, ty: st.clone(), id: *id });
            }
            PatternKind::At { name, id, sub } => {
                *id = match shared.get(name) {
                    Some(id) => *id,
                    None => self.fresh_id(),
                };
                binds.push(PatBind { name: name.clone(), span: look::start(span, name.len()), ty: st.clone(), id: *id });
                self.check_pattern(sub, st, binds, shared);
            }
            PatternKind::RangeOf { .. } => unreachable!("resolved above"),
            PatternKind::Float(_) => {
                if !compatible(st, &Type::Float) && *st != Type::Float32 {
                    type_err(self, "a `Float`");
                }
            }
            PatternKind::Array { before, rest, after } => {
                let elem = match st {
                    Type::Array(t) => (**t).clone(),
                    Type::Error => Type::Error,
                    _ => {
                        type_err(self, "an array");
                        return;
                    }
                };
                for s in before.iter_mut().chain(after.iter_mut()) {
                    self.check_pattern(s, &elem, binds, shared);
                }
                if let Some(Rest { bind: Some((name, sp, id)) }) = rest {
                    *id = match shared.get(name) {
                        Some(id) => *id,
                        None => self.fresh_id(),
                    };
                    binds.push(PatBind { name: name.clone(), span: *sp, ty: st.clone(), id: *id });
                }
            }
            PatternKind::Or(alts) => {
                let mut first: Vec<PatBind> = Vec::new();
                let mut ids = shared.clone();
                for (i, a) in alts.iter_mut().enumerate() {
                    if i == 0 {
                        self.check_pattern(a, st, &mut first, &ids);
                        ids.extend(first.iter().map(|b| (b.name.clone(), b.id)));
                        continue;
                    }
                    let mut more = Vec::new();
                    let errors = self.diags.items.len();
                    self.check_pattern(a, st, &mut more, &ids);
                    if self.diags.items.len() > errors {
                        continue;
                    }
                    let differ = first.iter().find(|b| !more.iter().any(|m| m.name == b.name));
                    if let Some(b) = differ.or_else(|| more.iter().find(|m| !first.iter().any(|b| m.name == b.name))) {
                        self.diags.error_note(
                            a.span,
                            format!("`{}` is not in every alternative of this pattern", b.name),
                            "the alternatives of `a | b` must bind the same names, so the code after it can use them",
                        );
                        continue;
                    }
                    for m in &more {
                        self.look_again(m.span, m.id);
                        if let Some(b) = first.iter().find(|b| b.name == m.name && !compatible(&b.ty, &m.ty)) {
                            self.diags.error(
                                m.span,
                                format!("`{}` is `{}` here, but `{}` in the first alternative", m.name, m.ty.name(), b.ty.name()),
                            );
                        }
                    }
                }
                binds.append(&mut first);
            }
            PatternKind::Tuple(subs) => {
                if *st == Type::Error {
                    for s in subs.iter_mut() {
                        self.check_pattern(s, st, binds, shared);
                    }
                    return;
                }
                if !self.is_tuple(st) {
                    type_err(self, "a tuple");
                    return;
                }
                let Type::Struct(k) = st else { unreachable!() };
                let tys: Vec<Type> = self.structs[k].fields.iter().map(|(_, t)| t.clone()).collect();
                if tys.len() != subs.len() {
                    self.diags.error(
                        span,
                        format!("this pattern has {}, but `{}` has {}", plural(subs.len(), "value"), st.name(), tys.len()),
                    );
                    return;
                }
                for (s, t) in subs.iter_mut().zip(&tys) {
                    self.check_pattern(s, t, binds, shared);
                }
            }
            PatternKind::Struct { name, fields, rest } => {
                if *st == Type::Error {
                    for (_, _, s) in fields.iter_mut() {
                        self.check_pattern(s, st, binds, shared);
                    }
                    return;
                }
                let Type::Struct(k) = st else {
                    type_err(self, &format!("the struct `{name}`"));
                    return;
                };
                let errors = self.diags.items.len();
                let key = self.type_key(name, span);
                if self.diags.items.len() > errors {
                    return;
                }
                let base = self.inst_of.get(k.as_str()).map(|(b, _)| b.clone());
                if key.is_none() || (key.as_deref() != Some(k.as_str()) && key != base) {
                    self.diags.error(span, format!("expected a pattern for `{k}`, found `{name}`"));
                    return;
                }
                let info = self.structs[k].clone();
                let names: Vec<String> = info.fields.iter().map(|(n, _)| n.clone()).collect();
                let given: Vec<(String, Span)> = fields.iter().map(|(f, sp, _)| (f.clone(), *sp)).collect();
                let Some(slots) = self.pattern_slots(name, &names, &given, *rest, span) else { return };
                for (i, (f, fsp, s)) in slots.into_iter().zip(fields.iter_mut()) {
                    if !self.field_visible(k, f) {
                        self.diags.error_note(
                            *fsp,
                            format!("field `{f}` of `{k}` is private to its module"),
                            "mark the field `pub`, or use a method of the type",
                        );
                    }
                    self.check_pattern(s, &info.fields[i].1, binds, shared);
                }
            }
            PatternKind::Int(_) | PatternKind::Range(..) => {
                let Some((least, most)) = st.int_range() else {
                    type_err(self, "an `Int`");
                    return;
                };
                let (lo, hi) = match p.kind {
                    PatternKind::Int(v) => (v, v),
                    PatternKind::Range(lo, hi) => (lo, hi),
                    _ => unreachable!(),
                };
                if lo < least || hi > most {
                    self.diags.error(span, format!("this pattern has values that `{}` cannot hold ({least} to {most})", st.name()));
                }
            }
            PatternKind::Str(_) => {
                if !compatible(st, &Type::String) {
                    type_err(self, "a `String`");
                }
            }
            PatternKind::Bool(_) => {
                if !compatible(st, &Type::Bool) {
                    type_err(self, "a `Bool`");
                }
            }
            PatternKind::Variant { enum_name, name, subs, parens, index } => {
                if *st == Type::Error {
                    for s in subs.iter_mut() {
                        self.check_pattern(s, st, binds, shared);
                    }
                    return;
                }
                let Type::Enum(en) = st else {
                    type_err(self, &format!("the variant `{name}`"));
                    return;
                };
                if let Some(given) = enum_name.clone() {
                    let errors = self.diags.items.len();
                    let gk = self.type_key(&given, span);
                    if self.diags.items.len() > errors {
                        return;
                    }
                    // `Option.Some(x)` matches any `Option<...>`.
                    let base = self.inst_of.get(en.as_str()).map(|(b, _)| b.clone());
                    if gk.as_deref() != Some(en.as_str()) && gk != base {
                        self.diags.error(span, format!("expected a variant of `{en}`, found `{given}.{name}`"));
                        return;
                    }
                }
                let info = self.enums[en].clone();
                let Some(i) = info.variants.iter().position(|(v, _)| v == name) else {
                    let names: Vec<&str> = info.variants.iter().map(|(v, _)| v.as_str()).collect();
                    self.diags.error_note(span, format!("`{en}` has no variant `{name}`"), format!("its variants are: {}", names.join(", ")));
                    return;
                };
                *index = i;
                let fields = &info.variants[i].1;
                // `Ok(_)` also matches the empty `Ok` of a `Result<Void, E>`.
                if fields.is_empty() && matches!(subs.as_slice(), [Pattern { kind: PatternKind::Wildcard, .. }]) && self.is_void_result(st) {
                    subs.clear();
                    return;
                }
                if !named && !info.names[i].is_empty() {
                    self.diags.error(
                        span,
                        format!("variant `{name}` has named fields; write `{name} {{ {} }}`, or `{name} {{ .. }}`", info.names[i].join(", ")),
                    );
                    return;
                }
                if subs.len() != fields.len() || (!*parens && !fields.is_empty()) {
                    let what = if fields.is_empty() {
                        format!("variant `{name}` has no values; write `{name}`")
                    } else {
                        format!("variant `{name}` has {}; write `{name}({})`", plural(fields.len(), "value"), vec!["_"; fields.len()].join(", "))
                    };
                    self.diags.error(span, what);
                    return;
                }
                for (sub, ft) in subs.iter_mut().zip(fields) {
                    self.check_pattern(sub, ft, binds, shared);
                }
            }
        }
    }

    /// What a pattern that names a constant stands for: the constant's value.
    fn const_pattern(&mut self, p: &Pattern) -> Option<PatternKind> {
        let (v, t) = match &p.kind {
            PatternKind::Ident(n) => {
                self.constant(&self.qualify(n), p.span);
                match self.lookup(n) {
                    Some(Binding::Const(v, t)) => {
                        if self.look.is_some() {
                            self.look_const(p.span, n);
                        }
                        (v, t)
                    }
                    _ => return None,
                }
            }
            PatternKind::Variant { enum_name: Some(alias), name, parens: false, .. } => {
                let key = in_module(self.imports.get(alias)?, name);
                self.constant(&key, p.span);
                let c = self.globals.get(&key).cloned()?;
                let written = format!("{alias}.{name}");
                self.check_visible(&key, &written, p.span);
                if self.look.is_some() {
                    self.look_path(p.span, &written, "const", &key);
                }
                c
            }
            _ => return None,
        };
        Some(match v {
            _ if t == Type::Error => PatternKind::Wildcard,
            ConstValue::Int(i) => PatternKind::Int(i),
            ConstValue::Float(f) => PatternKind::Float(f),
            ConstValue::Bool(b) => PatternKind::Bool(b),
            ConstValue::Str(s) => PatternKind::Str(s),
            ConstValue::Static(_) => {
                self.diags.error_note(p.span, format!("a `{}` constant cannot be a pattern", t.name()), "compare with `==` in a guard: `x if x == NAME => ...`");
                PatternKind::Wildcard
            }
            ConstValue::Lazy(_) => {
                self.diags.error_note(p.span, "this constant is made when the program runs, so it cannot be a pattern", "compare with `==` in a guard: `x if x == NAME => ...`");
                PatternKind::Wildcard
            }
        })
    }

    /// `field_slots` for a pattern, which says `..` when it leaves fields out.
    fn pattern_slots(&mut self, shown: &str, fields: &[String], given: &[(String, Span)], rest: bool, span: Span) -> Option<Vec<usize>> {
        let slots = self.field_slots(shown, fields, given, true, span)?;
        if !rest && slots.len() < fields.len() {
            let missing: Vec<String> = (0..fields.len()).filter(|i| !slots.contains(i)).map(|i| format!("`{}`", fields[i])).collect();
            let s = if missing.len() > 1 { "s" } else { "" };
            self.diags.error_note(
                span,
                format!("this pattern does not mention the field{s} {}", missing.join(", ")),
                "end it with `..` to leave fields out: `{ x, .. }`",
            );
            return None;
        }
        Some(slots)
    }

    /// The enum and the variant that `Shape.Rect` in `Shape.Rect { ... }` names.
    fn variant_path(&mut self, path: &str, span: Span) -> Option<(String, String)> {
        let (e, v) = path.rsplit_once('.')?;
        let key = match e.split_once('.') {
            Some((alias, rest)) => in_module(self.imports.get(alias)?, rest),
            None => self.local_key(e),
        };
        if !self.enums.contains_key(&key) && !self.enum_template(&key) {
            return None;
        }
        self.check_visible(&key, e, span);
        if self.look.is_some() {
            self.look_path(span, e, "type", &key);
        }
        Some((key, v.to_string()))
    }

    // ---- places -------------------------------------------------------------

    /// Checks that `target` is storage that may be changed: a `var`, or a field or element of one.
    fn check_mutable_place(&mut self, target: &Expr, verb: &str) {
        if target.ty == Type::Error {
            return; // already reported
        }
        let mut root = target;
        let mut nested = false;
        loop {
            match &root.kind {
                // What a pointer leads to can always be changed.
                ExprKind::Index(base, _) if self.pointed(&base.ty).is_some() => return,
                ExprKind::Field(base, _, _) | ExprKind::Index(base, _) => {
                    root = base;
                    nested = true;
                }
                ExprKind::Paren(inner) => root = inner,
                _ => break,
            }
        }
        let ExprKind::Name(name, resolved) = &root.kind else {
            self.diags.error(target.span, format!("cannot {verb} this expression"));
            return;
        };
        let what = if nested { format!("part of `{name}`") } else { format!("`{name}`") };
        if let Resolved::Const(_) = resolved {
            self.diags.error(target.span, format!("cannot {verb} {what}: it is a constant"));
            return;
        }
        let base = self.lambdas.last().map_or(0, |l| l.base);
        let outside = self.scopes.iter().rposition(|s| s.contains_key(name)).is_some_and(|d| d < base);
        match self.lookup(name) {
            Some(Binding::Local { kind: LocalKind::Var | LocalKind::SelfVar | LocalKind::VarParam, .. }) => {
                if let (true, Some(place)) = (outside, place_of(target)) {
                    self.changes.push(Change { place, what: format!("cannot {verb} {what}"), span: target.span });
                }
            }
            Some(Binding::Local { kind: LocalKind::SelfValue, .. }) => self.diags.error_note(
                target.span,
                format!("cannot {verb} {what}: this method takes `self`, which is immutable"),
                "declare the method with `var self` to let it change the value",
            ),
            Some(Binding::Local { kind: LocalKind::Let, .. }) => self.diags.error_note(
                target.span,
                format!("cannot {verb} {what}: `{name}` was declared with `let`"),
                format!("declare it with `var {name}` to allow changes"),
            ),
            Some(Binding::Local { kind: LocalKind::Param, .. }) => self.diags.error_note(
                target.span,
                format!("cannot {verb} {what}: parameters are immutable"),
                format!("copy it first with `var {name} = {name}`, or declare it `var {name}: ...` to change the caller's value"),
            ),
            Some(Binding::Local { kind: LocalKind::LoopVar | LocalKind::MatchBind, .. }) => {
                self.diags.error(target.span, format!("cannot {verb} {what}: it is immutable"))
            }
            Some(Binding::Const(..)) | None => {}
        }
    }

    /// What a name in an expression stands for. A constant has its value then.
    fn known(&mut self, name: &str, span: Span) -> Option<Binding> {
        if !self.waiting.is_empty() && !self.scopes.iter().any(|s| s.contains_key(name)) {
            self.constant(&self.qualify(name), span);
        }
        self.lookup(name)
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b.clone());
            }
        }
        self.globals.get(&self.qualify(name)).map(|(v, t)| Binding::Const(v.clone(), t.clone()))
    }

    /// The id to use for the outer local `id` (found at scope depth `depth`): inside a closure,
    /// the closure's own copy of it. Nested closures pass the copy along.
    fn capture(&mut self, name: &str, id: usize, ty: &Type, depth: usize) -> usize {
        let mut id = id;
        for i in 0..self.lambdas.len() {
            if depth >= self.lambdas[i].base {
                continue;
            }
            if let Some(c) = self.lambdas[i].captures.iter().find(|c| c.outer == id) {
                id = c.inner;
                continue;
            }
            let inner = self.fresh_id();
            self.lambdas[i].captures.push(Capture { name: name.to_string(), outer: id, inner, ty: ty.clone() });
            self.look_copy(inner, id);
            id = inner;
        }
        id
    }

    /// Whether the current code may call the function `key`: names that start with `__` belong
    /// to the prelude.
    fn callable(&self, key: &str) -> bool {
        self.in_prelude || !(key.starts_with("__") && (self.prelude.contains(key) || intrinsics().iter().any(|(n, ..)| *n == key)))
    }

    /// `key` used as a value: a function value, if it names a function without `var self`.
    fn fn_value(&mut self, e: &mut Expr, key: &str) -> Option<Type> {
        let sig = self.fns.get(key).filter(|_| self.callable(key))?;
        let mut params = sig.params.clone();
        if sig.receiver == Receiver::Var {
            params[0] = Type::Var(Box::new(params[0].clone()));
        }
        let t = Type::Fn(params, Box::new(sig.ret.clone()));
        let external = self.externs.get(key);
        if external.is_some_and(|x| x.variadic) || external.is_some() && sig.params.iter().any(|p| matches!(p, Type::Fn(..))) {
            self.diags.error_note(
                e.span,
                format!("the C function `{}` cannot be used as a value", short(key)),
                "it takes a function or any number of arguments; write a function that calls it",
            );
            return Some(Type::Error);
        }
        e.kind = ExprKind::FnRef(key.to_string());
        Some(t)
    }

    /// Checks a closure. `hint` is the type expected, which gives parameter types and the result
    /// type when they are not written; parts of it that are `Error` are unknown.
    fn lambda(&mut self, l: &mut Lambda, span: Span, hint: Option<&Type>) -> Type {
        let want = match hint {
            Some(Type::Fn(ps, r)) => Some((ps.clone(), (**r).clone())),
            _ => None,
        };
        if let Some((ps, _)) = &want {
            if ps.len() != l.params.len() {
                self.diags.error(
                    span,
                    format!("this closure takes {}, but a function with {} is expected", plural(l.params.len(), "parameter"), ps.len()),
                );
                return Type::Error;
            }
        }
        let mut params = Vec::new();
        for (i, p) in l.params.iter().enumerate() {
            let given = want.as_ref().map(|(ps, _)| if let Type::Var(t) = &ps[i] { (**t).clone() } else { ps[i].clone() });
            let given = given.filter(|t| *t != Type::Error);
            let ty = match (&p.ty, given) {
                (Some(t), _) => self.resolve_type(t),
                (None, Some(t)) => t,
                (None, None) => {
                    if !self.diags.has_errors() {
                        if p.name.starts_with('\'') {
                            self.diags.error_note(
                                p.span,
                                "cannot tell the type of this closure parameter",
                                "write its type: `|(a, b): (Int, String)|`",
                            );
                        } else {
                            self.diags.error_note(
                                p.span,
                                format!("cannot tell the type of the closure parameter `{}`", p.name),
                                format!("write its type: `|{}: Int|`", p.name),
                            );
                        }
                    }
                    Type::Error
                }
            };
            if ty == Type::Void {
                self.diags.error(p.span, "a parameter cannot have type `Void`");
            }
            params.push(if p.var { Type::Var(Box::new(ty)) } else { ty });
        }
        let mut ret = match &l.ret {
            Some(t) => Some(self.resolve_type(t)),
            None => want.map(|(_, r)| r).filter(|r| *r != Type::Error),
        };

        let saved = (self.ret.take(), self.infer_ret.take(), std::mem::take(&mut self.loops), std::mem::take(&mut self.in_defer));
        self.lambdas.push(LambdaCtx { base: self.scopes.len(), captures: Vec::new() });
        self.scopes.push(HashMap::default());
        for (p, ty) in l.params.iter_mut().zip(&params) {
            p.id = self.fresh_id();
            let (ty, kind) = if let Type::Var(of) = ty { (&**of, LocalKind::VarParam) } else { (ty, LocalKind::Param) };
            let b = Binding::Local { id: p.id, ty: ty.clone(), kind };
            if self.look.is_some() {
                self.look_local(&p.name, p.span, &b);
            }
            if self.scopes.last_mut().unwrap().insert(p.name.clone(), b).is_some() {
                self.diags.error(p.span, format!("parameter `{}` is declared twice", p.name));
            }
        }
        if ret != Some(Type::Void) {
            promote_trailing(&mut l.body);
        }
        let last = match l.body.stmts.last() {
            // `|s| match s { ... }` where nothing is returned: the arms need no value.
            Some(Stmt::Expr(Expr { kind: ExprKind::Match { .. } | ExprKind::If { .. }, .. })) if ret == Some(Type::Void) => {
                let Some(Stmt::Expr(e)) = l.body.stmts.pop() else { unreachable!() };
                l.body.stmts.push(void_stmt(e));
                None
            }
            Some(Stmt::Expr(_)) => l.body.stmts.pop(),
            _ => None,
        };
        self.ret = Some(ret.clone().unwrap_or(Type::Error));
        if ret.is_none() {
            self.infer_ret = Some(None);
        }
        let mut diverges = self.block_stmts(&mut l.body);
        let returned = self.infer_ret.clone().flatten();
        if let Some(Stmt::Expr(mut e)) = last {
            let sp = e.span;
            let known = ret.clone().or_else(|| returned.clone());
            let t = match &known {
                Some(k) if *k != Type::Void => self.expr_expect(&mut e, k),
                _ => self.expr(&mut e),
            };
            match &known {
                Some(Type::Void) => {
                    // The value of a call may be ignored, as in a statement.
                    let call = matches!(e.kind, ExprKind::Call { .. } | ExprKind::CallValue { .. });
                    if !call && !matches!(t, Type::Void | Type::Never | Type::Error) {
                        self.diags.error(sp, format!("this closure must return nothing, but its body is a value of type `{}`", t.name()));
                    }
                    l.body.stmts.push(void_stmt(e));
                }
                Some(k) => {
                    if t != Type::Never {
                        self.mismatch(sp, k, &t);
                    }
                    l.body.stmts.push(Stmt::Return(Some(e), sp));
                }
                None if matches!(t, Type::Void | Type::Never) => {
                    ret = Some(Type::Void);
                    l.body.stmts.push(void_stmt(e));
                }
                None => {
                    ret = Some(t);
                    l.body.stmts.push(Stmt::Return(Some(e), sp));
                }
            }
            diverges = true;
        }
        let ret = ret.or(returned).unwrap_or(Type::Void);
        if !diverges && !matches!(ret, Type::Void | Type::Error) {
            let close = Span::new(l.body.span.hi.saturating_sub(1), l.body.span.hi);
            self.diags.error_note(
                close,
                format!("this closure may end without returning {}", article(&ret)),
                "end it with a value, or add a `return` on every path",
            );
        }
        self.scopes.pop();
        l.captures = self.lambdas.pop().unwrap().captures;
        (self.ret, self.infer_ret, self.loops, self.in_defer) = saved;
        Type::Fn(params, Box::new(ret))
    }

    /// Checks a call of a function value of type `ft`.
    fn call_value(&mut self, ft: &Type, callee_span: Span, args: &mut Vec<Expr>, span: Span) -> Type {
        let Type::Fn(params, ret) = ft else {
            for a in args.iter_mut() {
                self.surplus(a);
            }
            if *ft != Type::Error {
                self.diags.error(callee_span, format!("a value of type `{}` cannot be called", ft.name()));
            }
            return Type::Error;
        };
        let sig = FnSig { params: params.clone(), ret: (**ret).clone(), receiver: Receiver::None };
        self.call_user("", "this function", &sig, args, 0, span)
    }

    /// True if `e` is a bare name that refers to an enum type (not shadowed by a value).
    /// If `e` names a struct or enum type (`Shape`, or `geo.Shape` from an imported module) and
    /// not a value, returns the type's qualified key and how it was written.
    fn names_type(&self, e: &Expr) -> Option<(String, String)> {
        match &e.kind {
            ExprKind::Name(n, _) => {
                // `Self` in an `impl app.App` block stands for a name with a dot.
                let key = match n.split_once('.') {
                    Some((alias, rest)) => in_module(self.imports.get(alias)?, rest),
                    None => self.local_key(n),
                };
                let key = self.behind_alias(key);
                if self.lookup(n).is_none() && self.is_type(&key) {
                    return Some((key, n.clone()));
                }
            }
            ExprKind::Field(base, t, _) => {
                let (alias, m) = self.module_alias(base)?;
                let key = self.behind_alias(in_module(&m, t));
                if self.is_type(&key) {
                    return Some((key, format!("{alias}.{t}")));
                }
            }
            _ => {}
        }
        None
    }

    /// Whether the current module may use field `field` of struct `key`.
    fn field_visible(&self, key: &str, field: &str) -> bool {
        (self.owner.get(key).is_none_or(|m| *m == self.module) && !self.in_other_prelude(key))
            || !self.private_fields.contains(&format!("{key}.{field}"))
    }

    /// Names of the methods (with `self`) of a type, for error notes.
    fn method_names(&self, key: &str) -> Vec<String> {
        let base = self.inst_of.get(key).map_or(key, |(b, _)| b.as_str());
        let prefix = format!("{base}.");
        let generic = self.generics.iter().map(|(k, g)| (k, &g.sig));
        let mut v: Vec<String> = self
            .fns
            .iter()
            .chain(generic)
            .filter(|(k, s)| s.receiver != Receiver::None && k.strip_prefix(&prefix).is_some_and(|r| !r.contains('.') && !r.contains('<')))
            .map(|(k, _)| format!("`{}`", short(k)))
            .collect();
        v.sort();
        v
    }

    /// The type that `n` stands for in `n.name(...)`: a type parameter, the `Self` of a trait, or a built-in
    /// type with such a function.
    fn type_behind(&self, n: &str, name: &str) -> Option<Type> {
        if self.lookup(n).is_some() {
            return None;
        }
        if let Some(t) = self.subst.get(n) {
            return Some(t.clone());
        }
        if n == "Self" {
            return self.self_type.clone();
        }
        let given = self.fns.get(&format!("{n}.{name}")).is_some_and(|s| s.receiver == Receiver::None);
        Type::basic(n).filter(|_| given)
    }

    /// `T.name(args)`, where `T`, written as `shown`, stands for the type `t`.
    #[allow(clippy::too_many_arguments)]
    fn type_call(
        &mut self,
        e: &mut Expr,
        t: Type,
        shown: &str,
        shown_span: Span,
        name: &str,
        name_span: Span,
        mut args: Vec<Expr>,
        hint: Option<&Type>,
    ) -> Type {
        let span = e.span;
        let full = format!("{shown}.{name}");
        let (key, known) = match &t {
            Type::Error => (String::new(), Vec::new()),
            Type::Param(p) => {
                let bounds = self.param_bounds.get(p).cloned().unwrap_or_default();
                let from = bounds.iter().find(|tk| self.traits.get(*tk).is_some_and(|t| t.methods.iter().any(|m| m.name == name)));
                (from.map_or(String::new(), |tk| format!("trait:{tk}.{name}")), vec![t.clone()])
            }
            Type::Array(of) => (format!("Array.{name}"), vec![(**of).clone()]),
            Type::Struct(k) | Type::Enum(k) => {
                let (base, args) = self.inst_of.get(k).cloned().unwrap_or((k.clone(), Vec::new()));
                (format!("{base}.{name}"), args)
            }
            t => (format!("{}.{name}", t.name()), Vec::new()),
        };
        let generic = self.generics.get(&key).map(|g| (g.sig.clone(), g.tparams.clone()));
        let sig = generic.as_ref().map(|g| g.0.clone()).or_else(|| self.fns.get(&key).cloned());
        let Some(sig) = sig.filter(|s| s.receiver == Receiver::None) else {
            let is_method = self.fns.get(&key).or(generic.as_ref().map(|g| &g.0)).is_some();
            for a in args.iter_mut() {
                self.surplus(a);
            }
            if is_method {
                self.diags.error_note(
                    name_span,
                    format!("`{full}` is a method, so it needs a value"),
                    format!("call it on a `{shown}`: `value.{name}(...)`"),
                );
            } else if t != Type::Error {
                self.diags.error_note(shown_span.to(name_span), format!("`{shown}` has no function `{name}`"), "a type parameter has the functions of the traits it is bound by");
            }
            return Type::Error;
        };
        e.kind = ExprKind::Call { callee: key.clone(), callee_span: name_span, args };
        let ExprKind::Call { callee, args, .. } = &mut e.kind else { unreachable!() };
        match generic {
            Some((_, tparams)) => {
                self.preset = tparams.into_iter().zip(known).collect();
                let (t, inst) = self.generic_call(&key, &full, args, 0, span, hint);
                *callee = inst.unwrap_or(key);
                t
            }
            None => self.call_user(&key, &full, &sig, args, 0, span),
        }
    }

    /// Rewrites `recv.name(args)` into what it means, then checks it. See `ExprKind::MethodCall`.
    fn method_call(&mut self, e: &mut Expr, hint: Option<&Type>) -> Type {
        let span = e.span;
        let ExprKind::MethodCall { recv, name, name_span, args } = &mut e.kind else { unreachable!() };
        let (name, name_span) = (name.clone(), *name_span);

        // `T.f(...)`: a function that a trait gives to the type that `T` stands for.
        if let ExprKind::Name(n, _) = &recv.kind {
            let (n, rspan) = (n.clone(), recv.span);
            self.look_want_behind(&n, name_span);
            if let Some(t) = self.type_behind(&n, &name) {
                if self.look.is_some() {
                    match &t {
                        _ if self.subst.contains_key(&n) => self.look_tparam(rspan, &n),
                        Type::Struct(k) | Type::Enum(k) => self.look_item(rspan, "type", &k.clone()), // `Self`
                        _ => {}
                    }
                }
                let args = std::mem::take(args);
                return self.type_call(e, t, &n, rspan, &name, name_span, args, hint);
            }
        }

        // `Type.f(...)`: enum construction, or an associated function.
        let string = matches!(&recv.kind, ExprKind::Name(n, _) if n == "String").then(|| ("String".to_string(), "String".to_string()));
        if let Some((key, shown)) = string.or_else(|| self.names_type(recv)) {
            if self.look.is_some() {
                self.look_names(recv, &key);
                if self.wanted(name_span) {
                    self.offer_type(&key);
                }
            }
            self.check_visible(&key, &shown, recv.span);
            let is_variant = self.enums.get(&key).is_some_and(|en| en.variants.iter().any(|(v, _)| *v == name))
                || matches!(self.templates.get(&key).map(|t| &t.decl),
                    Some(TemplateDecl::Enum(d)) if d.variants.iter().any(|v| v.name == name));
            let fkey = format!("{key}.{name}");
            let is_enum = self.enums.contains_key(&key) || self.enum_template(&key);
            if is_variant || (is_enum && !self.fns.contains_key(&fkey) && !self.generics.contains_key(&fkey)) {
                let mut args = std::mem::take(args);
                return self.construct_variant(e, key, name, name_span, &mut args, true, None, hint);
            }
            if self.generics.get(&fkey).is_some_and(|g| g.sig.receiver == Receiver::None) {
                self.check_visible(&fkey, &format!("{shown}.{name}"), name_span);
                let args = std::mem::take(args);
                e.kind = ExprKind::Call { callee: fkey.clone(), callee_span: name_span, args };
                let ExprKind::Call { callee, args, .. } = &mut e.kind else { unreachable!() };
                let (t, inst) = self.generic_call(&fkey, &format!("{shown}.{name}"), args, 0, span, hint);
                *callee = inst.unwrap_or(fkey);
                return t;
            }
            let fsig = self.fns.get(&fkey).cloned().or_else(|| self.generics.get(&fkey).map(|g| g.sig.clone()));
            return match fsig {
                Some(sig) if sig.receiver == Receiver::None => {
                    self.check_visible(&fkey, &format!("{shown}.{name}"), name_span);
                    let args = std::mem::take(args);
                    e.kind = ExprKind::Call { callee: fkey.clone(), callee_span: name_span, args };
                    let ExprKind::Call { args, .. } = &mut e.kind else { unreachable!() };
                    self.call_user(&fkey, &format!("{shown}.{name}"), &sig, args, 0, span)
                }
                Some(_) => {
                    for a in args.iter_mut() {
                        self.surplus(a);
                    }
                    self.diags.error_note(
                        name_span,
                        format!("`{shown}.{name}` is a method, so it needs a value"),
                        format!("call it on a `{shown}`: `value.{name}(...)`"),
                    );
                    Type::Error
                }
                None => {
                    for a in args.iter_mut() {
                        self.surplus(a);
                    }
                    self.diags.error(name_span, format!("`{shown}` has no function `{name}`"));
                    Type::Error
                }
            };
        }

        // `module.f(...)`: a function of an imported module.
        if let Some((alias, m)) = self.module_alias(recv) {
            if self.look.is_some() {
                self.look_item(recv.span, "module", &m);
                if self.wanted(name_span) {
                    self.offer_module(&m);
                }
            }
            let fkey = in_module(&m, &name);
            let shown = format!("{alias}.{name}");
            if self.generics.get(&fkey).is_some_and(|g| g.sig.receiver == Receiver::None) {
                self.check_visible(&fkey, &shown, name_span);
                let args = std::mem::take(args);
                e.kind = ExprKind::Call { callee: fkey.clone(), callee_span: name_span, args };
                let ExprKind::Call { callee, args, .. } = &mut e.kind else { unreachable!() };
                let (t, inst) = self.generic_call(&fkey, &shown, args, 0, span, hint);
                *callee = inst.unwrap_or(fkey);
                return t;
            }
            let sig = self.fns.get(&fkey).cloned().filter(|s| s.receiver == Receiver::None);
            let Some(sig) = sig else {
                for a in args.iter_mut() {
                    self.surplus(a);
                }
                let tkey = in_module(&m, &name);
                if self.structs.contains_key(&tkey) {
                    self.diags.error_note(name_span, format!("`{shown}` is a struct, not a function"), format!("create one with `{shown} {{ field: value }}`"));
                } else {
                    self.diags.error(name_span, format!("module `{alias}` has no function `{name}`"));
                }
                return Type::Error;
            };
            self.check_visible(&fkey, &shown, name_span);
            let args = std::mem::take(args);
            e.kind = ExprKind::Call { callee: fkey.clone(), callee_span: name_span, args };
            let ExprKind::Call { args, .. } = &mut e.kind else { unreachable!() };
            return self.call_user(&fkey, &shown, &sig, args, 0, span);
        }

        // `value.m(...)`: a method of the value's type.
        let rt = match self.checked.take() {
            Some(t) => t,
            None => self.expr(recv),
        };
        if self.wanted(name_span) {
            self.offer_members(&rt);
        }
        let builtin =
            matches!((&rt, name.as_str()), (Type::Array(_), "push" | "pop" | "len") | (Type::String, "len"));
        if builtin {
            let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
            let mut all = vec![recv];
            all.append(args);
            e.kind = ExprKind::Call { callee: name.clone(), callee_span: name_span, args: all };
            let ExprKind::Call { args, .. } = &mut e.kind else { unreachable!() };
            return self.call_type(&name, name_span, args, Some(rt), span);
        }
        // `unwrap` and the like of a `Result` without a value.
        let option = self.base_of(&rt).is_some_and(|(b, _)| b == "Option");
        if self.is_void_result(&rt) && (matches!(name.as_str(), "unwrap" | "expect") || (name == "map_err" && !option)) {
            let key = format!("__void_{}{name}", if option { "option_" } else { "" });
            let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
            let mut all = vec![recv];
            all.append(args);
            e.kind = ExprKind::Call { callee: key.clone(), callee_span: name_span, args: all };
            let ExprKind::Call { callee, args, .. } = &mut e.kind else { unreachable!() };
            if let Some(sig) = self.fns.get(&key).cloned() {
                return self.call_user(&name, &name, &sig, args, 1, span);
            }
            let (t, inst) = self.generic_call(&key, &name, args, 1, span, hint);
            *callee = inst.unwrap_or(key);
            return t;
        }
        // `a.wrapping_add(b)` of the integer types.
        if rt.is_int() && matches!(name.as_str(), "wrapping_add" | "wrapping_sub" | "wrapping_mul") {
            let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
            let mut all = vec![recv];
            all.append(args);
            let sig = FnSig { params: vec![rt.clone(), rt.clone()], ret: rt, receiver: Receiver::Value };
            let t = self.call_user(&name, &name, &sig, &mut all, 1, span);
            e.kind = ExprKind::Call { callee: format!("__{name}"), callee_span: name_span, args: all };
            return t;
        }
        if let Type::Param(p) = &rt {
            let p = p.clone();
            let t = self.param_method(&p, recv, &name, name_span, args, span, hint);
            let args = std::mem::take(args);
            e.kind = ExprKind::Call { callee: name, callee_span: name_span, args };
            return t;
        }
        let key = match &rt {
            Type::Struct(k) | Type::Enum(k) => k.clone(),
            Type::Dyn(k) if self.fns.contains_key(&format!("{k}.{name}")) => k.clone(),
            // Methods of the built-in types are in the prelude.
            Type::Array(_) if self.generics.contains_key(&format!("Array.{name}")) => "Array".to_string(),
            Type::String | Type::Int | Type::Sized(_) | Type::Float | Type::Float32 | Type::Bool
                if self.fns.contains_key(&format!("{}.{name}", rt.name())) || self.generics.contains_key(&format!("{}.{name}", rt.name())) =>
            {
                rt.name()
            }
            Type::Error => {
                for a in args.iter_mut() {
                    self.surplus(a);
                }
                return Type::Error;
            }
            t => {
                for a in args.iter_mut() {
                    self.surplus(a);
                }
                let note = match (t, name.as_str()) {
                    (Type::Array(_), "length" | "count" | "size") | (Type::String, "length" | "count" | "size") => {
                        Some("use `len()`".to_string())
                    }
                    (Type::Array(_), _) => {
                        Some(format!("arrays have the methods: `len`, `pop`, `push`, {}", self.method_names("Array").join(", ")))
                    }
                    (Type::String, _) => Some(format!("strings have the methods: `len`, {}", self.method_names("String").join(", "))),
                    (Type::Dyn(k), _) => {
                        let known = std::iter::once(k).chain(&self.traits[k].supers).any(|s| self.traits[s].methods.iter().any(|m| m.name == name));
                        Some(if known {
                            format!("`{name}` has type parameters or uses `Self`, so the type of the value must be known: use `fn f<T: {k}>(x: T)`")
                        } else {
                            format!("the methods of the trait `{k}` are: {}", self.method_names(k).join(", "))
                        })
                    }
                    _ => None,
                };
                let msg = format!("`{}` has no method `{name}`", t.name());
                match note {
                    Some(n) => self.diags.error_note(name_span, msg, n),
                    None => self.diags.error(name_span, msg),
                }
                return Type::Error;
            }
        };
        let fkey = format!("{key}.{name}");
        // A method of a generic type: `Box<Int>.get` is an instance of `Box.get`.
        if let Some((base, _)) = self.inst_of.get(&key).cloned() {
            let gkey = format!("{base}.{name}");
            if let Some(g) = self.generics.get(&gkey).cloned().filter(|g| g.sig.receiver != Receiver::None) {
                self.check_visible(&gkey, &format!("{key}.{name}"), name_span);
                if g.sig.receiver == Receiver::Var {
                    self.check_mutable_place(recv, &format!("call `{name}` (a `var self` method) on"));
                }
                let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
                let mut all = vec![recv];
                all.append(args);
                e.kind = ExprKind::Call { callee: gkey.clone(), callee_span: name_span, args: all };
                let ExprKind::Call { callee, args, .. } = &mut e.kind else { unreachable!() };
                let (t, inst) = self.generic_call(&gkey, &name, args, 1, span, hint);
                *callee = inst.unwrap_or(gkey);
                return t;
            }
        }
        if let Some(g) = self.generics.get(&fkey).cloned().filter(|g| g.sig.receiver != Receiver::None) {
            self.check_visible(&fkey, &format!("{key}.{name}"), name_span);
            if g.sig.receiver == Receiver::Var {
                self.check_mutable_place(recv, &format!("call `{name}` (a `var self` method) on"));
            }
            let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
            let mut all = vec![recv];
            all.append(args);
            e.kind = ExprKind::Call { callee: fkey.clone(), callee_span: name_span, args: all };
            let ExprKind::Call { callee, args, .. } = &mut e.kind else { unreachable!() };
            let (t, inst) = self.generic_call(&fkey, &name, args, 1, span, hint);
            *callee = inst.unwrap_or(fkey);
            return t;
        }
        let field = self.structs.get(&key).and_then(|s| s.fields.iter().find(|(f, _)| *f == name)).map(|(_, t)| t.clone());
        let Some(sig) = self.fns.get(&fkey).cloned().filter(|s| s.receiver != Receiver::None) else {
            // `button.on_click(x)`: a field that holds a function.
            if let Some(ft @ Type::Fn(..)) = field {
                if !self.field_visible(&key, &name) {
                    self.diags.error_note(
                        name_span,
                        format!("field `{name}` of `{key}` is private to its module"),
                        "mark the field `pub`, or use a method of the type",
                    );
                }
                if self.look.is_some() {
                    self.look_item(name_span, "field", &format!("{key}.{name}"));
                }
                let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
                let fspan = recv.span.to(name_span);
                let mut callee = Expr::new(ExprKind::Field(Box::new(recv), name.clone(), name_span), fspan);
                callee.ty = ft.clone();
                let mut args = std::mem::take(args);
                let t = self.call_value(&ft, name_span, &mut args, span);
                e.kind = ExprKind::CallValue { callee: Box::new(callee), args };
                return t;
            }
            for a in args.iter_mut() {
                self.surplus(a);
            }
            if field.is_some() {
                self.diags.error_note(name_span, format!("`{name}` is a field of `{key}`, not a method"), format!("read it without parentheses: `.{name}`"));
            } else if self.fns.contains_key(&fkey) {
                self.diags.error_note(
                    name_span,
                    format!("`{key}.{name}` has no `self`, so it is called on the type"),
                    format!("write `{}.{name}(...)`", short(&key)),
                );
            } else {
                let methods = self.method_names(&key);
                let msg = format!("`{key}` has no method `{name}`");
                if methods.is_empty() {
                    self.diags.error(name_span, msg);
                } else {
                    self.diags.error_note(name_span, msg, format!("its methods are: {}", methods.join(", ")));
                }
            }
            return Type::Error;
        };
        self.check_visible(&fkey, &format!("{key}.{name}"), name_span);
        if sig.receiver == Receiver::Var {
            self.check_mutable_place(recv, &format!("call `{name}` (a `var self` method) on"));
        }
        let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
        let mut all = vec![recv];
        all.append(args);
        e.kind = ExprKind::Call { callee: fkey.clone(), callee_span: name_span, args: all };
        let ExprKind::Call { args, .. } = &mut e.kind else { unreachable!() };
        self.call_user(&fkey, &name, &sig, args, 1, span)
    }

    /// The type of a `match` or `if` used as a value, from its branches.
    fn branch_type(&mut self, found: Option<Type>, span: Span, what: &str) -> Type {
        match found {
            Some(t) => t,
            None => {
                if !self.diags.has_errors() {
                    self.diags.error(span, format!("this `{what}` never produces a value: every branch leaves it"));
                }
                Type::Error
            }
        }
    }

    /// `alias.name` used as a value: a constant of an imported module.
    fn module_member(&mut self, e: &mut Expr, alias: &str, m: &str, name: &str, span: Span) -> Type {
        let key = in_module(m, name);
        let shown = format!("{alias}.{name}");
        self.constant(&key, span);
        if let Some((v, t)) = self.globals.get(&key).cloned() {
            self.check_visible(&key, &shown, span);
            if self.look.is_some() {
                self.look_item(span, "const", &key);
            }
            e.kind = ExprKind::Name(name.to_string(), Resolved::Const(v));
            return t;
        }
        let whole = e.span;
        if let Some(t) = self.fn_value(e, &key) {
            self.check_visible(&key, &shown, span);
            if self.look.is_some() {
                self.look_item(span, "fn", &key);
                self.look_skip(whole);
            }
            return t;
        }
        if self.generics.contains_key(&key) {
            self.diags.error_note(
                e.span,
                format!("the generic function `{shown}` cannot be used as a value"),
                format!("wrap it in a closure: `|x| {shown}(x)`"),
            );
        } else if self.enums.contains_key(&key) {
            self.diags.error_note(e.span, format!("`{shown}` is a type, not a value"), format!("write a variant: `{shown}.Variant`"));
        } else {
            self.diags.error(span, format!("module `{alias}` has no item `{name}`"));
        }
        Type::Error
    }

    /// Checks a call of the user function or method `key` (shown as `shown` in errors). The
    /// first `skip` arguments (the receiver) are already checked.
    fn call_user(&mut self, key: &str, shown: &str, sig: &FnSig, args: &mut Vec<Expr>, skip: usize, span: Span) -> Type {
        if !self.fit_args(key, shown, args, skip, span) {
            return sig.ret.clone();
        }
        let external = self.externs.get(key).cloned();
        for (i, a) in args.iter_mut().enumerate().skip(skip) {
            let t = match sig.params.get(i) {
                Some(p) if self.var_argument(a, p, shown) => a.ty.clone(),
                Some(p) => self.expr_expect(a, p),
                None => self.surplus(a),
            };
            if let Some(p) = sig.params.get(i) {
                self.mismatch(a.span, p, &t);
                if external.is_some() && matches!(p, Type::Fn(..)) && t != Type::Error {
                    self.check_callback(a);
                }
            } else if external.as_ref().is_some_and(|x| x.variadic) && !self.is_c_text(&t) && !self.satisfies(&t, "Native") {
                self.not_native(&t, a.span, "an argument of a C function");
            }
        }
        if external.is_some_and(|x| x.variadic) && args.len() >= sig.params.len() {
            return sig.ret.clone();
        }
        if args.len() != sig.params.len() {
            self.arity_error(shown, sig.params.len() - skip, args.len() - skip, span);
        }
        self.check_overlaps(args, sig.receiver);
        sig.ret.clone()
    }

    /// Checks an argument that no parameter takes.
    fn surplus(&mut self, a: &mut Expr) -> Type {
        match &mut a.kind {
            ExprKind::VarArg(place) => self.expr(place),
            _ => self.expr(a),
        }
    }

    /// Checks the argument `a` if it or its parameter, of type `p`, has a `var`; says whether.
    fn var_argument(&mut self, a: &mut Expr, p: &Type, shown: &str) -> bool {
        let wanted = matches!(p, Type::Var(_));
        let shown = if shown == "this function" { shown.to_string() } else { format!("`{shown}`") };
        let span = a.span;
        if let ExprKind::VarArg(place) = &mut a.kind {
            let t = self.expr(place);
            if wanted {
                self.check_mutable_place(place, "change");
                a.ty = if t == Type::Error { t } else { Type::Var(Box::new(t)) };
            } else {
                a.ty = Type::Error;
                if *p != Type::Error {
                    self.diags.error_note(span, format!("{shown} does not change this argument"), "leave out the `var`: it is for parameters that are declared with it");
                }
            }
            return true;
        }
        if wanted {
            self.expr(a);
            a.ty = Type::Error;
            self.diags.error_note(span, format!("{shown} can change this argument"), "write `var` before it, so that the call shows it");
        }
        wanted
    }

    /// Reports two arguments of one call that can change the same place: the function would see
    /// the changes through one of them in the other.
    fn check_overlaps(&mut self, args: &[Expr], receiver: Receiver) {
        let mut seen: Vec<Place> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let e = match &a.kind {
                ExprKind::VarArg(e) => e,
                _ if i == 0 && receiver == Receiver::Var => a,
                _ => continue,
            };
            let Some(place) = place_of(e) else { continue };
            if seen.iter().any(|p| p.overlaps(&place)) {
                self.diags.error_note(
                    a.span,
                    format!("this call can already change `{}`, or a part of it, through another argument", place.name),
                    "give each place once; two elements of one array count as the same place, so take one out first",
                );
                return;
            }
            seen.push(place);
        }
    }

    /// Reports an argument that C cannot call: a C function value is only an address, so it has no
    /// room for what a closure captures.
    fn check_callback(&mut self, a: &Expr) {
        match &bare(a).kind {
            ExprKind::FnRef(_) => {}
            ExprKind::Lambda(l) if l.captures.is_empty() => {}
            ExprKind::Lambda(l) => {
                let names: Vec<String> = l.captures.iter().map(|c| format!("`{}`", c.name)).collect();
                self.diags.error_note(
                    a.span,
                    format!("C cannot call a closure that uses variables from outside it (here {})", names.join(", ")),
                    "give it what it needs through a pointer, which most C libraries pass on to the function",
                );
            }
            _ => self.diags.error_note(a.span, "C can only call a function that is known here", "write the name of a function, or a closure"),
        }
    }

    // ---- expressions ------------------------------------------------------

    /// Checks `e` where a value of type `expected` is wanted, so `[]` gets an element type.
    fn expr_expect(&mut self, e: &mut Expr, expected: &Type) -> Type {
        if let (ExprKind::ArrayLit(items), Type::Array(elem)) = (&mut e.kind, expected) {
            for it in items.iter_mut() {
                let t = self.expr_expect(it, elem);
                self.mismatch(it.span, elem, &t);
            }
            e.ty = expected.clone();
            self.note(expected);
            return expected.clone();
        }
        if let (ExprKind::ArrayFill(..), Type::Array(elem)) = (&e.kind, expected) {
            e.ty = self.filled(e, Some(elem));
            return e.ty.clone();
        }
        self.expr_hint(e, Some(expected))
    }

    /// `[value; count]`, which becomes a call. Its elements are of type `elem`, or if nothing is expected of that of the value.
    fn filled(&mut self, e: &mut Expr, elem: Option<&Type>) -> Type {
        let span = e.span;
        let ExprKind::ArrayFill(value, count) = std::mem::replace(&mut e.kind, ExprKind::Error) else { unreachable!("asked before") };
        let (mut value, mut count) = (*value, *count);
        let of = match elem {
            Some(t) => {
                let found = self.expr_expect(&mut value, t);
                self.mismatch(value.span, t, &found);
                if found == Type::Never { Type::Error } else { t.clone() }
            }
            None => match self.expr(&mut value) {
                Type::Never => {
                    self.mismatch(value.span, &Type::Error, &Type::Never);
                    Type::Error
                }
                Type::Void => {
                    self.diags.error(value.span, "an array cannot hold `Void`");
                    Type::Error
                }
                t => t,
            },
        };
        let found = self.expr_expect(&mut count, &Type::Int);
        self.mismatch(count.span, &Type::Int, &found);
        if of == Type::Error {
            return Type::Error;
        }
        let ty = Type::Array(Box::new(of.clone()));
        self.note(&ty);
        let key = "__array_filled";
        let callee = if self.is_concrete(&of) { self.instantiate_fn(key, vec![of], span) } else { Some(key.to_string()) };
        let Some(callee) = callee else { return Type::Error };
        e.kind = ExprKind::Call { callee, callee_span: span, args: vec![value, count] };
        ty
    }

    fn expr(&mut self, e: &mut Expr) -> Type {
        self.expr_hint(e, None)
    }

    /// Checks `e`; `hint` is the type the context expects, used to infer type arguments
    /// (`let x: Option<Int> = None`). It does not report a mismatch: the caller does.
    fn expr_hint(&mut self, e: &mut Expr, hint: Option<&Type>) -> Type {
        if self.look.is_some() {
            self.look_want(e);
        }
        let t = self.expr_inner(e, hint);
        self.note(&t);
        e.ty = t.clone();
        if self.look.is_some() {
            self.look_expr(e);
        }
        if let Some(Type::Dyn(k)) = hint {
            if t != Type::Dyn(k.clone()) {
                return self.make_trait_value(e, k).unwrap_or(t);
            }
        }
        t
    }

    /// The enum (`Option` or `Result`) of a prelude variant written without its enum name:
    /// `Some(x)`, `None`, `Ok(x)`, `Err(e)`.
    fn prelude_variant(&self, name: &str) -> Option<String> {
        let en = match name {
            "Some" | "None" => "Option",
            "Ok" | "Err" => "Result",
            _ => return None,
        };
        let q = self.qualify(name);
        let shadowed = !self.in_prelude && (self.fns.contains_key(&q) || self.generics.contains_key(&q) || self.lookup(name).is_some());
        (!shadowed && self.prelude.contains(en) && self.templates.contains_key(en)).then(|| en.to_string())
    }

    fn expr_inner(&mut self, e: &mut Expr, hint: Option<&Type>) -> Type {
        let span = e.span;
        if matches!(e.kind, ExprKind::MethodCall { .. }) {
            return self.method_call(e, hint);
        }
        if matches!(e.kind, ExprKind::Try(_)) {
            return self.try_expr(e, hint);
        }
        // `None`, `Some(x)`, `Ok(x)`, `Err(e)`: prelude variants.
        if let ExprKind::Name(n, _) = &e.kind {
            if let Some(en) = self.prelude_variant(n) {
                let n = n.clone();
                return self.construct_variant(e, en, n, span, &mut Vec::new(), false, None, hint);
            }
        }
        if let ExprKind::Named(..) = &e.kind {
            self.diags.error(span, "only a function or method called by its name takes named arguments");
            return Type::Error;
        }
        if let ExprKind::Call { callee, callee_span, args } = &mut e.kind {
            // The value of an argument that was left out (see `fit_args`).
            if callee.contains("'default_") {
                let key = callee.clone();
                if let Some(sig) = self.fns.get(&key) {
                    return sig.ret.clone();
                }
                if self.generics.contains_key(&key) {
                    let (t, inst) = self.generic_call(&key, "the default value", args, 0, span, hint);
                    *callee = inst.unwrap_or(key);
                    return t;
                }
            }
            if let Some(en) = self.prelude_variant(callee) {
                let (n, sp) = (callee.clone(), *callee_span);
                let mut args = std::mem::take(args);
                return self.construct_variant(e, en, n, sp, &mut args, true, None, hint);
            }
            // A local or a constant that holds a function.
            if self.lookup(callee).is_some() {
                self.constant(&self.qualify(callee), *callee_span);
            }
            if let Some(Binding::Local { ty: Type::Fn(..), .. } | Binding::Const(_, Type::Fn(..))) = self.lookup(callee) {
                let name = Expr::new(ExprKind::Name(callee.clone(), Resolved::Unresolved), *callee_span);
                let args = std::mem::take(args);
                e.kind = ExprKind::CallValue { callee: Box::new(name), args };
                return self.expr_inner(e, hint);
            }
            if !self.callable(callee) {
                self.diags.error(*callee_span, format!("undefined function `{callee}`"));
                e.kind = ExprKind::Error;
                return Type::Error;
            }
            // A generic function of this module, or of the prelude.
            let key = self.local_key(callee);
            if self.generics.get(&key).is_some_and(|g| g.sig.receiver == Receiver::None) && self.lookup(callee).is_none() {
                let shown = callee.clone();
                let (t, inst) = self.generic_call(&key, &shown, args, 0, span, hint);
                *callee = inst.unwrap_or(key);
                return t;
            }
        }
        // `Type.Variant` (an enum value without values) and `module.item`.
        if let ExprKind::Field(base, v, vsp) = &e.kind {
            let (v, vsp) = (v.clone(), *vsp);
            if let ExprKind::Name(n, _) = &base.kind {
                self.look_want_behind(n, vsp);
            }
            if let Some((key, shown)) = self.names_type(base) {
                if self.look.is_some() {
                    self.look_names(base, &key);
                    if self.wanted(vsp) {
                        self.offer_type(&key);
                    }
                }
                self.check_visible(&key, &shown, base.span);
                // `Point.new` or `Point.area`: a function of the type, as a value.
                let fkey = format!("{key}.{v}");
                if let Some(t) = self.fn_value(e, &fkey) {
                    self.check_visible(&fkey, &format!("{shown}.{v}"), vsp);
                    if self.look.is_some() {
                        self.look_item(vsp, "fn", &fkey);
                        self.look_skip(span);
                    }
                    return t;
                }
                if self.enums.contains_key(&key) || self.enum_template(&key) {
                    return self.construct_variant(e, key, v, vsp, &mut Vec::new(), false, None, hint);
                }
                self.diags.error_note(
                    span,
                    format!("`{shown}` is a struct type, not a value"),
                    format!("create one with `{shown} {{ ... }}`, or call a function with `{shown}.{v}(...)`"),
                );
                return Type::Error;
            }
            if let Some((alias, m)) = self.module_alias(base) {
                if self.look.is_some() {
                    self.look_item(base.span, "module", &m);
                    if self.wanted(vsp) {
                        self.offer_module(&m);
                    }
                }
                return self.module_member(e, &alias, &m, &v, vsp);
            }
        }
        // `Shape.Rect { w: 1.0, h: 2.0 }`.
        if let ExprKind::StructLit { name, fields } = &mut e.kind {
            if self.look.is_some() {
                self.look_want_fields(name, fields);
            }
            let path = name.clone();
            if let Some((key, v)) = self.variant_path(&path, span) {
                let fields = std::mem::take(fields);
                let names: Vec<(String, Span)> = fields.iter().map(|(f, sp, _)| (f.clone(), *sp)).collect();
                let mut args: Vec<Expr> = fields.into_iter().map(|(_, _, v)| v).collect();
                return self.construct_variant(e, key, v, self.look_variant(span, &path), &mut args, true, Some(&names), hint);
            }
        }
        if let ExprKind::ArrayFill(..) = e.kind {
            return self.filled(e, None);
        }
        // `(a, b)`.
        if let ExprKind::Tuple(items) = &mut e.kind {
            let mut items = std::mem::take(items);
            let want: Vec<Type> = match hint {
                Some(h) if self.is_tuple(h) => self.base_of(h).map(|(_, a)| a).unwrap_or_default(),
                _ => Vec::new(),
            };
            let mut tys = Vec::new();
            for (i, it) in items.iter_mut().enumerate() {
                let t = match want.get(i).filter(|_| want.len() > i) {
                    Some(w) => self.expr_expect(it, w),
                    None => self.expr(it),
                };
                if t == Type::Void {
                    self.diags.error(it.span, "a tuple cannot hold `Void`");
                } else if t == Type::Never {
                    self.mismatch(it.span, &Type::Error, &t);
                }
                tys.push(if matches!(t, Type::Void | Type::Never) { Type::Error } else { t });
            }
            self.tuple_at = span;
            let ty = self.tuple_type(tys);
            if let Type::Struct(name) = &ty {
                let fields = items.into_iter().enumerate().map(|(i, v)| (i.to_string(), v.span, v)).collect();
                e.kind = ExprKind::StructLit { name: name.clone(), fields };
            }
            return ty;
        }
        match &mut e.kind {
            ExprKind::Int(v) => {
                let v = *v as i128;
                self.int_literal(v, span, hint)
            }
            ExprKind::Float(_) => hint.filter(|h| **h == Type::Float32).cloned().unwrap_or(Type::Float),
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::Str(parts) => {
                for p in parts.iter_mut() {
                    if let InterpPart::Expr(x) = p {
                        self.text_part(x);
                    }
                }
                Type::String
            }
            ExprKind::Name(name, resolved) => match self.known(name, e.span) {
                Some(Binding::Local { id, .. }) if self.const_from.is_some_and(|from| id < from) => {
                    self.diags.error(e.span, format!("`{name}` is not a constant, so it cannot be used in a `const`"));
                    Type::Error
                }
                Some(Binding::Local { id, ty, .. }) => {
                    let depth = self.scopes.iter().rposition(|s| s.contains_key(name.as_str())).unwrap_or(0);
                    *resolved = Resolved::Local(self.capture(name, id, &ty, depth));
                    ty
                }
                Some(Binding::Const(v, ty)) => {
                    *resolved = Resolved::Const(v);
                    ty
                }
                // A part of `(a, b) = value` that the value does not have: already reported.
                None if name.starts_with("'set") => Type::Error,
                None => {
                    let name = name.clone();
                    let fkey = self.local_key(&name);
                    if let Some(t) = self.fn_value(e, &fkey) {
                        return t;
                    }
                    let key = self.qualify(&name);
                    if name == "self" {
                        self.diags.error_note(
                            span,
                            "`self` is only available in methods",
                            "methods are declared in `impl TypeName { fn name(self) { ... } }`",
                        );
                    } else if self.imports.contains_key(&name) {
                        self.diags.error_note(span, format!("`{name}` is a module, not a value"), format!("use one of its items: `{name}.item`"));
                    } else if self.generics.contains_key(&key) || BUILTINS.contains(&name.as_str()) {
                        let what = if BUILTINS.contains(&name.as_str()) { "built-in" } else { "generic" };
                        self.diags.error_note(
                            span,
                            format!("the {what} function `{name}` cannot be used as a value"),
                            format!("call it, or wrap it in a closure: `|x| {name}(x)`"),
                        );
                    } else if self.ret.is_some() && self.script_names.contains(&name) {
                        self.diags.error_note(
                            span,
                            format!("undefined name `{name}`"),
                            "top-level `let`/`var` belong to the script body and are not visible in functions; use `const` or pass it as a parameter",
                        );
                    } else if self.structs.contains_key(&key) {
                        self.diags.error_note(span, format!("`{name}` is a type, not a value"), format!("create one with `{name} {{ ... }}`"));
                    } else if self.enums.contains_key(&key) {
                        self.diags.error_note(span, format!("`{name}` is a type, not a value"), format!("write a variant: `{name}.Variant`"));
                    } else {
                        self.diags.error(span, format!("undefined name `{name}`"));
                    }
                    Type::Error
                }
            },
            ExprKind::Paren(inner) => self.expr_hint(inner, hint),
            ExprKind::Lambda(l) => self.lambda(l, span, hint),
            ExprKind::FnRef(key) => {
                let sig = &self.fns[key.as_str()];
                Type::Fn(sig.params.clone(), Box::new(sig.ret.clone()))
            }
            ExprKind::CallValue { callee, args } => {
                let ft = self.expr(callee);
                self.call_value(&ft, callee.span, args, span)
            }
            ExprKind::Unary(op, inner) => {
                // `-9223372036854775808` is a valid literal.
                if *op == UnOp::Neg {
                    if let ExprKind::Int(v) = inner.kind {
                        inner.ty = self.int_literal(-(v as i128), span, hint);
                        return inner.ty.clone();
                    }
                }
                let t = self.expr_hint(inner, hint.filter(|_| is_int_literal(inner) || is_float_literal(inner)));
                let ok = match op {
                    UnOp::Neg => matches!(t, Type::Int | Type::Float | Type::Float32 | Type::Sized(Width { signed: true, .. })),
                    UnOp::Not => t == Type::Bool,
                    UnOp::BitNot => t.is_int(),
                };
                if t == Type::Error {
                    return Type::Error;
                }
                if !ok {
                    let sym = match op {
                        UnOp::Neg => "-",
                        UnOp::Not => "!",
                        UnOp::BitNot => "~",
                    };
                    self.diags.error(span, format!("operator `{sym}` cannot be applied to `{}`", t.name()));
                    return Type::Error;
                }
                t
            }
            ExprKind::Binary(op, l, r) => {
                let op = *op;
                // Literals take the type of the other side, or the one that the place asks for.
                if is_int_literal(l) && !is_int_literal(r) && !matches!(op, BinOp::Shl | BinOp::Shr | BinOp::And | BinOp::Or) {
                    let rt = self.expr(r);
                    let lt = self.expr_hint(l, Some(&rt));
                    return self.binary_type(op, &lt, &rt, span);
                }
                if is_float_literal(l) && !is_float_literal(r) {
                    let rt = self.expr(r);
                    let lt = self.expr_hint(l, Some(&rt));
                    return self.binary_type(op, &lt, &rt, span);
                }
                let sized = hint.filter(|h| matches!(h, Type::Sized(_) | Type::Float32) && !op.is_comparison() && !matches!(op, BinOp::And | BinOp::Or));
                let lt = self.expr_hint(l, sized);
                // `found == None`, `items == []`: the right side takes its type from the left.
                let rt = match lt {
                    Type::Enum(_) | Type::Array(_) | Type::Struct(_) if op.is_comparison() => self.expr_expect(r, &lt),
                    Type::Sized(_) | Type::Float32 => self.expr_hint(r, Some(&lt)),
                    _ => self.expr(r),
                };
                self.binary_type(op, &lt, &rt, span)
            }
            ExprKind::Call { callee, .. } if callee == "assert" => self.assert_expr(e),
            ExprKind::Call { callee, args, .. } if callee == "'format" => {
                self.format_args(args);
                Type::String
            }
            ExprKind::Call { callee, callee_span, args } => {
                // A function of this module or of the prelude, by its key. Only the prelude sees the
                // functions of the runtime.
                let key = self.local_key(callee);
                // A call that was checked before has the key already: no name has these signs.
                let known = callee.contains(['.', '<']) || (self.in_prelude && !self.fns.contains_key(&key));
                let key = if known { callee.clone() } else { key };
                if let Some(sig) = self.fns.get(&key).cloned() {
                    callee.clone_from(&key);
                    return self.call_user(&key, &key, &sig, args, 0, span);
                }
                let callee = callee.clone();
                let callee_span = *callee_span;
                let t = self.call_type(&callee, callee_span, args, None, span);
                if t == Type::Error {
                    // It is no use of a function with this name in another module.
                    e.kind = ExprKind::Error;
                }
                t
            }
            ExprKind::MethodCall { .. } => unreachable!("handled by `method_call`"),
            ExprKind::Named(..) => unreachable!("handled above"),
            ExprKind::VarArg(place) => {
                self.expr(place);
                self.diags.error_note(
                    span,
                    "nothing here can change this argument",
                    "`var` goes before an argument of a function whose parameter is declared with `var`",
                );
                Type::Error
            }
            ExprKind::ToTrait(_) => e.ty.clone(),
            ExprKind::Match { scrutinee, arms } => {
                let mut found = None;
                self.check_match(scrutinee, arms, span, Some(&mut found), None, hint);
                self.branch_type(found, span, "match")
            }
            ExprKind::If { branches, else_block } => {
                let mut found = None;
                for (c, b) in branches.iter_mut() {
                    self.cond(c, "the `if` condition");
                    self.value_block(b, &mut found, hint);
                }
                self.value_block(else_block, &mut found, hint);
                self.branch_type(found, span, "if")
            }
            ExprKind::Try(_) => unreachable!("handled by `try_expr`"),
            ExprKind::Tuple(_) | ExprKind::ArrayFill(..) => unreachable!("handled above"),
            ExprKind::Field(base, field, fspan) => {
                let bt = self.expr(base);
                if self.wanted(*fspan) {
                    self.offer_members(&bt);
                }
                match &bt {
                    Type::Struct(n) => {
                        let info = &self.structs[n];
                        match info.fields.iter().find(|(f, _)| f == field) {
                            Some((_, t)) => {
                                let t = t.clone();
                                if !self.field_visible(n, field) {
                                    self.diags.error_note(
                                        *fspan,
                                        format!("field `{field}` of `{n}` is private to its module"),
                                        "mark the field `pub`, or use a method of the type",
                                    );
                                }
                                t
                            }
                            None => {
                                if self.is_tuple(&bt) {
                                    let last = info.fields.len() - 1;
                                    self.diags.error_note(
                                        *fspan,
                                        format!("`{n}` has no value `{field}`"),
                                        format!("the values of a tuple are `.0` to `.{last}`"),
                                    );
                                    return Type::Error;
                                }
                                let fields: Vec<&str> = info.fields.iter().map(|(f, _)| f.as_str()).collect();
                                let note = format!("`{n}` has fields: {}", fields.join(", "));
                                self.diags.error_note(*fspan, format!("struct `{n}` has no field `{field}`"), note);
                                Type::Error
                            }
                        }
                    }
                    Type::Error => Type::Error,
                    Type::Array(_) if field == "len" || field == "length" => {
                        self.diags.error_note(*fspan, format!("arrays have no field `{field}`"), "use `len(x)`");
                        Type::Error
                    }
                    t => {
                        self.diags.error(*fspan, format!("`{}` has no fields", t.name()));
                        Type::Error
                    }
                }
            }
            ExprKind::Index(base, index) => {
                let bt = self.expr(base);
                let it = self.expr(index);
                if matches!(it, Type::Sized(_)) {
                    self.diags.error_note(index.span, format!("an index must be an `Int`, found `{}`", it.name()), "convert it with `Int(x)`");
                } else if !compatible(&it, &Type::Int) {
                    self.diags.error(index.span, format!("an index must be an `Int`, found `{}`", it.name()));
                }
                if let Some(of) = self.pointed(&bt) {
                    if !self.satisfies(&of, "Native") {
                        let note = match &of {
                            Type::Void => "what it points to is not known; give it a type first: `let p: *Int32 = pointer.cast()`".to_string(),
                            Type::Struct(k) if self.opaque.contains(k) => format!("only C knows the fields of `{}`", of.name()),
                            Type::Param(p) => format!("give the type parameter a bound: `{p}: Native`"),
                            _ => "C knows numbers, `Bool`, pointers (`*T`) and structs with `@repr(C)`".to_string(),
                        };
                        self.diags.error_note(span, format!("what a `{}` points to cannot be read or changed", bt.name()), note);
                        return Type::Error;
                    }
                    return of;
                }
                match bt {
                    Type::Array(t) => *t,
                    Type::Error => Type::Error,
                    Type::String => {
                        self.diags.error(span, "strings cannot be indexed; use `slice(start, end)` or `chars()`");
                        Type::Error
                    }
                    t => {
                        self.diags.error(span, format!("`{}` cannot be indexed", t.name()));
                        Type::Error
                    }
                }
            }
            ExprKind::ArrayLit(items) => {
                if items.is_empty() {
                    self.diags.error_note(
                        span,
                        "cannot tell the element type of an empty array",
                        "annotate it: `let items: Int[] = []`",
                    );
                    return Type::Error;
                }
                let first = self.expr(&mut items[0]);
                if first == Type::Never {
                    self.mismatch(items[0].span, &Type::Error, &first);
                    return Type::Error;
                }
                if first == Type::Void {
                    self.diags.error(items[0].span, "an array cannot hold `Void`");
                    return Type::Error;
                }
                for it in items.iter_mut().skip(1) {
                    let t = self.expr_expect(it, &first);
                    if !compatible(&first, &t) {
                        self.diags.error_note(
                            it.span,
                            format!("array elements must all have the same type: expected `{}`, found `{}`", first.name(), t.name()),
                            "the first element decides the element type",
                        );
                    }
                }
                if first == Type::Error {
                    return Type::Error;
                }
                Type::Array(Box::new(first))
            }
            ExprKind::StructLit { name, fields } => {
                let written = name.clone();
                if let Some(key) = self.type_key(&written, span) {
                    if self.look.is_some() {
                        self.look_path(span, &written, "type", &key);
                    }
                    *name = key;
                }
                let defaults = self.param_info.get(&format!("struct:{name}")).cloned().unwrap_or_default();
                let default_of = |field: &String| defaults.iter().find(|(n, _)| n == field).and_then(|(_, d)| d.clone());
                // A generic struct: its type arguments come from the field values.
                let mut prechecked = false;
                if self.templates.contains_key(name.as_str()) && !self.enum_template(name) {
                    let base = name.clone();
                    let g = self.templates[&base].clone();
                    let tps: HashSet<String> = g.tparams.iter().cloned().collect();
                    let abs = self.instantiate(&base, g.tparams.iter().map(|p| Type::Param(p.clone())).collect());
                    let Type::Struct(ak) = &abs else { return Type::Error };
                    let afields = self.structs[ak].fields.clone();
                    let mut map = HashMap::default();
                    if let Some(h) = hint {
                        self.unify(&abs, h, &tps, &mut map);
                    }
                    for (fname, _, value) in fields.iter_mut() {
                        let Some((_, ft)) = afields.iter().find(|(f, _)| f == fname) else {
                            self.expr(value);
                            continue;
                        };
                        let mut used = Vec::new();
                        self.params_in(ft, &tps, &mut used);
                        let vt = if used.iter().all(|u| map.contains_key(u)) {
                            let pt = self.subst_type(ft, &map);
                            self.expr_expect(value, &pt)
                        } else {
                            self.expr(value)
                        };
                        self.unify(ft, &vt, &tps, &mut map);
                    }
                    prechecked = true;
                    if let Some(p) = g.tparams.iter().find(|p| !map.contains_key(*p)) {
                        if hint == Some(&Type::Error) || fields.iter().any(|(_, _, v)| v.ty == Type::Error) {
                            return Type::Error; // the cause is already reported
                        }
                        if let Some((f, _)) = afields.iter().find(|(f, _)| default_of(f).is_none() && !fields.iter().any(|(n, ..)| n == f)) {
                            self.diags.error(span, format!("missing field `{f}` in `{written}`"));
                            return Type::Error;
                        }
                        self.diags.error_note(
                            span,
                            format!("cannot infer the type parameter `{p}` of `{written}`"),
                            format!("give the value a type, like `let x: {written}<Int> = ...`"),
                        );
                        return Type::Error;
                    }
                    let args = g.tparams.iter().map(|p| map[p].clone()).collect();
                    match self.instantiate(&base, args) {
                        Type::Struct(k) => *name = k,
                        _ => return Type::Error,
                    }
                }
                let name = name.clone();
                if self.opaque.contains(&name) {
                    self.diags.error_note(span, format!("only C can create a `{written}`"), "its fields are not known; C functions give pointers to it");
                    return Type::Error;
                }
                let Some(info) = self.structs.get(&name).cloned() else {
                    for (_, _, v) in fields.iter_mut() {
                        self.expr(v);
                    }
                    if self.enums.contains_key(&name) {
                        self.diags.error_note(span, format!("`{name}` is an enum, not a struct"), format!("write a variant: `{name}.Variant`"));
                    } else {
                        self.diags.error(span, format!("unknown struct `{name}`"));
                    }
                    return Type::Error;
                };
                // A struct with a private field can only be built in its own module.
                if let Some((hidden, _)) = info.fields.iter().find(|(f, _)| !self.field_visible(&name, f)) {
                    self.diags.error_note(
                        span,
                        format!("`{written}` cannot be created here: its field `{hidden}` is private"),
                        "use an associated function of the type, such as `new`, or mark every field `pub`",
                    );
                }
                let mut seen = HashSet::default();
                for (fname, fspan, value) in fields.iter_mut() {
                    let ft = info.fields.iter().find(|(f, _)| f == fname).map(|(_, t)| t.clone());
                    let vt = match &ft {
                        _ if prechecked => value.ty.clone(),
                        Some(t) => self.expr_expect(value, t),
                        None => self.expr(value),
                    };
                    if !seen.insert(fname.clone()) {
                        self.diags.error(*fspan, format!("field `{fname}` is given twice"));
                        continue;
                    }
                    match ft {
                        Some(ft) => {
                            if !compatible(&ft, &vt) {
                                self.diags.error(value.span, format!("field `{fname}` expects `{}`, found `{}`", ft.name(), vt.name()));
                            }
                        }
                        None => self.diags.error(*fspan, format!("struct `{name}` has no field `{fname}`")),
                    }
                }
                for (f, t) in info.fields.iter().filter(|(f, _)| !seen.contains(f)) {
                    let Some(callee) = default_of(f) else { continue };
                    let mut value = Expr::new(ExprKind::Call { callee, callee_span: span, args: Vec::new() }, span);
                    self.expr_expect(&mut value, t);
                    fields.push((f.clone(), span, value));
                }
                seen.extend(fields.iter().map(|(f, ..)| f.clone()));
                let missing: Vec<String> =
                    info.fields.iter().filter(|(f, _)| !seen.contains(f)).map(|(f, _)| format!("`{f}`")).collect();
                if !missing.is_empty() {
                    let s = if missing.len() > 1 { "s" } else { "" };
                    self.diags.error(span, format!("missing field{s} {} in `{name}`", missing.join(", ")));
                }
                Type::Struct(name)
            }
            ExprKind::Variant { enum_name, .. } => Type::Enum(enum_name.clone()),
            ExprKind::Error => Type::Error,
        }
    }

    /// `e?`. In a function that returns an `Option`, it is the value inside the `Option` `e`,
    /// or else `return None`; with `Result`, the value inside, or else `return Err(error)`.
    /// The expression becomes the `match` it stands for.
    fn try_expr(&mut self, e: &mut Expr, hint: Option<&Type>) -> Type {
        let span = e.span;
        let ExprKind::Try(mut inner) = std::mem::replace(&mut e.kind, ExprKind::Error) else { unreachable!() };
        // `let xs: Int[] = json.read(text)?`: what is expected tells the type arguments of the call.
        let calls = matches!(inner.kind, ExprKind::Call { .. } | ExprKind::MethodCall { .. });
        let wanted = hint.filter(|h| calls && self.infer_ret.is_none() && !matches!(h, Type::Error | Type::Void)).cloned();
        let wanted = wanted.and_then(|h| {
            let (base, mut args) = self.ret.as_ref().and_then(|r| self.base_of(r)).filter(|(b, _)| matches!(b.as_str(), "Option" | "Result"))?;
            args[0] = h;
            Some(self.instantiate(&base, args))
        });
        let t = self.expr_hint(&mut inner, wanted.as_ref());
        if self.in_defer {
            self.leaves_defer(span, "?");
            return Type::Error;
        }
        if self.infer_ret.is_some() {
            if t != Type::Error {
                self.diags.error_note(
                    span,
                    "`?` in a closure needs the closure's result type",
                    "write it: `|x| -> Result<Int, String> { ... }`",
                );
            }
            return Type::Error;
        }
        let ret = self.ret.clone();
        let ret_base = ret
            .as_ref()
            .and_then(|r| self.base_of(r))
            .filter(|(b, _)| self.prelude.contains(b) && (b == "Option" || b == "Result"));
        let Some((rb, rargs)) = ret_base else {
            if t != Type::Error && ret != Some(Type::Error) {
                let note = match &ret {
                    None => "the top level of a script cannot return; use `match`".to_string(),
                    Some(r) => format!("this function returns `{}`; use `match`, or return an `Option` or a `Result`", r.name()),
                };
                self.diags.error_note(span, "`?` can only be used in a function that returns `Option` or `Result`", note);
            }
            return Type::Error;
        };
        if t == Type::Error {
            return Type::Error;
        }
        let what = if rb == "Option" { "an `Option`" } else { "a `Result`" };
        let Some((tb, targs)) = self.base_of(&t).filter(|(b, _)| *b == rb) else {
            self.diags.error_note(
                inner.span,
                format!("`?` needs {what} here, found `{}`", t.name()),
                format!("this function returns `{}`", ret.as_ref().map_or(String::new(), Type::name)),
            );
            return Type::Error;
        };
        if tb == "Result" && !compatible(&rargs[1], &targs[1]) {
            self.diags.error_note(
                span,
                format!("`?` cannot pass on an error of type `{}`", targs[1].name()),
                format!("this function returns errors of type `{}`", rargs[1].name()),
            );
            return Type::Error;
        }
        let n = format!("'try{}", self.fresh_id());
        self.look_try(span);
        let name = |s: &str| Expr::new(ExprKind::Name(s.to_string(), Resolved::Unresolved), span);
        let variant = |v: &str, sub: Option<&str>| Pattern {
            kind: PatternKind::Variant {
                enum_name: None,
                name: v.to_string(),
                subs: sub
                    .map(|s| Pattern { kind: PatternKind::Bind { name: s.to_string(), id: 0 }, span })
                    .into_iter()
                    .collect(),
                parens: sub.is_some(),
                index: 0,
            },
            span,
        };
        let block = |s: Stmt| Block { stmts: vec![s], span };
        let (ok, fail, fail_value) = if tb == "Option" {
            ("Some", variant("None", None), name("None"))
        } else {
            let call = ExprKind::Call { callee: "Err".into(), callee_span: span, args: vec![name(&n)] };
            ("Ok", variant("Err", Some(&n)), Expr::new(call, span))
        };
        if self.is_void_result(&t) {
            // Nothing to unwrap: `save()?` only passes the error on.
            let mut arms = vec![
                Arm { pattern: variant(ok, None), guard: Vec::new(), body: Block { stmts: Vec::new(), span }, implied: false },
                Arm { pattern: fail, guard: Vec::new(), body: block(Stmt::Return(Some(fail_value), span)), implied: false },
            ];
            self.check_match(&mut inner, &mut arms, span, None, Some(t), None);
            e.kind = ExprKind::Match { scrutinee: inner, arms };
            return Type::Void;
        }
        let mut arms = vec![
            Arm { pattern: variant(ok, Some(&n)), guard: Vec::new(), body: block(Stmt::Expr(name(&n))), implied: false },
            Arm { pattern: fail, guard: Vec::new(), body: block(Stmt::Return(Some(fail_value), span)), implied: false },
        ];
        let mut found = None;
        self.check_match(&mut inner, &mut arms, span, Some(&mut found), Some(t), hint);
        e.kind = ExprKind::Match { scrutinee: inner, arms };
        self.branch_type(found, span, "?")
    }

    /// Whether `key` is a generic enum.
    fn enum_template(&self, key: &str) -> bool {
        self.templates.get(key).is_some_and(|t| matches!(t.decl, TemplateDecl::Enum(_)))
    }

    #[allow(clippy::too_many_arguments)]
    fn construct_variant(&mut self, e: &mut Expr, en: String, vname: String, vsp: Span, args: &mut Vec<Expr>, parens: bool, names: Option<&[(String, Span)]>, hint: Option<&Type>) -> Type {
        if self.look.is_some() {
            self.look_item(vsp, "variant", &format!("{en}.{vname}"));
            if let Some(names) = names {
                let values: Vec<Span> = args.iter().map(|a| a.span).collect();
                self.look_fields(&format!("{en}.{vname}"), names, &values);
            }
        }
        // A generic enum: its type arguments come from the values (and the expected type).
        let mut en = en;
        let mut prechecked = false;
        // With named fields, which field of the variant each argument is.
        let mut slots: Vec<usize> = Vec::new();
        let decl = match self.templates.get(&en).map(|t| &t.decl) {
            Some(TemplateDecl::Enum(d)) => d.variants.iter().find(|v| v.name == vname).map(|v| v.names.clone()),
            _ => {
                let info = &self.enums[&en];
                info.variants.iter().position(|(v, _)| *v == vname).map(|i| info.names[i].clone())
            }
        };
        if let Some(decl) = decl {
            let shown = format!("{en}.{vname}");
            let found = match names {
                Some(given) if !decl.is_empty() => self.field_slots(&shown, &decl, given, false, e.span),
                Some(_) => {
                    self.diags.error(e.span, format!("variant `{shown}` has no named fields"));
                    None
                }
                None if decl.is_empty() => Some(Vec::new()),
                None => {
                    let fs: Vec<String> = decl.iter().map(|f| format!("{f}: ...")).collect();
                    self.diags.error(e.span, format!("variant `{shown}` has named fields; write `{shown} {{ {} }}`", fs.join(", ")));
                    None
                }
            };
            let Some(found) = found else {
                for a in args.iter_mut() {
                    self.surplus(a);
                }
                return Type::Error;
            };
            slots = found;
        }
        let slot = |i: usize| slots.get(i).copied().unwrap_or(i);
        if self.enum_template(&en) {
            let base = en.clone();
            let g = self.templates[&base].clone();
            let tps: HashSet<String> = g.tparams.iter().cloned().collect();
            let abs = self.instantiate(&base, g.tparams.iter().map(|p| Type::Param(p.clone())).collect());
            let Type::Enum(ak) = &abs else { return Type::Error };
            let ainfo = self.enums[ak].clone();
            let Some(vi) = ainfo.variants.iter().position(|(v, _)| *v == vname) else {
                for a in args.iter_mut() {
                    self.surplus(a);
                }
                let names: Vec<&str> = ainfo.variants.iter().map(|(v, _)| v.as_str()).collect();
                self.diags.error_note(vsp, format!("`{base}` has no variant `{vname}`"), format!("its variants are: {}", names.join(", ")));
                return Type::Error;
            };
            let mut map = HashMap::default();
            if let Some(h) = hint {
                self.unify(&abs, h, &tps, &mut map);
            }
            let afields = ainfo.variants[vi].1.clone();
            for (i, a) in args.iter_mut().enumerate() {
                let Some(ft) = afields.get(slot(i)) else {
                    self.surplus(a);
                    continue;
                };
                let mut used = Vec::new();
                self.params_in(ft, &tps, &mut used);
                let t = if used.iter().all(|u| map.contains_key(u)) {
                    let pt = self.subst_type(ft, &map);
                    self.expr_expect(a, &pt)
                } else {
                    self.expr(a)
                };
                self.unify(ft, &t, &tps, &mut map);
            }
            prechecked = true;
            if let Some(p) = g.tparams.iter().find(|p| !map.contains_key(*p)) {
                if hint == Some(&Type::Error) || args.iter().any(|a| a.ty == Type::Error) {
                    return Type::Error; // the cause is already reported
                }
                let dots = if args.is_empty() { "" } else { "(...)" };
                let shown = if self.prelude.contains(&base) { vname.clone() } else { format!("{base}.{vname}") };
                self.diags.error_note(
                    e.span,
                    format!("cannot infer the type parameter `{p}` of `{shown}`"),
                    format!("give the value a type, like `let x: {base}<{}> = {shown}{dots}`", vec!["Int"; g.tparams.len()].join(", ")),
                );
                return Type::Error;
            }
            let targs = g.tparams.iter().map(|p| map[p].clone()).collect();
            match self.instantiate(&base, targs) {
                Type::Enum(k) => en = k,
                _ => return Type::Error,
            }
        }
        let info = self.enums[&en].clone();
        let Some(index) = info.variants.iter().position(|(v, _)| *v == vname) else {
            for a in args.iter_mut() {
                self.surplus(a);
            }
            let names: Vec<&str> = info.variants.iter().map(|(v, _)| v.as_str()).collect();
            self.diags.error_note(vsp, format!("`{en}` has no variant `{vname}`"), format!("its variants are: {}", names.join(", ")));
            return Type::Error;
        };
        let fields = info.variants[index].1.clone();
        let mut ok = true;
        if fields.is_empty() && parens && !(args.is_empty() && self.is_void_result(&Type::Enum(en.clone()))) {
            self.diags.error(e.span, format!("variant `{en}.{vname}` has no values; write `{en}.{vname}` without parentheses"));
            ok = false;
        } else if !fields.is_empty() && (!parens || args.len() != fields.len()) {
            self.diags.error(
                e.span,
                format!("variant `{en}.{vname}` needs {}, but {} given", plural(fields.len(), "value"), if parens { args.len() } else { 0 }),
            );
            ok = false;
        }
        for (i, a) in args.iter_mut().enumerate() {
            let t = match fields.get(slot(i)) {
                _ if prechecked => a.ty.clone(),
                Some(ft) => self.expr_expect(a, ft),
                None => self.surplus(a),
            };
            if let Some(ft) = fields.get(slot(i)) {
                self.mismatch(a.span, ft, &t);
            }
        }
        e.kind = ExprKind::Variant { enum_name: en.clone(), index, args: std::mem::take(args), slots };
        if ok { Type::Enum(en) } else { Type::Error }
    }

    fn binary_type(&mut self, op: BinOp, lt: &Type, rt: &Type, span: Span) -> Type {
        use BinOp::*;
        if *lt == Type::Error || *rt == Type::Error {
            return if op.is_comparison() || matches!(op, And | Or) { Type::Bool } else { Type::Error };
        }
        let mismatch = |c: &mut Self| {
            let mut note = None;
            if op == Add && (*lt == Type::String || *rt == Type::String) {
                note = Some("CM does not convert values to text implicitly; use interpolation `\"...{x}\"` or `String(x)`");
            } else if matches!((lt, rt), (Type::Int, Type::Float) | (Type::Float, Type::Int)) {
                note = Some("CM does not mix `Int` and `Float` implicitly; convert with `Float(x)` or `Int(x)`");
            } else if lt.is_float() && rt.is_float() {
                note = Some("CM does not mix `Float` and `Float32` implicitly; convert one, like `Float(x)`");
            } else if lt.is_int() && rt.is_int() {
                note = Some("CM does not mix integer types implicitly; convert one, like `Int(x)`");
            }
            let msg = format!("operator `{}` cannot be applied to `{}` and `{}`", op.symbol(), lt.name(), rt.name());
            let bound = match (op, lt) {
                (Eq | Ne, Type::Param(p)) if lt == rt => Some(format!("give the type parameter a bound: `{p}: Equal`")),
                (Lt | Le | Gt | Ge, Type::Param(p)) if lt == rt => Some(format!("give the type parameter a bound: `{p}: Ordered`")),
                _ => None,
            };
            if let Some(b) = bound {
                c.diags.error_note(span, msg, b);
                return Type::Error;
            }
            match note {
                Some(n) => c.diags.error_note(span, msg, n),
                None => c.diags.error(span, msg),
            }
            Type::Error
        };
        match op {
            Add | Sub | Mul | Div | Rem => match (lt, rt) {
                _ if lt.is_int() && lt == rt => lt.clone(),
                _ if lt.is_float() && lt == rt => lt.clone(),
                (Type::String, Type::String) if op == Add => Type::String,
                _ => mismatch(self),
            },
            BitAnd | BitOr | BitXor | Shl | Shr => match (lt, rt) {
                _ if lt.is_int() && lt == rt => lt.clone(),
                // Any integer can be shifted by an `Int`.
                (Type::Sized(_), Type::Int) if matches!(op, Shl | Shr) => lt.clone(),
                _ => mismatch(self),
            },
            Eq | Ne => match (lt, rt) {
                (Type::Float, Type::Float) | (Type::Float32, Type::Float32) | (Type::Bool, Type::Bool) | (Type::String, Type::String) => Type::Bool,
                _ if lt.is_int() && lt == rt => Type::Bool,
                _ if lt == rt && self.satisfies(lt, "Equal") => Type::Bool,
                (Type::Enum(_) | Type::Struct(_) | Type::Array(_), _) if lt == rt => {
                    let what = lt.name();
                    let mut of = lt;
                    while let Type::Array(t) = of {
                        of = t;
                    }
                    let msg = format!("values of `{what}` cannot be compared with `{}`", op.symbol());
                    match of {
                        Type::Struct(k) | Type::Enum(k) if !self.inst_of.contains_key(k) => {
                            let note = format!("add `impl Equal for {} {{}}` next to the type, to compare all its fields", short(k));
                            self.diags.error_note(span, msg, note);
                        }
                        Type::Struct(k) | Type::Enum(k) if !self.prelude.contains(k) && !self.is_tuple(of) => {
                            let base = self.inst_of[k].0.clone();
                            if ["Equal", "Key", "Ordered"].iter().any(|t| self.generic_impls.contains_key(&(base.clone(), t.to_string()))) {
                                self.diags.error_note(span, msg, "the `impl` of `Equal` asks for traits that its type arguments do not have");
                            } else {
                                let ps = self.templates[&base].tparams.clone();
                                let bounded: Vec<String> = ps.iter().map(|p| format!("{p}: Equal")).collect();
                                let note = format!("add `impl<{}> Equal for {}<{}> {{}}` next to the type", bounded.join(", "), short(&base), ps.join(", "));
                                self.diags.error_note(span, msg, note);
                            }
                        }
                        _ => self.diags.error(span, msg),
                    }
                    Type::Bool
                }
                _ => {
                    mismatch(self);
                    Type::Bool
                }
            },
            Lt | Le | Gt | Ge => match (lt, rt) {
                (Type::Float, Type::Float) | (Type::Float32, Type::Float32) | (Type::String, Type::String) => Type::Bool,
                _ if lt.is_int() && lt == rt => Type::Bool,
                _ if lt == rt && self.satisfies(lt, "Ordered") => Type::Bool,
                _ => {
                    mismatch(self);
                    Type::Bool
                }
            },
            And | Or => {
                if *lt != Type::Bool || *rt != Type::Bool {
                    mismatch(self);
                }
                Type::Bool
            }
        }
    }

    /// Checks a call of a function that is built in. When it is called as a method, `first` is the
    /// type of the value, which is checked.
    fn call_type(&mut self, callee: &str, callee_span: Span, args: &mut [Expr], mut first: Option<Type>, span: Span) -> Type {
        let arg_types: Vec<Type> = match callee {
            // `push(list, value)`: the value is checked against the element type.
            "push" if args.len() == 2 => {
                let lt = match first {
                    Some(t) => t,
                    None => self.expr(&mut args[0]),
                };
                let vt = match &lt {
                    Type::Array(elem) => {
                        let elem = (**elem).clone();
                        self.expr_expect(&mut args[1], &elem)
                    }
                    _ => self.expr(&mut args[1]),
                };
                vec![lt, vt]
            }
            // `UInt64(18446744073709551615)`: the literal has the type from the start.
            _ if first.is_none() && args.len() == 1 && callee != "Int" && is_int_literal(&args[0]) && !matches!(bare(&args[0]).kind, ExprKind::Binary(..)) => {
                let to = Type::basic(callee).filter(Type::is_int);
                vec![self.expr_hint(&mut args[0], to.as_ref())]
            }
            // `Float32(0.1)`.
            "Float32" if first.is_none() && args.len() == 1 && is_float_literal(&args[0]) => vec![self.expr_hint(&mut args[0], Some(&Type::Float32))],
            _ => args.iter_mut().map(|a| first.take().unwrap_or_else(|| self.expr(a))).collect(),
        };
        let arity = |c: &mut Self, n: usize| -> bool {
            if args.len() != n {
                c.arity_error(callee, n, args.len(), span);
                false
            } else {
                true
            }
        };
        let expect = |c: &mut Self, i: usize, ok: bool, wanted: &str| {
            if !ok && arg_types[i] != Type::Error {
                c.diags.error(args[i].span, format!("`{callee}` expects {wanted}, found `{}`", arg_types[i].name()));
            }
        };
        match callee {
            "'show" => Type::String,
            "__hash" if self.in_prelude => Type::Int,
            "__array_slice" | "__array_read" | "__spawn" | "__offset" if self.in_prelude => arg_types[0].clone(),
            "__size_of" if self.in_prelude => Type::Int,
            "__array_move" | "__array_write" | "__array_reserve" | "__array_sort" if self.in_prelude => Type::Void,
            "__spares" if self.in_prelude => Type::Fn(vec![arg_types[0].clone()], Box::new(arg_types[0].clone())),
            "__channel" if self.in_prelude => Type::Fn(vec![arg_types[1].clone(), Type::Int], Box::new(arg_types[1].clone())),
            "print" => {
                if arity(self, 1) {
                    let ok = self.printable(&arg_types[0]);
                    expect(self, 0, ok, "an `Int`, `Float`, `Bool`, `String` or `Printable` type");
                    self.textify(&mut args[0]);
                }
                Type::Void
            }
            "input" => {
                if arity(self, 1) {
                    expect(self, 0, arg_types[0] == Type::String, "a `String` prompt");
                }
                Type::String
            }
            "len" => {
                if arity(self, 1) {
                    let ok = matches!(arg_types[0], Type::String | Type::Array(_));
                    expect(self, 0, ok, "a `String` or an array");
                }
                Type::Int
            }
            "push" => {
                if arity(self, 2) {
                    match &arg_types[0] {
                        Type::Array(elem) => {
                            if !compatible(elem, &arg_types[1]) {
                                self.diags.error(
                                    args[1].span,
                                    format!("cannot push `{}` onto `{}`", arg_types[1].name(), arg_types[0].name()),
                                );
                            }
                            self.check_mutable_place(&args[0], "push onto");
                        }
                        _ => expect(self, 0, false, "an array"),
                    }
                }
                Type::Void
            }
            "pop" => {
                if arity(self, 1) {
                    match &arg_types[0] {
                        Type::Array(elem) => {
                            self.check_mutable_place(&args[0], "pop from");
                            return (**elem).clone();
                        }
                        _ => expect(self, 0, false, "an array"),
                    }
                }
                Type::Error
            }
            "exit" => {
                if arity(self, 1) {
                    expect(self, 0, arg_types[0] == Type::Int, "an `Int` exit code");
                }
                Type::Never
            }
            "panic" => {
                if arity(self, 1) {
                    expect(self, 0, arg_types[0] == Type::String, "a `String` message");
                }
                Type::Never
            }
            _ if Type::basic(callee).is_some_and(|t| t.is_float() || t.is_int()) => {
                if arity(self, 1) {
                    let ok = matches!(arg_types[0], Type::Int | Type::Sized(_) | Type::Float | Type::Float32 | Type::String);
                    expect(self, 0, ok, "an `Int`, `Float` or `String`");
                }
                Type::basic(callee).unwrap()
            }
            "String" => {
                if arity(self, 1) {
                    let ok = self.printable(&arg_types[0]);
                    expect(self, 0, ok, "an `Int`, `Float`, `Bool`, `String` or `Printable` type");
                    self.textify(&mut args[0]);
                }
                Type::String
            }
            _ => {
                let key = self.qualify(callee);
                if self.structs.contains_key(&key) {
                    self.diags.error_note(callee_span, format!("`{callee}` is a struct, not a function"), format!("create one with `{callee} {{ field: value }}`"));
                } else if self.enums.contains_key(&key) {
                    self.diags.error_note(callee_span, format!("`{callee}` is an enum, not a function"), format!("write a variant: `{callee}.Variant(...)`"));
                } else if self.lookup(callee).is_some() {
                    self.diags.error(callee_span, format!("`{callee}` is not a function"));
                } else {
                    self.diags.error(callee_span, format!("undefined function `{callee}`"));
                }
                Type::Error
            }
        }
    }

    /// `assert(condition)` or `assert(condition, message)`, whose message is made only when it fails.
    /// It becomes `match condition { 'ok => { if !'ok { panic("...") } } }`. Of a comparison it keeps both
    /// sides, to show them: `match (a, b) { ('left, 'right) => { if !('left == 'right) { panic("...") } } }`.
    fn assert_expr(&mut self, e: &mut Expr) -> Type {
        let span = e.span;
        let ExprKind::Call { args, .. } = &mut e.kind else { unreachable!() };
        let mut args = std::mem::take(args);
        if args.is_empty() || args.len() > 2 {
            for a in args.iter_mut() {
                self.surplus(a);
            }
            let given = if args.is_empty() { "nothing is".to_string() } else { format!("{} arguments are", args.len()) };
            self.diags.error(span, format!("`assert` takes a condition and an optional message, but {given} given"));
            e.kind = ExprKind::Error;
            return Type::Error;
        }
        let message = if args.len() == 2 { args.pop() } else { None };
        let mut cond = args.remove(0);
        let errors = self.diags.items.len();
        let t = self.expr(&mut cond);
        if t != Type::Bool && t != Type::Error {
            self.diags.error(cond.span, format!("`assert` expects a `Bool` condition, found `{}`", t.name()));
        }
        if self.diags.items.len() > errors {
            if let Some(mut m) = message {
                self.surplus(&mut m);
            }
            e.kind = ExprKind::Error;
            return Type::Error;
        }
        while let ExprKind::Paren(x) = cond.kind {
            cond = *x;
        }
        let name = |n: &str| Expr::new(ExprKind::Name(n.to_string(), Resolved::Unresolved), span);
        let bind = |n: &str| Pattern { kind: PatternKind::Bind { name: n.to_string(), id: 0 }, span };
        let call = |f: &str, x: Expr| Expr::new(ExprKind::Call { callee: f.to_string(), callee_span: span, args: vec![x] }, span);
        let mut text = vec![InterpPart::Lit("assertion failed".into())];
        if let Some(m) = message {
            text.extend([InterpPart::Lit(": ".into()), InterpPart::Expr(m)]);
        }
        let sides = match &cond.kind {
            ExprKind::Binary(op, l, r) if op.is_comparison() && t == Type::Bool => {
                self.tuple_at = span;
                match self.tuple_type(vec![l.ty.clone(), r.ty.clone()]) {
                    Type::Struct(key) => Some((*op, key, (**l).clone(), (**r).clone())),
                    _ => None,
                }
            }
            _ => None,
        };
        let (mut value, pattern, ok) = match sides {
            Some((op, key, l, r)) => {
                text.extend([
                    InterpPart::Lit("\n  left:  ".into()),
                    InterpPart::Expr(call("'show", name("'left"))),
                    InterpPart::Lit("\n  right: ".into()),
                    InterpPart::Expr(call("'show", name("'right"))),
                ]);
                let fields = vec![("0".to_string(), l.span, l), ("1".to_string(), r.span, r)];
                let pair = Expr { kind: ExprKind::StructLit { name: key.clone(), fields }, span, ty: Type::Struct(key) };
                let same = Expr::new(ExprKind::Binary(op, Box::new(name("'left")), Box::new(name("'right"))), span);
                (pair, Pattern { kind: PatternKind::Tuple(vec![bind("'left"), bind("'right")]), span }, same)
            }
            None => (cond, bind("'ok"), name("'ok")),
        };
        let fail = call("panic", Expr::new(ExprKind::Str(text), span));
        let branch = (Expr::new(ExprKind::Unary(UnOp::Not, Box::new(ok)), span), Block { stmts: vec![Stmt::Expr(fail)], span });
        let body = Block { stmts: vec![Stmt::If { branches: vec![branch], else_block: None }], span };
        let mut arms = vec![Arm { pattern, guard: Vec::new(), body, implied: false }];
        let known = value.ty.clone();
        self.check_match(&mut value, &mut arms, span, None, Some(known), None);
        e.kind = ExprKind::Match { scrutinee: Box::new(value), arms };
        Type::Void
    }

    fn arity_error(&mut self, callee: &str, n: usize, given: usize, span: Span) {
        self.diags.error(
            span,
            format!("{} takes {}, but {} {} given", if callee == "this function" { callee.to_string() } else { format!("`{callee}`") }, plural(n, "argument"), given, if given == 1 { "was" } else { "were" }),
        );
    }

    /// The type of the integer literal `v`: the one that its place asks for, or `Int`.
    fn int_literal(&mut self, v: i128, span: Span, hint: Option<&Type>) -> Type {
        let t = hint.filter(|h| h.is_int()).cloned().unwrap_or(Type::Int);
        let (least, most) = t.int_range().unwrap();
        if v < least || v > most {
            if t == Type::Int {
                self.diags.error(span, "integer literal is too large for `Int` (64-bit)");
            } else {
                self.diags.error(span, format!("`{v}` does not fit in `{}` ({least} to {most})", t.name()));
            }
            return Type::Error;
        }
        t
    }

    // ---- constants --------------------------------------------------------

    /// Evaluates a type-checked constant initializer, reporting why it is not constant.
    fn const_value(&mut self, name: &str, e: &Expr) -> Option<ConstValue> {
        if e.ty == Type::Error {
            return None;
        }
        let mut inner = e;
        while let ExprKind::Paren(x) = &inner.kind {
            inner = x;
        }
        let composite = matches!(inner.kind, ExprKind::StructLit { .. } | ExprKind::ArrayLit(_) | ExprKind::Variant { .. } | ExprKind::ToTrait(_));
        let value = if composite { self.static_value(inner).map(|()| ConstValue::Static(0)) } else { self.fold(e) };
        let lazy = match value {
            Ok(ConstValue::Static(0)) => false,
            Ok(v) => return Some(v),
            Err(NotNow::Later) => true,
            Err(NotNow::Wrong(sp, msg)) => {
                if !msg.is_empty() {
                    self.diags.error(sp, msg);
                }
                return None;
            }
        };
        let id = self.fresh_id();
        // The abstract copy of a generic function is never compiled, and there may be no type to make
        // the value of.
        let generic = self.subst.values().chain(&self.self_type).any(|t| !self.is_concrete(t));
        if !generic && self.is_concrete(&e.ty) {
            self.statics.push(Static { id, name: name.to_string(), value: e.clone(), lazy });
        }
        Some(if lazy { ConstValue::Lazy(id) } else { ConstValue::Static(id) })
    }

    /// Whether a constant can be `e`, which has parts: every part must be constant.
    fn static_value(&self, e: &Expr) -> Result<(), NotNow> {
        match &e.kind {
            _ if e.ty == Type::Error => Ok(()), // already reported
            ExprKind::Paren(x) | ExprKind::ToTrait(x) => self.static_value(x),
            ExprKind::ArrayLit(xs) | ExprKind::Variant { args: xs, .. } => xs.iter().try_for_each(|x| self.static_value(x)),
            ExprKind::StructLit { fields, .. } => fields.iter().try_for_each(|(_, _, x)| self.static_value(x)),
            _ => match self.fold(e)? {
                ConstValue::Lazy(_) => Err(NotNow::Later),
                _ => Ok(()),
            },
        }
    }

    /// Calculates what the value of a constant can be calculated of without running the program.
    fn fold(&self, e: &Expr) -> Result<ConstValue, NotNow> {
        use ConstValue as V;
        let err = |m: &str| Err(NotNow::Wrong(e.span, m.to_string()));
        if e.ty == Type::Error {
            return err(""); // already reported
        }
        match &e.kind {
            ExprKind::Int(v) => Ok(V::Int(*v as i128)),
            ExprKind::Float(v) => Ok(V::Float(rounded(*v, &e.ty))),
            ExprKind::Bool(b) => Ok(V::Bool(*b)),
            ExprKind::Str(parts) if parts.iter().any(|p| matches!(p, InterpPart::Expr(_))) => Err(NotNow::Later),
            ExprKind::Str(parts) => {
                Ok(V::Str(parts.iter().map(|p| if let InterpPart::Lit(s) = p { s.as_str() } else { "" }).collect()))
            }
            ExprKind::Name(_, Resolved::Const(v)) => Ok(v.clone()),
            ExprKind::Paren(inner) => self.fold(inner),
            ExprKind::Unary(op, inner) => {
                let (least, most) = e.ty.int_range().unwrap_or((0, 0));
                match (op, self.fold(inner)?) {
                    (UnOp::Neg, V::Int(i)) if -i < least || -i > most => err("integer overflow in constant"),
                    (UnOp::Neg, V::Int(i)) => Ok(V::Int(-i)),
                    // All bits of an unsigned number: what is left up to the largest.
                    (UnOp::BitNot, V::Int(i)) if least == 0 => Ok(V::Int(most - i)),
                    (UnOp::Neg, V::Float(f)) => Ok(V::Float(-f)),
                    (UnOp::Not, V::Bool(b)) => Ok(V::Bool(!b)),
                    (UnOp::BitNot, V::Int(i)) => Ok(V::Int(!i)),
                    _ => Err(NotNow::Later),
                }
            }
            ExprKind::Binary(op, l, r) => {
                let a = self.fold(l)?;
                if matches!(a, V::Static(_) | V::Lazy(_)) {
                    return Err(NotNow::Later);
                }
                // Short-circuit like the runtime would.
                if let (BinOp::And, V::Bool(false)) | (BinOp::Or, V::Bool(true)) = (op, &a) {
                    return Ok(a);
                }
                let b = self.fold(r)?;
                if matches!(b, V::Static(_) | V::Lazy(_)) {
                    return Err(NotNow::Later);
                }
                fold_binary(*op, a, b, &l.ty).map_err(|m| NotNow::Wrong(e.span, m))
            }
            ExprKind::Error => err(""),
            _ => Err(NotNow::Later),
        }
    }
}

/// `x` as a value of type `ty`.
fn rounded(x: f64, ty: &Type) -> f64 {
    if *ty == Type::Float32 { x as f32 as f64 } else { x }
}

fn fold_binary(op: BinOp, a: ConstValue, b: ConstValue, ty: &Type) -> Result<ConstValue, String> {
    use BinOp::*;
    use ConstValue as V;
    let (least, most) = ty.int_range().unwrap_or((0, 0));
    let fit = |v: i128| if v < least || v > most { Err("integer overflow in constant".to_string()) } else { Ok(V::Int(v)) };
    Ok(match (a, b) {
        (V::Int(x), V::Int(y)) => match op {
            Add => fit(x + y)?,
            Sub => fit(x - y)?,
            Mul => fit(x.checked_mul(y).unwrap_or(i128::MAX))?,
            Div | Rem => {
                if y == 0 {
                    return Err("division by zero in constant".into());
                }
                fit(if op == Div { x / y } else { x % y })?
            }
            BitAnd => V::Int(x & y),
            BitOr => V::Int(x | y),
            BitXor => V::Int(x ^ y),
            Shl | Shr => {
                let bits = 128 - (most - least).leading_zeros();
                if y < 0 || y >= bits as i128 {
                    return Err(format!("shift amount {y} is out of range 0..={}", bits.max(1) - 1));
                }
                // The bits that are shifted out are lost.
                let low = ((x as u128) << y) & ((1u128 << bits) - 1);
                let low = if least < 0 && low >> (bits - 1) == 1 { low as i128 - (1 << bits) } else { low as i128 };
                V::Int(if op == Shl { low } else { x >> y })
            }
            Eq => V::Bool(x == y),
            Ne => V::Bool(x != y),
            Lt => V::Bool(x < y),
            Le => V::Bool(x <= y),
            Gt => V::Bool(x > y),
            Ge => V::Bool(x >= y),
            And | Or => return Err("invalid constant expression".into()),
        },
        (V::Float(x), V::Float(y)) => match op {
            Add => V::Float(rounded(x + y, ty)),
            Sub => V::Float(rounded(x - y, ty)),
            Mul => V::Float(rounded(x * y, ty)),
            Div => V::Float(rounded(x / y, ty)),
            Rem => V::Float(rounded(x % y, ty)),
            Eq => V::Bool(x == y),
            Ne => V::Bool(x != y),
            Lt => V::Bool(x < y),
            Le => V::Bool(x <= y),
            Gt => V::Bool(x > y),
            Ge => V::Bool(x >= y),
            _ => return Err("invalid constant expression".into()),
        },
        (V::Bool(x), V::Bool(y)) => match op {
            And => V::Bool(x && y),
            Or => V::Bool(x || y),
            Eq => V::Bool(x == y),
            Ne => V::Bool(x != y),
            _ => return Err("invalid constant expression".into()),
        },
        (V::Str(x), V::Str(y)) => match op {
            Add => V::Str(x + &y),
            Eq => V::Bool(x == y),
            Ne => V::Bool(x != y),
            Lt => V::Bool(x < y),
            Le => V::Bool(x <= y),
            Gt => V::Bool(x > y),
            Ge => V::Bool(x >= y),
            _ => return Err("invalid constant expression".into()),
        },
        _ => return Err("invalid constant expression".into()),
    })
}

impl TraitMethodInfo {
    /// Its signature for a `Self` that is not known.
    fn own_sig(&self) -> FnSig {
        let this = (self.receiver != Receiver::None).then(|| Type::Param("Self".into()));
        FnSig { params: this.into_iter().chain(self.params.iter().cloned()).collect(), ret: self.ret.clone(), receiver: self.receiver }
    }
}

/// The function that makes a default value of type `ty`. It has those of the type parameters that `ty` mentions.
fn default_fn<'a>(name: String, value: Expr, ty: &TypeExpr, tparams: impl Iterator<Item = &'a TypeParam>) -> Item {
    Item::Fn(FnDecl {
        name,
        name_span: value.span,
        public: true,
        tparams: tparams.filter(|t| type_mentions(ty, &t.name)).cloned().collect(),
        receiver: Receiver::None,
        params: Vec::new(),
        external: None,
        export: None,
        ret: Some(ty.clone()),
        body: Block { span: value.span, stmts: vec![Stmt::Expr(value)] },
        test: None,
        declared: false,
    })
}
