//! Which closures may be kept after the call that they are given to, and which variables closures change.
//!
//! A closure that is only called while the function around it runs can use the variables themselves. One
//! that may be kept (stored, returned, given to a thread) outlives them, and has copies. A function
//! keeps what it is given unless all it does with its parameter is to call it, or to give it to functions
//! that do not keep it. So this looks at the whole program at once, after everything is checked.

use super::{place_of, short, Change, FnSig, Place, Static};
use crate::ast::*;
use crate::diag::{Diagnostics, Span};
use crate::maps::{HashMap, HashSet};

#[derive(Default)]
pub struct Shared {
    /// What closures use in its place and do not copy, by the ids inside them.
    pub captures: HashSet<usize>,
    /// The locals whose value is a closure that changes variables.
    pub closures: HashSet<usize>,
    /// The first capture of each closure that is not kept, by its id inside: these need no memory of their own.
    pub here: HashSet<usize>,
}

/// Where a function value goes.
#[derive(Clone)]
enum Goes {
    Kept,
    Called,
    /// To a parameter of a function, by its key.
    Given(String, usize),
    /// To a local that always has this value.
    Named(usize),
}

/// A function value as it is written: a closure or a local.
#[derive(Clone, Copy)]
enum Value {
    Closure(usize),
    Local(usize),
}

struct Call {
    /// What the call can change.
    places: Vec<(Place, Span)>,
    values: Vec<(Value, Option<Span>)>,
}

struct Closure {
    goes: Goes,
    kept: bool,
    captures: Vec<usize>,
    changes: Vec<Place>,
}

struct Keeps<'a> {
    fns: &'a HashMap<String, FnSig>,
    params: HashMap<String, Vec<usize>>,
    closures: Vec<Closure>,
    /// For each local that a closure captured: the one outside, and the closure.
    outer: HashMap<usize, (usize, usize)>,
    uses: Vec<(usize, Goes)>,
    kept: HashSet<usize>,
    named: HashMap<usize, Value>,
    calls: Vec<Call>,
}

pub fn find(modules: &[Module], instances: &[FnDecl], statics: &[Static], fns: &HashMap<String, FnSig>, changes: &[Change], diags: &mut Diagnostics) -> Shared {
    let mut k = Keeps {
        fns,
        params: HashMap::default(),
        closures: Vec::new(),
        outer: HashMap::default(),
        uses: Vec::new(),
        kept: HashSet::default(),
        named: HashMap::default(),
        calls: Vec::new(),
    };
    let items = || modules.iter().flat_map(|m| &m.program.items);
    for item in items() {
        match item {
            Item::Fn(f) => k.function(f),
            Item::Impl(i) => i.methods.iter().for_each(|f| k.function(f)),
            _ => {}
        }
    }
    instances.iter().for_each(|f| k.function(f));
    statics.iter().for_each(|s| k.expr(&s.value));
    for item in items() {
        if let Item::Stmt(s) = item {
            k.stmt(s);
        }
    }
    k.spread();
    k.solve(changes, diags)
}

