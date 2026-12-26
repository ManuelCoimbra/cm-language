//! The syntax tree as text, one node per line, for `cm tree`: what the parser written in CM is
//! compared with. Only for trees that the checker has not changed yet.

use crate::ast::*;
use crate::diag::Span;

pub fn show(program: &Program) -> String {
    let mut t = Tree { out: String::new(), depth: 0 };
    for item in &program.items {
        t.item(item);
    }
    for l in &program.links {
        t.leaf(l.span, &format!("link {} {}{}", l.name, l.on.join(" "), l.include.iter().map(|i| format!(" include {i}")).collect::<String>()));
    }
    t.out
}

pub fn quoted(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\0', "\\0")
}

struct Tree {
    out: String,
    depth: usize,
}

fn public(yes: bool) -> &'static str {
    if yes { " pub" } else { "" }
}

fn layout(of: Layout) -> &'static str {
    match of {
        Layout::Cm => "",
        Layout::C => " like C",
        Layout::Opaque => " extern",
    }
}

impl Tree {
    /// A line for a node without a place; what `parts` writes is inside it.
    fn group(&mut self, text: &str, parts: impl FnOnce(&mut Tree)) {
        for _ in 0..self.depth {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
        self.depth += 1;
        parts(self);
        self.depth -= 1;
    }

    fn node(&mut self, span: Span, text: &str, parts: impl FnOnce(&mut Tree)) {
        self.group(&format!("{} {} {text}", span.lo, span.hi), parts);
    }

    fn leaf(&mut self, span: Span, text: &str) {
        self.node(span, text, |_| {});
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Fn(f) => self.function(f),
            Item::Struct(s) => self.node(s.name_span, &format!("struct {}{}{}", s.name, public(s.public), layout(s.layout)), |t| {
                t.form(s.name_span, &s.form);
                t.tparams(&s.tparams);
                for f in &s.fields {
                    t.node(f.span, &format!("field {}{}", f.name, public(f.public)), |t| {
                        t.ty(&f.ty);
                        if let Some(n) = &f.outside {
                            t.node(f.span, &format!("name {n}"), |_| {});
                        }
                        if f.flat {
                            t.leaf(f.span, "flatten");
                        }
                        if f.skipped {
                            t.leaf(f.span, "skip");
                        }
                        if let Some(e) = &f.default {
                            t.expr(e);
                        }
                    });
                }
            }),
            Item::Enum(e) => self.node(e.name_span, &format!("enum {}{}", e.name, public(e.public)), |t| {
                t.form(e.name_span, &e.form);
                t.tparams(&e.tparams);
                for v in &e.variants {
                    t.node(v.span, &format!("variant {} {}", v.name, v.names.join(",")), |t| {
                        v.fields.iter().for_each(|f| t.ty(f));
                        if let Some(n) = &v.outside {
                            t.node(v.span, &format!("name {n}"), |_| {});
                        }
                    });
                }
            }),
            Item::Impl(i) => self.node(i.type_span, &format!("impl {}", i.type_name), |t| {
                if let Some((name, span)) = &i.trait_name {
                    t.leaf(*span, &format!("trait {name}"));
                }
                t.tparams(&i.tparams);
                i.methods.iter().for_each(|m| t.function(m));
            }),
            Item::Trait(d) => self.node(d.name_span, &format!("trait {}{}", d.name, public(d.public)), |t| {
                t.bounds(&d.supers);
                for m in &d.methods {
                    t.group(if m.has_body { "default" } else { "required" }, |t| t.function(&m.decl));
                }
            }),
            Item::Alias(a) => self.node(a.name_span, &format!("alias {}{}", a.name, public(a.public)), |t| {
                t.tparams(&a.tparams);
                t.ty(&a.ty);
            }),
            Item::Import(i) => self.node(i.span, &format!("import {} as {}", i.path.join("."), i.alias), |t| {
                for n in &i.names {
                    t.leaf(n.span, &format!("name {} as {}", n.name, n.local));
                }
            }),
            Item::Stmt(s) => self.stmt(s),
        }
    }

    fn form(&mut self, span: Span, form: &Form) {
        if let Some(n) = &form.names {
            self.leaf(span, &format!("names {n}"));
        }
        if let Some(n) = &form.tag {
            self.leaf(span, &format!("tag {n}"));
        }
        if form.strict {
            self.leaf(span, "strict");
        }
    }

    fn bounds(&mut self, bounds: &[(String, Span)]) {
        for (name, span) in bounds {
            self.leaf(*span, &format!("bound {name}"));
        }
    }

    fn tparams(&mut self, tparams: &[TypeParam]) {
        for p in tparams {
            self.node(p.span, &format!("type parameter {}", p.name), |t| t.bounds(&p.bounds));
        }
    }

