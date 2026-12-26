//! A checked program as text, one node per line, for `cm checked`: what the checker written in CM
//! is compared with. It shows all that the code generator needs. Generic functions are shown as
//! their instances.

use super::{Checked, TypeDecl};
use crate::ast::*;
use crate::diag::Span;
use crate::tree::quoted;

pub fn show(modules: &[Module], c: &Checked) -> String {
    let mut t = Typed { out: String::new(), depth: 0 };
    let main = c.main_ret.as_ref().map_or(String::new(), |r| format!(", main gives {}", r.key()));
    t.line(&format!("{}{main}", if c.script { "script" } else { "program" }));
    for d in &c.types {
        match d {
            TypeDecl::Struct(key, _) => t.line(&format!("struct {key}")),
            TypeDecl::Enum(key, e) => {
                let boxed = e.boxed.iter().map(|v| v.iter().map(|b| if *b { " box" } else { " -" }).collect::<String>() + ";");
                t.line(&format!("enum {key}{}", boxed.collect::<String>()));
            }
        }
    }
    let mut lines: Vec<String> = c.arrays.iter().map(|a| format!("array {}", a.key())).collect();
    lines.extend(c.fns.iter().map(|(key, s)| {
        let params: Vec<String> = s.params.iter().map(Type::key).collect();
        format!("signature {key} ({}) -> {}", params.join(", "), s.ret.key())
    }));
    lines.sort();
    lines.iter().for_each(|l| t.line(l));
    for d in &c.dyn_impls {
        t.line(&format!("{} as {}: {}", d.ty.key(), d.tk, d.methods.join(" ")));
    }
    for s in &c.statics {
        t.group(&format!("{} {}", if s.lazy { "lazy" } else { "static" }, s.id), |t| t.expr(&s.value));
    }
    for m in modules {
        for item in &m.program.items {
            match item {
                Item::Fn(f) => t.function(f, c),
                Item::Impl(i) => i.methods.iter().for_each(|f| t.function(f, c)),
                _ => {}
            }
        }
    }
    c.instances.iter().for_each(|f| t.function(f, c));
    if c.script {
        for item in &modules.last().unwrap().program.items {
            let Item::Stmt(s) = item else { continue };
            t.stmt(s);
        }
    }
    t.out
}

fn constant(v: &ConstValue) -> String {
    match v {
        ConstValue::Int(n) => format!("int {n}"),
        ConstValue::Float(x) => format!("float {x:?}"),
        ConstValue::Bool(b) => b.to_string(),
        ConstValue::Str(s) => format!("text {}", quoted(s)),
        ConstValue::Static(id) => format!("static {id}"),
        ConstValue::Lazy(id) => format!("lazy {id}"),
    }
}

struct Typed {
    out: String,
    depth: usize,
}

