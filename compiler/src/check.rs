//! Name resolution, type checking and constant evaluation for CM 0.1.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::diag::{Diagnostics, Span};

pub const BUILTINS: &[&str] = &["print", "input", "len", "exit", "Int", "Float", "String"];

#[derive(Clone)]
pub struct FnSig {
    pub params: Vec<Type>,
    pub ret: Type,
}

#[derive(Clone)]
pub struct StructInfo {
    pub fields: Vec<(String, Type)>,
}

/// What the code generator needs besides the annotated tree.
pub struct Checked {
    pub structs: Vec<(String, StructInfo)>,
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
}

struct Checker<'d> {
    diags: &'d mut Diagnostics,
    structs: HashMap<String, StructInfo>,
    struct_order: Vec<String>,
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
}

pub fn check(program: &mut Program, diags: &mut Diagnostics, need_entry: bool) -> Checked {
    let mut c = Checker {
        diags,
        structs: HashMap::new(),
        struct_order: Vec::new(),
        fns: HashMap::new(),
        globals: HashMap::new(),
        scopes: Vec::new(),
        next_id: 1,
        ret: None,
        loops: Vec::new(),
        script_names: HashSet::new(),
    };
    c.collect_structs(program);
    c.collect_fns(program);
    c.collect_consts(program);

    // Entry point (spec §1.1).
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
        let sig = c.fns["main"].clone();
        if !sig.params.is_empty() || !matches!(sig.ret, Type::Void | Type::Int | Type::Error) {
            c.diags.error_note(
                main_span,
                "`main` must take no parameters and return `Void` or `Int`",
                "write `fn main()`, `fn main() -> Void` or `fn main() -> Int`",
            );
        }
    } else if !has_stmts && need_entry {
        c.diags.error_note(
            Span::new(0, 0),
            "this program has no entry point",
            "add top-level statements, or declare `fn main()`",
        );
    }

    for item in program.items.iter_mut() {
        if let Item::Stmt(s) = item {
            if let Stmt::Bind { kind: BindKind::Let | BindKind::Var, name, .. } = s {
                c.script_names.insert(name.clone());
            }
        }
    }

    for item in program.items.iter_mut() {
        if let Item::Fn(f) = item {
            c.check_fn(f);
        }
    }

    // Script body: one scope holding top-level `let`/`var`.
    c.ret = None;
    c.scopes.push(HashMap::new());
    for item in program.items.iter_mut() {
        if let Item::Stmt(s) = item {
            if matches!(s, Stmt::Bind { kind: BindKind::Const, .. }) {
                continue; // evaluated in `collect_consts`
            }
            c.check_stmt(s);
        }
    }
    c.scopes.pop();

    let main_ret = if main.is_some() && !has_stmts { c.fns.get("main").map(|s| s.ret.clone()) } else { None };
    let structs = c.struct_order.iter().map(|n| (n.clone(), c.structs[n].clone())).collect();
    Checked { structs, fns: c.fns, script: has_stmts, main_ret }
}

fn compatible(a: &Type, b: &Type) -> bool {
    a == b || *a == Type::Error || *b == Type::Error
}

