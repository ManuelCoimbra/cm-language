//! What `cm lsp` asks the checker to keep: where each name is used, what it stands for, and where
//! that is declared. Editors show it when the pointer is on a name, and go to where it is declared.
//! It also tells what can be written where the editor asks: the names after `value.` and the others.
//! The checker keeps it only when asked, so a build does not pay for it.

use super::{Binding, Checker, LocalKind, Receiver};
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
    /// Where the editor asks what can be written: the name that is written there, maybe only in part.
    pub want: Option<(usize, usize)>,
    /// What can be written there, by name.
    pub offered: Option<Vec<(String, Target)>>,
    /// The module where a type is asked for while the declarations are made.
    pub late: Option<String>,
    /// A method of a type and that of its trait, which are renamed together: `fn Dog.name` and `fn Named.name`.
    pub links: Vec<(String, String)>,
    /// Where a field is written as the name of a local too: `Point { x }`, by the field it stands for.
    pub shorthand: Vec<(Span, String)>,
}

pub enum Target {
    Local(usize),
    Item(String),
    /// A keyword.
    Word,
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

/// Where the last part of a name written at the start of `span` is: `Point` in `shapes.Point`.
pub(super) fn last_part(span: Span, written: &str) -> Span {
    let last = written.rsplit('.').next().unwrap_or(written);
    Span::new(span.lo + written.len() - last.len(), span.lo + written.len())
}

/// The span of the first `len` bytes of `span`.
pub(super) fn start(span: Span, len: usize) -> Span {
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
    /// Before an expression is checked: a name where the editor asks what can be written.
    pub(super) fn look_want(&mut self, e: &Expr) {
        let at = match &e.kind {
            ExprKind::Name(..) => e.span,
            ExprKind::Call { callee_span, .. } => *callee_span,
            _ => return,
        };
        if self.wanted(at) {
            self.offer_names(true);
        }
    }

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
                // Not those that the checker writes in, nor `Point { x }`, where the name is the value too.
                for (f, span, _) in fields.iter().filter(|(_, s, v)| *s != e.span && *s != v.span) {
                    self.look_item(*span, "field", &format!("{name}.{f}"));
                }
                // Not the items of a tuple, which are a struct literal of the tuple's type by now.
                for (f, span, _) in fields.iter().filter(|(f, s, v)| *s != e.span && *s == v.span && !f.starts_with(|c: char| c.is_ascii_digit())) {
                    let field = format!("field {}.{f}", plain(name));
                    if let Some(look) = &mut self.look {
                        look.shorthand.push((*span, field));
                    }
                }
            }
            _ => {}
        }
    }

    /// The names in a pattern that is checked, which matches values of type `t`.
    pub(super) fn look_pattern(&mut self, p: &Pattern, t: &Type) {
        let Some(k) = Self::look_owner(t).map(str::to_string) else { return };
        match &p.kind {
            PatternKind::Variant { enum_name, name, .. } => {
                let written = enum_name.as_ref().map_or_else(|| name.clone(), |e| format!("{e}.{name}"));
                self.look_item(last_part(p.span, &written), "variant", &format!("{k}.{name}"))
            }
            PatternKind::Struct { name, fields, .. } => {
                self.look_item(last_part(p.span, name), "type", &k);
                for (f, span, sub) in fields {
                    self.look_item(*span, "field", &format!("{k}.{f}"));
                    if sub.span == *span {
                        let field = format!("field {}.{f}", plain(&k));
                        if let Some(look) = &mut self.look {
                            look.shorthand.push((*span, field));
                        }
                    }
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
        let at = last_part(t.span, n);
        if self.wanted(at) {
            match &mut self.look {
                // While the declarations are made, nothing is known yet: names are offered once they are.
                Some(look) if look.places.is_empty() => look.late = Some(self.module.clone()),
                _ => self.offer_names(false),
            }
        }
        match ty {
            Type::Struct(k) | Type::Enum(k) => self.look_item(at, "type", &k.clone()),
            Type::Dyn(k) => self.look_item(at, "trait", &k.clone()),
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
                    // The checker gave each function its key as its name, but not where the declaration is wrong.
                    Item::Fn(f) => {
                        let key = if f.declared { f.name.clone() } else { self.qualify(&f.name) };
                        self.look_place("fn", &key, f.name_span);
                    }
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
                        self.look_item(last_part(i.type_span, &i.type_name), "type", &key);
                        if let Some((n, span)) = &i.trait_name {
                            if let Some(k) = self.trait_named(n) {
                                self.look_item(*span, "trait", &k);
                                let names: Vec<String> = self.traits.get(&k).map(|t| t.methods.iter().map(|m| m.name.clone()).collect()).unwrap_or_default();
                                if let Some(look) = &mut self.look {
                                    for m in names {
                                        look.links.push((format!("fn {}.{m}", plain(&key)), format!("fn {}.{m}", plain(&k))));
                                    }
                                }
                            }
                        }
                        for f in &i.methods {
                            let name = if f.declared { f.name.clone() } else { format!("{key}.{}", f.name) };
                            self.look_place("fn", &name, f.name_span);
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

/// The words that `cm lsp` offers where a name can be written, after the names of the program.
pub const KEYWORDS: &[&str] = &[
    "break", "const", "continue", "else", "enum", "false", "fn", "for", "if", "impl", "import", "in", "let", "loop", "match",
    "pub", "return", "struct", "test", "trait", "true", "type", "var", "while",
];

impl Checker<'_> {
    /// Whether `span` is where the editor asks what can be written, and nothing is offered yet.
    pub(super) fn wanted(&self, span: Span) -> bool {
        self.look.as_ref().is_some_and(|l| l.offered.is_none() && l.want == Some((span.lo, span.hi)))
    }

    fn offer(&mut self, mut found: Vec<(String, Target)>) {
        // What the compiler writes, which a program cannot name.
        found.retain(|(n, _)| !n.starts_with("__") && !n.contains('\''));
        // The first of each name counts: a local hides an item, a field a method.
        let mut seen = HashSet::new();
        found.retain(|(n, _)| seen.insert(n.clone()));
        found.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(look) = &mut self.look {
            look.offered = Some(found);
        }
    }

    /// The places of the items whose keys are `prefix` and then a name: `(name, kind, key)`, in the order of their keys.
    fn look_items(&self, prefix: &str, kinds: &[&str]) -> Vec<(String, String, String)> {
        let Some(look) = &self.look else { return Vec::new() };
        let mut out = Vec::new();
        for k in look.places.keys() {
            let Some((kind, key)) = k.split_once(' ') else { continue };
            let Some(name) = key.strip_prefix(prefix) else { continue };
            if kinds.contains(&kind) && !name.is_empty() && !name.contains('.') {
                out.push((name.to_string(), kind.to_string(), key.to_string()));
            }
        }
        out.sort();
        out
    }

    /// What can be written where a name is asked for: the locals, the items of the module and of the prelude, what
    /// is imported, and the built-in functions. Where a type is written (`locals` false), the locals are left out.
    pub(super) fn offer_names(&mut self, locals: bool) {
        let mut found = Vec::new();
        for scope in self.scopes.iter().rev().filter(|_| locals) {
            for (name, b) in scope {
                if let Binding::Local { id, .. } = b {
                    if !name.starts_with('\'') && !found.iter().any(|(n, _): &(String, Target)| n == name) {
                        found.push((name.clone(), Target::Local(*id)));
                    }
                }
            }
        }
        // The locals of inner scopes first, so that they hide those of outer ones.
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let prefix = if self.module.is_empty() { String::new() } else { format!("{}.", self.module) };
        let kinds = ["fn", "type", "trait", "const"];
        for (name, kind, key) in self.look_items(&prefix, &kinds) {
            found.push((name, Target::Item(format!("{kind} {key}"))));
        }
        if !prefix.is_empty() {
            for (name, kind, key) in self.look_items("", &kinds) {
                if self.prelude.contains(&name) {
                    found.push((name, Target::Item(format!("{kind} {key}"))));
                }
            }
        }
        let mut selected: Vec<(String, String)> = self.selected.iter().map(|(n, k)| (n.clone(), k.clone())).collect();
        selected.sort();
        for (name, key) in selected {
            if let Some(kind) = kinds.iter().find(|k| self.look.as_ref().is_some_and(|l| l.places.contains_key(&format!("{k} {key}")))) {
                found.push((name, Target::Item(format!("{kind} {key}"))));
            }
        }
        let mut imports: Vec<(String, String)> = self.imports.iter().map(|(a, m)| (a.clone(), m.clone())).collect();
        imports.sort();
        for (alias, m) in imports {
            found.push((alias, Target::Item(format!("module {m}"))));
        }
        for name in ["print", "input", "len", "exit", "panic", "assert", "embed"] {
            found.push((name.to_string(), Target::Item(format!("fn {name}"))));
        }
        for word in KEYWORDS {
            found.push((word.to_string(), Target::Word));
        }
        self.offer(found);
    }

    /// The traits that the type `key` has, with the traits that those need.
    fn look_traits(&self, key: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (t, tk) in &self.impls {
            if plain(t) == key {
                out.push(tk.clone());
            }
        }
        out.sort();
        self.with_supers(out)
    }

    fn with_supers(&self, traits: Vec<String>) -> Vec<String> {
        let mut out = Vec::new();
        for tk in traits {
            let supers = self.traits.get(&tk).map(|t| t.supers.clone()).unwrap_or_default();
            for k in std::iter::once(tk).chain(supers) {
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
        out
    }

    /// Whether the function `key`, which is `name` of `owner`, has `self`.
    fn look_receiver(&self, owner: &str, name: &str, key: &str) -> Option<Receiver> {
        let own = self.fns.get(key).map(|s| s.receiver).or_else(|| self.generics.get(key).map(|g| g.sig.receiver));
        own.or_else(|| self.traits.get(owner)?.methods.iter().find(|m| m.name == name).map(|m| m.receiver))
    }

    /// The fields and the methods of a value of type `t`, after `value.`.
    pub(super) fn offer_members(&mut self, t: &Type) {
        let mut owners = Vec::new();
        let mut found = Vec::new();
        match t {
            Type::Struct(k) | Type::Enum(k) => {
                let key = plain(k);
                for (name, _, _) in self.look_items(&format!("{key}."), &["field"]) {
                    if self.field_visible(k, &name) {
                        found.push((name.clone(), Target::Item(format!("field {key}.{name}"))));
                    }
                }
                owners.push(key.clone());
                owners.extend(self.look_traits(&key));
            }
            Type::Dyn(k) => owners = self.with_supers(vec![k.clone()]),
            Type::Param(p) => {
                let mut bounds = self.param_bounds.get(p).cloned().unwrap_or_default();
                bounds.sort();
                owners = self.with_supers(bounds);
            }
            Type::Array(_) => {
                owners.push("Array".to_string());
                owners.extend(self.look_traits("Array"));
                for name in ["len", "pop", "push"] {
                    found.push((name.to_string(), Target::Item(format!("fn Array.{name}"))));
                }
            }
            Type::String => {
                owners.push("String".to_string());
                owners.extend(self.look_traits("String"));
                found.push(("len".to_string(), Target::Item("fn String.len".to_string())));
            }
            Type::Error => return,
            t => {
                owners.push(t.name());
                owners.extend(self.look_traits(&t.name()));
            }
        }
        for owner in owners {
            for (name, _, key) in self.look_items(&format!("{owner}."), &["fn"]) {
                if self.look_receiver(&owner, &name, &key).is_some_and(|r| r != Receiver::None) && self.visible(&key) {
                    found.push((name, Target::Item(format!("fn {key}"))));
                }
            }
        }
        self.offer(found);
    }

    /// The variants and the functions of the type `key`, after `Type.`.
    pub(super) fn offer_type(&mut self, key: &str) {
        let key = plain(key);
        let mut found = Vec::new();
        for (name, _, k) in self.look_items(&format!("{key}."), &["variant"]) {
            found.push((name, Target::Item(format!("variant {k}"))));
        }
        for owner in std::iter::once(key.clone()).chain(self.look_traits(&key)) {
            for (name, _, k) in self.look_items(&format!("{owner}."), &["fn"]) {
                if self.look_receiver(&owner, &name, &k) == Some(Receiver::None) && self.visible(&k) {
                    found.push((name, Target::Item(format!("fn {k}"))));
                }
            }
        }
        self.offer(found);
    }

    /// The public items of the module `m`, after `module.`.
    pub(super) fn offer_module(&mut self, m: &str) {
        let mut found = Vec::new();
        for (name, kind, key) in self.look_items(&format!("{m}."), &["fn", "type", "trait", "const"]) {
            if self.visible(&key) {
                found.push((name, Target::Item(format!("{kind} {key}"))));
            }
        }
        self.offer(found);
    }
}
