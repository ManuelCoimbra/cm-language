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
    pub late: Option<(String, String)>,
    /// The parameters that can be named where a value is asked for: `(name, key)`.
    pub can_name: Vec<(String, String)>,
    /// The type parameters that can be written there.
    can_type: Vec<String>,
    /// A method of a type and that of its trait, which are renamed together: `fn Dog.name` and `fn Named.name`.
    pub links: Vec<(String, String)>,
    /// Where a field is written as the name of a local too: `Point { x }`, by the field it stands for.
    pub shorthand: Vec<(Span, String)>,
    /// The local that a closure's own copy of it stands for, by the id of the copy.
    pub copies: HashMap<usize, usize>,
    /// The constants that a block declares, by the depth of their scope and their name. They are shown as locals.
    consts: HashMap<(usize, String), usize>,
    /// The parameters of functions, by where they are declared: `param key.name`.
    params: HashMap<usize, String>,
    /// The labels of the loops around the code that is checked.
    labels: Vec<(String, usize)>,
    /// Where the file has `Self`, which the parser replaces with the name of the type.
    pub selfs: HashSet<usize>,
    /// The functions that `impl Data for T {}` stands for. They are not in the file, so nothing in them is looked at.
    pub made: HashSet<String>,
    /// Where `x?` is written. The patterns that the checker writes in for it are there too.
    tried: HashSet<(usize, usize)>,
    /// The method of a trait by that of a trait that needs it: `fn Pet.name` and `fn Named.name`.
    supers: HashMap<String, String>,
    /// Where `import … as name` gives a name.
    pub aliases: HashSet<usize>,
    /// What cannot be renamed, and why.
    pub fixed: HashMap<String, String>,
    /// The locals that patterns declare, by where: also those whose place is that of a field, and those of each part
    /// of `a | b`.
    pub bound: HashMap<usize, usize>,
    /// Where parameters are declared, also those of closures.
    pub given: HashSet<usize>,
    /// The first statement of a block that comes after one which always leaves it.
    pub dead: Vec<Span>,
    /// Where type parameters are declared, by name, in the order of the program.
    tparams: HashMap<String, Vec<Span>>,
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
    let mut last = ' ';
    for c in key.chars() {
        match c {
            '<' => depth += 1,
            '>' if last != '-' => depth -= 1, // not that of `fn(Int) -> Int`
            _ if depth == 0 => out.push(c),
            _ => {}
        }
        last = c;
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
    /// Nothing is shown here: the checker writes it in.
    pub(super) fn look_skip(&mut self, span: Span) {
        if let Some(look) = &mut self.look {
            look.taken.insert((span.lo, span.hi));
        }
    }

    /// `x?`, whose patterns are not written. Nothing is shown on all of it.
    pub(super) fn look_try(&mut self, span: Span) {
        self.look_skip(span);
        if let Some(look) = &mut self.look {
            look.tried.insert((span.lo, span.hi));
        }
    }

    /// Where `written` ends, which is at the start of `span`: `Self` is written for a type whose name can be longer.
    fn look_end(&self, span: Span, written: &str) -> usize {
        let own = self.look.as_ref().is_some_and(|l| l.selfs.contains(&span.lo));
        span.lo + if own { 4 } else { written.len() }
    }

    /// Where the variant of `Shape.Rect` is, written at the start of `span`.
    pub(super) fn look_variant(&self, span: Span, written: &str) -> Span {
        match written.rsplit_once('.') {
            Some((e, v)) => {
                let lo = self.look_end(span, e) + 1;
                Span::new(lo, lo + v.len())
            }
            None => start(span, written.len()),
        }
    }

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
            let key = plain(key.strip_prefix("trait:").unwrap_or(key));
            // `unwrap` and the like of a `Result` without a value.
            let key = match key.strip_prefix("__void_") {
                Some(m) => m.strip_prefix("option_").map_or_else(|| format!("Result.{m}"), |m| format!("Option.{m}")),
                None => key,
            };
            let mut item = format!("{kind} {key}");
            if let Some(own) = self.look.as_ref().and_then(|l| l.supers.get(&item)) {
                item = own.clone();
            }
            self.look_use(span, Target::Item(item));
        }
    }

    /// The name that `import … as name` gives to an item or a module.
    pub(super) fn look_alias(&mut self, span: Option<Span>, kind: &str, key: &str) {
        let Some(span) = span else { return };
        self.look_item(span, kind, key);
        if let Some(look) = &mut self.look {
            look.aliases.insert(span.lo);
        }
    }

    /// A name written with dots at the start of `span`: `shapes.Point`, or `Point`. `key` is what it names.
    pub(super) fn look_path(&mut self, span: Span, written: &str, kind: &str, key: &str) {
        if written.contains('\'') {
            return; // what the checker writes in
        }
        if self.look.as_ref().is_some_and(|l| l.selfs.contains(&span.lo)) {
            return self.look_item(start(span, 4), kind, key);
        }
        if let Some((alias, _)) = written.split_once('.') {
            if let Some(m) = self.imports.get(alias).cloned() {
                self.look_item(start(span, alias.len()), "module", &m);
            }
        }
        let at = last_part(span, written);
        match self.alias_key(written).filter(|_| matches!(kind, "type" | "trait")) {
            Some(alias) => self.look_item(at, "type", &alias), // a name of its own
            None => self.look_item(at, kind, key),
        }
    }

    /// The name of a type parameter: the last one of this name that is declared before it.
    pub(super) fn look_tparam(&mut self, span: Span, name: &str) {
        let declared = self.look.as_ref().and_then(|l| l.tparams.get(name)?.iter().rev().find(|s| s.lo <= span.lo).copied());
        match declared {
            Some(s) => self.look_item(span, "tparam", &s.lo.to_string()),
            None => self.look_skip(span),
        }
    }

    /// The label of a loop that is checked next. It is shown as a local.
    pub(super) fn look_label(&mut self, name: &str, span: Span) {
        let id = usize::MAX - span.lo;
        if let Some(look) = &mut self.look {
            look.locals.entry(id).or_insert((span, format!("{name}: a loop")));
            look.labels.push((name.to_string(), id));
        }
        self.look_use(span, Target::Local(id));
    }

    /// The loop is checked: its label has ended.
    pub(super) fn look_label_end(&mut self) {
        if let Some(look) = &mut self.look {
            look.labels.pop();
        }
    }

    /// `break outer`, which ends with the label.
    pub(super) fn look_label_use(&mut self, span: Span, name: &str) {
        let id = self.look.as_ref().and_then(|l| l.labels.iter().rev().find(|(n, _)| n == name).map(|l| l.1));
        if let Some(id) = id {
            self.look_use(Span::new(span.hi - name.len(), span.hi), Target::Local(id));
        }
    }

    /// The field `f` of `key` is written as the name of a local too.
    fn look_shorthand(&mut self, span: Span, key: &str, f: &str) {
        if let Some(look) = &mut self.look {
            look.shorthand.push((span, format!("field {}.{f}", plain(key))));
        }
    }

    /// The fields that a variant is given, or that its pattern names. A value or a pattern where the name is, is
    /// the name of a local too.
    pub(super) fn look_fields(&mut self, key: &str, fields: &[(String, Span)], values: &[Span]) {
        for ((f, span), value) in fields.iter().zip(values) {
            if span == value {
                self.look_shorthand(*span, key, f);
            } else {
                self.look_item(*span, "field", &format!("{key}.{f}"));
            }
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
        let depth = self.scopes.len() - 1;
        let Some(look) = &mut self.look else { return };
        if name.starts_with("'set") {
            return; // `(a, b) = value`, where `a` is
        }
        if name.starts_with('\'') {
            // What the checker writes in, as for `x?`. Nothing is there to show.
            look.taken.insert((span.lo, span.hi));
            return;
        }
        let (id, ty, kind) = match b {
            Binding::Local { id, ty, kind } => (*id, ty, *kind),
            // A constant of a block has no id.
            Binding::Const(_, ty) => {
                let id = usize::MAX - span.lo;
                look.consts.insert((depth, name.to_string()), id);
                look.locals.entry(id).or_insert((span, format!("const {name}: {}", ty.name())));
                return self.look_use(span, Target::Local(id));
            }
        };
        // Another constant of this name was in a block that has ended.
        look.consts.remove(&(depth, name.to_string()));
        let word = match kind {
            LocalKind::Let | LocalKind::LoopVar | LocalKind::MatchBind => "let ",
            LocalKind::Var | LocalKind::SelfVar | LocalKind::VarParam => "var ",
            LocalKind::Param | LocalKind::SelfValue => "",
        };
        let shown = format!("{word}{name}: {}", ty.name()).replace(PARAM_MARK, "");
        look.locals.entry(id).or_insert((span, shown));
        look.bound.insert(span.lo, id);
        if matches!(kind, LocalKind::Param | LocalKind::VarParam | LocalKind::SelfValue | LocalKind::SelfVar) {
            look.given.insert(span.lo);
        }
        // A parameter that a call names: `f(size: 3)`.
        if let Some(param) = look.params.remove(&span.lo) {
            look.links.push((param, format!("local {id}")));
        }
        self.look_use(span, Target::Local(id));
    }

    /// Before an expression is checked: a name where the editor asks what can be written.
    pub(super) fn look_want(&mut self, e: &Expr) {
        let at = match &e.kind {
            ExprKind::Name(..) => e.span,
            ExprKind::Call { callee_span, .. } => *callee_span,
            _ => return,
        };
        if self.wanted(at) {
            self.look.as_mut().unwrap().can_type = self.subst.keys().cloned().collect();
            self.offer_values();
        }
    }

    /// A name in another part of `a | b`, which is the local of the first one.
    pub(super) fn look_again(&mut self, span: Span, id: usize) {
        if let Some(look) = &mut self.look {
            look.bound.insert(span.lo, id);
        }
        self.look_use(span, Target::Local(id));
    }

    /// The statement `s` never runs.
    pub(super) fn look_dead(&mut self, s: &Stmt) {
        if let (Some(look), Some(span)) = (&mut self.look, super::stmt_span(s)) {
            look.dead.push(span);
        }
    }

    /// A closure's own copy of a local, which is shown as the local.
    pub(super) fn look_copy(&mut self, copy: usize, of: usize) {
        if let Some(look) = &mut self.look {
            look.copies.insert(copy, of);
        }
    }

    /// The name of a constant: one of a block, or of the module.
    pub(super) fn look_const(&mut self, span: Span, name: &str) {
        let depth = self.scopes.iter().rposition(|s| s.contains_key(name));
        match depth.and_then(|d| self.look.as_ref()?.consts.get(&(d, name.to_string())).copied()) {
            Some(id) => self.look_use(span, Target::Local(id)),
            None => {
                let key = self.qualify(name);
                self.look_item(span, "const", &key);
            }
        }
    }

    /// The names in an expression that is checked.
    pub(super) fn look_expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Name(n, Resolved::Local(_)) if n.starts_with("'set") => {}
            ExprKind::Name(n, Resolved::Local(_)) if n.starts_with('\'') => self.look_skip(e.span),
            ExprKind::Name(_, Resolved::Local(id)) => {
                let mut id = *id;
                while let Some(of) = self.look.as_ref().and_then(|l| l.copies.get(&id)) {
                    id = *of;
                }
                self.look_use(e.span, Target::Local(id));
            }
            // Not `module.NAME`, which is looked at where it is checked.
            ExprKind::Name(n, Resolved::Const(_)) if e.span.hi - e.span.lo == n.len() => self.look_const(e.span, n),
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
                    self.look_shorthand(*span, name, f);
                }
            }
            _ => {}
        }
    }

    /// The names in a pattern that is checked, which matches values of type `t`.
    pub(super) fn look_pattern(&mut self, p: &Pattern, t: &Type) {
        let Some(k) = Self::look_owner(t).map(str::to_string) else { return };
        // The patterns that the checker writes in for `x?`.
        if self.look.as_ref().is_some_and(|l| l.tried.contains(&(p.span.lo, p.span.hi))) {
            return;
        }
        // `Rect { w }` stays a struct where the fields are wrong.
        let variant = match &p.kind {
            PatternKind::Variant { enum_name, name, .. } => Some(enum_name.as_ref().map_or_else(|| name.clone(), |e| format!("{e}.{name}"))),
            PatternKind::Struct { name, .. } if self.enums.contains_key(&k) => Some(name.clone()),
            _ => None,
        };
        if let Some(written) = variant {
            if let Some((e, _)) = written.rsplit_once('.') {
                self.look_path(p.span, e, "type", &k);
            }
            let name = written.rsplit('.').next().unwrap_or(&written);
            return self.look_item(self.look_variant(p.span, &written), "variant", &format!("{k}.{name}"));
        }
        if let PatternKind::Struct { name, fields, .. } = &p.kind {
            self.look_path(p.span, name, "type", &k);
            for (f, span, sub) in fields {
                self.look_item(*span, "field", &format!("{k}.{f}"));
                if sub.span == *span {
                    self.look_shorthand(*span, &k, f);
                }
            }
        }
    }

    /// A type that an expression names: `Point` or `shapes.Point`. `key` is what it names.
    pub(super) fn look_names(&mut self, e: &Expr, key: &str) {
        match &e.kind {
            ExprKind::Name(n, _) => self.look_path(e.span, n, "type", key),
            ExprKind::Field(base, n, span) => {
                let mut key = key.to_string();
                if let Some((alias, m)) = self.module_alias(base) {
                    self.look_item(base.span, "module", &m);
                    key = self.alias_key(&format!("{alias}.{n}")).unwrap_or(key);
                }
                self.look_item(*span, "type", &key);
            }
            _ => {}
        }
    }

    /// The name of a type where it is written.
    pub(super) fn look_type(&mut self, t: &TypeExpr, ty: &Type) {
        let (TypeExprKind::Named(n) | TypeExprKind::Applied(n, _)) = &t.kind else { return };
        if n.contains('\'') || (n == "Self" && !self.look.as_ref().is_some_and(|l| l.selfs.contains(&t.span.lo))) {
            return; // what the checker writes in
        }
        let at = last_part(t.span, n);
        self.look_want_type(t.span, n);
        if self.subst.contains_key(n) {
            return self.look_tparam(at, n);
        }
        match ty {
            Type::Dyn(k) => self.look_path(t.span, n, "trait", &k.clone()),
            Type::Struct(k) | Type::Enum(k) => self.look_path(t.span, n, "type", &k.clone()),
            _ => {
                if let Some(k) = self.alias_key(n) {
                    self.look_path(t.span, n, "type", &k);
                }
            }
        }
    }

    /// Where the type parameters of the modules are declared, before any type is looked at.
    pub(super) fn look_tparams(&mut self, modules: &[Module]) {
        let mut found: Vec<&TypeParam> = Vec::new();
        for item in modules.iter().flat_map(|m| &m.program.items) {
            match item {
                Item::Fn(f) => found.extend(&f.tparams),
                Item::Struct(s) => found.extend(&s.tparams),
                Item::Enum(e) => found.extend(&e.tparams),
                Item::Alias(a) => found.extend(&a.tparams),
                Item::Trait(t) => found.extend(t.methods.iter().flat_map(|m| &m.decl.tparams)),
                Item::Impl(i) => {
                    found.extend(&i.tparams);
                    found.extend(i.methods.iter().flat_map(|f| &f.tparams));
                }
                _ => {}
            }
        }
        found.sort_by_key(|t| t.span.lo);
        if let Some(look) = &mut self.look {
            for t in found {
                look.tparams.entry(t.name.clone()).or_default().push(t.span);
            }
        }
    }

    /// The parameters of the function `key`. One without a body has no locals: its parameters are shown here.
    fn look_params(&mut self, key: &str, f: &FnDecl, has_body: bool) {
        for p in f.params.iter().filter(|p| p.name != "self" && !p.name.starts_with('\'')) {
            let param = format!("param {}.{}", plain(key), p.name);
            self.look_place("param", &format!("{key}.{}", p.name), p.span);
            if !has_body {
                self.look_use(p.span, Target::Item(param.clone()));
            }
            if let Some(look) = &mut self.look {
                look.params.insert(p.span.lo, param);
            }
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
                        self.look_alias(i.alias_span, "module", &path);
                    }
                    // The checker gave each function its key as its name, but not where the declaration is wrong.
                    Item::Fn(f) => {
                        let key = if f.declared { f.name.clone() } else { self.qualify(&f.name) };
                        self.look_place("fn", &key, f.name_span);
                        self.look_params(&key, f, f.external.is_none());
                        let attribute = if f.external.is_some() { "extern" } else { "export" };
                        let symbol = f.external.as_ref().map(|x| &x.symbol).or(f.export.as_ref());
                        let name = &key[key.rfind('.').map_or(0, |i| i + 1)..];
                        let fixed = if key == "main" {
                            Some("the program starts in `main`, which cannot be renamed".to_string())
                        } else {
                            symbol.filter(|s| *s == name).map(|s| format!("`{s}` is its name in C too: write `@{attribute}(\"C\", symbol: \"{s}\")` to give it another name here"))
                        };
                        if let (Some(why), Some(look)) = (fixed, &mut self.look) {
                            look.fixed.insert(format!("fn {key}"), why);
                        }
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
                            for (f, span) in v.names.iter().zip(&v.name_spans) {
                                self.look_place("field", &format!("{key}.{}.{f}", v.name), *span);
                            }
                        }
                    }
                    Item::Alias(a) => self.look_place("type", &self.qualify(&a.name), a.name_span),
                    Item::Trait(t) => {
                        let key = self.qualify(&t.name);
                        self.look_place("trait", &key, t.name_span);
                        for tm in &t.methods {
                            let name = format!("{key}.{}", tm.decl.name);
                            self.look_place("fn", &name, tm.decl.name_span);
                            self.look_params(&name, &tm.decl, tm.has_body);
                        }
                        let supers = self.traits.get(&key).map(|t| t.supers.clone()).unwrap_or_default();
                        for s in supers {
                            let names: Vec<String> = self.traits.get(&s).map(|t| t.methods.iter().map(|m| m.name.clone()).collect()).unwrap_or_default();
                            if let Some(look) = &mut self.look {
                                for m in names {
                                    look.supers.insert(format!("fn {key}.{m}"), format!("fn {s}.{m}"));
                                }
                            }
                        }
                    }
                    Item::Impl(i) => {
                        // The methods of `T[]` are those of `Array`.
                        let key = if i.type_name == "[]" { "Array".to_string() } else { self.impl_key(&i.type_name) };
                        for (b, span) in i.tparams.iter().flat_map(|p| &p.bounds) {
                            if self.wanted(last_part(*span, b)) {
                                self.look.as_mut().unwrap().late = Some((self.module.clone(), b.clone()));
                            }
                        }
                        if !i.type_name.starts_with(['[', '(']) {
                            if self.wanted(last_part(i.type_span, &i.type_name)) {
                                let look = self.look.as_mut().unwrap();
                                look.can_type = i.tparams.iter().map(|p| p.name.clone()).collect();
                                look.late = Some((self.module.clone(), i.type_name.clone()));
                            }
                            self.look_path(i.type_span, &i.type_name, "type", &key);
                        }
                        for (p, span) in i.tparams.iter().zip(&i.targ_spans) {
                            self.look_tparam(*span, &p.name);
                        }
                        if let Some((n, span)) = &i.trait_name {
                            if let Some(k) = self.trait_named(n) {
                                self.look_path(*span, n, "trait", &k);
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
                            self.look_params(&name, f, true);
                        }
                    }
                    Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, name_span, .. }) => {
                        self.look_place("const", &self.qualify(name), *name_span)
                    }
                    _ => {}
                }
            }
        }
        let tparams: Vec<Span> = self.look.iter().flat_map(|l| l.tparams.values().flatten().copied()).collect();
        for span in tparams {
            self.look_place("tparam", &span.lo.to_string(), span);
        }
        // A declaration is a use of itself. A parameter is a local where its function is checked.
        let places = self.look.iter().flat_map(|l| l.places.iter().map(|(k, s)| (k.clone(), *s)));
        let mut places: Vec<(String, Span)> = places.filter(|(k, _)| !k.starts_with("param ")).collect();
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

