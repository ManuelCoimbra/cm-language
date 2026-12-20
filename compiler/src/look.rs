//! What `cm lsp` asks the checker to keep: where each name is used, what it stands for, and where
//! that is declared. Editors show it when the pointer is on a name, and go to where it is declared.
//! The checker keeps it only when asked, so a build does not pay for it.

use super::{Binding, Checker, LocalKind};
use crate::ast::*;
use crate::diag::Span;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Look {
    /// Each name where it is written, and what it stands for. A declaration is a use of itself.
    pub uses: Vec<(Span, Target)>,
    /// Each local by its id: where it is declared, and how it is shown, as `let x: Int`.
    pub locals: HashMap<usize, (Span, String)>,
    /// Where each item is declared: `fn key`, `type key`, `trait key`, `const key`, `field Type.name`
    /// or `variant Enum.Name`. A key has no type arguments: `Box.get`, and not `Box<Int>.get`.
    pub places: HashMap<String, Span>,
    /// Where a name is used already: only the first of what it stands for counts. The code of a generic
    /// function comes before its instances, and what it shows is kept: `T`, and not `Int`. What the checker
    /// writes in comes after what is written: the `entries()` that a `for` loop calls.
    taken: HashSet<(usize, usize)>,
}

pub enum Target {
    Local(usize),
    Item(String),
}