impl Checker<'_> {
    fn fresh_id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn resolve_type(&mut self, t: &TypeExpr) -> Type {
        match t.name.as_str() {
            "Int" => Type::Int,
            "Float" => Type::Float,
            "Bool" => Type::Bool,
            "String" => Type::String,
            "Void" => Type::Void,
            n if self.structs.contains_key(n) => Type::Struct(n.to_string()),
            n => {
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

    // ---- declarations -----------------------------------------------------

    fn collect_structs(&mut self, program: &Program) {
        let decls: Vec<&StructDecl> = program
            .items
            .iter()
            .filter_map(|it| if let Item::Struct(s) = it { Some(s) } else { None })
            .collect();
        for s in &decls {
            if self.structs.contains_key(&s.name) || is_builtin_type(&s.name) {
                self.diags.error(s.name_span, format!("the type `{}` is already defined", s.name));
                continue;
            }
            self.structs.insert(s.name.clone(), StructInfo { fields: Vec::new() });
            self.struct_order.push(s.name.clone());
        }
        for s in &decls {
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
                fields.push((f.name.clone(), ty));
            }
            if let Some(info) = self.structs.get_mut(&s.name) {
                if info.fields.is_empty() {
                    info.fields = fields;
                }
            }
        }
        // A struct may not contain itself.
        let mut bad = HashSet::new();
        for s in &decls {
            let mut path = Vec::new();
            if self.contains_struct(&s.name, &s.name, &mut path) && bad.insert(s.name.clone()) {
                self.diags.error_note(
                    s.name_span,
                    format!("struct `{}` contains itself", s.name),
                    "a struct value cannot hold a value of its own type, directly or through other structs",
                );
            }
        }
        // Emit structs in dependency order for C.
        let mut ordered = Vec::new();
        let mut seen = HashSet::new();
        for n in self.struct_order.clone() {
            self.order_struct(&n, &mut seen, &mut ordered, &bad);
        }
        self.struct_order = ordered;
    }

    fn contains_struct(&self, cur: &str, target: &str, path: &mut Vec<String>) -> bool {
        if path.iter().any(|p| p == cur) {
            return false;
        }
        path.push(cur.to_string());
        let Some(info) = self.structs.get(cur) else { return false };
        for (_, t) in &info.fields {
            if let Type::Struct(n) = t {
                if n == target || self.contains_struct(n, target, path) {
                    return true;
                }
            }
        }
        false
    }

    fn order_struct(&self, n: &str, seen: &mut HashSet<String>, out: &mut Vec<String>, bad: &HashSet<String>) {
        if !seen.insert(n.to_string()) {
            return;
        }
        if let Some(info) = self.structs.get(n) {
            if !bad.contains(n) {
                for (_, t) in &info.fields {
                    if let Type::Struct(m) = t {
                        self.order_struct(m, seen, out, bad);
                    }
                }
            }
        }
        out.push(n.to_string());
    }

    fn collect_fns(&mut self, program: &mut Program) {
        for item in program.items.iter_mut() {
            let Item::Fn(f) = item else { continue };
            if BUILTINS.contains(&f.name.as_str()) {
                self.diags.error(f.name_span, format!("`{}` is a built-in function and cannot be redefined", f.name));
                continue;
            }
            if self.fns.contains_key(&f.name) {
                self.diags.error_note(
                    f.name_span,
                    format!("function `{}` is already defined", f.name),
                    "CM 0.1 has no function overloading",
                );
                continue;
            }
            let mut params = Vec::new();
            let mut seen = HashSet::new();
            for p in f.params.iter_mut() {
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
            self.fns.insert(f.name.clone(), FnSig { params, ret });
        }
    }

    fn collect_consts(&mut self, program: &mut Program) {
        self.scopes.push(HashMap::new()); // empty scope: only earlier constants are visible
        for item in program.items.iter_mut() {
            let Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, name_span, ty, init, .. }) = item else {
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
            if self.globals.contains_key(name.as_str()) {
                self.diags.error(*name_span, format!("constant `{name}` is already defined"));
                continue;
            }
            if let Some(v) = value {
                self.globals.insert(name.clone(), (v, declared.unwrap_or(found)));
            } else {
                // Keep the name defined to avoid cascading "undefined" errors.
                self.globals.insert(name.clone(), (ConstValue::Int(0), Type::Error));
            }
        }
        self.scopes.pop();
    }

    fn check_fn(&mut self, f: &mut FnDecl) {
        let Some(sig) = self.fns.get(&f.name).cloned() else { return };
        // A trailing expression is the function's result (spec §7).
        if sig.ret != Type::Void {
            if let Some(Stmt::Expr(_)) = f.body.stmts.last() {
                let Some(Stmt::Expr(e)) = f.body.stmts.pop() else { unreachable!() };
                let sp = e.span;
                f.body.stmts.push(Stmt::Return(Some(e), sp));
            }
        }
        self.ret = Some(sig.ret.clone());
        self.scopes.push(HashMap::new());
        for (p, ty) in f.params.iter_mut().zip(sig.params.iter()) {
            p.id = self.fresh_id();
            let b = Binding::Local { id: p.id, ty: ty.clone(), kind: LocalKind::Param };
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

    fn check_stmt(&mut self, s: &mut Stmt) -> bool {
        match s {
            Stmt::Bind { kind, name, name_span, ty, init, id } => {
                let declared = ty.as_ref().map(|t| self.resolve_type(t));
                let found = self.expr(init);
                if found == Type::Void {
                    self.diags.error(init.span, "this expression has no value (`Void`)");
                }
                if let Some(d) = &declared {
                    if !compatible(d, &found) {
                        self.diags.error(init.span, format!("expected `{}`, found `{}`", d.name(), found.name()));
                    }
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
                let vt = self.expr(value);
                self.check_assign_target(target);
                match op {
                    None => {
                        if !compatible(&tt, &vt) {
                            self.diags.error(value.span, format!("expected `{}`, found `{}`", tt.name(), vt.name()));
                        }
                    }
                    Some(op) => {
                        let r = self.binary_type(*op, &tt, &vt, *span);
                        if !compatible(&r, &tt) {
                            self.diags.error(*span, format!("`{}=` produces `{}`, but the target is `{}`", op.symbol(), r.name(), tt.name()));
                        }
                    }
                }
                false
            }
            Stmt::Expr(e) => {
                self.expr(e);
                if !matches!(e.kind, ExprKind::Call { .. } | ExprKind::Error) {
                    self.diags.error_note(
                        e.span,
                        "this expression's value is not used",
                        "only function calls can stand alone as statements",
                    );
                }
                false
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
            Stmt::For { var, var_span, start, end, body, id, .. } => {
                for e in [&mut *start, &mut *end] {
                    let t = self.expr(e);
                    if !compatible(&t, &Type::Int) {
                        self.diags.error(e.span, format!("range bounds must be `Int`, found `{}`", t.name()));
                    }
                }
                *id = self.fresh_id();
                self.scopes.push(HashMap::new());
                let b = Binding::Local { id: *id, ty: Type::Int, kind: LocalKind::LoopVar };
                let (var, sp) = (var.clone(), *var_span);
                self.declare(&var, sp, b);
                self.loops.push(false);
                self.block(body);
                self.loops.pop();
                self.scopes.pop();
                false
            }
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
                        let t = self.expr(v);
                        if ret == Type::Void {
                            if t != Type::Error {
                                self.diags.error(v.span, "this function returns `Void`, so `return` cannot have a value");
                            }
                        } else if !compatible(&ret, &t) {
                            self.diags.error(v.span, format!("expected `{}`, found `{}`", ret.name(), t.name()));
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

    fn check_assign_target(&mut self, target: &Expr) {
        let mut root = target;
        let mut via_field = false;
        loop {
            match &root.kind {
                ExprKind::Field(base, _, _) => {
                    root = base;
                    via_field = true;
                }
                ExprKind::Paren(inner) => root = inner,
                _ => break,
            }
        }
        let ExprKind::Name(name, _) = &root.kind else {
            if !matches!(root.kind, ExprKind::Error) {
                self.diags.error(target.span, "cannot assign to this expression");
            }
            return;
        };
        let what = if via_field { format!("a field of `{name}`") } else { format!("`{name}`") };
        match self.lookup(name) {
            Some(Binding::Local { kind: LocalKind::Var, .. }) => {}
            Some(Binding::Local { kind: LocalKind::Let, .. }) => self.diags.error_note(
                target.span,
                format!("cannot assign to {what}: `{name}` was declared with `let`"),
                format!("declare it with `var {name}` to allow changes"),
            ),
            Some(Binding::Local { kind: LocalKind::Param, .. }) => self.diags.error_note(
                target.span,
                format!("cannot assign to {what}: parameters are immutable"),
                format!("copy it first: `var {name} = {name}`"),
            ),
            Some(Binding::Local { kind: LocalKind::LoopVar, .. }) => {
                self.diags.error(target.span, format!("cannot assign to {what}: loop variables are immutable"))
            }
            Some(Binding::Const(..)) => self.diags.error(target.span, format!("cannot assign to {what}: it is a constant")),
            None => {}
        }
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b.clone());
            }
        }
        self.globals.get(name).map(|(v, t)| Binding::Const(v.clone(), t.clone()))
    }

    // ---- expressions ------------------------------------------------------

    fn expr(&mut self, e: &mut Expr) -> Type {
        let t = self.expr_inner(e);
        e.ty = t.clone();
        t
    }

    fn expr_inner(&mut self, e: &mut Expr) -> Type {
        let span = e.span;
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
                    if self.fns.contains_key(&name) || BUILTINS.contains(&name.as_str()) {
                        self.diags.error_note(span, format!("`{name}` is a function"), format!("call it: `{name}(...)`"));
                    } else if self.ret.is_some() && self.script_names.contains(&name) {
                        self.diags.error_note(
                            span,
                            format!("undefined name `{name}`"),
                            "top-level `let`/`var` belong to the script body and are not visible in functions; use `const` or pass it as a parameter",
                        );
                    } else if self.structs.contains_key(&name) {
                        self.diags.error_note(span, format!("`{name}` is a type, not a value"), format!("create one with `{name} {{ ... }}`"));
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
                let callee = callee.clone();
                let callee_span = *callee_span;
                let arg_types: Vec<Type> = args.iter_mut().map(|a| self.expr(a)).collect();
                self.call_type(&callee, callee_span, args, &arg_types, span)
            }
            ExprKind::Field(base, field, fspan) => {
                let bt = self.expr(base);
                match &bt {
                    Type::Struct(n) => {
                        let info = &self.structs[n];
                        match info.fields.iter().find(|(f, _)| f == field) {
                            Some((_, t)) => t.clone(),
                            None => {
                                let fields: Vec<&str> = info.fields.iter().map(|(f, _)| f.as_str()).collect();
                                let note = format!("`{n}` has fields: {}", fields.join(", "));
                                self.diags.error_note(*fspan, format!("struct `{n}` has no field `{field}`"), note);
                                Type::Error
                            }
                        }
                    }
                    Type::Error => Type::Error,
                    t => {
                        self.diags.error(*fspan, format!("`{}` has no fields", t.name()));
                        Type::Error
                    }
                }
            }
            ExprKind::StructLit { name, fields } => {
                let name = name.clone();
                let Some(info) = self.structs.get(&name).cloned() else {
                    for (_, _, v) in fields.iter_mut() {
                        self.expr(v);
                    }
                    self.diags.error(span, format!("unknown struct `{name}`"));
                    return Type::Error;
                };
                let mut seen = HashSet::new();
                for (fname, fspan, value) in fields.iter_mut() {
                    let vt = self.expr(value);
                    if !seen.insert(fname.clone()) {
                        self.diags.error(*fspan, format!("field `{fname}` is given twice"));
                        continue;
                    }
                    match info.fields.iter().find(|(f, _)| f == fname) {
                        Some((_, ft)) => {
                            if !compatible(ft, &vt) {
                                self.diags.error(value.span, format!("field `{fname}` expects `{}`, found `{}`", ft.name(), vt.name()));
                            }
                        }
                        None => self.diags.error(*fspan, format!("struct `{name}` has no field `{fname}`")),
                    }
                }
                let missing: Vec<String> =
                    info.fields.iter().filter(|(f, _)| !seen.contains(f)).map(|(f, _)| format!("`{f}`")).collect();
                if !missing.is_empty() {
                    self.diags.error(span, format!("missing field{} {} in `{name}`", if missing.len() > 1 { "s" } else { "" }, missing.join(", ")));
                }
                Type::Struct(name)
            }
            ExprKind::Error => Type::Error,
        }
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
                (Type::Struct(a), Type::Struct(b)) if a == b => {
                    self.diags.error(span, "structs cannot be compared with `==` in CM 0.1; compare their fields");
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

    fn call_type(&mut self, callee: &str, callee_span: Span, args: &[Expr], arg_types: &[Type], span: Span) -> Type {
        let arity = |c: &mut Self, n: usize| -> bool {
            if args.len() != n {
                c.diags.error(
                    span,
                    format!("`{callee}` takes {n} argument{}, but {} {} given", if n == 1 { "" } else { "s" }, args.len(), if args.len() == 1 { "was" } else { "were" }),
                );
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
                    expect(self, 0, arg_types[0] == Type::String, "a `String`");
                }
                Type::Int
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
                let Some(sig) = self.fns.get(callee).cloned() else {
                    if self.structs.contains_key(callee) {
                        self.diags.error_note(callee_span, format!("`{callee}` is a struct, not a function"), format!("create one with `{callee} {{ field: value }}`"));
                    } else if let Some(Binding::Local { .. } | Binding::Const(..)) = self.lookup(callee) {
                        self.diags.error(callee_span, format!("`{callee}` is not a function"));
                    } else {
                        self.diags.error(callee_span, format!("undefined function `{callee}`"));
                    }
                    return Type::Error;
                };
                if arity(self, sig.params.len()) {
                    for (i, p) in sig.params.iter().enumerate() {
                        if !compatible(p, &arg_types[i]) {
                            self.diags.error(args[i].span, format!("expected `{}`, found `{}`", p.name(), arg_types[i].name()));
                        }
                    }
                }
                sig.ret
            }
        }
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
            ExprKind::Str(parts) => {
                if parts.iter().any(|p| matches!(p, InterpPart::Expr(_))) {
                    return err("string interpolation is evaluated at run time and cannot be used in a `const`");
                }
                Ok(V::Str(parts.iter().map(|p| if let InterpPart::Lit(s) = p { s.as_str() } else { "" }).collect()))
            }
            ExprKind::Name(n, Resolved::Const(v)) => {
                let _ = n;
                Ok(v.clone())
            }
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
            ExprKind::StructLit { .. } => err("struct values cannot be constants in CM 0.1"),
            ExprKind::Field(..) => err("field access is not allowed in a `const`"),
            ExprKind::Error => err("invalid constant expression"),
        }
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
                let r = if op == Div { x.checked_div(y) } else { x.checked_rem(y) };
                V::Int(r.ok_or_else(overflow)?)
            }
            BitAnd => V::Int(x & y),
            BitOr => V::Int(x | y),
            BitXor => V::Int(x ^ y),
            Shl | Shr => {
                if !(0..=63).contains(&y) {
                    return Err(format!("shift amount {y} is out of range 0..=63"));
                }
                V::Int(if op == Shl { x << y } else { x >> y })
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
