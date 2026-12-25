//! What a program has and does not use: variables, private items, imports, and code after a `return`. The names come from
//! what the checker keeps for `cm lsp` (`look`), so an instance of a generic function counts as its code.
//!
//! What is `pub` can be for other programs, a parameter can be there for its callers, and a name that starts with `_` is
//! meant to be unused. These are never reported, and neither is a method of a trait.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::check::look::{Look, Target};
use crate::diag::{Diagnostic, SourceMap, Span};

/// The items of a program and where they are used.
struct Uses<'a> {
    sm: &'a SourceMap,
    look: &'a Look,
    modules: &'a [Module],
    /// What is declared or used at a place.
    at: HashMap<usize, String>,
    /// Where each thing is used. Its declaration and an import are no uses.
    used: HashMap<String, Vec<usize>>,
    /// The parts of the program where a use of a type does not count: its own methods.
    own: HashMap<String, Vec<Span>>,
    found: Vec<Diagnostic>,
    /// The files of packages, which others write.
    others: HashSet<String>,
}

const NOTE: &str = "a name that starts with `_` can stay unused";

pub fn find(modules: &[Module], look: &Look, sm: &SourceMap) -> Vec<Diagnostic> {
    // Every instance of a generic function has locals of its own, which are declared at the same place.
    let local = |mut id: usize| {
        while let Some(of) = look.copies.get(&id) {
            id = *of;
        }
        look.locals.get(&id).map(|(span, _)| format!("local {}", span.lo))
    };
    let key = |t: &Target| match t {
        Target::Local(id) => local(*id),
        Target::Item(k) => Some(k.clone()),
        Target::Word => None,
    };
    // A module is declared where its file starts, which is nothing that is written there.
    let places = look.places.values().filter(|s| s.hi > s.lo).map(|s| s.lo);
    let mut declared: HashSet<usize> = look.locals.values().map(|(s, _)| s.lo).chain(places).chain(look.bound.keys().copied()).collect();
    for m in modules.iter().filter(|m| !m.prelude) {
        for item in &m.program.items {
            match item {
                Item::Import(i) => {
                    declared.extend([i.span.lo].into_iter().chain(i.alias_span.map(|s| s.lo)));
                    declared.extend(i.names.iter().flat_map(|n| [Some(n.span), n.local_span]).flatten().map(|s| s.lo));
                }
                Item::Impl(i) => {
                    declared.insert(last_at(&i.type_name, i.type_span));
                }
                _ => {}
            }
        }
    }
    let others = modules.iter().filter(|m| m.package).map(|m| sm.path_at(m.start.lo).to_string()).collect();
    let mut u = Uses { sm, look, modules, at: HashMap::new(), used: HashMap::new(), own: HashMap::new(), found: Vec::new(), others };
    for (span, target) in look.uses.iter().filter(|(s, _)| s.hi > s.lo) {
        let Some(k) = key(target) else { continue };
        if !declared.contains(&span.lo) {
            u.used.entry(k.clone()).or_default().push(span.lo);
        }
        u.at.insert(span.lo, k);
    }
    for (span, shown) in look.locals.values() {
        let (word, name) = shown.split_once(' ').unwrap_or_default();
        let name = name.split(':').next().unwrap_or("");
        let what = match word {
            "let" | "var" if !look.given.contains(&span.lo) => "variable",
            "const" => "constant",
            _ => continue,
        };
        if !u.used.contains_key(&format!("local {}", span.lo)) {
            u.report(what, name, *span);
        }
    }
    for m in modules.iter().filter(|m| !m.prelude) {
        u.module(m);
    }
    for span in &look.dead {
        u.add(*span, "this code never runs".to_string(), "what is before it always leaves the block");
    }
    u.found
}