/// A key without its type arguments: `Box<Int>.get` is `Box.get`.
pub fn plain(key: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in key.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// The span of the first `len` bytes of `span`.
fn start(span: Span, len: usize) -> Span {
    Span::new(span.lo, (span.lo + len).min(span.hi.max(span.lo)))
}

impl Checker<'_> {
    fn look_use(&mut self, span: Span, target: Target) {
        if let Some(look) = &mut self.look {
            if !look.taken.insert((span.lo, span.hi)) {
                return;
            }
            look.uses.push((span, target));
        }
    }

    pub(super) fn look_item(&mut self, span: Span, kind: &str, key: &str) {
        // What the checker writes in, as a default value, is not written in the program.
        if !key.contains('\'') {
            // The method of a trait, which a value of a type parameter has.
            let key = key.strip_prefix("trait:").unwrap_or(key);
            self.look_use(span, Target::Item(format!("{kind} {}", plain(key))));
        }
    }

    fn look_place(&mut self, kind: &str, key: &str, span: Span) {
        if key.contains('\'') {
            return; // what the checker writes in
        }
        if let Some(look) = &mut self.look {
            look.places.entry(format!("{kind} {}", plain(key))).or_insert(span);
        }
    }

    /// The key of the type or the enum that values of `t` are of.
    fn look_owner(t: &Type) -> Option<&str> {
        match t {
            Type::Struct(k) | Type::Enum(k) => Some(k),
            Type::Var(t) => Self::look_owner(t),
            _ => None,
        }
    }

    /// A local, as it is declared.
    pub(super) fn look_local(&mut self, name: &str, span: Span, b: &Binding) {
        let Binding::Local { id, ty, kind } = b else { return };
        let Some(look) = &mut self.look else { return };
        let word = match kind {
            LocalKind::Let | LocalKind::LoopVar | LocalKind::MatchBind => "let ",
            LocalKind::Var | LocalKind::SelfVar | LocalKind::VarParam => "var ",
            LocalKind::Param | LocalKind::SelfValue => "",
        };
        let shown = format!("{word}{name}: {}", ty.name()).replace(PARAM_MARK, "");
        look.locals.entry(*id).or_insert((span, shown));
        self.look_use(span, Target::Local(*id));
    }

    /// The names in an expression that is checked.
    pub(super) fn look_expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Name(_, Resolved::Local(id)) => self.look_use(e.span, Target::Local(*id)),
            ExprKind::Name(n, Resolved::Const(_)) => {
                let key = self.qualify(n);
                self.look_item(e.span, "const", &key);
            }
            ExprKind::Call { callee, callee_span, .. } => self.look_item(*callee_span, "fn", callee),
            ExprKind::FnRef(key) => self.look_item(e.span, "fn", key),
            ExprKind::Field(base, name, span) => {
                if let Some(k) = Self::look_owner(&base.ty) {
                    self.look_item(*span, "field", &format!("{k}.{name}"));
                }
            }
            ExprKind::StructLit { name, fields } => {
                self.look_item(e.span, "type", name);
                // Not those that the checker writes in, nor `Point { x }`, where the name is the value too.
                for (f, span, _) in fields.iter().filter(|(_, s, v)| *s != e.span && *s != v.span) {
                    self.look_item(*span, "field", &format!("{name}.{f}"));
                }
            }
            ExprKind::Variant { enum_name, index, .. } => {
                if let Some((v, _)) = self.enums.get(enum_name).and_then(|i| i.variants.get(*index)) {
                    let key = format!("{enum_name}.{v}");
                    self.look_item(e.span, "variant", &key);
                }
            }
            _ => {}
        }
    }

    /// The names in a pattern that is checked, which matches values of type `t`.
    pub(super) fn look_pattern(&mut self, p: &Pattern, t: &Type) {
        let Some(k) = Self::look_owner(t).map(str::to_string) else { return };
        match &p.kind {
            PatternKind::Variant { name, .. } => self.look_item(p.span, "variant", &format!("{k}.{name}")),
            PatternKind::Struct { fields, .. } => {
                self.look_item(p.span, "type", &k);
                for (f, span, _) in fields {
                    self.look_item(*span, "field", &format!("{k}.{f}"));
                }
            }
            _ => {}
        }
    }

    /// A type that an expression names: `Point` or `shapes.Point`. `key` is what it names.
    pub(super) fn look_names(&mut self, e: &Expr, key: &str) {
        match &e.kind {
            ExprKind::Name(..) => self.look_item(e.span, "type", key),
            ExprKind::Field(base, _, span) => {
                if let Some((_, m)) = self.module_alias(base) {
                    self.look_item(base.span, "module", &m);
                }
                self.look_item(*span, "type", key);
            }
            _ => {}
        }
    }

    /// The name of a type where it is written.
    pub(super) fn look_type(&mut self, t: &TypeExpr, ty: &Type) {
        let (TypeExprKind::Named(n) | TypeExprKind::Applied(n, _)) = &t.kind else { return };
        match ty {
            Type::Struct(k) | Type::Enum(k) => self.look_item(start(t.span, n.len()), "type", &k.clone()),
            Type::Dyn(k) => self.look_item(start(t.span, n.len()), "trait", &k.clone()),
            _ => {}
        }
    }

    /// Where the items of the modules are declared, once their names are known.
    pub(super) fn look_places(&mut self, modules: &[Module]) {
        for m in modules {
            self.enter(&m.name);
            if !m.name.is_empty() {
                self.look_place("module", &m.name, m.start);
            }
            for item in &m.program.items {
                match item {
                    Item::Import(i) => {
                        let path = i.path.join(".");
                        self.look_item(i.span, "module", &path);
                    }
                    // The checker gave each function its key as its name.
                    Item::Fn(f) if f.declared => self.look_place("fn", &f.name, f.name_span),
                    Item::Struct(s) => {
                        let key = self.qualify(&s.name);
                        self.look_place("type", &key, s.name_span);
                        for f in &s.fields {
                            self.look_place("field", &format!("{key}.{}", f.name), f.span);
                        }
                    }
                    Item::Enum(e) => {
                        let key = self.qualify(&e.name);
                        self.look_place("type", &key, e.name_span);
                        for v in &e.variants {
                            self.look_place("variant", &format!("{key}.{}", v.name), v.span);
                        }
                    }
                    Item::Alias(a) => self.look_place("type", &self.qualify(&a.name), a.name_span),
                    Item::Trait(t) => {
                        let key = self.qualify(&t.name);
                        self.look_place("trait", &key, t.name_span);
                        for tm in &t.methods {
                            self.look_place("fn", &format!("{key}.{}", tm.decl.name), tm.decl.name_span);
                        }
                    }
                    Item::Impl(i) => {
                        let key = self.impl_key(&i.type_name);
                        self.look_item(start(i.type_span, i.type_name.len()), "type", &key);
                        if let Some((n, span)) = &i.trait_name {
                            if let Some(k) = self.trait_named(n) {
                                self.look_item(*span, "trait", &k);
                            }
                        }
                        for f in i.methods.iter().filter(|f| f.declared) {
                            self.look_place("fn", &f.name, f.name_span);
                        }
                    }
                    Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, name_span, .. }) => {
                        self.look_place("const", &self.qualify(name), *name_span)
                    }
                    _ => {}
                }
            }
        }
        // A declaration is a use of itself.
        let mut places: Vec<(String, Span)> = self.look.iter().flat_map(|l| l.places.iter().map(|(k, s)| (k.clone(), *s))).collect();
        places.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, span) in places {
            self.look_use(span, Target::Item(key));
        }
    }
}
