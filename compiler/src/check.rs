//! Name resolution, type checking and constant evaluation for CM 0.3.
//!
//! Items are keyed by their *qualified name*: the module name, a `.`, then the item name
//! (`shapes.circle.Circle`); items of the main file use their bare name. Methods are functions
//! keyed `Type.method` (`shapes.circle.Circle.area`). The checker rewrites names in the tree to
//! these keys, and rewrites method calls into plain calls, so the code generator sees one
//! flat program.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::diag::{Diagnostics, Span};

pub const BUILTINS: &[&str] = &["print", "input", "len", "exit", "push", "pop", "Int", "Float", "String"];

#[derive(Clone)]
pub struct FnSig {
    /// Parameter types; for a method, the first one is `self`.
    pub params: Vec<Type>,
    pub ret: Type,
    pub receiver: Receiver,
}

#[derive(Clone)]
pub struct StructInfo {
    pub fields: Vec<(String, Type)>,
}

#[derive(Clone)]
pub struct EnumInfo {
    pub variants: Vec<(String, Vec<Type>)>,
}

/// A user-defined type, in an order where every by-value dependency comes first.
pub enum TypeDecl {
    Struct(String, StructInfo),
    Enum(String, EnumInfo),
}

/// What the code generator needs besides the annotated tree.
pub struct Checked {
    pub types: Vec<TypeDecl>,
    /// Every array type used by the program (as `Type::Array`).
    pub arrays: Vec<Type>,
    pub fns: HashMap<String, FnSig>,
    /// True if the program runs top-level statements instead of `main`.
    pub script: bool,
    /// Result type of `main` in main form.
    pub main_ret: Option<Type>,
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
}

struct Checker<'d> {
    diags: &'d mut Diagnostics,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    type_order: Vec<String>,
    arrays: Vec<Type>,
    fns: HashMap<String, FnSig>,
    globals: HashMap<String, (ConstValue, Type)>,
    scopes: Vec<HashMap<String, Binding>>,
    next_id: usize,
    /// Result type of the function being checked; `None` in the script body.
    ret: Option<Type>,
    /// One entry per enclosing loop: whether it contains a `break`.
    loops: Vec<bool>,
    /// Names of top-level `let`/`var`, for a hint when a function uses one.
    script_names: HashSet<String>,
    /// The module being checked (empty for the main file).
    module: String,
    /// Import aliases of the module being checked: alias -> module name.
    imports: HashMap<String, String>,
    /// Import aliases of every module.
    all_imports: HashMap<String, HashMap<String, String>>,
    /// Module that declares each qualified item (types, functions, methods, constants).
    owner: HashMap<String, String>,
    /// Qualified items declared `pub`.
    public: HashSet<String>,
    /// Fields not declared `pub`, as `TypeKey.field`.
    private_fields: HashSet<String>,
    traits: HashMap<String, TraitInfo>,
    /// (type key, trait key) for every `impl Trait for Type`.
    impls: HashSet<(String, String)>,
    /// Traits each type parameter must implement, while a generic body is checked.
    param_bounds: HashMap<String, Vec<String>>,
    /// The module whose names a function body uses, when it is not the module of its `impl`:
    /// a trait's default method copied into an `impl` in another file.
    fn_module: HashMap<String, String>,
}

#[derive(Clone)]
struct TraitInfo {
    module: String,
    methods: Vec<TraitMethodInfo>,
}

#[derive(Clone)]
struct TraitMethodInfo {
    name: String,
    receiver: Receiver,
    /// Parameter types after `self`.
    params: Vec<Type>,
    ret: Type,
    /// The default body, unchecked, copied into each `impl` that does not give its own.
    default: Option<FnDecl>,
}

pub fn check(modules: &mut [Module], diags: &mut Diagnostics, need_entry: bool) -> Checked {
    let mut c = Checker {
        diags,
        structs: HashMap::new(),
        enums: HashMap::new(),
        type_order: Vec::new(),
        arrays: Vec::new(),
        fns: HashMap::new(),
        globals: HashMap::new(),
        scopes: Vec::new(),
        next_id: 1,
        ret: None,
        loops: Vec::new(),
        script_names: HashSet::new(),
        module: String::new(),
        imports: HashMap::new(),
        all_imports: HashMap::new(),
        owner: HashMap::new(),
        public: HashSet::new(),
        private_fields: HashSet::new(),
        traits: HashMap::new(),
        impls: HashSet::new(),
        param_bounds: HashMap::new(),
        fn_module: HashMap::new(),
    };
    c.collect_imports(modules);
    c.collect_types(modules);
    c.collect_traits(modules);
    c.collect_fns(modules);
    c.check_trait_defaults();
    // Constants, module by module: imported modules come first, so their constants are known.
    for m in modules.iter_mut() {
        c.enter(&m.name);
        c.collect_consts(&mut m.program);
    }

    // Only the main file may run statements; the others only declare things.
    let entry = modules.len() - 1;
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
    } else if !has_stmts && need_entry {
        c.diags.error_note(
            modules[entry].start,
            "this program has no entry point",
            "add top-level statements, or declare `fn main()`",
        );
    }

    for item in modules[entry].program.items.iter() {
        if let Item::Stmt(Stmt::Bind { kind: BindKind::Let | BindKind::Var, name, .. }) = item {
            c.script_names.insert(name.clone());
        }
    }

    for m in modules.iter_mut() {
        c.enter(&m.name);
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
    c.ret = None;
    c.scopes.push(HashMap::new());
    for item in modules[entry].program.items.iter_mut() {
        if let Item::Stmt(s) = item {
            if matches!(s, Stmt::Bind { kind: BindKind::Const, .. }) {
                continue; // evaluated in `collect_consts`
            }
            c.check_stmt(s);
        }
    }
    c.scopes.pop();

    let main_ret = if main.is_some() && !has_stmts { c.fns.get("main").map(|s| s.ret.clone()) } else { None };
    let types = c
        .type_order
        .iter()
        .map(|n| match c.structs.get(n) {
            Some(s) => TypeDecl::Struct(n.clone(), s.clone()),
            None => TypeDecl::Enum(n.clone(), c.enums[n].clone()),
        })
        .collect();
    Checked { types, arrays: c.arrays, fns: c.fns, script: has_stmts, main_ret }
}

/// A position to report a statement at, if it has one.
fn stmt_span(s: &Stmt) -> Option<Span> {
    match s {
        Stmt::Bind { name_span, .. } => Some(*name_span),
        Stmt::Assign { span, .. } | Stmt::Match { span, .. } => Some(*span),
        Stmt::Expr(e) => Some(e.span),
        Stmt::If { branches, .. } => branches.first().map(|(c, _)| c.span),
        Stmt::While { cond, .. } => Some(cond.span),
        Stmt::For { var_span, .. } => Some(*var_span),
        Stmt::Break(sp) | Stmt::Continue(sp) | Stmt::Return(_, sp) => Some(*sp),
        Stmt::Loop { body } | Stmt::Block(body) => Some(body.span),
        Stmt::Error => None,
    }
}