    fn function(&mut self, f: &FnDecl) {
        let receiver = match f.receiver {
            Receiver::None => "",
            Receiver::Value => " self",
            Receiver::Var => " var self",
        };
        let external = f.external.as_ref().map_or(String::new(), |x| format!(" extern {}{}{}", x.symbol, if x.variadic { " ..." } else { "" }, x.on.iter().map(|s| format!(" on {s}")).collect::<String>()));
        let export = f.export.as_ref().map_or(String::new(), |s| format!(" export {s}"));
        let test = f.test.as_ref().map_or(String::new(), |t| {
            let panics = t.panics.as_ref().map_or(String::new(), |p| format!(" panics {}", quoted(p)));
            format!(" test {}{panics}", quoted(&t.title))
        });
        self.node(f.name_span, &format!("fn {}{}{receiver}{external}{export}{test}", f.name, public(f.public)), |t| {
            t.tparams(&f.tparams);
            for p in &f.params {
                t.node(p.span, &format!("parameter {}", p.name), |t| {
                    t.ty(&p.ty);
                    if let Some(e) = &p.default {
                        t.expr(e);
                    }
                });
            }
            if let Some(r) = &f.ret {
                t.group("returns", |t| t.ty(r));
            }
            t.block(&f.body);
        });
    }

