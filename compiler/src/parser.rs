//! Recursive-descent parser for CM 0.1 (spec §1–§8).

use crate::ast::*;
use crate::diag::{Diagnostics, Span};
use crate::lexer::{self, StrPart, Tok, Token};

type PResult<T> = Result<T, ()>;

pub fn parse(tokens: Vec<Token>, diags: &mut Diagnostics) -> Program {
    let mut p = Parser { toks: tokens, pos: 0, diags, no_struct: false };
    p.program()
}

struct Parser<'d> {
    toks: Vec<Token>,
    pos: usize,
    diags: &'d mut Diagnostics,
    /// Set while parsing `if`/`while`/`for` headers, where `Name {` starts the body.
    no_struct: bool,
}

const UNSUPPORTED_ITEMS: &[(&str, &str)] = &[
    ("class", "classes"),
    ("enum", "enums"),
    ("trait", "traits"),
    ("interface", "interfaces"),
    ("impl", "`impl` blocks"),
    ("import", "imports and modules"),
    ("module", "modules"),
    ("type", "type aliases"),
    ("macro", "macros"),
    ("comptime", "`comptime`"),
    ("async", "`async` functions"),
    ("await", "`await`"),
    ("pub", "visibility modifiers"),
    ("match", "`match`"),
    ("try", "exceptions"),
    ("catch", "exceptions"),
    ("throw", "exceptions"),
    ("defer", "`defer`"),
    ("unsafe", "`unsafe`"),
    ("null", "`null` and optional types"),
    ("this", "`this`"),
    ("self", "`self`"),
];

fn unsupported_kw(k: &str) -> Option<&'static str> {
    UNSUPPORTED_ITEMS.iter().find(|(kw, _)| *kw == k).map(|(_, what)| *what)
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Ident(n) => format!("identifier `{n}`"),
        Tok::Kw(k) => format!("keyword `{k}`"),
        Tok::Int(_) | Tok::Float(_) => "number".into(),
        Tok::Str(_) => "string".into(),
        Tok::Sym(s) => format!("`{s}`"),
        Tok::Newline => "end of line".into(),
        Tok::Eof => "end of file".into(),
    }
}