/// The types that come with the language.
const TYPES: &[&str] = &[
    "Bool", "Float", "Float32", "Float64", "Int", "Int8", "Int16", "Int32", "Int64", "String", "UInt8", "UInt16", "UInt32", "UInt64",
    "Void",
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
    fn offer_values(&mut self) {
        let found = self.names(true);
        self.offer(found);
    }

    fn names(&self, locals: bool) -> Vec<(String, Target)> {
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
        for name in self.look.iter().flat_map(|l| &l.can_type) {
            found.push((name.clone(), Target::Item(format!("tparam {name}"))));
        }
        for name in TYPES {
            found.push((name.to_string(), Target::Item(format!("type {name}"))));
        }
        if locals {
            for of in ["Option", "Result"] {
                found.extend(self.look_items(&format!("{of}."), &["variant"]).into_iter().map(|(n, _, k)| (n, Target::Item(format!("variant {k}")))));
            }
            let params = self.look.iter().flat_map(|l| &l.can_name);
            found.extend(params.map(|(n, k)| (format!("{n}:"), Target::Item(format!("param {k}")))));
        }
        for word in KEYWORDS {
            found.push((word.to_string(), Target::Word));
        }
        found
    }

    /// Before the arguments `given` of a call of the function `key` are put in order: where the editor asks for one of them,
    /// the parameters that it can name.
    pub(super) fn look_want_param(&mut self, key: &str, info: &[(String, Option<String>)], given: &[Expr]) {
        let mut next = 0;
        for a in given {
            let params = |from: usize| info[from.min(info.len())..].iter().map(|(n, _)| (n.clone(), format!("{key}.{n}"))).collect::<Vec<_>>();
            if let ExprKind::Named(name, _) = &a.kind {
                if self.wanted(start(a.span, name.len())) {
                    return self.offer(params(next).into_iter().map(|(n, k)| (n, Target::Item(format!("param {k}")))).collect());
                }
                next = info.iter().position(|(n, _)| n == name).map_or(next, |i| i + 1);
            } else {
                if matches!(a.kind, ExprKind::Name(..)) && self.wanted(a.span) {
                    self.look.as_mut().unwrap().can_name = params(next);
                }
                next += 1;
            }
        }
    }

    /// Before the name of a type or a trait is looked up: what can be written there.
    pub(super) fn look_want_type(&mut self, span: Span, written: &str) {
        if self.wanted(last_part(span, written)) {
            self.look.as_mut().unwrap().can_type = self.subst.keys().cloned().collect();
            match &mut self.look {
                // While the declarations are made, nothing is known yet: names are offered once they are.
                Some(look) if look.places.is_empty() => look.late = Some((self.module.clone(), written.to_string())),
                _ => self.offer_path(written),
            }
        }
    }

    /// What can be written where a type or a trait has the name `written`: after `module.`, what the module has.
    pub(super) fn offer_path(&mut self, written: &str) {
        match written.split_once('.') {
            None => {
                let mut found = self.names(false);
                found.retain(|(name, target)| match target {
                    Target::Item(k) => ["type ", "trait ", "module ", "tparam "].iter().any(|kind| k.starts_with(kind)),
                    _ => name == "fn",
                });
                self.offer(found);
            }
            Some((alias, _)) => {
                if let Some(m) = self.imports.get(alias).cloned() {
                    self.offer_module(&m);
                }
            }
        }
    }

    /// What a name with dots stands for, without a check: `Shape.Rect`, or `shapes.Shape`.
    fn look_key(&self, written: &str) -> String {
        match written.split_once('.') {
            Some((first, rest)) => match self.imports.get(first) {
                Some(m) => super::in_module(m, rest),
                None => format!("{}.{rest}", self.local_key(first)),
            },
            None => self.local_key(written),
        }
    }

    /// Before `Point { x: 1, y }` or `Shape.Rect { width }` is checked, as a value or as a pattern: where the editor asks
    /// for a field, those of `owner` that are not given.
    pub(super) fn look_want_field(&mut self, owner: &str, given: &[(String, Span)]) {
        if !given.iter().any(|(_, span)| self.wanted(*span)) {
            return;
        }
        let mut found = Vec::new();
        for (name, _, key) in self.look_items(&format!("{owner}."), &["field"]) {
            if self.field_visible(owner, &name) && !given.iter().any(|(n, span)| *n == name && !self.wanted(*span)) {
                found.push((name, Target::Item(format!("field {key}"))));
            }
        }
        self.offer(found);
    }

    pub(super) fn look_want_fields(&mut self, written: &str, fields: &[(String, Span, Expr)]) {
        let given: Vec<(String, Span)> = fields.iter().map(|(n, span, _)| (n.clone(), *span)).collect();
        self.look_want_field(&self.look_key(written), &given);
    }

    /// Before a pattern for values of type `t` is checked: where the editor asks for a name in it, the variants of
    /// the type, and what else a pattern can start with. Looks into it by itself, as the check stops where a part is
    /// missing.
    pub(super) fn look_want_pattern(&mut self, p: &Pattern, t: &Type) {
        let Some((lo, hi)) = self.look.as_ref().and_then(|l| l.want) else { return };
        if lo < p.span.lo || hi > p.span.hi {
            return;
        }
        let mut t = t.clone();
        let parts: Vec<(&Pattern, Type)> = match (&p.kind, &t) {
            (PatternKind::Or(subs), _) => subs.iter().map(|s| (s, t.clone())).collect(),
            (PatternKind::At { sub, .. }, _) => vec![(&**sub, t.clone())],
            (PatternKind::Array { before, after, .. }, Type::Array(of)) => before.iter().chain(after).map(|s| (s, (**of).clone())).collect(),
            (PatternKind::Tuple(subs), Type::Struct(k)) if self.is_tuple(&t) => {
                subs.iter().zip(&self.structs[k].fields).map(|(s, (_, t))| (s, t.clone())).collect()
            }
            (PatternKind::Struct { fields, .. }, Type::Struct(k)) => {
                let of = &self.structs[k].fields;
                fields.iter().filter_map(|(f, _, s)| Some((s, of.iter().find(|(n, _)| n == f)?.1.clone()))).collect()
            }
            (PatternKind::Variant { name, .. } | PatternKind::Struct { name, .. }, Type::Enum(k)) => {
                let (info, name) = (&self.enums[k], name.rsplit('.').next().unwrap_or(name));
                match (info.variants.iter().position(|(v, _)| v == name), &p.kind) {
                    (Some(i), PatternKind::Variant { subs, .. }) => subs.iter().zip(info.variants[i].1.clone()).collect(),
                    (Some(i), PatternKind::Struct { fields, .. }) => {
                        let slot = |f: &String| info.names[i].iter().position(|n| n == f);
                        fields.iter().filter_map(|(f, _, s)| Some((s, info.variants[i].1[slot(f)?].clone()))).collect()
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        for (sub, t) in parts {
            // `Rect { width }`: the field, for which see below.
            if !matches!(&p.kind, PatternKind::Struct { fields, .. } if fields.iter().any(|(_, span, _)| *span == sub.span)) {
                self.look_want_pattern(sub, &t);
            }
        }
        // The first pattern of a tuple whose other ones are not written yet: `(Circle`.
        if let (true, Type::Struct(k)) = (self.is_tuple(&t), &t) {
            t = self.structs[k].fields[0].1.clone();
        }
        let t = &t;
        let written = match &p.kind {
            PatternKind::Ident(n) => n.clone(),
            PatternKind::Variant { enum_name: Some(e), name, .. } => format!("{e}.{name}"),
            PatternKind::Variant { name, .. } => name.clone(),
            PatternKind::Struct { name, fields, .. } => {
                let given: Vec<(String, Span)> = fields.iter().map(|(n, span, _)| (n.clone(), *span)).collect();
                let owner = match (t, name.contains('.')) {
                    (Type::Enum(k), false) => format!("{}.{name}", plain(k)),
                    _ => self.look_key(name),
                };
                self.look_want_field(&owner, &given);
                name.clone()
            }
            _ => return,
        };
        if !self.wanted(self.look_variant(p.span, &written)) {
            return;
        }
        let mut found = Vec::new();
        if let Some((of, _)) = written.rsplit_once('.') {
            if let Some(m) = self.imports.get(of).cloned() {
                return self.offer_module(&m);
            }
            found = self.look_items(&format!("{}.", self.look_key(of)), &["variant"]);
        }
        let mut found: Vec<(String, Target)> = found.into_iter().map(|(n, _, k)| (n, Target::Item(format!("variant {k}")))).collect();
        if !written.contains('.') {
            // Where the type is not known, as before the `=` of `if let`, those of all types.
            let own = match t {
                Type::Struct(k) | Type::Enum(k) => Some(plain(k)),
                _ => None,
            };
            if *t == Type::Bool {
                found.extend(["false", "true"].map(|w| (w.to_string(), Target::Word)));
            }
            for (name, target) in self.names(false) {
                let Target::Item(item) = &target else { continue };
                let Some((kind, key)) = item.split_once(' ') else { continue };
                let fits = own.as_deref() == Some(key) || *t == Type::Error;
                if kind == "type" && fits {
                    found.extend(self.look_items(&format!("{key}."), &["variant"]).into_iter().map(|(n, _, k)| (n, Target::Item(format!("variant {k}")))));
                }
                if matches!(kind, "const" | "module") || kind == "type" && fits {
                    found.push((name, target));
                }
            }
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

    /// What `T.`, `Self.` and `String.` can take at `span`: the functions without `self` of what the name stands for.
    pub(super) fn look_want_behind(&mut self, name: &str, span: Span) {
        if !self.wanted(span) || self.lookup(name).is_some() {
            return;
        }
        let of = match self.subst.get(name) {
            Some(t) => Some(t.clone()),
            None if name == "Self" => self.self_type.clone(),
            None => Type::basic(name),
        };
        match of {
            Some(Type::Param(p)) => {
                let mut bounds = self.param_bounds.get(&p).cloned().unwrap_or_default();
                bounds.sort();
                let owners = self.with_supers(bounds);
                self.offer_functions(Vec::new(), owners);
            }
            Some(Type::Struct(k) | Type::Enum(k)) => self.offer_type(&k),
            Some(t) => self.offer_type(&t.name()),
            None => {}
        }
    }

    /// The variants and the functions of the type `key`, after `Type.`.
    pub(super) fn offer_type(&mut self, key: &str) {
        let key = plain(key);
        let mut found = Vec::new();
        for (name, _, k) in self.look_items(&format!("{key}."), &["variant"]) {
            found.push((name, Target::Item(format!("variant {k}"))));
        }
        let mut owners = vec![key.clone()];
        owners.extend(self.look_traits(&key));
        self.offer_functions(found, owners);
    }

    fn offer_functions(&mut self, mut found: Vec<(String, Target)>, owners: Vec<String>) {
        for owner in owners {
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