impl Typed {
    /// A line; what `parts` writes is inside it.
    fn group(&mut self, text: &str, parts: impl FnOnce(&mut Typed)) {
        for _ in 0..self.depth {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
        self.depth += 1;
        parts(self);
        self.depth -= 1;
    }

    fn line(&mut self, text: &str) {
        self.group(text, |_| {});
    }

    fn at(&mut self, span: Span, text: &str, parts: impl FnOnce(&mut Typed)) {
        self.group(&format!("{} {} {text}", span.lo, span.hi), parts);
    }

    fn function(&mut self, f: &FnDecl, c: &Checked) {
        if f.external.is_some() || !c.fns.contains_key(&f.name) {
            return; // generic
        }
        let params: Vec<String> = f.params.iter().map(|p| format!(" {}:{}", p.name, p.id)).collect();
        self.group(&format!("fn {}{}", f.name, params.concat()), |t| t.block(&f.body));
    }

    fn block(&mut self, b: &Block) {
        self.at(b.span, "block", |t| b.stmts.iter().for_each(|s| t.stmt(s)));
    }

    fn otherwise(&mut self, b: &Option<Block>) {
        if let Some(b) = b {
            self.group("else", |t| t.block(b));
        }
    }

    fn branches(&mut self, branches: &[(Expr, Block)]) {
        for (cond, body) in branches {
            self.expr(cond);
            self.block(body);
        }
    }

    fn arms(&mut self, arms: &[Arm]) {
        for a in arms {
            self.group("arm", |t| {
                t.pattern(&a.pattern);
                for g in &a.guard {
                    match g {
                        Guard::Cond(e) => t.group("when", |t| t.expr(e)),
                        Guard::Let(p, e) => t.group("when let", |t| {
                            t.pattern(p);
                            t.expr(e);
                        }),
                    }
                }
                t.block(&a.body);
            });
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Bind { kind: BindKind::Const, .. } | Stmt::Error => {}
            Stmt::Bind { kind, name, init, id, .. } => {
                let word = if matches!(kind, BindKind::Var) { "var" } else { "let" };
                self.group(&format!("{word} {name}:{id}"), |t| t.expr(init));
            }
            Stmt::BindPattern { pattern, init, else_block, mutable, .. } => self.group(if *mutable { "var pattern" } else { "let pattern" }, |t| {
                t.pattern(pattern);
                t.expr(init);
                t.otherwise(else_block);
            }),
            Stmt::Assign { op, target, value, span } => self.at(*span, &format!("assign {}", op.map_or("", BinOp::symbol)), |t| {
                t.expr(target);
                t.expr(value);
            }),
            Stmt::Expr(e) => self.expr(e),
            Stmt::If { branches, else_block } => self.group("if", |t| {
                t.branches(branches);
                t.otherwise(else_block);
            }),
            Stmt::While { cond, body } => self.group("while", |t| {
                t.expr(cond);
                t.block(body);
            }),
            Stmt::Loop { body } => self.group("loop", |t| t.block(body)),
            Stmt::For { var, iter, body, id, .. } => self.group(&format!("for {var}:{id}"), |t| {
                match iter {
                    ForIter::Range { start, end, inclusive } => t.group(if *inclusive { "..=" } else { ".." }, |t| {
                        t.expr(start);
                        t.expr(end);
                    }),
                    ForIter::Array(e) => t.expr(e),
                }
                t.block(body);
            }),
            Stmt::Match { scrutinee, arms, span } => self.at(*span, "match", |t| {
                t.expr(scrutinee);
                t.arms(arms);
            }),
            Stmt::Break(_, _, depth) => self.line(&format!("break {depth}")),
            Stmt::Continue(_, _, depth) => self.line(&format!("continue {depth}")),
            Stmt::Labeled(_, _, s) => self.stmt(s),
            Stmt::Return(value, span) => self.at(*span, "return", |t| value.iter().for_each(|v| t.expr(v))),
            Stmt::Defer(b, _) => self.group("defer", |t| t.block(b)),
            Stmt::Block(b) => self.block(b),
        }
    }

    fn pattern(&mut self, p: &Pattern) {
        let text = match &p.kind {
            PatternKind::Wildcard => "_".to_string(),
            PatternKind::Bind { name, id } => format!("bind {name}:{id}"),
            PatternKind::Variant { index, .. } => format!("variant {index}"),
            PatternKind::Tuple(_) => "tuple".into(),
            PatternKind::Struct { .. } => "struct".into(),
            PatternKind::Or(_) => "or".into(),
            PatternKind::Range(lo, hi) => format!("range {lo} {hi}"),
            PatternKind::At { name, id, .. } => format!("{name}:{id} @"),
            PatternKind::Array { .. } => "array".into(),
            PatternKind::Float(x) => format!("float {x:?}"),
            PatternKind::Int(n) => format!("int {n}"),
            PatternKind::Str(s) => format!("text {}", quoted(s)),
            PatternKind::Bool(b) => b.to_string(),
            PatternKind::Ident(_) | PatternKind::RangeOf { .. } => "unresolved".into(),
        };
        self.at(p.span, &format!("pattern {text}"), |t| match &p.kind {
            PatternKind::Variant { subs, .. } | PatternKind::Tuple(subs) | PatternKind::Or(subs) => subs.iter().for_each(|s| t.pattern(s)),
            PatternKind::Struct { fields, .. } => fields.iter().for_each(|(name, _, p)| t.group(&format!("field {name}"), |t| t.pattern(p))),
            PatternKind::At { sub, .. } => t.pattern(sub),
            PatternKind::Array { before, rest, after } => {
                before.iter().for_each(|p| t.pattern(p));
                match rest {
                    Some(Rest { bind: Some((name, _, id)) }) => t.line(&format!("rest {name}:{id}")),
                    Some(_) => t.line("rest"),
                    None => {}
                }
                after.iter().for_each(|p| t.pattern(p));
            }
            _ => {}
        });
    }

    fn expr(&mut self, e: &Expr) {
        let text = match &e.kind {
            ExprKind::Int(n) => format!("int {n}"),
            ExprKind::Float(x) => format!("float {x:?}"),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Str(_) => "string".into(),
            ExprKind::Name(n, Resolved::Local(id)) => format!("local {n}:{id}"),
            ExprKind::Name(_, Resolved::Const(v)) => format!("const {}", constant(v)),
            ExprKind::Unary(UnOp::Neg, _) => "unary -".into(),
            ExprKind::Unary(UnOp::Not, _) => "unary !".into(),
            ExprKind::Unary(UnOp::BitNot, _) => "unary ~".into(),
            ExprKind::Binary(op, ..) => format!("binary {}", op.symbol()),
            ExprKind::Call { callee, .. } => format!("call {callee}"),
            ExprKind::CallValue { .. } => "call value".into(),
            ExprKind::Lambda(l) => {
                let params: Vec<String> = l.params.iter().map(|p| format!(" {}:{}", p.name, p.id)).collect();
                format!("closure{}", params.concat())
            }
            ExprKind::FnRef(key) => format!("function {key}"),
            ExprKind::Field(_, n, _) => format!("field {n}"),
            ExprKind::Index(..) => "index".into(),
            ExprKind::StructLit { name, .. } => format!("struct {name}"),
            ExprKind::ArrayLit(_) => "array".into(),
            ExprKind::Variant { enum_name, index, slots, .. } => format!("variant {index} of {enum_name} {slots:?}"),
            ExprKind::Match { .. } => "match".into(),
            ExprKind::If { .. } => "if".into(),
            ExprKind::ToTrait(_) => "to trait".into(),
            ExprKind::Paren(_) => "parentheses".into(),
            ExprKind::VarArg(_) => "var".into(),
            ExprKind::Name(_, Resolved::Unresolved)
            | ExprKind::Named(..)
            | ExprKind::MethodCall { .. }
            | ExprKind::Tuple(_)
            | ExprKind::ArrayFill(..)
            | ExprKind::Try(_)
            | ExprKind::Error => "unresolved".into(),
        };
        self.at(e.span, &format!("{} {text}", e.ty.key()), |t| match &e.kind {
            ExprKind::Str(parts) => {
                for p in parts {
                    match p {
                        InterpPart::Lit(s) => t.line(&format!("text {}", quoted(s))),
                        InterpPart::Expr(x) => t.expr(x),
                    }
                }
            }
            ExprKind::Unary(_, x) | ExprKind::Field(x, ..) | ExprKind::ToTrait(x) | ExprKind::Paren(x) | ExprKind::VarArg(x) => t.expr(x),
            ExprKind::Binary(_, l, r) | ExprKind::Index(l, r) => {
                t.expr(l);
                t.expr(r);
            }
            ExprKind::Call { args, .. } | ExprKind::ArrayLit(args) | ExprKind::Variant { args, .. } => args.iter().for_each(|a| t.expr(a)),
            ExprKind::CallValue { callee, args } => {
                t.expr(callee);
                args.iter().for_each(|a| t.expr(a));
            }
            ExprKind::Lambda(l) => {
                for c in &l.captures {
                    t.line(&format!("capture {} {}:{} {}", c.name, c.outer, c.inner, c.ty.key()));
                }
                t.block(&l.body);
            }
            ExprKind::StructLit { fields, .. } => fields.iter().for_each(|(name, _, x)| t.group(&format!("field {name}"), |t| t.expr(x))),
            ExprKind::Match { scrutinee, arms } => {
                t.expr(scrutinee);
                t.arms(arms);
            }
            ExprKind::If { branches, else_block } => {
                t.branches(branches);
                t.group("else", |t| t.block(else_block));
            }
            _ => {}
        });
    }
}