impl Parser<'_> {
    // ---- token helpers ----------------------------------------------------

    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }
    fn peek_at(&self, n: usize) -> &Tok {
        let i = (self.pos + n).min(self.toks.len() - 1);
        &self.toks[i].tok
    }
    fn span(&self) -> Span {
        self.toks[self.pos].span
    }
    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn at_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }
    fn at_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Tok::Kw(x) if *x == k)
    }
    fn eat_sym(&mut self, s: &str) -> bool {
        if self.at_sym(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Tok::Newline) {
            self.bump();
        }
    }
    fn error_here(&mut self, expected: &str) {
        let found = describe(self.peek());
        let sp = self.span();
        self.diags.error(sp, format!("expected {expected}, found {found}"));
    }
    fn expect_sym(&mut self, s: &str) -> PResult<Span> {
        if self.at_sym(s) {
            Ok(self.bump().span)
        } else {
            self.error_here(&format!("`{s}`"));
            Err(())
        }
    }
    fn expect_lbrace(&mut self) -> PResult<Span> {
        self.skip_newlines();
        self.expect_sym("{")
    }
    fn expect_ident(&mut self, what: &str) -> PResult<(String, Span)> {
        match self.peek().clone() {
            Tok::Ident(n) => {
                let sp = self.bump().span;
                Ok((n, sp))
            }
            Tok::Kw(k) => {
                let sp = self.span();
                self.diags.error(sp, format!("expected {what}, found keyword `{k}` (keywords cannot be used as names)"));
                Err(())
            }
            _ => {
                self.error_here(what);
                Err(())
            }
        }
    }

    /// Ends a statement: newline, `;`, or before `}` / end of file.
    fn terminator(&mut self) -> PResult<()> {
        match self.peek() {
            Tok::Newline => {
                self.bump();
                Ok(())
            }
            Tok::Sym(";") => {
                self.bump();
                Ok(())
            }
            Tok::Sym("}") | Tok::Eof => Ok(()),
            _ => {
                self.error_here("end of statement (newline or `;`)");
                Err(())
            }
        }
    }

    /// Skips to the start of the next statement after an error.
    fn synchronize(&mut self) {
        let start = self.pos;
        let mut depth = 0usize;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::Sym("{") => depth += 1,
                Tok::Sym("}") => {
                    if depth == 0 {
                        if self.pos == start {
                            self.bump();
                        }
                        return;
                    }
                    depth -= 1;
                    if depth == 0 {
                        self.bump();
                        if matches!(self.peek(), Tok::Newline | Tok::Sym(";")) {
                            self.bump();
                        }
                        return;
                    }
                }
                Tok::Newline | Tok::Sym(";") if depth == 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    fn unsupported(&mut self, what: &str) {
        let sp = self.span();
        self.diags.error_note(
            sp,
            format!("{what} are not supported in CM 0.1"),
            "see docs/CM-0.1-SPEC.md §11 for the features planned after 0.1",
        );
    }

    // ---- items ------------------------------------------------------------

    fn program(&mut self) -> Program {
        let mut items = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(";")) {
                self.bump();
            }
            if matches!(self.peek(), Tok::Eof) {
                break;
            }
            let before = self.pos;
            let item = match self.peek() {
                Tok::Kw("fn") => self.fn_decl().map(Item::Fn),
                Tok::Kw("struct") => self.struct_decl().map(Item::Struct),
                _ => Ok(Item::Stmt(self.stmt())),
            };
            match item {
                Ok(it) => items.push(it),
                Err(()) => self.synchronize(),
            }
            if self.pos == before {
                self.bump();
            }
        }
        Program { items }
    }

    fn type_expr(&mut self) -> PResult<TypeExpr> {
        let (name, span) = self.expect_ident("a type name")?;
        if self.at_sym("<") {
            self.unsupported("generic types");
            return Err(());
        }
        if self.at_sym("?") {
            self.unsupported("optional types");
            return Err(());
        }
        if self.at_sym("[") {
            self.unsupported("arrays");
            return Err(());
        }
        Ok(TypeExpr { name, span })
    }

    fn fn_decl(&mut self) -> PResult<FnDecl> {
        let start = self.bump().span; // `fn`
        let (name, name_span) = self.expect_ident("a function name")?;
        if self.at_sym("<") {
            self.unsupported("generic functions");
            return Err(());
        }
        self.expect_sym("(")?;
        let mut params = Vec::new();
        while !self.at_sym(")") {
            if self.at_kw("mut") {
                self.unsupported("`mut` parameters");
                return Err(());
            }
            let (pname, pspan) = self.expect_ident("a parameter name")?;
            if !self.at_sym(":") {
                let sp = self.span();
                self.diags.error_note(
                    sp,
                    format!("parameter `{pname}` needs a type annotation"),
                    format!("write `{pname}: Int` (or another type)"),
                );
                return Err(());
            }
            self.bump();
            let ty = self.type_expr()?;
            if self.at_sym("=") {
                self.unsupported("default arguments");
                return Err(());
            }
            params.push(Param { name: pname, ty, span: pspan, id: 0 });
            if !self.eat_sym(",") {
                break;
            }
        }
        self.expect_sym(")")?;
        let ret = if self.eat_sym("->") { Some(self.type_expr()?) } else { None };
        let (body, arrow_body) = if self.at_sym("=>") {
            self.bump();
            let e = self.expr()?;
            let sp = e.span;
            self.terminator()?;
            (Block { stmts: vec![Stmt::Expr(e)], span: sp }, true)
        } else {
            (self.block()?, false)
        };
        let span = start.to(body.span);
        Ok(FnDecl { name, name_span, params, ret, body, arrow_body, span })
    }

    fn struct_decl(&mut self) -> PResult<StructDecl> {
        self.bump(); // `struct`
        let (name, name_span) = self.expect_ident("a struct name")?;
        if self.at_sym("<") {
            self.unsupported("generic structs");
            return Err(());
        }
        self.expect_lbrace()?;
        let mut fields = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";")) {
                self.bump();
            }
            if self.eat_sym("}") {
                break;
            }
            if self.at_kw("fn") {
                self.unsupported("methods");
                return Err(());
            }
            if self.at_kw("mut") || self.at_kw("pub") {
                self.unsupported("field modifiers");
                return Err(());
            }
            let (fname, fspan) = self.expect_ident("a field name or `}`")?;
            self.expect_sym(":")?;
            let ty = self.type_expr()?;
            fields.push(Field { name: fname, ty, span: fspan });
            if !matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";") | Tok::Sym("}")) {
                self.error_here("`,`, a newline or `}` after the field");
                return Err(());
            }
        }
        self.terminator()?;
        Ok(StructDecl { name, name_span, fields })
    }

    // ---- statements -------------------------------------------------------

    fn block(&mut self) -> PResult<Block> {
        let open = self.expect_lbrace()?;
        let mut stmts = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(";")) {
                self.bump();
            }
            match self.peek() {
                Tok::Sym("}") => break,
                Tok::Eof => {
                    self.diags.error_note(open, "unclosed `{`", "this block has no matching `}`");
                    return Err(());
                }
                _ => {}
            }
            let before = self.pos;
            stmts.push(self.stmt());
            if self.pos == before {
                self.bump();
            }
        }
        let close = self.bump().span;
        Ok(Block { stmts, span: open.to(close) })
    }

    /// Parses one statement, recovering from errors.
    fn stmt(&mut self) -> Stmt {
        match self.stmt_inner() {
            Ok(s) => s,
            Err(()) => {
                self.synchronize();
                Stmt::Error
            }
        }
    }

    fn stmt_inner(&mut self) -> PResult<Stmt> {
        match self.peek().clone() {
            Tok::Kw(k @ ("let" | "var" | "const")) => {
                self.bump();
                let kind = match k {
                    "let" => BindKind::Let,
                    "var" => BindKind::Var,
                    _ => BindKind::Const,
                };
                let (name, name_span) = self.expect_ident("a name")?;
                let ty = if self.eat_sym(":") { Some(self.type_expr()?) } else { None };
                if !self.at_sym("=") {
                    let sp = self.span();
                    self.diags.error_note(
                        sp,
                        format!("`{name}` needs an initial value"),
                        format!("write `{k} {name} = ...`; CM 0.1 requires an initializer"),
                    );
                    return Err(());
                }
                self.bump();
                let init = self.expr()?;
                self.terminator()?;
                Ok(Stmt::Bind { kind, name, name_span, ty, init, id: 0 })
            }
            Tok::Kw("if") => {
                let s = self.if_stmt()?;
                self.terminator()?;
                Ok(s)
            }
            Tok::Kw("while") => {
                self.bump();
                let cond = self.header_expr()?;
                let body = self.block()?;
                self.terminator()?;
                Ok(Stmt::While { cond, body })
            }
            Tok::Kw("loop") => {
                self.bump();
                let body = self.block()?;
                self.terminator()?;
                Ok(Stmt::Loop { body })
            }
            Tok::Kw("for") => {
                self.bump();
                let (var, var_span) = self.expect_ident("a loop variable")?;
                if !self.at_kw("in") {
                    self.error_here("`in`");
                    return Err(());
                }
                self.bump();
                let saved = self.no_struct;
                self.no_struct = true;
                let start = self.expr();
                let range = start.and_then(|start| {
                    let inclusive = if self.eat_sym("..=") {
                        true
                    } else if self.eat_sym("..") {
                        false
                    } else {
                        let sp = self.span();
                        self.diags.error_note(
                            sp,
                            "expected a range `a..b` or `a..=b` after `in`",
                            "CM 0.1 can only iterate over integer ranges",
                        );
                        return Err(());
                    };
                    let end = self.expr()?;
                    Ok((start, end, inclusive))
                });
                self.no_struct = saved;
                let (start, end, inclusive) = range?;
                let body = self.block()?;
                self.terminator()?;
                Ok(Stmt::For { var, var_span, start, end, inclusive, body, id: 0 })
            }
            Tok::Kw("break") => {
                let sp = self.bump().span;
                if matches!(self.peek(), Tok::Ident(_)) {
                    self.unsupported("loop labels");
                    return Err(());
                }
                self.terminator()?;
                Ok(Stmt::Break(sp))
            }
            Tok::Kw("continue") => {
                let sp = self.bump().span;
                self.terminator()?;
                Ok(Stmt::Continue(sp))
            }
            Tok::Kw("return") => {
                let sp = self.bump().span;
                let value = if matches!(self.peek(), Tok::Newline | Tok::Sym(";") | Tok::Sym("}") | Tok::Eof) {
                    None
                } else {
                    Some(self.expr()?)
                };
                let span = value.as_ref().map_or(sp, |v| sp.to(v.span));
                self.terminator()?;
                Ok(Stmt::Return(value, span))
            }
            Tok::Kw("fn") => {
                let sp = self.span();
                self.diags.error(sp, "functions can only be declared at the top level of a file in CM 0.1");
                Err(())
            }
            Tok::Kw("struct") => {
                let sp = self.span();
                self.diags.error(sp, "structs can only be declared at the top level of a file");
                Err(())
            }
            Tok::Kw("else") => {
                let sp = self.span();
                self.diags.error(sp, "`else` without a matching `if`");
                Err(())
            }
            Tok::Sym("@") => {
                self.unsupported("attributes");
                Err(())
            }
            Tok::Sym("{") => {
                let b = self.block()?;
                self.terminator()?;
                Ok(Stmt::Block(b))
            }
            Tok::Kw(k) if unsupported_kw(k).is_some() => {
                self.unsupported(unsupported_kw(k).unwrap());
                Err(())
            }
            _ => {
                let target = self.expr()?;
                let op = match self.peek() {
                    Tok::Sym("=") => Some(None),
                    Tok::Sym("+=") => Some(Some(BinOp::Add)),
                    Tok::Sym("-=") => Some(Some(BinOp::Sub)),
                    Tok::Sym("*=") => Some(Some(BinOp::Mul)),
                    Tok::Sym("/=") => Some(Some(BinOp::Div)),
                    Tok::Sym("%=") => Some(Some(BinOp::Rem)),
                    Tok::Sym("&=") => Some(Some(BinOp::BitAnd)),
                    Tok::Sym("|=") => Some(Some(BinOp::BitOr)),
                    Tok::Sym("^=") => Some(Some(BinOp::BitXor)),
                    Tok::Sym("<<=") => Some(Some(BinOp::Shl)),
                    Tok::Sym(">>=") => Some(Some(BinOp::Shr)),
                    _ => None,
                };
                if let Some(op) = op {
                    self.bump();
                    let value = self.expr()?;
                    let span = target.span.to(value.span);
                    self.terminator()?;
                    return Ok(Stmt::Assign { op, target, value, span });
                }
                if matches!(self.peek(), Tok::Sym("++") | Tok::Sym("--")) {
                    self.unsupported("`++` and `--`");
                    return Err(());
                }
                self.terminator()?;
                Ok(Stmt::Expr(target))
            }
        }
    }

    fn header_expr(&mut self) -> PResult<Expr> {
        let saved = self.no_struct;
        self.no_struct = true;
        let e = self.expr();
        self.no_struct = saved;
        e
    }

    fn if_stmt(&mut self) -> PResult<Stmt> {
        self.bump(); // `if`
        let mut branches = Vec::new();
        let cond = self.header_expr()?;
        let body = self.block()?;
        branches.push((cond, body));
        let mut else_block = None;
        loop {
            // `else` may start the next line.
            if matches!(self.peek(), Tok::Newline) && matches!(self.peek_at(1), Tok::Kw("else")) {
                self.bump();
            }
            if !self.at_kw("else") {
                break;
            }
            self.bump();
            if self.at_kw("if") {
                self.bump();
                let cond = self.header_expr()?;
                let body = self.block()?;
                branches.push((cond, body));
            } else {
                else_block = Some(self.block()?);
                break;
            }
        }
        Ok(Stmt::If { branches, else_block })
    }

    // ---- expressions ------------------------------------------------------

    pub fn expr(&mut self) -> PResult<Expr> {
        self.or_expr()
    }

    fn binary(&mut self, op: BinOp, l: Expr, r: Expr) -> Expr {
        let span = l.span.to(r.span);
        Expr::new(ExprKind::Binary(op, Box::new(l), Box::new(r)), span)
    }

    fn or_expr(&mut self) -> PResult<Expr> {
        let mut l = self.and_expr()?;
        while self.eat_sym("||") {
            let r = self.and_expr()?;
            l = self.binary(BinOp::Or, l, r);
        }
        Ok(l)
    }

    fn and_expr(&mut self) -> PResult<Expr> {
        let mut l = self.cmp_expr()?;
        while self.eat_sym("&&") {
            let r = self.cmp_expr()?;
            l = self.binary(BinOp::And, l, r);
        }
        Ok(l)
    }

    fn cmp_op(&self) -> Option<BinOp> {
        match self.peek() {
            Tok::Sym("==") => Some(BinOp::Eq),
            Tok::Sym("!=") => Some(BinOp::Ne),
            Tok::Sym("<") => Some(BinOp::Lt),
            Tok::Sym("<=") => Some(BinOp::Le),
            Tok::Sym(">") => Some(BinOp::Gt),
            Tok::Sym(">=") => Some(BinOp::Ge),
            _ => None,
        }
    }

    fn cmp_expr(&mut self) -> PResult<Expr> {
        let l = self.bit_expr()?;
        if let Some(op) = self.cmp_op() {
            self.bump();
            let r = self.bit_expr()?;
            let e = self.binary(op, l, r);
            if self.cmp_op().is_some() {
                let sp = self.span();
                self.diags.error_note(
                    sp,
                    "comparison operators cannot be chained",
                    "write `a < b && b < c` instead of `a < b < c`",
                );
                return Err(());
            }
            return Ok(e);
        }
        if let Tok::Ident(w) = self.peek() {
            if w == "and" || w == "or" {
                let sp = self.span();
                let sym = if w == "and" { "&&" } else { "||" };
                self.diags.error_note(sp, format!("unexpected `{w}`"), format!("CM uses `{sym}` for logical {w}"));
                return Err(());
            }
        }
        Ok(l)
    }

    fn bit_expr(&mut self) -> PResult<Expr> {
        let mut l = self.add_expr()?;
        loop {
            let op = match self.peek() {
                Tok::Sym("&") => BinOp::BitAnd,
                Tok::Sym("|") => BinOp::BitOr,
                Tok::Sym("^") => BinOp::BitXor,
                Tok::Sym("<<") => BinOp::Shl,
                Tok::Sym(">>") => BinOp::Shr,
                _ => return Ok(l),
            };
            self.bump();
            let r = self.add_expr()?;
            l = self.binary(op, l, r);
        }
    }

    fn add_expr(&mut self) -> PResult<Expr> {
        let mut l = self.mul_expr()?;
        loop {
            let op = match self.peek() {
                Tok::Sym("+") => BinOp::Add,
                Tok::Sym("-") => BinOp::Sub,
                _ => return Ok(l),
            };
            self.bump();
            let r = self.mul_expr()?;
            l = self.binary(op, l, r);
        }
    }

    fn mul_expr(&mut self) -> PResult<Expr> {
        let mut l = self.unary_expr()?;
        loop {
            let op = match self.peek() {
                Tok::Sym("*") => BinOp::Mul,
                Tok::Sym("/") => BinOp::Div,
                Tok::Sym("%") => BinOp::Rem,
                _ => return Ok(l),
            };
            self.bump();
            let r = self.unary_expr()?;
            l = self.binary(op, l, r);
        }
    }

    fn unary_expr(&mut self) -> PResult<Expr> {
        let op = match self.peek() {
            Tok::Sym("-") => UnOp::Neg,
            Tok::Sym("!") => UnOp::Not,
            Tok::Sym("~") => UnOp::BitNot,
            Tok::Sym("&") | Tok::Sym("*") => {
                self.unsupported("pointers and references");
                return Err(());
            }
            _ => return self.postfix_expr(),
        };
        let sp = self.bump().span;
        let inner = self.unary_expr()?;
        let span = sp.to(inner.span);
        Ok(Expr::new(ExprKind::Unary(op, Box::new(inner)), span))
    }

    fn postfix_expr(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        loop {
            match self.peek() {
                Tok::Sym("(") => {
                    let ExprKind::Name(callee, _) = &e.kind else {
                        let sp = self.span();
                        self.diags.error(sp, "only named functions can be called in CM 0.1");
                        return Err(());
                    };
                    let callee = callee.clone();
                    let callee_span = e.span;
                    self.bump();
                    let saved = self.no_struct;
                    self.no_struct = false;
                    let mut args = Vec::new();
                    let res: PResult<()> = (|| {
                        while !self.at_sym(")") {
                            if matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek_at(1), Tok::Sym(":")) {
                                self.unsupported("named arguments");
                                return Err(());
                            }
                            args.push(self.expr()?);
                            if !self.eat_sym(",") {
                                break;
                            }
                        }
                        Ok(())
                    })();
                    self.no_struct = saved;
                    res?;
                    let close = self.expect_sym(")")?;
                    e = Expr::new(ExprKind::Call { callee, callee_span, args }, callee_span.to(close));
                }
                Tok::Sym(".") => {
                    self.bump();
                    let (field, fspan) = self.expect_ident("a field name")?;
                    if self.at_sym("(") {
                        self.unsupported("methods");
                        return Err(());
                    }
                    let span = e.span.to(fspan);
                    e = Expr::new(ExprKind::Field(Box::new(e), field, fspan), span);
                }
                Tok::Sym("[") | Tok::Sym("?[") => {
                    self.unsupported("indexing and arrays");
                    return Err(());
                }
                Tok::Sym("?") | Tok::Sym("?.") | Tok::Sym("??") => {
                    self.unsupported("optional values and `?`");
                    return Err(());
                }
                Tok::Sym("|>") => {
                    self.unsupported("pipelines");
                    return Err(());
                }
                Tok::Kw("as") | Tok::Kw("is") => {
                    let sp = self.span();
                    self.diags.error_note(
                        sp,
                        "`as` and `is` are not supported in CM 0.1",
                        "convert with `Int(x)`, `Float(x)` or `String(x)`",
                    );
                    return Err(());
                }
                _ => return Ok(e),
            }
        }
    }

    fn primary(&mut self) -> PResult<Expr> {
        let tok = self.peek().clone();
        let sp = self.span();
        match tok {
            Tok::Int(v) => {
                self.bump();
                Ok(Expr::new(ExprKind::Int(v), sp))
            }
            Tok::Float(v) => {
                self.bump();
                Ok(Expr::new(ExprKind::Float(v), sp))
            }
            Tok::Kw("true") => {
                self.bump();
                Ok(Expr::new(ExprKind::Bool(true), sp))
            }
            Tok::Kw("false") => {
                self.bump();
                Ok(Expr::new(ExprKind::Bool(false), sp))
            }
            Tok::Str(parts) => {
                self.bump();
                let mut out = Vec::new();
                for part in parts {
                    match part {
                        StrPart::Lit(s) => out.push(InterpPart::Lit(s)),
                        StrPart::Expr(src, offset) => {
                            let e = self.interpolation(&src, offset)?;
                            out.push(InterpPart::Expr(e));
                        }
                    }
                }
                Ok(Expr::new(ExprKind::Str(out), sp))
            }
            Tok::Ident(name) => {
                self.bump();
                if self.at_sym("{") && !self.no_struct {
                    return self.struct_lit(name, sp);
                }
                Ok(Expr::new(ExprKind::Name(name, Resolved::Unresolved), sp))
            }
            Tok::Sym("(") => {
                self.bump();
                let saved = self.no_struct;
                self.no_struct = false;
                let inner = self.expr();
                self.no_struct = saved;
                let inner = inner?;
                if self.at_sym(",") {
                    self.unsupported("tuples");
                    return Err(());
                }
                let close = self.expect_sym(")")?;
                Ok(Expr::new(ExprKind::Paren(Box::new(inner)), sp.to(close)))
            }
            Tok::Sym("[") => {
                self.unsupported("arrays");
                Err(())
            }
            Tok::Kw("if") | Tok::Kw("loop") | Tok::Kw("while") => {
                self.diags.error_note(
                    sp,
                    "control flow cannot be used as a value in CM 0.1",
                    "use a `var` and assign it in each branch",
                );
                Err(())
            }
            Tok::Kw(k) if unsupported_kw(k).is_some() => {
                self.unsupported(unsupported_kw(k).unwrap());
                Err(())
            }
            _ => {
                self.error_here("an expression");
                Err(())
            }
        }
    }

    fn struct_lit(&mut self, name: String, name_span: Span) -> PResult<Expr> {
        self.bump(); // `{`
        let mut fields = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(",")) {
                self.bump();
            }
            if self.at_sym("}") {
                break;
            }
            let (fname, fspan) = self.expect_ident("a field name or `}`")?;
            self.expect_sym(":")?;
            let saved = self.no_struct;
            self.no_struct = false;
            let value = self.expr();
            self.no_struct = saved;
            fields.push((fname, fspan, value?));
            if !matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym("}")) {
                self.error_here("`,` or `}` in struct literal");
                return Err(());
            }
        }
        let close = self.bump().span;
        Ok(Expr::new(ExprKind::StructLit { name, fields }, name_span.to(close)))
    }

    fn interpolation(&mut self, src: &str, offset: usize) -> PResult<Expr> {
        let errors_before = self.diags.items.len();
        let toks = lexer::lex(src, offset, self.diags);
        if self.diags.items.len() > errors_before {
            return Err(());
        }
        let mut sub = Parser { toks, pos: 0, diags: self.diags, no_struct: false };
        let e = sub.expr()?;
        sub.skip_newlines();
        if !matches!(sub.peek(), Tok::Eof) {
            sub.error_here("`}` to end the interpolation");
            return Err(());
        }
        Ok(e)
    }
}