    fn ty(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeExprKind::Named(n) => self.leaf(ty.span, &format!("type {n}")),
            TypeExprKind::Applied(n, args) => self.node(ty.span, &format!("type {n} of"), |t| args.iter().for_each(|a| t.ty(a))),
            TypeExprKind::Array(of) => self.node(ty.span, "type array", |t| t.ty(of)),
            TypeExprKind::Tuple(parts) => self.node(ty.span, "type tuple", |t| parts.iter().for_each(|p| t.ty(p))),
            TypeExprKind::Var(of) => self.node(ty.span, "type var", |t| t.ty(of)),
            TypeExprKind::Fn(params, ret) => self.node(ty.span, "type fn", |t| {
                params.iter().for_each(|p| t.ty(p));
                if let Some(r) = ret {
                    t.group("returns", |t| t.ty(r));
                }
            }),
        }
    }

    fn maybe_ty(&mut self, ty: &Option<TypeExpr>) {
        if let Some(ty) = ty {
            self.ty(ty);
        }
    }

    fn block(&mut self, b: &Block) {
        self.node(b.span, "block", |t| b.stmts.iter().for_each(|s| t.stmt(s)));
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
            self.group(if a.implied { "implied arm" } else { "arm" }, |t| {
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
        let label = |l: &Option<String>| l.as_ref().map_or(String::new(), |l| format!(" {l}"));
        match s {
            Stmt::Bind { kind, name, name_span, ty, init, public: p, .. } => {
                let kind = match kind {
                    BindKind::Let => "let",
                    BindKind::Var => "var",
                    BindKind::Const => "const",
                };
                self.node(*name_span, &format!("{kind} {name}{}", public(*p)), |t| {
                    t.maybe_ty(ty);
                    t.expr(init);
                });
            }
            Stmt::BindPattern { pattern, mutable, ty, init, else_block } => {
                self.group(if *mutable { "var pattern" } else { "let pattern" }, |t| {
                    t.pattern(pattern);
                    t.maybe_ty(ty);
                    t.expr(init);
                    t.otherwise(else_block);
                });
            }
            Stmt::Assign { op, target, value, span } => {
                self.node(*span, &format!("assign {}", op.map_or("", BinOp::symbol)), |t| {
                    t.expr(target);
                    t.expr(value);
                });
            }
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
            Stmt::For { var, var_span, iter, body, .. } => self.node(*var_span, &format!("for {var}"), |t| {
                match iter {
                    ForIter::Range { start, end, inclusive } => t.group(if *inclusive { "..=" } else { ".." }, |t| {
                        t.expr(start);
                        t.expr(end);
                    }),
                    ForIter::Array(e) => t.expr(e),
                }
                t.block(body);
            }),
            Stmt::Match { scrutinee, arms, span } => self.node(*span, "match", |t| {
                t.expr(scrutinee);
                t.arms(arms);
            }),
            Stmt::Break(span, l, _) => self.leaf(*span, &format!("break{}", label(l))),
            Stmt::Continue(span, l, _) => self.leaf(*span, &format!("continue{}", label(l))),
            Stmt::Labeled(name, span, s) => self.node(*span, &format!("label {name}"), |t| t.stmt(s)),
            Stmt::Return(value, span) => self.node(*span, "return", |t| value.iter().for_each(|v| t.expr(v))),
            Stmt::Defer(b, span) => self.node(*span, "defer", |t| t.block(b)),
            Stmt::Block(b) => self.block(b),
            Stmt::Error => self.group("error", |_| {}),
        }
    }

    fn pattern(&mut self, p: &Pattern) {
        let text = match &p.kind {
            PatternKind::Wildcard => "pattern _".to_string(),
            PatternKind::Ident(n) => format!("pattern name {n}"),
            PatternKind::Bind { name, .. } => format!("pattern bind {name}"),
            PatternKind::Variant { enum_name, name, parens, .. } => {
                format!("pattern variant {}.{name}{}", enum_name.as_deref().unwrap_or(""), if *parens { "()" } else { "" })
            }
            PatternKind::Tuple(_) => "pattern tuple".into(),
            PatternKind::Struct { name, rest, .. } => format!("pattern struct {name}{}", if *rest { " .." } else { "" }),
            PatternKind::Or(_) => "pattern or".into(),
            PatternKind::Range(lo, hi) => format!("pattern range {lo} {hi}"),
            PatternKind::RangeOf { inclusive, .. } => format!("pattern range {}", if *inclusive { "..=" } else { ".." }),
            PatternKind::At { name, .. } => format!("pattern {name} @"),
            PatternKind::Array { .. } => "pattern array".into(),
            PatternKind::Float(x) => format!("float {x:?}"),
            PatternKind::Int(n) => format!("pattern int {n}"),
            PatternKind::Str(s) => format!("pattern text {}", quoted(s)),
            PatternKind::Bool(b) => format!("pattern {b}"),
        };
        self.node(p.span, &text, |t| match &p.kind {
            PatternKind::Variant { subs, .. } | PatternKind::Tuple(subs) | PatternKind::Or(subs) => subs.iter().for_each(|s| t.pattern(s)),
            PatternKind::Struct { fields, .. } => {
                for (name, span, p) in fields {
                    t.node(*span, &format!("field {name}"), |t| t.pattern(p));
                }
            }
            PatternKind::RangeOf { lo, hi, .. } => {
                for (which, end) in [("from", lo), ("to", hi)] {
                    if let Some(p) = end {
                        t.group(which, |t| t.pattern(p));
                    }
                }
            }
            PatternKind::At { sub, .. } => t.pattern(sub),
            PatternKind::Array { before, rest, after } => {
                before.iter().for_each(|p| t.pattern(p));
                if let Some(r) = rest {
                    match &r.bind {
                        Some((name, span, _)) => t.leaf(*span, &format!("rest {name}")),
                        None => t.group("rest", |_| {}),
                    }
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
            ExprKind::Name(n, _) => format!("name {n}"),
            ExprKind::Unary(op, _) => format!(
                "unary {}",
                match op {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                    UnOp::BitNot => "~",
                }
            ),
            ExprKind::Binary(op, ..) => format!("binary {}", op.symbol()),
            ExprKind::Call { callee, callee_span, .. } => format!("call {callee} {} {}", callee_span.lo, callee_span.hi),
            ExprKind::Named(n, _) => format!("argument {n}"),
            ExprKind::VarArg(_) => "var".into(),
            ExprKind::MethodCall { name, name_span, .. } => format!("method {name} {} {}", name_span.lo, name_span.hi),
            ExprKind::CallValue { .. } => "call value".into(),
            ExprKind::Lambda(_) => "closure".into(),
            ExprKind::Field(_, n, span) => format!("field {n} {} {}", span.lo, span.hi),
            ExprKind::Index(..) => "index".into(),
            ExprKind::StructLit { name, .. } => format!("struct {name}"),
            ExprKind::ArrayLit(_) => "array".into(),
            ExprKind::ArrayFill(..) => "array filled".into(),
            ExprKind::Tuple(_) => "tuple".into(),
            ExprKind::Match { .. } => "match value".into(),
            ExprKind::If { .. } => "if value".into(),
            ExprKind::Try(_) => "try".into(),
            ExprKind::Paren(_) => "parentheses".into(),
            ExprKind::FnRef(_) | ExprKind::Variant { .. } | ExprKind::ToTrait(_) | ExprKind::Error => "made by the checker".into(),
        };
        self.node(e.span, &text, |t| match &e.kind {
            ExprKind::Str(parts) => {
                for p in parts {
                    match p {
                        InterpPart::Lit(s) => t.group(&format!("text {}", quoted(s)), |_| {}),
                        InterpPart::Expr(x) => t.expr(x),
                    }
                }
            }
            ExprKind::Unary(_, x) | ExprKind::Named(_, x) | ExprKind::VarArg(x) | ExprKind::Field(x, ..) | ExprKind::Try(x) | ExprKind::Paren(x) => t.expr(x),
            ExprKind::Binary(_, l, r) | ExprKind::Index(l, r) | ExprKind::ArrayFill(l, r) => {
                t.expr(l);
                t.expr(r);
            }
            ExprKind::Call { args, .. } | ExprKind::ArrayLit(args) | ExprKind::Tuple(args) => args.iter().for_each(|a| t.expr(a)),
            ExprKind::MethodCall { recv: first, args, .. } | ExprKind::CallValue { callee: first, args } => {
                t.expr(first);
                args.iter().for_each(|a| t.expr(a));
            }
            ExprKind::Lambda(l) => {
                for p in &l.params {
                    let var = if p.var { "var " } else { "" };
                    t.node(p.span, &format!("parameter {var}{}", p.name), |t| t.maybe_ty(&p.ty));
                }
                if let Some(r) = &l.ret {
                    t.group("returns", |t| t.ty(r));
                }
                t.block(&l.body);
            }
            ExprKind::StructLit { fields, .. } => {
                for (name, span, value) in fields {
                    t.node(*span, &format!("field {name}"), |t| t.expr(value));
                }
            }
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