impl Uses<'_> {
    fn add(&mut self, span: Span, message: String, note: &str) {
        // What comes with the language is not the program's, and `cm test` writes a file of its own.
        let path = self.sm.path_at(span.lo);
        if !path.starts_with('<') && !self.others.contains(path) {
            self.found.push(Diagnostic { span, message, notes: vec![note.to_string()], warning: true });
        }
    }

    fn report(&mut self, what: &str, name: &str, span: Span) {
        if !name.starts_with('_') {
            self.add(Span::new(span.lo, span.lo + name.len()), format!("the {what} `{name}` is never used"), NOTE);
        }
    }

    /// Whether what is declared at `span` is used, not counting what is in `own`.
    fn is_used(&self, span: Span, own: &[Span]) -> bool {
        // What the checker does not know is not reported.
        let Some(key) = self.at.get(&span.lo) else { return true };
        self.used.get(key).is_some_and(|all| all.iter().any(|at| !own.iter().any(|s| s.lo <= *at && *at < s.hi)))
    }

    fn module(&mut self, m: &Module) {
        for item in &m.program.items {
            if let Item::Impl(i) = item {
                if let Some(key) = self.at.get(&last_at(&i.type_name, i.type_span)).cloned() {
                    self.own.entry(key).or_default().extend(i.methods.iter().map(all_of));
                }
            }
        }
        let path = self.sm.path_at(m.start.lo).to_string();
        for item in &m.program.items {
            match item {
                Item::Import(i) => {
                    // A name of another file is used in this one. Methods for a type use it too.
                    let extended = |u: &Self, key: &String| {
                        m.program.items.iter().any(|item| matches!(item, Item::Impl(i) if u.at.get(&last_at(&i.type_name, i.type_span)) == Some(key)))
                    };
                    let used = |u: &Self, lo: usize| {
                        u.at.get(&lo).is_none_or(|k| u.used.get(k).is_some_and(|all| all.iter().any(|at| u.sm.path_at(*at) == path)) || extended(u, k))
                    };
                    if i.names.is_empty() && !used(self, i.span.lo) && !self.adds(i.span.lo) {
                        self.imported(&i.alias, i.span);
                    }
                    for n in i.names.iter().filter(|n| !used(self, n.span.lo)).collect::<Vec<_>>() {
                        self.imported(&n.local, n.local_span.unwrap_or(n.span));
                    }
                }
                Item::Fn(f) if f.export.is_none() && f.test.is_none() => {
                    let name = f.name.rsplit('.').next().unwrap_or("");
                    if name != "main" || !m.name.is_empty() {
                        self.function(f, "function");
                    }
                }
                Item::Struct(s) if !s.public => self.of_type("struct", &s.name, s.name_span, s.fields.last().map_or(s.name_span, |f| f.ty.span)),
                Item::Enum(e) if !e.public => {
                    let end = e.variants.last().map_or(e.name_span, |v| v.fields.last().map_or(v.span, |f| f.span));
                    self.of_type("enum", &e.name, e.name_span, end)
                }
                Item::Alias(a) if !a.public => self.of_type("type", &a.name, a.name_span, a.name_span),
                Item::Trait(t) if !t.public => self.of_type("trait", &t.name, t.name_span, t.name_span),
                Item::Impl(i) if i.trait_name.is_none() => {
                    for f in &i.methods {
                        self.function(f, "method");
                    }
                }
                Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, name_span, public: false, .. }) if !self.is_used(*name_span, &[]) => {
                    self.report("constant", name, *name_span);
                }
                _ => {}
            }
        }
    }

    /// Whether the module that is imported at `lo` gives types of other files something that the program uses: methods, or
    /// a trait. It must be imported for that, but nothing has its name.
    fn adds(&self, lo: usize) -> bool {
        let start = |key: Option<&String>| key.and_then(|k| self.look.places.get(k)).map(|s| s.lo);
        let Some(m) = self.modules.iter().find(|m| start(self.at.get(&lo)) == Some(m.start.lo)) else { return false };
        let path = self.sm.path_at(m.start.lo);
        let away = |lo: usize| {
            let used = self.at.get(&lo).and_then(|key| self.used.get(key));
            used.is_some_and(|all| all.iter().map(|at| self.sm.path_at(*at)).any(|p| p != path && !p.starts_with('<')))
        };
        m.program.items.iter().any(|item| {
            let Item::Impl(i) = item else { return false };
            if start(self.at.get(&last_at(&i.type_name, i.type_span))).is_some_and(|lo| self.sm.path_at(lo) == path) {
                return false;
            }
            let of_trait = i.trait_name.as_ref().is_some_and(|(name, span)| {
                // One that comes with the language is used without its name, as `Printable` is by `print`.
                let Some(lo) = start(self.at.get(&last_at(name, *span))).filter(|lo| self.sm.path_at(*lo) != "<prelude>") else { return true };
                let mut traits = self.modules.iter().flat_map(|m| &m.program.items).filter_map(|item| match item {
                    Item::Trait(t) if t.name_span.lo == lo => Some(t),
                    _ => None,
                });
                away(lo) || traits.any(|t| t.methods.iter().any(|f| away(f.decl.name_span.lo)))
            });
            of_trait || i.methods.iter().any(|f| away(f.name_span.lo))
        })
    }

    fn imported(&mut self, name: &str, span: Span) {
        if !name.starts_with('_') {
            self.add(span, format!("the import `{name}` is never used"), "nothing in this file has the name");
        }
    }

    fn function(&mut self, f: &FnDecl, what: &str) {
        if !f.public && !self.is_used(f.name_span, &[all_of(f)]) {
            let name = f.name.split('<').next().unwrap_or("").rsplit('.').next().unwrap_or("").to_string();
            self.report(what, &name, f.name_span);
        }
    }

    fn of_type(&mut self, what: &str, name: &str, span: Span, end: Span) {
        let mut own = self.at.get(&span.lo).and_then(|k| self.own.get(k)).cloned().unwrap_or_default();
        own.push(Span::new(span.lo, end.hi));
        if !self.is_used(span, &own) {
            self.report(what, name, span);
        }
    }
}

/// All of a function, from its name on.
fn all_of(f: &FnDecl) -> Span {
    Span::new(f.name_span.lo, f.body.span.hi.max(f.name_span.hi))
}

/// Where the last part of a name is: `Point` in `shapes.Point`.
fn last_at(name: &str, span: Span) -> usize {
    span.lo + name.rfind('.').map_or(0, |at| at + 1)
}