impl Keeps<'_> {
    // ---- the program ----

    fn function(&mut self, f: &FnDecl) {
        if f.external.is_none() && self.fns.contains_key(&f.name) {
            self.params.insert(f.name.clone(), f.params.iter().map(|p| p.id).collect());
            self.block(&f.body);
        }
    }

    fn block(&mut self, b: &Block) {
        b.stmts.iter().for_each(|s| self.stmt(s));
    }

    fn branches(&mut self, branches: &[(Expr, Block)], other: Option<&Block>) {
        for (cond, body) in branches {
            self.expr(cond);
            self.block(body);
        }
        other.iter().for_each(|b| self.block(b));
    }

    fn arms(&mut self, arms: &[Arm]) {
        for a in arms {
            for g in &a.guard {
                let (Guard::Cond(e) | Guard::Let(_, e)) = g;
                self.expr(e);
            }
            self.block(&a.body);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Bind { kind: BindKind::Const, .. } | Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error => {}
            Stmt::Bind { kind: BindKind::Let, init, id, .. } => {
                if let Some(v) = self.value(init, Goes::Named(*id)) {
                    self.named.insert(*id, v);
                }
            }
            Stmt::Bind { init, .. } => self.expr(init),
            Stmt::BindPattern { init, else_block, .. } => {
                self.expr(init);
                else_block.iter().for_each(|b| self.block(b));
            }
            Stmt::Assign { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            Stmt::Expr(e) => self.expr(e),
            Stmt::If { branches, else_block } => self.branches(branches, else_block.as_ref()),
            Stmt::While { cond, body } => {
                self.expr(cond);
                self.block(body);
            }
            Stmt::For { iter, body, .. } => {
                match iter {
                    ForIter::Range { start, end, .. } => {
                        self.expr(start);
                        self.expr(end);
                    }
                    ForIter::Array(e) => self.expr(e),
                }
                self.block(body);
            }
            Stmt::Match { scrutinee, arms, .. } => {
                self.expr(scrutinee);
                self.arms(arms);
            }
            Stmt::Labeled(_, _, s) => self.stmt(s),
            Stmt::Return(value, _) => value.iter().for_each(|e| self.expr(e)),
            Stmt::Loop { body } | Stmt::Defer(body, _) | Stmt::Block(body) => self.block(body),
        }
    }

    fn expr(&mut self, e: &Expr) {
        self.value(e, Goes::Kept);
    }

    fn exprs(&mut self, es: &[Expr]) {
        es.iter().for_each(|e| self.expr(e));
    }

    /// An expression whose value goes there, if it is a function.
    fn value(&mut self, e: &Expr, goes: Goes) -> Option<Value> {
        match &e.kind {
            ExprKind::Paren(x) => return self.value(x, goes),
            ExprKind::Lambda(l) => {
                let at = self.closures.len();
                let captures = l.captures.iter().map(|c| c.inner).collect();
                self.closures.push(Closure { goes, kept: false, captures, changes: Vec::new() });
                for c in &l.captures {
                    self.outer.insert(c.inner, (c.outer, at));
                }
                self.block(&l.body);
                return Some(Value::Closure(at));
            }
            ExprKind::Name(_, Resolved::Local(id)) => {
                if matches!(e.ty, Type::Fn(..)) {
                    self.uses.push((*id, goes));
                    return Some(Value::Local(*id));
                }
            }
            ExprKind::Call { callee, args, .. } => {
                let receiver = self.fns.get(callee).is_some_and(|s| s.receiver == super::Receiver::Var);
                self.call(None, args, receiver, |i| match callee.as_str() {
                    "__array_sort" => Goes::Called,
                    _ => Goes::Given(callee.clone(), i),
                });
            }
            ExprKind::CallValue { callee, args } => self.call(Some(callee), args, false, |_| Goes::Kept),
            ExprKind::Str(parts) => parts.iter().for_each(|p| {
                if let InterpPart::Expr(x) = p {
                    self.expr(x);
                }
            }),
            ExprKind::Unary(_, x) | ExprKind::Field(x, ..) | ExprKind::ToTrait(x) | ExprKind::VarArg(x) => self.expr(x),
            ExprKind::Binary(_, l, r) | ExprKind::Index(l, r) => {
                self.expr(l);
                self.expr(r);
            }
            ExprKind::ArrayLit(xs) | ExprKind::Variant { args: xs, .. } => self.exprs(xs),
            ExprKind::StructLit { fields, .. } => fields.iter().for_each(|(_, _, x)| self.expr(x)),
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                self.arms(arms);
            }
            ExprKind::If { branches, else_block } => self.branches(branches, Some(else_block)),
            _ => {}
        }
        None
    }

    fn call(&mut self, callee: Option<&Expr>, args: &[Expr], receiver: bool, goes: impl Fn(usize) -> Goes) {
        let mut call = Call { places: Vec::new(), values: Vec::new() };
        if let Some(v) = callee.and_then(|c| self.value(c, Goes::Called)) {
            call.values.push((v, None));
        }
        for (i, a) in args.iter().enumerate() {
            let place = match &a.kind {
                ExprKind::VarArg(x) => place_of(x),
                _ if i == 0 && receiver => place_of(a),
                _ => None,
            };
            call.places.extend(place.map(|p| (p, a.span)));
            if let Some(v) = self.value(a, goes(i)) {
                call.values.push((v, Some(a.span)));
            }
        }
        if !call.places.is_empty() && !call.values.is_empty() {
            self.calls.push(call);
        }
    }

    // ---- what is kept ----

    fn keeps(&self, goes: &Goes) -> bool {
        match goes {
            Goes::Kept => true,
            Goes::Called => false,
            Goes::Named(id) => self.kept.contains(id),
            Goes::Given(key, i) => self.params.get(key).is_none_or(|ids| self.kept.contains(&ids[*i])),
        }
    }

    /// The local outside all closures that `id` is, or a copy of.
    fn origin(&self, mut id: usize) -> usize {
        while let Some((outside, _)) = self.outer.get(&id) {
            id = *outside;
        }
        id
    }

    /// The local that `id` is if closures that are not kept share what they capture.
    fn root(&self, mut id: usize) -> usize {
        while let Some((outside, closure)) = self.outer.get(&id) {
            if self.closures[*closure].kept {
                break;
            }
            id = *outside;
        }
        id
    }

    /// Finds all that is kept: what goes to something that is kept is kept too.
    fn spread(&mut self) {
        loop {
            let mut more = false;
            for i in 0..self.closures.len() {
                if !self.closures[i].kept && self.keeps(&self.closures[i].goes) {
                    self.closures[i].kept = true;
                    more = true;
                }
            }
            for (id, goes) in &self.uses {
                // A closure that is kept keeps what it captured.
                let origin = self.origin(*id);
                if !self.kept.contains(&origin) && (self.keeps(goes) || self.root(*id) != origin) {
                    self.kept.insert(origin);
                    more = true;
                }
            }
            if !more {
                return;
            }
        }
    }

    // ---- what closures change ----

    fn solve(&mut self, changes: &[Change], diags: &mut Diagnostics) -> Shared {
        // Each instance of a generic function has the same code.
        let mut reported = HashSet::default();
        let mut changed = HashSet::default();
        for c in changes {
            let root = self.root(c.place.id);
            if let Some((_, closure)) = self.outer.get(&root) {
                if reported.insert((c.span.lo, c.span.hi)) {
                    let note = match &self.closures[*closure].goes {
                        Goes::Given(key, _) => format!("`{}` may keep the function that it gets; return the new value instead", short(key.split('<').next().unwrap_or(key))),
                        _ => "a closure can change variables if all that happens to it is that it is called, or given to functions that only call it; return the new value instead".to_string(),
                    };
                    diags.error_note(c.span, format!("{}: a closure that may be kept has its own copy of it", c.what), note);
                }
                continue;
            }
            changed.insert(root);
            let mut id = c.place.id;
            while let Some((outside, closure)) = self.outer.get(&id) {
                self.closures[*closure].changes.push(Place { id: root, ..c.place.clone() });
                id = *outside;
            }
        }
        let mut shared = Shared::default();
        shared.here.extend(self.closures.iter().filter(|c| !c.kept).filter_map(|c| c.captures.first()));
        // Should two closures have the same ids, both need what one of them needs.
        self.closures.iter().filter(|c| c.kept).filter_map(|c| c.captures.first()).for_each(|id| {
            shared.here.remove(id);
        });
        if changed.is_empty() {
            return shared;
        }
        for call in &self.calls {
            for (value, span) in &call.values {
                let theirs = self.changes_of(*value);
                let found = call.places.iter().find(|(p, _)| {
                    let p = Place { id: self.root(p.id), ..p.clone() };
                    theirs.iter().any(|t| t.overlaps(&p))
                });
                if let Some((Place { name, .. }, at)) = found {
                    let at = span.unwrap_or(*at);
                    if reported.insert((at.lo, at.hi)) {
                        diags.error_note(
                            at,
                            format!("this call can already change `{name}`, or a part of it, through another argument"),
                            "the closure changes it too; take what it needs out first, or let only one of them change it",
                        );
                    }
                }
            }
        }
        for (id, (_, closure)) in &self.outer {
            if !self.closures[*closure].kept && changed.contains(&self.root(*id)) {
                shared.captures.insert(*id);
            }
        }
        let names: HashSet<usize> = self.named.iter().filter(|(_, v)| !self.changes_of(**v).is_empty()).map(|(id, _)| *id).collect();
        shared.closures.extend(self.outer.keys().filter(|id| names.contains(&self.origin(**id))));
        shared.closures.extend(names);
        shared
    }

    /// What a function value changes when it is called. The caller of a function makes sure that its
    /// parameters change nothing that it has another way to.
    fn changes_of(&self, v: Value) -> Vec<Place> {
        match v {
            Value::Local(id) => self.named.get(&self.origin(id)).map_or(Vec::new(), |v| self.changes_of(*v)),
            Value::Closure(at) => {
                let c = &self.closures[at];
                let mut all = c.changes.clone();
                for id in &c.captures {
                    all.extend(self.changes_of(Value::Local(*id)));
                }
                all
            }
        }
    }
}