/// Whether a block ends in a value: an expression, or an `if`/`match` with a branch that does.
fn ends_with_value(b: &Block) -> bool {
    match b.stmts.last() {
        Some(Stmt::Expr(_)) => true,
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
        (Type::Array(x), Type::Array(y)) => compatible(x, y),
        _ => a == b,
    }
}

fn article(t: &Type) -> String {
    let n = t.name();
    let an = n.starts_with(['A', 'E', 'I', 'O', 'U']);
    format!("{} `{n}`", if an { "an" } else { "a" })
}

fn is_builtin_type(n: &str) -> bool {
    matches!(n, "Int" | "Float" | "Bool" | "String" | "Void")
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// The part of a qualified name after the module: `shapes.Circle` -> `Circle`.
fn short(q: &str) -> &str {
    q.rsplit('.').next().unwrap_or(q)
}

impl Checker<'_> {
    fn fresh_id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Records array types so the code generator can emit their C support code.
    fn note(&mut self, t: &Type) {
        if let Type::Array(inner) = t {
            if inner.as_ref() == &Type::Error {
                return;
            }
            self.note(inner);
            if !self.arrays.contains(t) {
                self.arrays.push(t.clone());
            }
        }
    }

    // ---- modules and names ------------------------------------------------

    /// Makes `module` the one whose names are being resolved.
    fn enter(&mut self, module: &str) {
        self.module = module.to_string();
        self.imports = self.all_imports.get(module).cloned().unwrap_or_default();
    }

    /// The qualified name of an item declared in the current module.
    fn qualify(&self, name: &str) -> String {
        if self.module.is_empty() { name.to_string() } else { format!("{}.{name}", self.module) }
    }

    /// Whether the current module may use the qualified item `q`.
    fn visible(&self, q: &str) -> bool {
        self.owner.get(q).is_none_or(|m| *m == self.module) || self.public.contains(q)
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
    fn check_visible(&mut self, q: &str, shown: &str, span: Span) {
        if !self.visible(q) {
            self.diags.error_note(
                span,
                format!("`{shown}` is private to its module"),
                "mark it `pub` in its file to use it from other files",
            );
        }
    }

    fn collect_imports(&mut self, modules: &[Module]) {
        let names: HashSet<&str> = modules.iter().map(|m| m.name.as_str()).collect();
        for m in modules {
            let mut map = HashMap::new();
            for it in &m.program.items {
                let Item::Import(imp) = it else { continue };
                let target = imp.path.join(".");
                if !names.contains(target.as_str()) {
                    continue; // the loader already reported it
                }
                if map.insert(imp.alias.clone(), target).is_some() {
                    self.diags.error_note(
                        imp.span,
                        format!("the name `{}` is already used by another import", imp.alias),
                        format!("give one of them another name: `import {} as other`", imp.path.join(".")),
                    );
                }
            }
            self.all_imports.insert(m.name.clone(), map);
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
                let key = format!("{m}.{rest}");
                if self.structs.contains_key(&key) || self.enums.contains_key(&key) {
                    self.check_visible(&key, n, span);
                }
                key
            }
            None => self.qualify(n),
        };
        if self.structs.contains_key(&key) || self.enums.contains_key(&key) {
            Some(key)
        } else {
            None
        }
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
            TypeExprKind::Named(n) => match n.as_str() {
                "Int" => Type::Int,
                "Float" => Type::Float,
                "Bool" => Type::Bool,
                "String" => Type::String,
                "Void" => Type::Void,
                n => {
                    let errors = self.diags.items.len();
                    match self.type_key(n, t.span) {
                        Some(k) if self.structs.contains_key(&k) => Type::Struct(k),
                        Some(k) => Type::Enum(k),
                        None if self.diags.items.len() > errors => Type::Error,
                        None => {
                            let hint = match n {
                                "int" | "i32" | "i64" | "Integer" | "Int64" | "long" => Some("Int"),
                                "float" | "f64" | "f32" | "double" | "Float64" => Some("Float"),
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
        ty
    }

    // ---- declarations -----------------------------------------------------

    fn collect_types(&mut self, modules: &[Module]) {
        let mut order = Vec::new();
        let mut spans = HashMap::new();
        // Pass 1: names.
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let (name, span, is_enum, public) = match it {
                    Item::Struct(s) => (&s.name, s.name_span, false, s.public),
                    Item::Enum(e) => (&e.name, e.name_span, true, e.public),
                    _ => continue,
                };
                let key = self.qualify(name);
                if self.structs.contains_key(&key) || self.enums.contains_key(&key) || is_builtin_type(name) {
                    self.diags.error(span, format!("the type `{name}` is already defined"));
                    continue;
                }
                if is_enum {
                    self.enums.insert(key.clone(), EnumInfo { variants: Vec::new() });
                } else {
                    self.structs.insert(key.clone(), StructInfo { fields: Vec::new() });
                }
                self.owner.insert(key.clone(), m.name.clone());
                if public {
                    self.public.insert(key.clone());
                }
                spans.insert(key.clone(), span);
                order.push(key);
            }
        }
        // Pass 2: members.
        let mut done = HashSet::new();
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
                        }
                        if variants.is_empty() {
                            self.diags.error(e.name_span, format!("enum `{}` needs at least one variant", e.name));
                        }
                        self.enums.get_mut(&key).unwrap().variants = variants;
                    }
                    _ => {}
                }
            }
        }
        // A type may not contain itself by value (arrays are fine: they live on the heap).
        let mut bad = HashSet::new();
        for n in &order {
            let mut path = Vec::new();
            if self.contains_type(n, n, &mut path) && bad.insert(n.clone()) {
                self.diags.error_note(
                    spans[n],
                    format!("type `{n}` contains itself"),
                    "a value cannot hold a value of its own type directly; use an array (`T[]`) for recursive data",
                );
            }
        }
        let mut seen = HashSet::new();
        let mut ordered = Vec::new();
        for n in &order {
            self.order_type(n, &mut seen, &mut ordered, &bad);
        }
        self.type_order = ordered;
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

    fn contains_type(&self, cur: &str, target: &str, path: &mut Vec<String>) -> bool {
        if path.iter().any(|p| p == cur) {
            return false;
        }
        path.push(cur.to_string());
        for t in self.members(cur) {
            if let Type::Struct(n) | Type::Enum(n) = t {
                if n == target || self.contains_type(&n, target, path) {
                    return true;
                }
            }
        }
        false
    }

    fn order_type(&self, n: &str, seen: &mut HashSet<String>, out: &mut Vec<String>, bad: &HashSet<String>) {
        if !seen.insert(n.to_string()) {
            return;
        }
        if !bad.contains(n) {
            for t in self.members(n) {
                if let Type::Struct(m) | Type::Enum(m) = t {
                    self.order_type(&m, seen, out, bad);
                }
            }
        }
        out.push(n.to_string());
    }

    /// Records the signatures of all functions and methods, and renames each `FnDecl` to its
    /// qualified key. A method gets its `self` parameter added in front.
    fn collect_fns(&mut self, modules: &mut [Module]) {
        for m in modules.iter_mut() {
            self.enter(&m.name);
            let module = m.name.clone();
            for item in m.program.items.iter_mut() {
                match item {
                    Item::Fn(f) => {
                        if BUILTINS.contains(&f.name.as_str()) {
                            self.diags.error(f.name_span, format!("`{}` is a built-in function and cannot be redefined", f.name));
                            continue;
                        }
                        let key = self.qualify(&f.name);
                        self.declare_fn(f, key, &module, None);
                    }
                    Item::Impl(imp) => {
                        let key = self.qualify(&imp.type_name);
                        let ty = if self.structs.contains_key(&key) {
                            Type::Struct(key.clone())
                        } else if self.enums.contains_key(&key) {
                            Type::Enum(key.clone())
                        } else {
                            let note = if imp.type_name.contains('.') || is_builtin_type(&imp.type_name) {
                                "methods can only be added to structs and enums declared in the same file"
                            } else {
                                "declare the struct or enum in this file first"
                            };
                            self.diags.error_note(imp.type_span, format!("unknown type `{}`", imp.type_name), note);
                            continue;
                        };
                        let trait_key = match &imp.trait_name {
                            Some((tn, tsp)) => match self.trait_key(tn, *tsp) {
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
                            let declared = self.declare_fn(f, mkey.clone(), &module, Some((&ty, imp.type_span)));
                            if let (Some(tk), true) = (&trait_key, declared) {
                                self.conform(tk, &mkey, f.name_span);
                            }
                        }
                        if let Some(tk) = trait_key {
                            self.complete_impl(imp, &ty, &key, &tk, &module);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Records a function's signature under `key`; returns false if `key` was taken.
    fn declare_fn(&mut self, f: &mut FnDecl, key: String, module: &str, self_ty: Option<(&Type, Span)>) -> bool {
        if self.fns.contains_key(&key) {
            let (what, note) = match self_ty {
                Some(_) => ("method", "a type cannot have two methods with the same name, even from different traits"),
                None => ("function", "CM has no overloading"),
            };
            self.diags.error_note(f.name_span, format!("{what} `{}` is already defined", f.name), note);
            return false;
        }
        let mut params = Vec::new();
        let mut seen = HashSet::new();
        if f.receiver != Receiver::None {
            let (ty, span) = self_ty.expect("receivers are only parsed in `impl` blocks");
            params.push(ty.clone());
            let te = TypeExpr { kind: TypeExprKind::Named(short(&ty.name()).to_string()), span };
            f.params.insert(0, Param { name: "self".into(), ty: te, span: f.name_span, id: 0 });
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
        self.owner.insert(key.clone(), module.to_string());
        if f.public {
            self.public.insert(key.clone());
        }
        self.fns.insert(key.clone(), FnSig { params, ret, receiver: f.receiver });
        f.name = key;
        true
    }

    // ---- traits -----------------------------------------------------------

    /// Resolves a trait name written in the current module (`Describe`, `geo.Describe`).
    fn trait_key(&mut self, n: &str, span: Span) -> Option<String> {
        let key = match n.split_once('.') {
            Some((alias, rest)) => match self.imports.get(alias) {
                Some(m) => format!("{m}.{rest}"),
                None => {
                    self.diags.error_note(span, format!("unknown trait `{n}`"), format!("`{alias}` is not an imported module"));
                    return None;
                }
            },
            None => self.qualify(n),
        };
        if self.traits.contains_key(&key) {
            self.check_visible(&key, n, span);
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

    fn collect_traits(&mut self, modules: &[Module]) {
        for m in modules {
            self.enter(&m.name);
            for it in &m.program.items {
                let Item::Trait(t) = it else { continue };
                let key = self.qualify(&t.name);
                if self.traits.contains_key(&key) || self.structs.contains_key(&key) || self.enums.contains_key(&key) {
                    self.diags.error(t.name_span, format!("the name `{}` is already defined", t.name));
                    continue;
                }
                let mut methods: Vec<TraitMethodInfo> = Vec::new();
                for tm in &t.methods {
                    let d = &tm.decl;
                    if d.receiver == Receiver::None {
                        self.diags.error_note(
                            d.name_span,
                            format!("trait method `{}` needs `self` or `var self`", d.name),
                            "write `fn name(self, ...)`",
                        );
                        continue;
                    }
                    if methods.iter().any(|x| x.name == d.name) {
                        self.diags.error(d.name_span, format!("method `{}` is declared twice in this trait", d.name));
                        continue;
                    }
                    let params = d.params.iter().map(|p| self.resolve_type(&p.ty)).collect();
                    let ret = d.ret.as_ref().map_or(Type::Void, |t| self.resolve_type(t));
                    let default = tm.has_body.then(|| d.clone());
                    methods.push(TraitMethodInfo { name: d.name.clone(), receiver: d.receiver, params, ret, default });
                }
                self.owner.insert(key.clone(), m.name.clone());
                if t.public {
                    self.public.insert(key.clone());
                }
                self.traits.insert(key, TraitInfo { module: m.name.clone(), methods });
            }
        }
    }

    /// How a trait method is written, for error notes.
    fn trait_sig(tm: &TraitMethodInfo) -> String {
        let recv = if tm.receiver == Receiver::Var { "var self" } else { "self" };
        let mut parts = vec![recv.to_string()];
        parts.extend(tm.params.iter().map(|t| t.name()));
        let ret = if tm.ret == Type::Void { String::new() } else { format!(" -> {}", tm.ret.name()) };
        format!("fn {}({}){ret}", tm.name, parts.join(", "))
    }

    /// Checks that method `mkey` of an `impl Trait for Type` matches the trait's declaration.
    fn conform(&mut self, tk: &str, mkey: &str, span: Span) {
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
        let sig = self.fns[mkey].clone();
        let same = sig.receiver == tm.receiver
            && sig.params.len() == tm.params.len() + 1
            && sig.params[1..].iter().zip(&tm.params).all(|(a, b)| compatible(a, b))
            && compatible(&sig.ret, &tm.ret);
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
        if !self.impls.insert((key.to_string(), tk.to_string())) {
            self.diags.error(imp.type_span, format!("`{key}` already implements `{tk}`"));
            return;
        }
        let info = self.traits[tk].clone();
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
            let ok = self.declare_fn(&mut f, mkey.clone(), module, Some((ty, imp.type_span)));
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
                format!("`{key}` does not implement every method of trait `{tk}`"),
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
                let te = TypeExpr { kind: TypeExprKind::Named("Self".into()), span: f.name_span };
                f.params.insert(0, Param { name: "self".into(), ty: te, span: f.name_span, id: 0 });
                let mut params = vec![Type::Param("Self".into())];
                params.extend(tm.params.iter().cloned());
                let sig = FnSig { params, ret: tm.ret.clone(), receiver: tm.receiver };
                self.param_bounds.insert("Self".into(), vec![tk.clone()]);
                self.check_body(&mut f, sig);
                self.param_bounds.clear();
            }
        }
    }

    /// `x.m(args)` where `x` has a type parameter's type: a method of one of its traits.
    fn param_method(&mut self, p: &str, recv: &mut Expr, name: &str, name_span: Span, args: &mut [Expr], span: Span) -> Type {
        let bounds = self.param_bounds.get(p).cloned().unwrap_or_default();
        let found = bounds
            .iter()
            .find_map(|tk| self.traits.get(tk).and_then(|t| t.methods.iter().find(|m| m.name == name)).cloned());
        let Some(tm) = found else {
            for a in args.iter_mut() {
                self.expr(a);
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
        if tm.receiver == Receiver::Var {
            self.check_mutable_place(recv, &format!("call `{name}` (a `var self` method) on"));
        }
        let mut params = vec![Type::Param(p.to_string())];
        params.extend(tm.params.iter().cloned());
        let sig = FnSig { params, ret: tm.ret.clone(), receiver: tm.receiver };
        let mut all: Vec<Expr> = vec![recv.clone()];
        all.extend(args.iter().cloned());
        let t = self.call_user(name, name, &sig, &mut all, 1, span);
        for (a, b) in args.iter_mut().zip(all.into_iter().skip(1)) {
            *a = b;
        }
        t
    }

    fn collect_consts(&mut self, program: &mut Program) {
        self.scopes.push(HashMap::new()); // empty scope: only earlier constants are visible
        for item in program.items.iter_mut() {
            let Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, name_span, ty, init, public, .. }) = item else {
                continue;
            };
            let declared = ty.as_ref().map(|t| self.resolve_type(t));
            let found = self.expr(init);
            if let Some(d) = &declared {
                if !compatible(d, &found) {
                    self.diags.error(init.span, format!("expected `{}`, found `{}`", d.name(), found.name()));
                }
            }
            let value = self.const_value(init);
            let key = self.qualify(name);
            if self.globals.contains_key(key.as_str()) {
                self.diags.error(*name_span, format!("constant `{name}` is already defined"));
                continue;
            }
            self.owner.insert(key.clone(), self.module.clone());
            if *public {
                self.public.insert(key.clone());
            }
            match value {
                Some(v) => self.globals.insert(key, (v, declared.unwrap_or(found))),
                // Keep the name defined to avoid cascading "undefined" errors.
                None => self.globals.insert(key, (ConstValue::Int(0), Type::Error)),
            };
        }
        self.scopes.pop();
    }

    fn check_fn(&mut self, f: &mut FnDecl) {
        let Some(sig) = self.fns.get(&f.name).cloned() else { return };
        self.check_body(f, sig);
    }

    /// Checks a function body against its signature (`self` already among the parameters).
    fn check_body(&mut self, f: &mut FnDecl, sig: FnSig) {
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
        self.scopes.push(HashMap::new());
        for (i, (p, ty)) in f.params.iter_mut().zip(sig.params.iter()).enumerate() {
            p.id = self.fresh_id();
            let kind = match (i, sig.receiver) {
                (0, Receiver::Value) => LocalKind::SelfValue,
                (0, Receiver::Var) => LocalKind::SelfVar,
                _ => LocalKind::Param,
            };
            let b = Binding::Local { id: p.id, ty: ty.clone(), kind };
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
        self.scopes.last_mut().unwrap().insert(name.to_string(), b);
    }

    /// Checks a block in a new scope. Returns true if control never reaches its end.
    fn block(&mut self, b: &mut Block) -> bool {
        self.scopes.push(HashMap::new());
        let d = self.block_stmts(b);
        self.scopes.pop();
        d
    }

    /// Checks a block whose value is its last expression (an arm or branch of a `match` or `if`
    /// used as a value). The value's type is unified with `found`. Returns whether the block
    /// never finishes (it ends in `return`, `break`, ...): such a block needs no value.
    fn value_block(&mut self, b: &mut Block, found: &mut Option<Type>) -> bool {
        promote_trailing(b);
        self.scopes.push(HashMap::new());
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
                if !compatible(&f, &t) {
                    self.diags.error_note(
                        e.span,
                        format!("this branch has type `{}`, but the earlier ones have `{}`", t.name(), f.name()),
                        "every branch of a `match` or `if` used as a value must have the same type",
                    );
                }
                t
            }
            None => self.expr(&mut e),
        };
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
        for s in b.stmts.iter_mut() {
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
        if !compatible(expected, found) {
            self.diags.error(span, format!("expected `{}`, found `{}`", expected.name(), found.name()));
        }
    }

    fn check_stmt(&mut self, s: &mut Stmt) -> bool {
        match s {
            Stmt::Bind { kind, name, name_span, ty, init, id, .. } => {
                let declared = ty.as_ref().map(|t| self.resolve_type(t));
                let found = match &declared {
                    Some(d) => self.expr_expect(init, d),
                    None => self.expr(init),
                };
                if found == Type::Void {
                    self.diags.error(init.span, "this expression has no value (`Void`)");
                }
                if let Some(d) = &declared {
                    self.mismatch(init.span, d, &found);
                }
                let ty = declared.unwrap_or(found);
                let binding = match kind {
                    BindKind::Const => match self.const_value(init) {
                        Some(v) => Binding::Const(v, ty),
                        None => Binding::Const(ConstValue::Int(0), Type::Error),
                    },
                    BindKind::Let | BindKind::Var => {
                        *id = self.fresh_id();
                        let kind = if *kind == BindKind::Let { LocalKind::Let } else { LocalKind::Var };
                        Binding::Local { id: *id, ty, kind }
                    }
                };
                let (name, sp) = (name.clone(), *name_span);
                self.declare(&name, sp, binding);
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
                self.expr(e);
                if !matches!(e.kind, ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Error) {
                    self.diags.error_note(
                        e.span,
                        "this expression's value is not used",
                        "only function calls can stand alone as statements",
                    );
                }
                // `exit(...)` never returns.
                matches!(&e.kind, ExprKind::Call { callee, .. } if callee == "exit")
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
            Stmt::While { cond, body } => {
                self.cond(cond, "the `while` condition");
                self.loops.push(false);
                self.block(body);
                self.loops.pop();
                false
            }
            Stmt::Loop { body } => {
                self.loops.push(false);
                self.block(body);
                let has_break = self.loops.pop().unwrap();
                !has_break
            }
            Stmt::For { var, var_span, iter, body, id } => {
                let elem = match iter {
                    ForIter::Range { start, end, .. } => {
                        for e in [start, end] {
                            let t = self.expr(e);
                            if !compatible(&t, &Type::Int) {
                                self.diags.error(e.span, format!("range bounds must be `Int`, found `{}`", t.name()));
                            }
                        }
                        Type::Int
                    }
                    ForIter::Array(e) => match self.expr(e) {
                        Type::Array(t) => *t,
                        Type::Error => Type::Error,
                        t => {
                            self.diags.error_note(
                                e.span,
                                format!("cannot iterate over `{}`", t.name()),
                                "`for` iterates over an array (`for x in items`) or a range (`for i in 0..n`)",
                            );
                            Type::Error
                        }
                    },
                };
                *id = self.fresh_id();
                self.scopes.push(HashMap::new());
                let b = Binding::Local { id: *id, ty: elem, kind: LocalKind::LoopVar };
                let (var, sp) = (var.clone(), *var_span);
                self.declare(&var, sp, b);
                self.loops.push(false);
                self.block(body);
                self.loops.pop();
                self.scopes.pop();
                false
            }
            Stmt::Match { scrutinee, arms, span } => self.check_match(scrutinee, arms, *span, None),
            Stmt::Break(_) | Stmt::Continue(_) => {
                let is_break = matches!(s, Stmt::Break(_));
                let (Stmt::Break(sp) | Stmt::Continue(sp)) = s else { unreachable!() };
                match self.loops.last_mut() {
                    Some(has_break) => {
                        if is_break {
                            *has_break = true;
                        }
                    }
                    None => {
                        let kw = if is_break { "break" } else { "continue" };
                        self.diags.error(*sp, format!("`{kw}` outside of a loop"));
                    }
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
                        if ret == Type::Void {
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

    // ---- match --------------------------------------------------------------

    /// Checks a `match`. With `value`, it is used as a value and each arm's type is unified there.
    fn check_match(&mut self, scrutinee: &mut Expr, arms: &mut [Arm], span: Span, mut value: Option<&mut Option<Type>>) -> bool {
        let st = self.expr(scrutinee);
        match &st {
            Type::Int | Type::String | Type::Bool | Type::Enum(_) | Type::Error => {}
            t => {
                self.diags.error(
                    scrutinee.span,
                    format!("cannot `match` on `{}`; CM 0.3 matches `Int`, `String`, `Bool` and enums", t.name()),
                );
            }
        }
        let variant_count = match &st {
            Type::Enum(n) => self.enums[n].variants.len(),
            _ => 0,
        };
        let mut covered_variants = vec![false; variant_count];
        let mut covered_bools = [false, false];
        let mut catch_all = false;
        let mut all_diverge = true;

        for arm in arms.iter_mut() {
            if catch_all {
                self.diags.error_note(
                    arm.pattern.span,
                    "this arm can never run",
                    "an earlier arm without a guard already matches every value",
                );
            }
            self.scopes.push(HashMap::new());
            self.check_pattern(&mut arm.pattern, &st);
            if let Some(g) = &mut arm.guard {
                self.cond(g, "a match guard");
            }
            let unguarded = arm.guard.is_none();
            match &arm.pattern.kind {
                PatternKind::Wildcard | PatternKind::Bind { .. } if unguarded => catch_all = true,
                PatternKind::Variant { index, name, .. } if st != Type::Error => {
                    if *index < covered_variants.len() {
                        if covered_variants[*index] && unguarded && !catch_all {
                            self.diags.error(arm.pattern.span, format!("variant `{name}` is already matched by an earlier arm"));
                        }
                        if unguarded {
                            covered_variants[*index] = true;
                        }
                    }
                }
                PatternKind::Bool(b) if unguarded => covered_bools[*b as usize] = true,
                _ => {}
            }
            let d = match value.as_deref_mut() {
                Some(found) => self.value_block(&mut arm.body, found),
                None => self.block_stmts(&mut arm.body),
            };
            if !d {
                all_diverge = false;
            }
            self.scopes.pop();
        }

        let exhaustive = catch_all
            || st == Type::Error
            || (variant_count > 0 && covered_variants.iter().all(|c| *c))
            || (st == Type::Bool && covered_bools[0] && covered_bools[1]);
        if !exhaustive {
            match &st {
                Type::Enum(n) => {
                    let missing: Vec<String> = self.enums[n]
                        .variants
                        .iter()
                        .zip(&covered_variants)
                        .filter(|(_, c)| !**c)
                        .map(|((v, _), _)| format!("`{v}`"))
                        .collect();
                    self.diags.error_note(
                        span,
                        format!("`match` does not cover every `{n}`: missing {}", missing.join(", ")),
                        "add arms for them, or a `_ => ...` arm",
                    );
                }
                t => self.diags.error_note(
                    span,
                    format!("`match` on `{}` does not cover every value", t.name()),
                    "add a `_ => ...` arm",
                ),
            }
        }
        exhaustive && all_diverge && !arms.is_empty()
    }

    fn check_pattern(&mut self, p: &mut Pattern, st: &Type) {
        let span = p.span;
        // Resolve a bare name: a variant of the matched enum, otherwise a new binding.
        if let PatternKind::Ident(name) = &p.kind {
            let name = name.clone();
            let is_variant = matches!(st, Type::Enum(e) if self.enums[e].variants.iter().any(|(v, _)| *v == name));
            p.kind = if is_variant {
                PatternKind::Variant { enum_name: None, name, subs: Vec::new(), parens: false, index: 0 }
            } else {
                PatternKind::Bind { name, id: 0 }
            };
        }
        let type_err = |c: &mut Self, what: &str| {
            if *st != Type::Error {
                c.diags.error(span, format!("{what} pattern cannot match a value of type `{}`", st.name()));
            }
        };
        match &mut p.kind {
            PatternKind::Wildcard | PatternKind::Ident(_) => {}
            PatternKind::Bind { name, id } => {
                *id = self.fresh_id();
                let b = Binding::Local { id: *id, ty: st.clone(), kind: LocalKind::MatchBind };
                let name = name.clone();
                self.declare(&name, span, b);
            }
            PatternKind::Int(_) => {
                if !compatible(st, &Type::Int) {
                    type_err(self, "an `Int`");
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
                    if gk.as_deref() != Some(en.as_str()) {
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
                    if let SubPattern::Bind { name, span, id } = sub {
                        *id = self.fresh_id();
                        let b = Binding::Local { id: *id, ty: ft.clone(), kind: LocalKind::MatchBind };
                        let (name, span) = (name.clone(), *span);
                        self.declare(&name, span, b);
                    }
                }
            }
        }
    }

    // ---- places -------------------------------------------------------------

    /// Checks that `target` is storage that may be changed: a `var`, or a field or element of one.
    fn check_mutable_place(&mut self, target: &Expr, verb: &str) {
        let mut root = target;
        let mut nested = false;
        loop {
            match &root.kind {
                ExprKind::Field(base, _, _) | ExprKind::Index(base, _) => {
                    root = base;
                    nested = true;
                }
                ExprKind::Paren(inner) => root = inner,
                _ => break,
            }
        }
        let ExprKind::Name(name, _) = &root.kind else {
            if !matches!(root.kind, ExprKind::Error) {
                self.diags.error(target.span, format!("cannot {verb} this expression"));
            }
            return;
        };
        let what = if nested { format!("part of `{name}`") } else { format!("`{name}`") };
        match self.lookup(name) {
            Some(Binding::Local { kind: LocalKind::Var | LocalKind::SelfVar, .. }) => {}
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
                format!("copy it first: `var {name} = {name}`"),
            ),
            Some(Binding::Local { kind: LocalKind::LoopVar | LocalKind::MatchBind, .. }) => {
                self.diags.error(target.span, format!("cannot {verb} {what}: it is immutable"))
            }
            Some(Binding::Const(..)) => self.diags.error(target.span, format!("cannot {verb} {what}: it is a constant")),
            None => {}
        }
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b.clone());
            }
        }
        self.globals.get(&self.qualify(name)).map(|(v, t)| Binding::Const(v.clone(), t.clone()))
    }

    /// True if `e` is a bare name that refers to an enum type (not shadowed by a value).
    /// If `e` names a struct or enum type (`Shape`, or `geo.Shape` from an imported module) and
    /// not a value, returns the type's qualified key and how it was written.
    fn names_type(&self, e: &Expr) -> Option<(String, String)> {
        match &e.kind {
            ExprKind::Name(n, _) => {
                let key = self.qualify(n);
                if self.lookup(n).is_none() && (self.enums.contains_key(&key) || self.structs.contains_key(&key)) {
                    return Some((key, n.clone()));
                }
            }
            ExprKind::Field(base, t, _) => {
                let (alias, m) = self.module_alias(base)?;
                let key = format!("{m}.{t}");
                if self.enums.contains_key(&key) || self.structs.contains_key(&key) {
                    return Some((key, format!("{alias}.{t}")));
                }
            }
            _ => {}
        }
        None
    }

    /// Whether the current module may use field `field` of struct `key`.
    fn field_visible(&self, key: &str, field: &str) -> bool {
        self.owner.get(key).is_none_or(|m| *m == self.module) || !self.private_fields.contains(&format!("{key}.{field}"))
    }

    /// Names of the methods (with `self`) of a type, for error notes.
    fn method_names(&self, key: &str) -> Vec<String> {
        let prefix = format!("{key}.");
        let mut v: Vec<String> = self
            .fns
            .iter()
            .filter(|(k, s)| s.receiver != Receiver::None && k.strip_prefix(&prefix).is_some_and(|r| !r.contains('.')))
            .map(|(k, _)| format!("`{}`", short(k)))
            .collect();
        v.sort();
        v
    }

    /// Rewrites `recv.name(args)` into what it means, then checks it. See `ExprKind::MethodCall`.
    fn method_call(&mut self, e: &mut Expr) -> Type {
        let span = e.span;
        let ExprKind::MethodCall { recv, name, name_span, args } = &mut e.kind else { unreachable!() };
        let (name, name_span) = (name.clone(), *name_span);

        // `Type.f(...)`: enum construction, or an associated function.
        if let Some((key, shown)) = self.names_type(recv) {
            self.check_visible(&key, &shown, recv.span);
            let is_variant = self.enums.get(&key).is_some_and(|en| en.variants.iter().any(|(v, _)| *v == name));
            let fkey = format!("{key}.{name}");
            if is_variant || (self.enums.contains_key(&key) && !self.fns.contains_key(&fkey)) {
                let mut args = std::mem::take(args);
                return self.construct_variant(e, key, name, name_span, &mut args, true);
            }
            return match self.fns.get(&fkey).cloned() {
                Some(sig) if sig.receiver == Receiver::None => {
                    self.check_visible(&fkey, &format!("{shown}.{name}"), name_span);
                    let args = std::mem::take(args);
                    e.kind = ExprKind::Call { callee: fkey.clone(), callee_span: name_span, args };
                    let ExprKind::Call { args, .. } = &mut e.kind else { unreachable!() };
                    self.call_user(&fkey, &format!("{shown}.{name}"), &sig, args, 0, span)
                }
                Some(_) => {
                    for a in args.iter_mut() {
                        self.expr(a);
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
                        self.expr(a);
                    }
                    self.diags.error(name_span, format!("`{shown}` has no function `{name}`"));
                    Type::Error
                }
            };
        }

        // `module.f(...)`: a function of an imported module.
        if let Some((alias, m)) = self.module_alias(recv) {
            let fkey = format!("{m}.{name}");
            let shown = format!("{alias}.{name}");
            let sig = self.fns.get(&fkey).cloned().filter(|s| s.receiver == Receiver::None);
            let Some(sig) = sig else {
                for a in args.iter_mut() {
                    self.expr(a);
                }
                let tkey = format!("{m}.{name}");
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
        let rt = self.expr(recv);
        let builtin =
            matches!((&rt, name.as_str()), (Type::Array(_), "push" | "pop" | "len") | (Type::String, "len"));
        if builtin {
            let recv = std::mem::replace(recv.as_mut(), Expr::new(ExprKind::Error, span));
            let mut all = vec![recv];
            all.append(args);
            e.kind = ExprKind::Call { callee: name.clone(), callee_span: name_span, args: all };
            let ExprKind::Call { args, .. } = &mut e.kind else { unreachable!() };
            return self.call_type(&name, name_span, args, span);
        }
        if let Type::Param(p) = &rt {
            let p = p.clone();
            return self.param_method(&p, recv, &name, name_span, args, span);
        }
        let key = match &rt {
            Type::Struct(k) | Type::Enum(k) => k.clone(),
            Type::Error => {
                for a in args.iter_mut() {
                    self.expr(a);
                }
                return Type::Error;
            }
            t => {
                for a in args.iter_mut() {
                    self.expr(a);
                }
                let note = match (t, name.as_str()) {
                    (Type::Array(_), "length" | "count" | "size") | (Type::String, "length" | "count" | "size") => {
                        Some("use `len()`")
                    }
                    (Type::Array(_), _) => Some("arrays have the methods `push`, `pop` and `len`"),
                    (Type::String, _) => Some("strings have the method `len`"),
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
        let Some(sig) = self.fns.get(&fkey).cloned().filter(|s| s.receiver != Receiver::None) else {
            for a in args.iter_mut() {
                self.expr(a);
            }
            let is_field = self.structs.get(&key).is_some_and(|s| s.fields.iter().any(|(f, _)| *f == name));
            if is_field {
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
        let key = format!("{m}.{name}");
        let shown = format!("{alias}.{name}");
        if let Some((v, t)) = self.globals.get(&key).cloned() {
            self.check_visible(&key, &shown, span);
            e.kind = ExprKind::Name(name.to_string(), Resolved::Const(v));
            return t;
        }
        if self.fns.contains_key(&key) {
            self.diags.error_note(e.span, format!("`{shown}` is a function"), format!("call it: `{shown}(...)`"));
        } else if self.enums.contains_key(&key) {
            self.diags.error_note(e.span, format!("`{shown}` is a type, not a value"), format!("write a variant: `{shown}.Variant`"));
        } else {
            self.diags.error(span, format!("module `{alias}` has no item `{name}`"));
        }
        Type::Error
    }

    /// Checks a call of the user function or method `key` (shown as `shown` in errors). The
    /// first `skip` arguments (the receiver) are already checked.
    fn call_user(&mut self, key: &str, shown: &str, sig: &FnSig, args: &mut [Expr], skip: usize, span: Span) -> Type {
        let _ = key;
        for (i, a) in args.iter_mut().enumerate().skip(skip) {
            let t = match sig.params.get(i) {
                Some(p) => self.expr_expect(a, p),
                None => self.expr(a),
            };
            if let Some(p) = sig.params.get(i) {
                self.mismatch(a.span, p, &t);
            }
        }
        if args.len() != sig.params.len() {
            self.arity_error(shown, sig.params.len() - skip, args.len() - skip, span);
        }
        sig.ret.clone()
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
        self.expr(e)
    }

    fn expr(&mut self, e: &mut Expr) -> Type {
        let t = self.expr_inner(e);
        self.note(&t);
        e.ty = t.clone();
        t
    }

    fn expr_inner(&mut self, e: &mut Expr) -> Type {
        let span = e.span;
        if matches!(e.kind, ExprKind::MethodCall { .. }) {
            return self.method_call(e);
        }
        // `Type.Variant` (an enum value without values) and `module.item`.
        if let ExprKind::Field(base, v, vsp) = &e.kind {
            let (v, vsp) = (v.clone(), *vsp);
            if let Some((key, shown)) = self.names_type(base) {
                self.check_visible(&key, &shown, base.span);
                if self.enums.contains_key(&key) {
                    return self.construct_variant(e, key, v, vsp, &mut Vec::new(), false);
                }
                self.diags.error_note(
                    span,
                    format!("`{shown}` is a struct type, not a value"),
                    format!("create one with `{shown} {{ ... }}`, or call a function with `{shown}.{v}(...)`"),
                );
                return Type::Error;
            }
            if let Some((alias, m)) = self.module_alias(base) {
                return self.module_member(e, &alias, &m, &v, vsp);
            }
        }
        match &mut e.kind {
            ExprKind::Int(v) => {
                if *v > i64::MAX as u64 {
                    self.diags.error(span, "integer literal is too large for `Int` (64-bit)");
                    return Type::Error;
                }
                Type::Int
            }
            ExprKind::Float(_) => Type::Float,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::Str(parts) => {
                for p in parts.iter_mut() {
                    if let InterpPart::Expr(x) = p {
                        let t = self.expr(x);
                        if !t.is_printable() {
                            self.diags.error(x.span, format!("a `{}` cannot be interpolated into a string", t.name()));
                        }
                    }
                }
                Type::String
            }
            ExprKind::Name(name, resolved) => match self.lookup(name) {
                Some(Binding::Local { id, ty, .. }) => {
                    *resolved = Resolved::Local(id);
                    ty
                }
                Some(Binding::Const(v, ty)) => {
                    *resolved = Resolved::Const(v);
                    ty
                }
                None => {
                    let name = name.clone();
                    let key = self.qualify(&name);
                    if name == "self" {
                        self.diags.error_note(
                            span,
                            "`self` is only available in methods",
                            "methods are declared in `impl TypeName { fn name(self) { ... } }`",
                        );
                    } else if self.imports.contains_key(&name) {
                        self.diags.error_note(span, format!("`{name}` is a module, not a value"), format!("use one of its items: `{name}.item`"));
                    } else if self.fns.contains_key(&key) || BUILTINS.contains(&name.as_str()) {
                        self.diags.error_note(span, format!("`{name}` is a function"), format!("call it: `{name}(...)`"));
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
            ExprKind::Paren(inner) => self.expr(inner),
            ExprKind::Unary(op, inner) => {
                // `-9223372036854775808` is a valid literal.
                if *op == UnOp::Neg {
                    if let ExprKind::Int(v) = inner.kind {
                        if v == i64::MAX as u64 + 1 {
                            inner.ty = Type::Int;
                            return Type::Int;
                        }
                    }
                }
                let t = self.expr(inner);
                let ok = match op {
                    UnOp::Neg => matches!(t, Type::Int | Type::Float),
                    UnOp::Not => t == Type::Bool,
                    UnOp::BitNot => t == Type::Int,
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
                let lt = self.expr(l);
                let rt = self.expr(r);
                self.binary_type(op, &lt, &rt, span)
            }
            ExprKind::Call { callee, callee_span, args } => {
                // A function of this module: use its qualified key.
                let key = self.qualify(callee);
                if self.fns.get(&key).is_some_and(|s| s.receiver == Receiver::None) {
                    *callee = key;
                }
                let callee = callee.clone();
                let callee_span = *callee_span;
                self.call_type(&callee, callee_span, args, span)
            }
            ExprKind::MethodCall { .. } => unreachable!("handled by `method_call`"),
            ExprKind::Match { scrutinee, arms } => {
                let mut found = None;
                self.check_match(scrutinee, arms, span, Some(&mut found));
                self.branch_type(found, span, "match")
            }
            ExprKind::If { branches, else_block } => {
                let mut found = None;
                for (c, b) in branches.iter_mut() {
                    self.cond(c, "the `if` condition");
                    self.value_block(b, &mut found);
                }
                self.value_block(else_block, &mut found);
                self.branch_type(found, span, "if")
            }
            ExprKind::Field(base, field, fspan) => {
                let bt = self.expr(base);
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
                if !compatible(&it, &Type::Int) {
                    self.diags.error(index.span, format!("an index must be an `Int`, found `{}`", it.name()));
                }
                match bt {
                    Type::Array(t) => *t,
                    Type::Error => Type::Error,
                    Type::String => {
                        self.diags.error(span, "strings cannot be indexed in CM 0.3");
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
                    *name = key;
                }
                let name = name.clone();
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
                let mut seen = HashSet::new();
                for (fname, fspan, value) in fields.iter_mut() {
                    let ft = info.fields.iter().find(|(f, _)| f == fname).map(|(_, t)| t.clone());
                    let vt = match &ft {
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

    fn construct_variant(&mut self, e: &mut Expr, en: String, vname: String, vsp: Span, args: &mut Vec<Expr>, parens: bool) -> Type {
        let info = self.enums[&en].clone();
        let Some(index) = info.variants.iter().position(|(v, _)| *v == vname) else {
            for a in args.iter_mut() {
                self.expr(a);
            }
            let names: Vec<&str> = info.variants.iter().map(|(v, _)| v.as_str()).collect();
            self.diags.error_note(vsp, format!("`{en}` has no variant `{vname}`"), format!("its variants are: {}", names.join(", ")));
            return Type::Error;
        };
        let fields = info.variants[index].1.clone();
        let mut ok = true;
        if fields.is_empty() && parens {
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
            let t = match fields.get(i) {
                Some(ft) => self.expr_expect(a, ft),
                None => self.expr(a),
            };
            if let Some(ft) = fields.get(i) {
                self.mismatch(a.span, ft, &t);
            }
        }
        e.kind = ExprKind::Variant { enum_name: en.clone(), index, args: std::mem::take(args) };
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
            }
            let msg = format!("operator `{}` cannot be applied to `{}` and `{}`", op.symbol(), lt.name(), rt.name());
            match note {
                Some(n) => c.diags.error_note(span, msg, n),
                None => c.diags.error(span, msg),
            }
            Type::Error
        };
        match op {
            Add | Sub | Mul | Div | Rem => match (lt, rt) {
                (Type::Int, Type::Int) => Type::Int,
                (Type::Float, Type::Float) => Type::Float,
                (Type::String, Type::String) if op == Add => Type::String,
                _ => mismatch(self),
            },
            BitAnd | BitOr | BitXor | Shl | Shr => match (lt, rt) {
                (Type::Int, Type::Int) => Type::Int,
                _ => mismatch(self),
            },
            Eq | Ne => match (lt, rt) {
                (Type::Int, Type::Int) | (Type::Float, Type::Float) | (Type::Bool, Type::Bool) | (Type::String, Type::String) => {
                    Type::Bool
                }
                (Type::Enum(a), Type::Enum(b)) if a == b => {
                    if self.enums[a].variants.iter().any(|(_, f)| !f.is_empty()) {
                        self.diags.error_note(
                            span,
                            format!("values of `{a}` cannot be compared with `{}` because some variants carry values", op.symbol()),
                            "use `match` instead",
                        );
                    }
                    Type::Bool
                }
                (Type::Struct(a), Type::Struct(b)) if a == b => {
                    self.diags.error(span, "structs cannot be compared with `==` in CM 0.3; compare their fields");
                    Type::Bool
                }
                (Type::Array(_), Type::Array(_)) => {
                    self.diags.error(span, "arrays cannot be compared with `==` in CM 0.3; compare their elements");
                    Type::Bool
                }
                _ => {
                    mismatch(self);
                    Type::Bool
                }
            },
            Lt | Le | Gt | Ge => match (lt, rt) {
                (Type::Int, Type::Int) | (Type::Float, Type::Float) | (Type::String, Type::String) => Type::Bool,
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

    fn call_type(&mut self, callee: &str, callee_span: Span, args: &mut [Expr], span: Span) -> Type {
        // User functions: check arguments against parameter types (so `[]` gets a type).
        if let Some(sig) = self.fns.get(callee).cloned() {
            return self.call_user(callee, callee, &sig, args, 0, span);
        }
        let arg_types: Vec<Type> = match callee {
            // `push(list, value)`: the value is checked against the element type.
            "push" if args.len() == 2 => {
                let lt = self.expr(&mut args[0]);
                let vt = match &lt {
                    Type::Array(elem) => {
                        let elem = (**elem).clone();
                        self.expr_expect(&mut args[1], &elem)
                    }
                    _ => self.expr(&mut args[1]),
                };
                vec![lt, vt]
            }
            _ => args.iter_mut().map(|a| self.expr(a)).collect(),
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
            "print" => {
                if arity(self, 1) {
                    expect(self, 0, arg_types[0].is_printable(), "an `Int`, `Float`, `Bool` or `String`");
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
                Type::Void
            }
            "Int" | "Float" => {
                if arity(self, 1) {
                    let ok = matches!(arg_types[0], Type::Int | Type::Float | Type::String);
                    expect(self, 0, ok, "an `Int`, `Float` or `String`");
                }
                if callee == "Int" { Type::Int } else { Type::Float }
            }
            "String" => {
                if arity(self, 1) {
                    expect(self, 0, arg_types[0].is_printable(), "an `Int`, `Float`, `Bool` or `String`");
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

    fn arity_error(&mut self, callee: &str, n: usize, given: usize, span: Span) {
        self.diags.error(
            span,
            format!("`{callee}` takes {}, but {} {} given", plural(n, "argument"), given, if given == 1 { "was" } else { "were" }),
        );
    }

    // ---- constants --------------------------------------------------------

    /// Evaluates a type-checked constant initializer, reporting why it is not constant.
    fn const_value(&mut self, e: &Expr) -> Option<ConstValue> {
        if e.ty == Type::Error {
            return None;
        }
        match self.fold(e) {
            Ok(v) => Some(v),
            Err((sp, msg)) => {
                self.diags.error(sp, msg);
                None
            }
        }
    }

    fn fold(&self, e: &Expr) -> Result<ConstValue, (Span, String)> {
        use ConstValue as V;
        let err = |m: &str| Err((e.span, m.to_string()));
        match &e.kind {
            ExprKind::Int(v) => Ok(V::Int(*v as i64)),
            ExprKind::Float(v) => Ok(V::Float(*v)),
            ExprKind::Bool(b) => Ok(V::Bool(*b)),
            ExprKind::Match { .. } | ExprKind::If { .. } => {
                err("`match` and `if` are evaluated at run time and cannot be used in a `const`")
            }
            ExprKind::Str(parts) => {
                if parts.iter().any(|p| matches!(p, InterpPart::Expr(_))) {
                    return err("string interpolation is evaluated at run time and cannot be used in a `const`");
                }
                Ok(V::Str(parts.iter().map(|p| if let InterpPart::Lit(s) = p { s.as_str() } else { "" }).collect()))
            }
            ExprKind::Name(_, Resolved::Const(v)) => Ok(v.clone()),
            ExprKind::Name(n, _) => Err((e.span, format!("`{n}` is not a constant, so it cannot be used in a `const`"))),
            ExprKind::Paren(inner) => self.fold(inner),
            ExprKind::Unary(op, inner) => {
                if let (UnOp::Neg, ExprKind::Int(v)) = (op, &inner.kind) {
                    if *v == i64::MAX as u64 + 1 {
                        return Ok(V::Int(i64::MIN));
                    }
                }
                match (op, self.fold(inner)?) {
                    (UnOp::Neg, V::Int(i)) => i.checked_neg().map(V::Int).ok_or((e.span, "integer overflow in constant".into())),
                    (UnOp::Neg, V::Float(f)) => Ok(V::Float(-f)),
                    (UnOp::Not, V::Bool(b)) => Ok(V::Bool(!b)),
                    (UnOp::BitNot, V::Int(i)) => Ok(V::Int(!i)),
                    _ => err("invalid constant expression"),
                }
            }
            ExprKind::Binary(op, l, r) => {
                let a = self.fold(l)?;
                // Short-circuit like the runtime would.
                if let (BinOp::And, V::Bool(false)) | (BinOp::Or, V::Bool(true)) = (op, &a) {
                    return Ok(a);
                }
                let b = self.fold(r)?;
                fold_binary(*op, a, b).map_err(|m| (e.span, m))
            }
            ExprKind::Call { callee, .. } => Err((e.span, format!("calls (here `{callee}`) are not allowed in a `const`"))),
            ExprKind::StructLit { .. } | ExprKind::ArrayLit(_) | ExprKind::Variant { .. } => {
                err("only `Int`, `Float`, `Bool` and `String` values can be constants in CM 0.3")
            }
            ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::MethodCall { .. } => {
                err("field access and indexing are not allowed in a `const`")
            }
            ExprKind::Error => err("invalid constant expression"),
        }
    }
}

fn fold_binary(op: BinOp, a: ConstValue, b: ConstValue) -> Result<ConstValue, String> {
    use BinOp::*;
    use ConstValue as V;
    let overflow = || "integer overflow in constant".to_string();
    Ok(match (a, b) {
        (V::Int(x), V::Int(y)) => match op {
            Add => V::Int(x.checked_add(y).ok_or_else(overflow)?),
            Sub => V::Int(x.checked_sub(y).ok_or_else(overflow)?),
            Mul => V::Int(x.checked_mul(y).ok_or_else(overflow)?),
            Div | Rem => {
                if y == 0 {
                    return Err("division by zero in constant".into());
                }
                let r = if op == Div { x.checked_div(y) } else { Some(x.wrapping_rem(y)) };
                V::Int(r.ok_or_else(overflow)?)
            }
            BitAnd => V::Int(x & y),
            BitOr => V::Int(x | y),
            BitXor => V::Int(x ^ y),
            Shl | Shr => {
                if !(0..=63).contains(&y) {
                    return Err(format!("shift amount {y} is out of range 0..=63"));
                }
                V::Int(if op == Shl { ((x as u64) << y) as i64 } else { x >> y })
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
            Add => V::Float(x + y),
            Sub => V::Float(x - y),
            Mul => V::Float(x * y),
            Div => V::Float(x / y),
            Rem => V::Float(x % y),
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
