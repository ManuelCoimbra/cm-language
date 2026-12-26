//! Recursive-descent parser for CM 0.24.

use crate::ast::*;
use crate::diag::{Diagnostics, Span};
use crate::lexer::{self, StrPart, Tok, Token};

type PResult<T> = Result<T, ()>;

/// How deep code can be nested. A bracket is one level, a block or a `match` is two, and a `for` three: `cl`
/// takes 128 blocks inside each other, and they are up to that many in C.
const MAX_LEVELS: usize = 100;
/// How high the tree of an expression can be, with its operators, calls and fields. Every pass over
/// the tree calls itself for each level, also in the compiler in CM, whose stack has 8 MB.
const MAX_HEIGHT: usize = 250;

/// `folder` is where the files of `embed` are looked for: empty, or with a `/` at its end.
pub fn parse(tokens: Vec<Token>, diags: &mut Diagnostics, folder: &str) -> Program {
    parse_marked(tokens, diags, folder).0
}

/// `parse`, which also tells where `<`, `>` and `>>` are operators, and not around types.
pub fn parse_marked(tokens: Vec<Token>, diags: &mut Diagnostics, folder: &str) -> (Program, Vec<usize>) {
    let mut p = Parser::new(tokens, diags, folder, None);
    let program = p.program();
    let compares = std::mem::take(&mut p.compares);
    // What the parser said after it gave up is of no use.
    if let Some(n) = p.stopped {
        diags.items.truncate(n);
    }
    (program, compares)
}

struct Parser<'d> {
    toks: Vec<Token>,
    /// Where the operators are that compare or shift, and not `<` and `>` around types.
    compares: Vec<usize>,
    pos: usize,
    diags: &'d mut Diagnostics,
    folder: &'d str,
    /// Set while parsing `if`/`while`/`for` headers, where `Name {` starts the body.
    no_struct: bool,
    /// Set while parsing a single-statement `match` arm, where `,` also ends the statement.
    in_arm: bool,
    /// Parsing a trait: a method may end after its signature, without a body.
    trait_mode: bool,
    /// Set by `fn_decl` in `trait_mode` when the method had no body.
    no_body: bool,
    /// The type of the `impl` block being parsed, which `Self` stands for.
    impl_name: Option<String>,
    /// What the `@link` attributes so far name.
    links: Vec<Link>,
    /// How many levels deep the parser is.
    level: usize,
    /// The height of the highest tree so far at this level.
    height: usize,
    /// Set when the code is nested too deeply, which ends the parsing: the number of errors then.
    stopped: Option<usize>,
    /// The keywords that were taken for names, after an error for each.
    told: Vec<&'static str>,
}

/// The texts of the options of an attribute that have the name `name`.
fn only(options: &[(String, String, Span)], name: &str) -> Vec<String> {
    options.iter().filter(|o| o.0 == name).map(|o| o.1.clone()).collect()
}

/// The attributes before a declaration, other than `@link`.
#[derive(Default)]
struct Attributes {
    /// Where `@extern` is, and the name in C that it gives.
    external: Option<(Span, Option<String>, Vec<String>)>,
    /// Where `@export` is, and the name in C that it gives.
    export: Option<(Span, Option<String>)>,
    /// Where `@repr(C)` is.
    repr: Option<Span>,
    link: Option<Span>,
    /// Where the first of `@names`, `@tag` and `@strict` is, and what they say.
    data: Option<Span>,
    form: Form,
}

/// The attributes before a field or a variant.
#[derive(Default)]
struct Marks {
    name: Option<String>,
    flat: bool,
    skipped: bool,
}

/// What `@names` can say.
pub const STYLES: &[&str] = &["lowercase", "UPPERCASE", "snake_case", "kebab-case", "camelCase", "PascalCase", "SCREAMING_SNAKE_CASE"];

/// Whether `name` can be the name of a function in C.
pub fn is_c_name(name: &str) -> bool {
    name.chars().enumerate().all(|(i, c)| c == '_' || c.is_ascii_alphabetic() || i > 0 && c.is_ascii_digit()) && !name.is_empty()
}

/// Whether `name` can be given to a C compiler as a library or a file.
fn is_library_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || !c.is_ascii() || matches!(c, '_' | '-' | '+' | '.' | '/' | ' ');
    !name.is_empty() && name.chars().all(plain) && !name.starts_with(['-', ' ']) && !name.ends_with(' ')
}

const UNSUPPORTED_ITEMS: &[(&str, &str)] = &[
    ("class", "classes"),
    ("interface", "interfaces"),
    ("macro", "macros"),
    ("comptime", "`comptime`"),
    ("async", "`async` functions"),
    ("await", "`await`"),
    ("try", "exceptions"),
    ("catch", "exceptions"),
    ("throw", "exceptions"),
    ("unsafe", "`unsafe`"),
    ("null", "`null` and optional types"),
    ("this", "`this` (CM uses `self`)"),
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

/// `match value { pattern if guard => body, _ => other }`.
fn if_let((pattern, value, guard): LetCond, body: Block, other: Block, span: Span) -> Stmt {
    let any = Pattern { kind: PatternKind::Wildcard, span };
    let arms = vec![
        Arm { pattern, guard, body, implied: false },
        Arm { pattern: any, guard: Vec::new(), body: other, implied: true },
    ];
    Stmt::Match { scrutinee: value, arms, span }
}

/// The first pattern of an `if let` or `while let`, its value, and the conditions after it.
type LetCond = (Pattern, Expr, Vec<Guard>);

/// `let pattern = name`.
fn take_apart(name: &str, pattern: Pattern) -> Stmt {
    let init = Expr::new(ExprKind::Name(name.to_string(), Resolved::Unresolved), pattern.span);
    Stmt::BindPattern { pattern, mutable: false, ty: None, init, else_block: None }
}

/// Whether `a first b next c` has a meaning: all the operators must go the same way.
fn chains(first: BinOp, next: BinOp) -> bool {
    use BinOp::*;
    matches!((first, next), (Lt | Le, Lt | Le) | (Gt | Ge, Gt | Ge) | (Eq, Eq))
}

/// Whether an expression is written as a value. Its type can depend on its place.
fn is_literal(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) => true,
        ExprKind::Str(parts) => parts.iter().all(|p| matches!(p, InterpPart::Lit(_))),
        ExprKind::Paren(x) | ExprKind::Unary(_, x) => is_literal(x),
        ExprKind::Binary(_, l, r) => is_literal(l) && is_literal(r),
        _ => false,
    }
}

/// Whether reading the expression twice in a row is the same as reading it once.
fn is_plain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(..) => true,
        ExprKind::Field(x, ..) | ExprKind::Paren(x) => is_plain(x),
        _ => is_literal(e),
    }
}

/// The comparisons of `l` with the first of `rest`, of that with the second, and so on: `a < b < c`
/// is `a < b && b < c`. What is between two operators is evaluated once, before what follows it, and
/// only if the comparisons before it hold.
fn chain(l: Expr, mut rest: Vec<(BinOp, Expr)>, depth: usize) -> Expr {
    let (op, r) = rest.remove(0);
    let compare = |op, l: Expr, r: Expr| {
        let span = l.span.to(r.span);
        Expr::new(ExprKind::Binary(op, Box::new(l), Box::new(r)), span)
    };
    if rest.is_empty() {
        return compare(op, l, r);
    }
    if is_plain(&r) {
        let again = chain(r.clone(), rest, depth + 1);
        return compare(BinOp::And, compare(op, l, r), again);
    }
    // The value gets a name that nobody can write. One before it has to be evaluated before.
    let named = |value: Expr, name: String, body: &mut dyn FnMut(Expr) -> Expr| {
        let span = value.span;
        let e = body(Expr::new(ExprKind::Name(name.clone(), Resolved::Unresolved), span));
        let whole = e.span;
        let body = Block { span: whole, stmts: vec![Stmt::Expr(e)] };
        let arm = Arm { pattern: Pattern { kind: PatternKind::Ident(name), span }, guard: Vec::new(), body, implied: false };
        Expr::new(ExprKind::Match { scrutinee: Box::new(value), arms: vec![arm] }, whole)
    };
    let mut inner = |l: Expr| {
        named(r.clone(), format!("'mid{depth}"), &mut |m| {
            compare(BinOp::And, compare(op, l.clone(), m.clone()), chain(m, rest.clone(), depth + 1))
        })
    };
    if is_literal(&l) || matches!(&l.kind, ExprKind::Name(n, _) if n.starts_with('\'')) {
        inner(l)
    } else {
        named(l, format!("'left{depth}"), &mut inner)
    }
}

/// `(a, b) = value`: the whole value is taken apart before anything is assigned.
fn assign_parts(target: Expr, value: Expr, span: Span) -> Stmt {
    fn take(target: Expr, stmts: &mut Vec<Stmt>) -> Pattern {
        let span = target.span;
        let kind = match target.kind {
            ExprKind::Tuple(parts) => PatternKind::Tuple(parts.into_iter().map(|p| take(p, stmts)).collect()),
            ExprKind::Name(n, _) if n == "_" => PatternKind::Wildcard,
            kind => {
                let name = format!("'set{}", stmts.len());
                let value = Expr::new(ExprKind::Name(name.clone(), Resolved::Unresolved), span);
                stmts.push(Stmt::Assign { op: None, target: Expr::new(kind, span), value, span });
                PatternKind::Ident(name)
            }
        };
        Pattern { kind, span }
    }
    let mut stmts = Vec::new();
    let pattern = take(target, &mut stmts);
    stmts.insert(0, Stmt::BindPattern { pattern, mutable: false, ty: None, init: value, else_block: None });
    Stmt::Block(Block { stmts, span })
}

/// `a`, or `a.b`: names joined by dots.
fn dotted(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Name(n, _) if n != "self" => Some(n.clone()),
        ExprKind::Field(base, n, _) => match &base.kind {
            ExprKind::Name(m, _) if m != "self" => Some(format!("{m}.{n}")),
            _ => None,
        },
        _ => None,
    }
}

impl<'d> Parser<'d> {
    fn new(toks: Vec<Token>, diags: &'d mut Diagnostics, folder: &'d str, impl_name: Option<String>) -> Parser<'d> {
        Parser {
            toks,
            compares: Vec::new(),
            pos: 0,
            diags,
            folder,
            no_struct: false,
            in_arm: false,
            trait_mode: false,
            no_body: false,
            impl_name,
            links: Vec::new(),
            level: 0,
            height: 0,
            stopped: None,
            told: Vec::new(),
        }
    }

    // ---- nesting ----------------------------------------------------------

    /// Parses something that is `levels` deeper.
    fn nested<T>(&mut self, levels: usize, parse: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        if self.level + levels > MAX_LEVELS {
            return self.too_deep();
        }
        let before = std::mem::take(&mut self.height);
        self.level += levels;
        let result = parse(self);
        self.level -= levels;
        let height = self.height + 1;
        self.height = before.max(height);
        if result.is_ok() && height > MAX_HEIGHT {
            return self.too_deep();
        }
        result
    }

    /// Puts one more operation on top of the tree.
    fn higher(&mut self) -> PResult<()> {
        self.height += 1;
        if self.height > MAX_HEIGHT {
            return self.too_deep();
        }
        Ok(())
    }

    fn too_deep<T>(&mut self) -> PResult<T> {
        if self.stopped.is_none() {
            let sp = self.span();
            self.diags.error_note(sp, "this code is nested too deeply", "give a part of it its own variable or function");
            self.stopped = Some(self.diags.items.len());
        }
        self.pos = self.toks.len() - 1;
        Err(())
    }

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
                // Where it can only be meant as a name it is one, so that this one mistake does not lead to others.
                let meant = match what {
                    _ if k == "self" => false,
                    "a function name" => matches!(self.peek_at(1), Tok::Sym("(" | "<")),
                    "a field name" => self.toks[self.pos - 1].span.hi == sp.lo,
                    _ => matches!(self.peek_at(1), Tok::Sym(":" | "=" | "," | ")" | "|")),
                };
                if !(meant && self.told.contains(&k)) {
                    self.diags.error(sp, format!("expected {what}, found keyword `{k}` (keywords cannot be used as names)"));
                }
                if !meant {
                    return Err(());
                }
                self.told.push(k);
                self.bump();
                Ok((k.to_string(), sp))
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
            Tok::Sym(",") if self.in_arm => Ok(()),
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
            format!("{what} are not supported in CM 0.24"),
            "see docs/CM-0.24-SPEC.md for what CM 0.24 supports",
        );
    }

    // ---- items ------------------------------------------------------------

    /// The text of a string literal without expressions in it, like the `"C"` of `@extern("C")`.
    fn attribute_text(&mut self, what: &str) -> PResult<(String, Span)> {
        let text = match self.peek() {
            Tok::Str(parts) => match parts.as_slice() {
                [] => Some(String::new()),
                [StrPart::Lit(s)] => Some(s.clone()),
                _ => None,
            },
            _ => None,
        };
        match text {
            Some(s) => Ok((s, self.bump().span)),
            None => {
                self.error_here(&format!("{what} in quotes"));
                Err(())
            }
        }
    }

    /// `, name: "text"` before the `)` of an attribute, as often as it is there, with one of `names`.
    fn attribute_options(&mut self, attribute: &str, names: &[&str]) -> PResult<Vec<(String, String, Span)>> {
        let mut out: Vec<(String, String, Span)> = Vec::new();
        while self.eat_sym(",") {
            let sp = self.span();
            let name = match self.peek() {
                Tok::Ident(n) if names.contains(&n.as_str()) && matches!(self.peek_at(1), Tok::Sym(":")) => n.clone(),
                _ => {
                    let all: Vec<String> = names.iter().map(|n| format!("`{n}: \"...\"`")).collect();
                    self.diags.error(sp, format!("`@{attribute}` takes {} here", all.join(" or ")));
                    return Err(());
                }
            };
            self.bump();
            self.bump();
            let (text, tsp) = self.attribute_text("a name")?;
            if name == "on" && !matches!(text.as_str(), "windows" | "linux" | "macos" | "android") {
                self.diags.error_note(tsp, format!("unknown system `{text}`"), "the systems are: `windows`, `linux`, `macos`, `android`");
            }
            out.push((name, text, tsp));
        }
        Ok(out)
    }

    /// The `symbol` among the options of an attribute.
    fn symbol(&mut self, options: &[(String, String, Span)]) -> Option<String> {
        let mut symbol = None;
        for (_, s, sp) in options.iter().filter(|o| o.0 == "symbol") {
            if !is_c_name(s) {
                self.diags.error(*sp, format!("`{s}` cannot be the name of a C function"));
            } else if symbol.is_some() {
                self.diags.error(*sp, "a C function has one `symbol`");
            }
            symbol = Some(s.clone());
        }
        symbol
    }

    /// `@extern("C")`, `@link("z")`, `@repr(C)`: the attributes before a declaration.
    fn attributes(&mut self) -> PResult<Attributes> {
        let mut a = Attributes::default();
        while self.at_sym("@") {
            let start = self.bump().span;
            let (name, nspan) = self.expect_ident("the name of an attribute")?;
            let at = start.to(nspan);
            match name.as_str() {
                "extern" => {
                    self.expect_sym("(")?;
                    let (language, lspan) = self.attribute_text("the language, \"C\",")?;
                    if language != "C" {
                        self.diags.error_note(lspan, format!("CM cannot call `{language}` code"), "write `@extern(\"C\")`; most languages can make functions for C");
                        return Err(());
                    }
                    let options = self.attribute_options("extern", &["symbol", "on"])?;
                    let symbol = self.symbol(&options);
                    self.expect_sym(")")?;
                    if a.external.is_some() {
                        self.diags.error(at, "`@extern` is given twice");
                    }
                    a.external = Some((at, symbol, only(&options, "on")));
                }
                "export" => {
                    self.expect_sym("(")?;
                    let (language, lspan) = self.attribute_text("the language, \"C\",")?;
                    if language != "C" {
                        self.diags.error_note(lspan, format!("CM cannot make functions for `{language}`"), "write `@export(\"C\")`; most languages can call functions of C");
                        return Err(());
                    }
                    let options = self.attribute_options("export", &["symbol"])?;
                    let symbol = self.symbol(&options);
                    self.expect_sym(")")?;
                    if a.export.is_some() {
                        self.diags.error(at, "`@export` is given twice");
                    }
                    a.export = Some((at, symbol));
                }
                "link" => {
                    self.expect_sym("(")?;
                    let (library, lspan) = self.attribute_text("the name of a library or a file")?;
                    let options = self.attribute_options("link", &["on", "include"])?;
                    self.expect_sym(")")?;
                    if !is_library_name(&library) {
                        self.diags.error_note(
                            lspan,
                            format!("`{library}` is not the name of a library"),
                            "write the name without `lib` and without an ending, like \"sqlite3\", or a file, like \"native/shapes.c\", with `/` between folders",
                        );
                    }
                    if let Some((_, _, sp)) = options.iter().find(|o| o.0 == "include").filter(|_| !library.ends_with(".c")) {
                        self.diags.error(*sp, "only a file with C code has an `include`");
                    }
                    self.links.push(Link { name: library, on: only(&options, "on"), include: only(&options, "include"), span: lspan });
                    a.link = Some(at);
                }
                "repr" => {
                    self.expect_sym("(")?;
                    if !matches!(self.peek(), Tok::Ident(n) if n == "C") {
                        self.error_here("`C`");
                        return Err(());
                    }
                    self.bump();
                    self.expect_sym(")")?;
                    a.repr = Some(at);
                }
                "names" | "tag" => {
                    self.expect_sym("(")?;
                    let (text, tspan) = self.attribute_text("a name")?;
                    self.expect_sym(")")?;
                    let of = if name == "tag" { &mut a.form.tag } else { &mut a.form.names };
                    if of.is_some() {
                        self.diags.error(at, format!("`@{name}` is given twice"));
                    }
                    if name == "names" && !STYLES.contains(&text.as_str()) {
                        let all: Vec<String> = STYLES.iter().map(|s| format!("`{s}`")).collect();
                        self.diags.error_note(tspan, format!("unknown way to write names: `{text}`"), format!("there are: {}", all.join(", ")));
                    }
                    *of = Some(text);
                    a.data = a.data.or(Some(at));
                }
                "strict" => {
                    if a.form.strict {
                        self.diags.error(at, "`@strict` is given twice");
                    }
                    a.form.strict = true;
                    a.data = a.data.or(Some(at));
                }
                _ => {
                    self.diags.error_note(
                        at,
                        format!("unknown attribute `@{name}`"),
                        "the attributes are: `@extern(\"C\")`, `@export(\"C\")`, `@link(\"library\")`, `@repr(C)`, and for JSON `@names(\"kebab-case\")`, `@tag(\"kind\")`, `@strict`",
                    );
                    return Err(());
                }
            }
            self.skip_newlines();
        }
        Ok(a)
    }

    /// `@name("font-size")`, `@flatten` and `@skip` before a field, or `@name` before a variant.
    fn marks(&mut self, field: bool) -> PResult<Marks> {
        let mut m = Marks::default();
        while self.at_sym("@") {
            let start = self.bump().span;
            let (name, span) = self.expect_ident("the name of an attribute")?;
            let at = start.to(span);
            let before = (m.name.is_some(), m.flat, m.skipped);
            let twice = match name.as_str() {
                "name" => {
                    self.expect_sym("(")?;
                    m.name = Some(self.attribute_text("the name")?.0);
                    self.expect_sym(")")?;
                    before.0
                }
                "flatten" if field => std::mem::replace(&mut m.flat, true),
                "skip" if field => std::mem::replace(&mut m.skipped, true),
                _ => {
                    let note = if field {
                        "a field can have `@name(\"text\")`, its name in JSON, or `@flatten` or `@skip`"
                    } else {
                        "a variant can have `@name(\"text\")`, its name in JSON"
                    };
                    self.diags.error_note(at, format!("unknown attribute `@{name}`"), note);
                    return Err(());
                }
            };
            if twice {
                self.diags.error(at, format!("`@{name}` is given twice"));
            } else if before != (false, false, false) {
                self.diags.error(at, "a field has only one of `@name`, `@flatten` and `@skip`");
            }
            self.skip_newlines();
        }
        Ok(m)
    }

    /// A declaration with attributes before it.
    fn with_attributes(&mut self) -> PResult<Item> {
        let Ok(a) = self.attributes() else {
            // What it is for goes too: without the attribute it would only give more errors.
            loop {
                self.synchronize();
                while matches!(self.peek(), Tok::Newline | Tok::Sym(";")) {
                    self.bump();
                }
                if !self.at_sym("@") {
                    return Err(());
                }
            }
        };
        let public = self.at_kw("pub");
        if public {
            self.bump();
        }
        if let (Some(at), None) = (a.link, &a.external) {
            self.diags.error_note(at, "`@link` goes with `@extern`", "write it before a function of the library, above `@extern(\"C\")`");
        }
        if let (Some(at), Some(_)) = (a.repr, &a.external) {
            self.diags.error(at, "`@repr(C)` and `@extern` do not go together");
        }
        if let (Some(at), true) = (a.data, a.external.is_some() || a.link.is_some()) {
            self.diags.error(at, "an attribute for JSON and `@extern` do not go together");
        }
        if let Some((at, symbol)) = a.export {
            if a.external.is_some() || a.link.is_some() || a.repr.is_some() || a.data.is_some() {
                self.diags.error(at, "`@export` does not go together with other attributes");
            }
            if !self.at_kw("fn") {
                self.error_here("`fn` after `@export`");
                return Err(());
            }
            let mut f = self.fn_decl(public, false)?;
            if let Some(t) = f.tparams.first() {
                self.diags.error(t.span, "a function for C cannot have type parameters");
                return Err(());
            }
            f.export = Some(symbol.unwrap_or_else(|| f.name.clone()));
            return Ok(Item::Fn(f));
        }
        if let (Some(at), None, true) = (a.data, a.repr, self.at_kw("enum")) {
            if a.form.strict {
                self.diags.error(at, "`@strict` is for a struct");
            }
            let mut e = self.enum_decl(public)?;
            e.form = a.form;
            return Ok(Item::Enum(e));
        }
        if self.at_kw("fn") {
            if let Some((_, symbol, on)) = a.external {
                return self.extern_fn(public, symbol, on).map(Item::Fn);
            }
        }
        if self.at_kw("struct") {
            if let Some((at, symbol, on)) = a.external {
                if symbol.is_some() {
                    self.diags.error(at, "only a function has a `symbol`");
                }
                if !on.is_empty() {
                    self.diags.error(at, "only a function has an `on`");
                }
                return self.opaque_struct(public).map(Item::Struct);
            }
            let mut s = self.struct_decl(public)?;
            if a.repr.is_some() {
                s.layout = Layout::C;
            }
            if let (Some(at), Some(_)) = (a.data, &a.form.tag) {
                self.diags.error(at, "`@tag` is for an enum");
            }
            s.form = a.form;
            return Ok(Item::Struct(s));
        }
        self.error_here(if a.external.is_some() { "`fn` or `struct` after `@extern`" } else if a.repr.is_some() { "`struct` after `@repr(C)`" } else if a.data.is_some() { "`struct` or `enum` after an attribute for JSON" } else { "`fn` after `@link`" });
        Err(())
    }

    /// `struct Name` after `@extern("C")`: a type whose fields only C knows.
    fn opaque_struct(&mut self, public: bool) -> PResult<StructDecl> {
        self.bump(); // `struct`
        let (name, name_span) = self.expect_ident("a struct name")?;
        if self.at_sym("{") {
            let sp = self.span();
            self.diags.error_note(sp, "an `@extern` struct has no fields here", "write `@repr(C)` before a struct whose fields CM knows");
            return Err(());
        }
        self.terminator()?;
        Ok(StructDecl { name, name_span, public, tparams: Vec::new(), fields: Vec::new(), layout: Layout::Opaque, form: Form::default() })
    }

    /// `fn name(params) -> T` after `@extern("C")`: a function without a body.
    fn extern_fn(&mut self, public: bool, symbol: Option<String>, on: Vec<String>) -> PResult<FnDecl> {
        self.bump(); // `fn`
        let (name, name_span) = self.expect_ident("a function name")?;
        if self.at_sym("<") {
            let sp = self.span();
            self.diags.error(sp, "a C function cannot have type parameters");
            return Err(());
        }
        self.expect_sym("(")?;
        let mut params = Vec::new();
        let mut variadic = false;
        while !self.at_sym(")") {
            if self.at_sym("..") && matches!(self.peek_at(1), Tok::Sym(".")) {
                let sp = self.bump().span.to(self.span());
                self.bump();
                variadic = true;
                if params.is_empty() {
                    self.diags.error(sp, "a C function needs a parameter before `...`");
                }
                break;
            }
            let var = if self.at_kw("var") { Some(self.bump().span) } else { None };
            let (pname, span) = self.expect_ident("a parameter name")?;
            self.expect_sym(":")?;
            let ty = var_type(var, self.type_expr()?);
            let default = if self.eat_sym("=") { Some(self.expr()?) } else { None };
            params.push(Param { name: pname, ty, default, span, id: 0 });
            if !self.eat_sym(",") {
                break;
            }
        }
        self.expect_sym(")")?;
        let ret = if self.eat_sym("->") { Some(self.type_expr()?) } else { None };
        if self.at_sym("{") || self.at_sym("=>") {
            let sp = self.span();
            self.diags.error_note(sp, "an `@extern` function has no body", "its code is in the C library");
            return Err(());
        }
        let body = Block { stmts: Vec::new(), span: self.prev_tok_span() };
        self.terminator()?;
        let external = Some(Extern { symbol: symbol.unwrap_or_else(|| name.clone()), variadic, on });
        Ok(FnDecl { name, name_span, public, tparams: Vec::new(), receiver: Receiver::None, params, ret, body, external, export: None, test: None, declared: false })
    }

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
            let public = self.at_kw("pub");
            if public {
                self.bump();
                if !matches!(self.peek(), Tok::Kw("fn" | "struct" | "enum" | "const" | "trait" | "type")) {
                    self.error_here("`fn`, `struct`, `enum`, `trait`, `type` or `const` after `pub`");
                    self.synchronize();
                    continue;
                }
            }
            let item = match self.peek() {
                Tok::Sym("@") => self.with_attributes(),
                Tok::Kw("fn") => self.fn_decl(public, false).map(Item::Fn),
                Tok::Kw("struct") => self.struct_decl(public).map(Item::Struct),
                Tok::Kw("enum") => self.enum_decl(public).map(Item::Enum),
                Tok::Kw("impl") => self.impl_decl().map(Item::Impl),
                Tok::Kw("trait") => self.trait_decl(public).map(Item::Trait),
                Tok::Kw("type") => self.alias_decl(public).map(Item::Alias),
                Tok::Kw("import") => self.import_decl().map(Item::Import),
                Tok::Ident(n) if n == "test" && matches!(self.peek_at(1), Tok::Str(_)) => self.test_decl().map(Item::Fn),
                Tok::Kw("module") => {
                    let sp = self.span();
                    self.diags.error_note(
                        sp,
                        "module declarations are not used in CM 0.24",
                        "a file's module name comes from its path: `shapes/circle.cm` is imported as `import shapes.circle`",
                    );
                    Err(())
                }
                _ => {
                    let mut s = self.stmt();
                    if let Stmt::Bind { public: p, .. } = &mut s {
                        *p = public;
                    }
                    Ok(Item::Stmt(s))
                }
            };
            match item {
                Ok(it) => items.push(it),
                Err(()) => self.synchronize(),
            }
            if self.pos == before {
                self.bump();
            }
        }
        Program { items, links: std::mem::take(&mut self.links) }
    }

    /// `test "name" { ... }`, or `test "name" panics "text" { ... }`. Other modules can name it, as the
    /// main file that `cm test` makes does.
    fn test_decl(&mut self) -> PResult<FnDecl> {
        self.bump();
        let name_span = self.span();
        let title = self.plain_text("the name of a test")?;
        let panics = if matches!(self.peek(), Tok::Ident(n) if n == "panics") {
            self.bump();
            Some(if matches!(self.peek(), Tok::Str(_)) { self.plain_text("a part of the message")? } else { String::new() })
        } else {
            None
        };
        let body = self.block()?;
        Ok(FnDecl {
            name: format!("__test_{}", name_span.lo),
            name_span,
            public: true,
            tparams: Vec::new(),
            receiver: Receiver::None,
            params: Vec::new(),
            ret: None,
            body,
            external: None,
            export: None,
            test: Some(TestInfo { title, panics }),
            declared: false,
        })
    }

    /// A string without expressions in it.
    fn plain_text(&mut self, what: &str) -> PResult<String> {
        let Tok::Str(parts) = self.peek() else {
            self.error_here(&format!("{what} in quotes"));
            return Err(());
        };
        let text = match parts.as_slice() {
            [] => String::new(),
            [StrPart::Lit(s)] => s.clone(),
            _ => {
                let sp = self.span();
                self.diags.error(sp, format!("{what} cannot have `{{...}}` in it"));
                return Err(());
            }
        };
        self.bump();
        Ok(text)
    }

    fn import_decl(&mut self) -> PResult<ImportDecl> {
        let start = self.bump().span; // `import`
        if self.at_sym("{") || matches!(self.peek(), Tok::Str(_)) {
            let sp = self.span();
            self.diags.error_note(sp, "expected a module name", "write `import geometry` or `import geometry.{Point, distance}`");
            return Err(());
        }
        let mut names = Vec::new();
        let (first, mut span) = self.expect_ident("a module name")?;
        let mut path = vec![first];
        while self.eat_sym(".") {
            if self.at_sym("*") {
                self.unsupported("wildcard imports");
                return Err(());
            }
            if self.at_sym("{") {
                let open = self.bump().span;
                while !self.at_sym("}") {
                    let (name, nspan) = self.expect_ident("a name from the module")?;
                    let (local, local_span) = if self.at_kw("as") {
                        self.bump();
                        let (local, sp) = self.expect_ident("a name")?;
                        (local, Some(sp))
                    } else {
                        (name.clone(), None)
                    };
                    names.push(ImportName { name, local, local_span, span: nspan });
                    if !self.eat_sym(",") {
                        break;
                    }
                }
                span = self.expect_sym("}")?;
                if names.is_empty() {
                    self.diags.error(open.to(span), "this import takes no names");
                    return Err(());
                }
                break;
            }
            let (part, sp) = self.expect_ident("a module name")?;
            path.push(part);
            span = sp;
        }
        let (alias, alias_span) = if self.at_kw("as") {
            self.bump();
            let (a, sp) = self.expect_ident("an alias name")?;
            span = sp;
            (a, Some(sp))
        } else {
            (path.last().unwrap().clone(), None)
        };
        self.terminator()?;
        Ok(ImportDecl { path, alias, alias_span, names, span: start.to(span) })
    }

    fn impl_decl(&mut self) -> PResult<ImplDecl> {
        self.bump(); // `impl`
        let tparams = self.tparams()?;
        let (mut type_name, mut type_span) = self.expect_ident("a type name")?;
        while self.at_sym(".") {
            self.bump();
            let (part, sp) = self.expect_ident("a name")?;
            type_name = format!("{type_name}.{part}");
            type_span = type_span.to(sp);
        }
        let mut trait_name = None;
        let mut targ_spans = Vec::new();
        if self.at_sym("<") && !self.peek_is_for_after_angle() {
            targ_spans = self.impl_type_args(&tparams)?;
        } else if self.at_sym("<") {
            self.unsupported("generic traits");
            return Err(());
        }
        if self.at_kw("for") {
            self.bump();
            trait_name = Some((type_name, type_span));
            if self.at_sym("(") {
                let tuple = self.type_expr()?;
                let names: Vec<&str> = match &tuple.kind {
                    TypeExprKind::Tuple(parts) => parts
                        .iter()
                        .map(|p| if let TypeExprKind::Named(n) = &p.kind { n.as_str() } else { "" })
                        .collect(),
                    _ => Vec::new(),
                };
                if names.is_empty() || names != tparams.iter().map(|p| p.name.as_str()).collect::<Vec<_>>() {
                    self.diags.error_note(tuple.span, "an `impl` block is for all tuples with as many values", "write `impl<A, B> Trait for (A, B)`");
                    return Err(());
                }
                let TypeExprKind::Tuple(parts) = &tuple.kind else { unreachable!() };
                let targ_spans = parts.iter().map(|p| p.span).collect();
                return self.impl_body(format!("({}", names.len()), tuple.span, trait_name, tparams, targ_spans);
            }
            (type_name, type_span) = self.expect_ident("a type name")?;
            while self.at_sym(".") {
                self.bump();
                let (part, sp) = self.expect_ident("a name")?;
                type_name = format!("{type_name}.{part}");
                type_span = type_span.to(sp);
            }
            if self.at_sym("<") {
                targ_spans = self.impl_type_args(&tparams)?;
            } else if self.at_sym("[") {
                self.bump();
                let end = self.span();
                self.expect_sym("]")?;
                type_span = type_span.to(end);
                if tparams.len() != 1 || tparams[0].name != type_name {
                    self.diags.error_note(type_span, "an `impl` block is for all arrays", "write `impl<T> Trait for T[]`");
                    return Err(());
                }
                targ_spans = vec![Span::new(type_span.lo, type_span.lo + type_name.len())];
                type_name = "[]".into();
            }
        }
        self.impl_body(type_name, type_span, trait_name, tparams, targ_spans)
    }

    fn impl_body(&mut self, type_name: String, type_span: Span, trait_name: Option<(String, Span)>, tparams: Vec<TypeParam>, targ_spans: Vec<Span>) -> PResult<ImplDecl> {
        self.expect_lbrace()?;
        self.impl_name = Some(type_name.clone());
        let mut methods = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(";")) {
                self.bump();
            }
            if self.eat_sym("}") {
                break;
            }
            let public = self.at_kw("pub");
            if public {
                self.bump();
            }
            if !self.at_kw("fn") {
                self.error_here("`fn` or `}` in an `impl` block");
                return Err(());
            }
            methods.push(self.fn_decl(public, true)?);
        }
        self.impl_name = None;
        self.terminator()?;
        Ok(ImplDecl { type_name, type_span, trait_name, tparams, targ_spans, methods })
    }

    /// The name `n` in an expression or a pattern, where `Self` is the type of the `impl` block.
    fn own_name(&self, n: String) -> String {
        if n == "Self" { self.impl_name.clone().unwrap_or(n) } else { n }
    }

    /// `Bound + Other`, after the `:`.
    fn bounds(&mut self) -> PResult<Vec<(String, Span)>> {
        let mut bounds = Vec::new();
        loop {
            let (mut b, mut bsp) = self.expect_ident("a trait name")?;
            while self.at_sym(".") {
                self.bump();
                let (part, sp) = self.expect_ident("a trait name")?;
                b = format!("{b}.{part}");
                bsp = bsp.to(sp);
            }
            bounds.push((b, bsp));
            if !self.eat_sym("+") {
                return Ok(bounds);
            }
        }
    }

    fn trait_decl(&mut self, public: bool) -> PResult<TraitDecl> {
        self.bump(); // `trait`
        let (name, name_span) = self.expect_ident("a trait name")?;
        if self.at_sym("<") {
            self.unsupported("generic traits");
            return Err(());
        }
        let supers = if self.eat_sym(":") { self.bounds()? } else { Vec::new() };
        self.expect_lbrace()?;
        let mut methods = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(";")) {
                self.bump();
            }
            if self.eat_sym("}") {
                break;
            }
            if self.at_kw("pub") {
                let sp = self.span();
                self.diags.error_note(sp, "trait methods are not marked `pub`", "a trait's methods are as visible as the trait itself");
                return Err(());
            }
            if self.at_kw("type") {
                self.unsupported("associated types");
                return Err(());
            }
            if !self.at_kw("fn") {
                self.error_here("`fn` or `}` in a `trait`");
                return Err(());
            }
            self.trait_mode = true;
            self.no_body = false;
            let decl = self.fn_decl(false, true);
            self.trait_mode = false;
            methods.push(TraitMethod { decl: decl?, has_body: !self.no_body });
        }
        self.terminator()?;
        Ok(TraitDecl { name, name_span, public, supers, methods })
    }

    /// A type name, possibly from an imported module: `Point`, `geo.Point`.
    /// `<T, U: Bound + Other>` after a declaration's name, or nothing.
    fn tparams(&mut self) -> PResult<Vec<TypeParam>> {
        let mut out = Vec::new();
        if !self.eat_sym("<") {
            return Ok(out);
        }
        loop {
            let (name, span) = self.expect_ident("a type parameter name")?;
            let bounds = if self.eat_sym(":") { self.bounds()? } else { Vec::new() };
            if self.at_sym("=") {
                self.unsupported("default type arguments");
                return Err(());
            }
            out.push(TypeParam { name, span, bounds });
            if !self.eat_sym(",") {
                break;
            }
        }
        self.close_angle()?;
        Ok(out)
    }

    /// Consumes one `>`, splitting a `>>` token (`Option<Box<Int>>`).
    fn close_angle(&mut self) -> PResult<()> {
        if self.eat_sym(">") {
            return Ok(());
        }
        if self.at_sym(">>") {
            let sp = self.span();
            self.toks[self.pos].tok = Tok::Sym(">");
            self.toks[self.pos].span = Span::new(sp.lo + 1, sp.hi);
            return Ok(());
        }
        self.error_here("`>` to close the type arguments");
        Err(())
    }

    /// `impl<T, U> Name<T, U>`: the type must take the block's parameters, in order.
    fn impl_type_args(&mut self, tparams: &[TypeParam]) -> PResult<Vec<Span>> {
        let start = self.bump().span; // `<`
        let (mut names, mut spans) = (Vec::new(), Vec::new());
        loop {
            let (n, sp) = self.expect_ident("a type parameter name")?;
            names.push(n);
            spans.push(sp);
            if !self.eat_sym(",") {
                break;
            }
        }
        self.close_angle()?;
        let want: Vec<&str> = tparams.iter().map(|p| p.name.as_str()).collect();
        if tparams.is_empty() {
            let sp = start.to(self.prev_tok_span());
            self.diags.error_note(
                sp,
                "an `impl` block of a generic type is for all its type arguments, not some",
                "write `impl<T> Name<T>`",
            );
            return Err(());
        }
        if names.iter().map(String::as_str).ne(want.iter().copied()) {
            let sp = start.to(self.prev_tok_span());
            self.diags.error_note(
                sp,
                "the type of an `impl` block must take the block's type parameters, in order",
                format!("write `impl<{0}> Name<{0}>`", want.join(", ")),
            );
            return Err(());
        }
        Ok(spans)
    }

    /// Whether the `<...>` at the cursor is followed by `for` (a generic trait: `impl Tr<T> for`).
    fn peek_is_for_after_angle(&self) -> bool {
        let mut depth = 0;
        let mut i = self.pos;
        while let Some(t) = self.toks.get(i) {
            match &t.tok {
                Tok::Sym("<") => depth += 1,
                Tok::Sym(">") => depth -= 1,
                Tok::Sym(">>") => depth -= 2,
                Tok::Sym("{") | Tok::Newline | Tok::Eof => return false,
                _ => {}
            }
            i += 1;
            if depth <= 0 {
                return matches!(self.toks.get(i).map(|t| &t.tok), Some(Tok::Kw("for")));
            }
        }
        false
    }

    fn type_expr(&mut self) -> PResult<TypeExpr> {
        self.nested(1, Self::type_parts)
    }

    fn type_parts(&mut self) -> PResult<TypeExpr> {
        if self.at_kw("fn") {
            return self.fn_type();
        }
        // `*T` is `Pointer<T>`, and `*T[]` an array of them.
        if self.at_sym("*") {
            let start = self.bump().span;
            let mut ty = self.type_expr()?;
            let mut of = &mut ty;
            while matches!(of.kind, TypeExprKind::Array(_)) {
                of.span = start.to(of.span);
                let TypeExprKind::Array(inner) = &mut of.kind else { unreachable!() };
                of = inner;
            }
            let span = start.to(of.span);
            let to = std::mem::replace(of, TypeExpr { kind: TypeExprKind::Named(String::new()), span });
            of.kind = TypeExprKind::Applied("Pointer".into(), vec![to]);
            return Ok(ty);
        }
        if self.eat_sym("(") {
            // `(fn(Int) -> Int)[]`: an array of functions.
            let start = self.prev_tok_span();
            let mut ty = self.type_expr()?;
            if self.at_sym(",") {
                let mut parts = vec![ty];
                while self.eat_sym(",") && !self.at_sym(")") {
                    parts.push(self.type_expr()?);
                }
                let span = start.to(self.span());
                if parts.len() < 2 {
                    self.diags.error(span, "a tuple has at least two values");
                    return Err(());
                }
                ty = TypeExpr { kind: TypeExprKind::Tuple(parts), span };
            }
            self.expect_sym(")")?;
            return self.array_suffix(ty);
        }
        let (mut name, mut span) = self.expect_ident("a type name")?;
        while self.at_sym(".") {
            self.bump();
            let (part, sp) = self.expect_ident("a type name")?;
            name = format!("{name}.{part}");
            span = span.to(sp);
        }
        let ty = if self.eat_sym("<") {
            let mut args = Vec::new();
            loop {
                args.push(self.type_expr()?);
                if !self.eat_sym(",") {
                    break;
                }
            }
            self.close_angle()?;
            let span = span.to(self.prev_tok_span());
            TypeExpr { kind: TypeExprKind::Applied(name, args), span }
        } else {
            TypeExpr { kind: TypeExprKind::Named(name), span }
        };
        if self.at_sym("?") {
            let sp = self.span();
            self.diags.error_note(sp, "`T?` optional types are not in CM", "write `Option<T>`");
            return Err(());
        }
        self.array_suffix(ty)
    }

    /// `fn(A, B) -> R`, after checking that `fn` is next.
    fn fn_type(&mut self) -> PResult<TypeExpr> {
        let start = self.bump().span;
        self.expect_sym("(")?;
        let mut params = Vec::new();
        while !self.at_sym(")") {
            // `fn(var T)`: the function can change what it is given.
            let var = if self.at_kw("var") { Some(self.bump().span) } else { None };
            params.push(var_type(var, self.type_expr()?));
            if !self.eat_sym(",") {
                break;
            }
        }
        self.expect_sym(")")?;
        let ret = if self.eat_sym("->") { Some(Box::new(self.type_expr()?)) } else { None };
        let span = start.to(self.prev_tok_span());
        Ok(TypeExpr { kind: TypeExprKind::Fn(params, ret), span })
    }

    fn array_suffix(&mut self, mut ty: TypeExpr) -> PResult<TypeExpr> {
        let mut arrays = 0;
        while self.at_sym("[") {
            arrays += 1;
            if self.level + arrays > MAX_LEVELS {
                return self.too_deep();
            }
            self.higher()?;
            self.bump();
            if !self.at_sym("]") {
                let sp = self.span();
                self.diags.error_note(
                    sp,
                    "fixed-size arrays are not supported in CM 0.24",
                    "use a growable array type like `Int[]`",
                );
                return Err(());
            }
            let close = self.bump().span;
            let span = ty.span.to(close);
            ty = TypeExpr { kind: TypeExprKind::Array(Box::new(ty)), span };
        }
        if self.at_sym("?") {
            self.unsupported("optional types");
            return Err(());
        }
        Ok(ty)
    }

    fn enum_decl(&mut self, public: bool) -> PResult<EnumDecl> {
        self.bump(); // `enum`
        let (name, name_span) = self.expect_ident("an enum name")?;
        let tparams = self.tparams()?;
        self.expect_lbrace()?;
        let mut variants = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";")) {
                self.bump();
            }
            if self.eat_sym("}") {
                break;
            }
            let outside = self.marks(false)?.name;
            let (vname, vspan) = self.expect_ident("a variant name or `}`")?;
            let mut fields = Vec::new();
            if self.eat_sym("(") {
                while !self.at_sym(")") {
                    fields.push(self.type_expr()?);
                    if !self.eat_sym(",") {
                        break;
                    }
                }
                self.expect_sym(")")?;
            }
            let (mut names, mut name_spans) = (Vec::new(), Vec::new());
            if fields.is_empty() && self.eat_sym("{") {
                loop {
                    while matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";")) {
                        self.bump();
                    }
                    if self.eat_sym("}") {
                        break;
                    }
                    let (fname, fspan) = self.expect_ident("a field name or `}`")?;
                    self.expect_sym(":")?;
                    fields.push(self.type_expr()?);
                    if names.contains(&fname) {
                        self.diags.error(fspan, format!("field `{fname}` is declared twice"));
                    }
                    names.push(fname);
                    name_spans.push(fspan);
                    if !matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";") | Tok::Sym("}")) {
                        self.error_here("`,`, a newline or `}` after the field");
                        return Err(());
                    }
                }
                if names.is_empty() {
                    self.diags.error_note(vspan, format!("variant `{vname}` has no fields"), format!("write `{vname}` without braces"));
                }
            }
            if self.at_sym("=") {
                self.unsupported("explicit variant values");
                return Err(());
            }
            variants.push(Variant { name: vname, span: vspan, fields, names, name_spans, outside });
            if !matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";") | Tok::Sym("}")) {
                self.error_here("`,`, a newline or `}` after the variant");
                return Err(());
            }
        }
        self.terminator()?;
        Ok(EnumDecl { name, name_span, public, tparams, variants, form: Form::default() })
    }

    /// `fn name(params) -> T { ... }`. In an `impl` block (`in_impl`) the first parameter may be
    /// `self` or `var self`.
    fn fn_decl(&mut self, public: bool, in_impl: bool) -> PResult<FnDecl> {
        self.bump(); // `fn`
        let (name, name_span) = self.expect_ident("a function name")?;
        let tparams = self.tparams()?;
        self.expect_sym("(")?;
        let mut receiver = Receiver::None;
        let is_var_self = self.at_kw("var") && matches!(self.peek_at(1), Tok::Kw("self"));
        if self.at_kw("self") || is_var_self {
            let sp = self.span();
            if is_var_self {
                self.bump();
            }
            self.bump(); // `self`
            if !in_impl {
                self.diags.error_note(sp, "`self` can only be used by methods", "declare the method inside `impl TypeName { ... }`");
                return Err(());
            }
            if self.at_sym(":") {
                let s = self.span();
                self.diags.error(s, "`self` has no type annotation: it is the type of the `impl` block");
                return Err(());
            }
            receiver = if is_var_self { Receiver::Var } else { Receiver::Value };
            if !self.at_sym(")") {
                self.expect_sym(",")?;
            }
        }
        let mut params = Vec::new();
        // `fn f((a, b): (Int, Int))`: the body starts by taking the parameter apart.
        let mut apart = Vec::new();
        while !self.at_sym(")") {
            if self.at_kw("self") {
                let sp = self.span();
                self.diags.error(sp, "`self` must be the first parameter");
                return Err(());
            }
            if self.at_kw("mut") {
                let sp = self.span();
                self.diags.error_note(sp, "`mut` is not a word of CM", "a parameter that the function can change is written `var name: Type`");
                return Err(());
            }
            let var = if self.at_kw("var") { Some(self.bump().span) } else { None };
            let plain = var.is_some() || !matches!(self.peek(), Tok::Sym("(" | "[")) && !matches!(self.peek_at(1), Tok::Sym("{" | "(" | "@" | "."));
            let (pname, pspan) = if plain {
                self.expect_ident("a parameter name")?
            } else {
                let p = self.pattern_one()?;
                let name = format!("'arg{}", params.len());
                let span = p.span;
                apart.push(take_apart(&name, p));
                (name, span)
            };
            if !self.at_sym(":") {
                let sp = self.span();
                self.diags.error_note(
                    sp,
                    if plain { format!("parameter `{pname}` needs a type annotation") } else { "this parameter needs a type annotation".to_string() },
                    if plain { format!("write `{pname}: Int` (or another type)") } else { "write it after the pattern: `(a, b): (Int, String)`".to_string() },
                );
                return Err(());
            }
            self.bump();
            let ty = var_type(var, self.type_expr()?);
            if var.is_some() && self.at_sym("=") {
                let sp = self.span();
                self.diags.error_note(sp, "a `var` parameter cannot have a default value", "the function changes what the caller gives it");
                return Err(());
            }
            let default = if self.eat_sym("=") { Some(self.expr()?) } else { None };
            params.push(Param { name: pname, ty, default, span: pspan, id: 0 });
            if !self.eat_sym(",") {
                break;
            }
        }
        self.expect_sym(")")?;
        let ret = if self.eat_sym("->") { Some(self.type_expr()?) } else { None };
        let mut body = if self.at_sym("=>") {
            self.bump();
            let e = self.expr()?;
            let sp = e.span;
            self.terminator()?;
            Block { stmts: vec![Stmt::Expr(e)], span: sp }
        } else if self.trait_mode && !self.at_sym("{") {
            if let Some(s) = apart.first() {
                let sp = if let Stmt::BindPattern { pattern, .. } = s { pattern.span } else { name_span };
                self.diags.error(sp, "a method without a body needs plain names for its parameters");
                apart.clear();
            }
            // A required trait method: only the signature.
            let sp = self.prev_tok_span();
            self.terminator()?;
            self.no_body = true;
            Block { stmts: Vec::new(), span: sp }
        } else {
            self.block()?
        };
        body.stmts.splice(0..0, apart);
        Ok(FnDecl { name, name_span, public, tparams, receiver, params, ret, body, external: None, export: None, test: None, declared: false })
    }

    /// `type Name<T> = Type`
    fn alias_decl(&mut self, public: bool) -> PResult<AliasDecl> {
        self.bump(); // `type`
        let (name, name_span) = self.expect_ident("a name for the type")?;
        let tparams = self.tparams()?;
        self.expect_sym("=")?;
        let ty = self.type_expr()?;
        self.terminator()?;
        Ok(AliasDecl { name, name_span, public, tparams, ty })
    }

    fn struct_decl(&mut self, public: bool) -> PResult<StructDecl> {
        self.bump(); // `struct`
        let (name, name_span) = self.expect_ident("a struct name")?;
        let tparams = self.tparams()?;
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
                let sp = self.span();
                self.diags.error_note(
                    sp,
                    "methods are declared in an `impl` block, not inside the struct",
                    "write `impl TypeName { fn name(self) { ... } }` after the struct",
                );
                // Skip the method so the rest of the struct still parses.
                let _ = self.fn_decl(false, true);
                continue;
            }
            if self.at_kw("mut") {
                self.unsupported("field modifiers");
                return Err(());
            }
            let marks = self.marks(true)?;
            let field_pub = self.at_kw("pub");
            if field_pub {
                self.bump();
            }
            let (fname, fspan) = self.expect_ident("a field name or `}`")?;
            self.expect_sym(":")?;
            let ty = self.type_expr()?;
            let default = if self.eat_sym("=") { Some(self.expr()?) } else { None };
            fields.push(Field { name: fname, public: field_pub, ty, default, outside: marks.name, flat: marks.flat, skipped: marks.skipped, span: fspan });
            if !matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";") | Tok::Sym("}")) {
                self.error_here("`,`, a newline or `}` after the field");
                return Err(());
            }
        }
        self.terminator()?;
        Ok(StructDecl { name, name_span, public, tparams, fields, layout: Layout::Cm, form: Form::default() })
    }

    // ---- statements -------------------------------------------------------

    fn block(&mut self) -> PResult<Block> {
        self.nested(2, Self::block_parts)
    }

    fn block_parts(&mut self) -> PResult<Block> {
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
                let plain = matches!(self.peek(), Tok::Ident(n) if n != "_") && !matches!(self.peek_at(1), Tok::Sym("(" | "{" | "." | "|" | "@"));
                if !plain && kind != BindKind::Const && !matches!(self.peek(), Tok::Kw(_)) {
                    return self.bind_pattern(kind == BindKind::Var);
                }
                let (name, name_span) = self.expect_ident("a name")?;
                let ty = if self.eat_sym(":") { Some(self.type_expr()?) } else { None };
                if !self.at_sym("=") {
                    let sp = self.span();
                    self.diags.error_note(
                        sp,
                        format!("`{name}` needs an initial value"),
                        format!("write `{k} {name} = ...`; CM requires an initializer"),
                    );
                    return Err(());
                }
                self.bump();
                let init = self.expr()?;
                // `let Empty = value else { ... }`: the name may be a variant.
                if kind != BindKind::Const {
                    if let Some(b) = self.let_else()? {
                        self.terminator()?;
                        let pattern = Pattern { kind: PatternKind::Ident(name), span: name_span };
                        return Ok(Stmt::BindPattern { pattern, mutable: kind == BindKind::Var, ty, init, else_block: Some(b) });
                    }
                }
                self.terminator()?;
                Ok(Stmt::Bind { kind, name, name_span, ty, init, id: 0, public: false })
            }
            Tok::Kw("if") => {
                let (s, _) = self.if_stmt()?;
                self.terminator()?;
                Ok(s)
            }
            Tok::Kw("while") => {
                let start = self.bump().span;
                if self.let_ahead("{") {
                    // `loop { match value { pattern => body, _ => break } }`
                    let cond = self.let_cond()?;
                    let body = self.block()?;
                    let span = start.to(body.span);
                    self.terminator()?;
                    let out = Block { stmts: vec![Stmt::Break(span, None, 0)], span };
                    let stmts = vec![if_let(cond, body, out, span)];
                    return Ok(Stmt::Loop { body: Block { stmts, span } });
                }
                let cond = self.header_expr()?;
                let body = self.block()?;
                self.terminator()?;
                Ok(Stmt::While { cond, body })
            }
            // `outer: for ...`
            Tok::Ident(name) if matches!(self.peek_at(1), Tok::Sym(":")) && matches!(self.peek_at(2), Tok::Kw("loop" | "while" | "for")) => {
                let sp = self.bump().span;
                self.bump();
                Ok(Stmt::Labeled(name, sp, Box::new(self.stmt_inner()?)))
            }
            Tok::Kw("loop") => {
                self.bump();
                let body = self.block()?;
                self.terminator()?;
                Ok(Stmt::Loop { body })
            }
            Tok::Kw("for") => {
                self.bump();
                // `for (k, v) in pairs`: the body starts by taking the element apart.
                let mut apart = None;
                let (var, var_span) = if matches!(self.peek_at(1), Tok::Kw("in")) {
                    self.expect_ident("a loop variable")?
                } else if matches!(self.peek(), Tok::Ident(_) | Tok::Sym("(" | "[")) {
                    let pattern = self.pattern()?;
                    let span = pattern.span;
                    apart = Some(take_apart("'item", pattern));
                    ("'item".to_string(), span)
                } else {
                    self.expect_ident("a loop variable")?
                };
                if !self.at_kw("in") {
                    self.error_here("`in`");
                    return Err(());
                }
                self.bump();
                let saved = self.no_struct;
                self.no_struct = true;
                let iter = self.expr().and_then(|start| {
                    let inclusive = if self.eat_sym("..=") {
                        true
                    } else if self.eat_sym("..") {
                        false
                    } else {
                        return Ok(ForIter::Array(start));
                    };
                    let end = self.expr()?;
                    Ok(ForIter::Range { start, end, inclusive })
                });
                self.no_struct = saved;
                let iter = iter?;
                let mut body = self.nested(1, Self::block)?;
                if let Some(s) = apart {
                    let span = body.span;
                    body = Block { stmts: vec![s, Stmt::Block(body)], span };
                }
                self.terminator()?;
                Ok(Stmt::For { var, var_span, iter, body, id: 0 })
            }
            Tok::Kw("match") => {
                let s = self.match_stmt()?;
                self.terminator()?;
                Ok(s)
            }
            Tok::Kw("break") => {
                let mut sp = self.bump().span;
                let label = self.label(&mut sp);
                self.terminator()?;
                Ok(Stmt::Break(sp, label, 0))
            }
            Tok::Kw("continue") => {
                let mut sp = self.bump().span;
                let label = self.label(&mut sp);
                self.terminator()?;
                Ok(Stmt::Continue(sp, label, 0))
            }
            Tok::Kw("return") => {
                let sp = self.bump().span;
                let value = if matches!(self.peek(), Tok::Newline | Tok::Sym(";") | Tok::Sym("}") | Tok::Eof)
                    || (self.in_arm && self.at_sym(",")) {
                    None
                } else {
                    Some(self.expr()?)
                };
                let span = value.as_ref().map_or(sp, |v| sp.to(v.span));
                self.terminator()?;
                Ok(Stmt::Return(value, span))
            }
            Tok::Kw("defer") => {
                let sp = self.bump().span;
                if self.at_sym("{") {
                    let body = self.block()?;
                    self.terminator()?;
                    return Ok(Stmt::Defer(body, sp));
                }
                if matches!(self.peek(), Tok::Kw(k) if *k != "self") {
                    self.error_here("a call or a block after `defer`");
                    return Err(());
                }
                let s = self.nested(1, Self::stmt_inner)?;
                Ok(Stmt::Defer(Block { stmts: vec![s], span: sp }, sp))
            }
            Tok::Kw("fn") => {
                let sp = self.span();
                self.diags.error(sp, "functions can only be declared at the top level of a file in CM 0.24");
                Err(())
            }
            Tok::Kw("struct") => {
                let sp = self.span();
                self.diags.error(sp, "structs can only be declared at the top level of a file");
                Err(())
            }
            Tok::Kw("enum") => {
                let sp = self.span();
                self.diags.error(sp, "enums can only be declared at the top level of a file");
                Err(())
            }
            Tok::Kw("type") => {
                let sp = self.span();
                self.diags.error(sp, "type aliases can only be declared at the top level of a file");
                Err(())
            }
            Tok::Kw(k @ ("impl" | "import" | "pub" | "trait")) => {
                let sp = self.span();
                let what = match k {
                    "impl" => "`impl` blocks",
                    "trait" => "traits",
                    "import" => "imports",
                    _ => "`pub` declarations",
                };
                self.diags.error(sp, format!("{what} can only appear at the top level of a file"));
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
                let s = self.assignment(target)?;
                if matches!(s, Stmt::Assign { .. } | Stmt::Block(_)) {
                    self.terminator()?;
                    return Ok(s);
                }
                if matches!(self.peek(), Tok::Sym("++") | Tok::Sym("--")) {
                    self.unsupported("`++` and `--`");
                    return Err(());
                }
                self.terminator()?;
                Ok(s)
            }
        }
    }

    /// `target`, or an assignment to it if a `=` or the like follows.
    fn assignment(&mut self, target: Expr) -> PResult<Stmt> {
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
        let Some(op) = op else { return Ok(Stmt::Expr(target)) };
        self.bump();
        let value = self.expr()?;
        let span = target.span.to(value.span);
        if let (None, ExprKind::Tuple(_)) = (op, &target.kind) {
            return Ok(assign_parts(target, value, span));
        }
        Ok(Stmt::Assign { op, target, value, span })
    }

    fn header_expr(&mut self) -> PResult<Expr> {
        let saved = self.no_struct;
        self.no_struct = true;
        let e = self.expr();
        self.no_struct = saved;
        e
    }

    /// The label after `break` or `continue`, if there is one.
    fn label(&mut self, sp: &mut Span) -> Option<String> {
        let Tok::Ident(n) = self.peek().clone() else { return None };
        *sp = sp.to(self.bump().span);
        Some(n)
    }

    /// Whether a condition that ends at `stop` has a `let` in it, outside brackets.
    fn let_ahead(&self, stop: &str) -> bool {
        let mut depth = 0;
        for t in &self.toks[self.pos..] {
            match &t.tok {
                Tok::Sym(s) if depth == 0 && *s == stop => return false,
                Tok::Sym("(" | "[" | "{") => depth += 1,
                // The braces of a struct pattern come after its `let`.
                Tok::Sym(")" | "]" | "}") => depth -= 1,
                Tok::Kw("let") if depth == 0 => return true,
                Tok::Newline | Tok::Eof if depth == 0 => return false,
                _ => {}
            }
            if depth < 0 {
                return false;
            }
        }
        false
    }

    /// Conditions joined by `&&`, where some are `let pattern = value`.
    fn conditions(&mut self) -> PResult<Vec<Guard>> {
        let mut out = Vec::new();
        loop {
            if self.at_kw("let") {
                self.bump();
                let pattern = self.pattern()?;
                self.expect_sym("=")?;
                out.push(Guard::Let(pattern, self.cmp_expr()?));
            } else {
                out.push(Guard::Cond(self.cmp_expr()?));
            }
            if self.at_sym("||") {
                let sp = self.span();
                self.diags.error_note(
                    sp,
                    "`||` cannot be combined with `let` in a condition",
                    "put the `||` in parentheses between `&&`, or use two `if`s",
                );
                return Err(());
            }
            if !self.at_sym("&&") {
                return Ok(out);
            }
            self.bump_op();
        }
    }

    /// The header of an `if` or `while` with a `let` in it.
    fn let_cond(&mut self) -> PResult<LetCond> {
        let sp = self.span();
        let saved = self.no_struct;
        self.no_struct = true;
        let conds = self.conditions();
        self.no_struct = saved;
        let mut conds = conds?;
        if matches!(conds[0], Guard::Let(..)) {
            let Guard::Let(pattern, value) = conds.remove(0) else { unreachable!() };
            return Ok((pattern, value, conds));
        }
        // A plain condition comes first: `match true { _ if conditions => ... }`.
        Ok((Pattern { kind: PatternKind::Wildcard, span: sp }, Expr::new(ExprKind::Bool(true), sp), conds))
    }

    /// The `else { ... }` of a `let`, if there is one.
    fn let_else(&mut self) -> PResult<Option<Block>> {
        if matches!(self.peek(), Tok::Newline) && matches!(self.peek_at(1), Tok::Kw("else")) {
            self.bump();
        }
        if !self.at_kw("else") {
            return Ok(None);
        }
        self.bump();
        self.block().map(Some)
    }

    /// The rest of `let pattern = value [else { ... }]`, after `let` or `var`.
    fn bind_pattern(&mut self, mutable: bool) -> PResult<Stmt> {
        let pattern = self.pattern()?;
        let ty = if self.eat_sym(":") { Some(self.type_expr()?) } else { None };
        self.expect_sym("=")?;
        let init = self.expr()?;
        let else_block = self.let_else()?;
        self.terminator()?;
        Ok(Stmt::BindPattern { pattern, mutable, ty, init, else_block })
    }

    /// An `if`, and whether it has a final `else`. `if let` becomes the `match` it stands for.
    fn if_stmt(&mut self) -> PResult<(Stmt, bool)> {
        let start = self.bump().span; // `if`
        if self.let_ahead("{") {
            let cond = self.let_cond()?;
            let body = self.block()?;
            let span = start.to(body.span);
            if matches!(self.peek(), Tok::Newline) && matches!(self.peek_at(1), Tok::Kw("else")) {
                self.bump();
            }
            let mut has_else = self.at_kw("else");
            let mut other = Block { stmts: Vec::new(), span };
            if has_else {
                self.bump();
                if self.at_kw("if") {
                    let at = self.span();
                    let (s, e) = self.nested(2, Self::if_stmt)?;
                    has_else = e;
                    other = Block { stmts: vec![s], span: at.to(self.prev_tok_span()) };
                } else {
                    other = self.block()?;
                }
            }
            return Ok((if_let(cond, body, other, span), has_else));
        }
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
            if self.at_kw("if") && self.let_ahead("{") {
                let at = self.span();
                let (s, has_else) = self.nested(2, Self::if_stmt)?;
                let b = Block { stmts: vec![s], span: at.to(self.prev_tok_span()) };
                return Ok((Stmt::If { branches, else_block: Some(b) }, has_else));
            }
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
        let has_else = else_block.is_some();
        Ok((Stmt::If { branches, else_block }, has_else))
    }

    fn match_stmt(&mut self) -> PResult<Stmt> {
        self.nested(2, Self::match_parts)
    }

    fn match_parts(&mut self) -> PResult<Stmt> {
        let start = self.bump().span; // `match`
        let scrutinee = self.header_expr()?;
        self.expect_lbrace()?;
        let mut arms = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";")) {
                self.bump();
            }
            if self.at_sym("}") {
                break;
            }
            if matches!(self.peek(), Tok::Eof) {
                self.error_here("`}` to close the `match`");
                return Err(());
            }
            let pattern = self.pattern()?;
            let guard = if !self.at_kw("if") {
                Vec::new()
            } else if self.let_ahead("=>") {
                self.bump();
                self.conditions()?
            } else {
                self.bump();
                vec![Guard::Cond(self.expr()?)]
            };
            self.expect_sym("=>")?;
            let is_block = self.at_sym("{");
            let body = if is_block {
                self.block()?
            } else {
                let saved = self.in_arm;
                self.in_arm = true;
                let s = self.stmt_inner();
                self.in_arm = saved;
                let s = s?;
                Block { stmts: vec![s], span: self.prev_tok_span() }
            };
            arms.push(Arm { pattern, guard, body, implied: false });
            // A single-statement arm has already consumed its terminator.
            if is_block && !matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym(";") | Tok::Sym("}")) {
                self.error_here("`,`, a newline or `}` after the match arm");
                return Err(());
            }
        }
        let close = self.bump().span;
        Ok(Stmt::Match { scrutinee, arms, span: start.to(close) })
    }

    fn prev_tok_span(&self) -> Span {
        self.toks[self.pos.saturating_sub(1)].span
    }

    /// Whether `p` can be the end of a range: an integer, or the name of a constant.
    fn range_end(p: &Pattern) -> bool {
        matches!(&p.kind, PatternKind::Int(_) | PatternKind::Ident(_) | PatternKind::Variant { parens: false, .. })
    }

    /// A pattern: `p`, or alternatives `p | q`.
    fn pattern(&mut self) -> PResult<Pattern> {
        self.nested(1, Self::alternatives)
    }

    fn alternatives(&mut self) -> PResult<Pattern> {
        let first = self.pattern_one()?;
        if !self.at_sym("|") {
            return Ok(first);
        }
        let mut alts = vec![first];
        while self.at_sym("|") {
            self.bump_op();
            alts.push(self.pattern_one()?);
        }
        let span = alts[0].span.to(alts[alts.len() - 1].span);
        Ok(Pattern { kind: PatternKind::Or(alts), span })
    }

    /// A pattern without alternatives at its top level.
    fn pattern_one(&mut self) -> PResult<Pattern> {
        // `..=9`: from the smallest `Int`.
        if self.at_sym("..=") {
            let start = self.bump().span;
            let hi = self.pattern_atom()?;
            let span = start.to(hi.span);
            if !Self::range_end(&hi) {
                self.diags.error(hi.span, "the end of a range pattern must be an integer or a constant");
                return Err(());
            }
            return Ok(Pattern { kind: PatternKind::RangeOf { lo: None, hi: Some(Box::new(hi)), inclusive: true }, span });
        }
        let p = self.pattern_atom()?;
        // `whole @ pattern`.
        if self.at_sym("@") {
            if let PatternKind::Ident(name) = &p.kind {
                let name = name.clone();
                self.bump();
                let sub = self.pattern_one()?;
                let span = p.span.to(sub.span);
                return Ok(Pattern { kind: PatternKind::At { name, id: 0, sub: Box::new(sub) }, span });
            }
            self.error_here("a name before `@`");
            return Err(());
        }
        let inclusive = self.at_sym("..=");
        if !Self::range_end(&p) || (!inclusive && !self.at_sym("..")) {
            return Ok(p);
        }
        let dots = self.bump().span;
        // `10..`: to the largest `Int`.
        let open = !inclusive && !matches!(self.peek(), Tok::Int(_) | Tok::Ident(_) | Tok::Sym("-"));
        let hi = if open { None } else { Some(self.pattern_atom()?) };
        if let Some(h) = hi.as_ref().filter(|h| !Self::range_end(h)) {
            self.diags.error(h.span, "the end of a range pattern must be an integer or a constant");
            return Err(());
        }
        let span = p.span.to(hi.as_ref().map_or(dots, |h| h.span));
        Ok(Pattern { kind: PatternKind::RangeOf { lo: Some(Box::new(p)), hi: hi.map(Box::new), inclusive }, span })
    }

    /// `[a, b]`, `[first, ..]`, `[first, ..middle, last]`.
    fn array_pattern(&mut self) -> PResult<Pattern> {
        let open = self.bump().span; // `[`
        let (mut before, mut rest, mut after) = (Vec::new(), None, Vec::new());
        while !self.at_sym("]") {
            if self.at_sym("..") {
                let mut sp = self.bump().span;
                let mut bind = None;
                if let Tok::Ident(n) = self.peek().clone() {
                    let nsp = self.bump().span;
                    sp = sp.to(nsp);
                    if n != "_" {
                        bind = Some((n, nsp, 0));
                    }
                }
                if rest.is_some() {
                    self.diags.error(sp, "an array pattern can have only one `..`");
                }
                rest = Some(Rest { bind });
            } else {
                let p = self.pattern()?;
                if rest.is_some() { after.push(p) } else { before.push(p) }
            }
            if !self.eat_sym(",") {
                break;
            }
        }
        let close = self.expect_sym("]")?;
        Ok(Pattern { kind: PatternKind::Array { before, rest, after }, span: open.to(close) })
    }

    /// The fields of a struct pattern, after its name: `{ x, y: 0, .. }`.
    fn struct_pattern(&mut self, name: String, start: Span) -> PResult<Pattern> {
        self.bump(); // `{`
        let mut fields = Vec::new();
        let mut rest = false;
        loop {
            while matches!(self.peek(), Tok::Newline | Tok::Sym(",")) {
                self.bump();
            }
            if self.at_sym("}") {
                break;
            }
            if self.eat_sym("..") {
                rest = true;
                self.skip_newlines();
                if !self.at_sym("}") {
                    self.error_here("`}` after `..`");
                    return Err(());
                }
                break;
            }
            let (f, fsp) = self.expect_ident("a field name, `..` or `}`")?;
            let p = if self.eat_sym(":") {
                self.pattern()?
            } else {
                Pattern { kind: PatternKind::Bind { name: f.clone(), id: 0 }, span: fsp }
            };
            fields.push((f, fsp, p));
            if !matches!(self.peek(), Tok::Newline | Tok::Sym(",") | Tok::Sym("}")) {
                self.error_here("`,` or `}` in the pattern");
                return Err(());
            }
        }
        let close = self.bump().span;
        Ok(Pattern { kind: PatternKind::Struct { name, fields, rest }, span: start.to(close) })
    }

    fn pattern_list(&mut self) -> PResult<(Vec<Pattern>, Span)> {
        self.bump(); // `(`
        let mut subs = Vec::new();
        while !self.at_sym(")") {
            subs.push(self.pattern()?);
            if !self.eat_sym(",") {
                break;
            }
        }
        let close = self.expect_sym(")")?;
        Ok((subs, close))
    }

    fn pattern_atom(&mut self) -> PResult<Pattern> {
        let sp = self.span();
        match self.peek().clone() {
            Tok::Ident(n) if n == "_" => {
                self.bump();
                Ok(Pattern { kind: PatternKind::Wildcard, span: sp })
            }
            Tok::Int(v) => {
                self.bump();
                Ok(Pattern { kind: PatternKind::Int(v as i128), span: sp })
            }
            Tok::Float(v) => {
                self.bump();
                Ok(Pattern { kind: PatternKind::Float(v), span: sp })
            }
            Tok::Sym("-") if matches!(self.peek_at(1), Tok::Float(_)) => {
                self.bump();
                let Tok::Float(v) = self.peek().clone() else { unreachable!() };
                let end = self.bump().span;
                Ok(Pattern { kind: PatternKind::Float(-v), span: sp.to(end) })
            }
            Tok::Sym("[") => self.array_pattern(),
            Tok::Sym("-") => {
                self.bump();
                let Tok::Int(v) = self.peek().clone() else {
                    self.error_here("an integer after `-` in a pattern");
                    return Err(());
                };
                let end = self.bump().span;
                Ok(Pattern { kind: PatternKind::Int(-(v as i128)), span: sp.to(end) })
            }
            Tok::Kw(b @ ("true" | "false")) => {
                self.bump();
                Ok(Pattern { kind: PatternKind::Bool(b == "true"), span: sp })
            }
            Tok::Str(parts) => {
                self.bump();
                let mut text = String::new();
                for p in parts {
                    match p {
                        StrPart::Lit(s) => text.push_str(&s),
                        StrPart::Expr(..) => {
                            self.diags.error(sp, "string patterns cannot use interpolation");
                            return Err(());
                        }
                    }
                }
                Ok(Pattern { kind: PatternKind::Str(text), span: sp })
            }
            Tok::Ident(first) => {
                let first = self.own_name(first);
                self.bump();
                let (enum_name, name, mut span) = if self.at_sym(".") {
                    self.bump();
                    let (mut v, mut vsp) = self.expect_ident("a variant name")?;
                    let mut qual = first;
                    // `geo.Shape.Circle`: an enum from an imported module.
                    if self.at_sym(".") {
                        self.bump();
                        qual = format!("{qual}.{v}");
                        (v, vsp) = self.expect_ident("a variant name")?;
                    }
                    (Some(qual), v, sp.to(vsp))
                } else {
                    (None, first, sp)
                };
                if self.at_sym("{") {
                    let full = enum_name.map_or(name.clone(), |e| format!("{e}.{name}"));
                    return self.struct_pattern(full, span);
                }
                if !self.at_sym("(") {
                    if enum_name.is_none() {
                        return Ok(Pattern { kind: PatternKind::Ident(name), span });
                    }
                    let kind = PatternKind::Variant { enum_name, name, subs: Vec::new(), parens: false, index: 0 };
                    return Ok(Pattern { kind, span });
                }
                let (subs, close) = self.pattern_list()?;
                span = span.to(close);
                let kind = PatternKind::Variant { enum_name, name, subs, parens: true, index: 0 };
                Ok(Pattern { kind, span })
            }
            Tok::Sym("(") => {
                let (mut subs, close) = self.pattern_list()?;
                let span = sp.to(close);
                match subs.len() {
                    0 => {
                        self.diags.error(span, "expected a pattern inside `( )`");
                        Err(())
                    }
                    1 => Ok(subs.remove(0)),
                    _ => Ok(Pattern { kind: PatternKind::Tuple(subs), span }),
                }
            }
            _ => {
                self.error_here("a pattern");
                Err(())
            }
        }
    }

    // ---- expressions ------------------------------------------------------

    pub fn expr(&mut self) -> PResult<Expr> {
        self.nested(1, Self::or_expr)
    }

    fn binary(&mut self, op: BinOp, l: Expr, r: Expr) -> Expr {
        let span = l.span.to(r.span);
        Expr::new(ExprKind::Binary(op, Box::new(l), Box::new(r)), span)
    }

    fn or_expr(&mut self) -> PResult<Expr> {
        let mut l = self.and_expr()?;
        while self.eat_sym("||") {
            self.higher()?;
            let r = self.and_expr()?;
            l = self.binary(BinOp::Or, l, r);
        }
        Ok(l)
    }

    fn and_expr(&mut self) -> PResult<Expr> {
        let mut l = self.cmp_expr()?;
        while self.eat_sym("&&") {
            self.higher()?;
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

    /// Consumes a binary operator. The lexer ends a line after `>` and `>>`, because they may
    /// close type arguments; after an operator the expression goes on, as with any other.
    fn bump_op(&mut self) {
        self.compares.push(self.span().lo);
        self.bump();
        while matches!(self.peek(), Tok::Newline) {
            self.bump();
        }
    }

    fn cmp_expr(&mut self) -> PResult<Expr> {
        let l = self.bit_expr()?;
        if let Some(op) = self.cmp_op() {
            self.bump_op();
            let mut rest = vec![(op, self.bit_expr()?)];
            while let Some(next) = self.cmp_op() {
                if !chains(op, next) {
                    let sp = self.span();
                    self.diags.error_note(
                        sp,
                        format!("`{}` and `{}` cannot be chained", op.symbol(), next.symbol()),
                        "a chain goes one way, like `a < b <= c`, `a > b >= c` or `a == b == c`; join other comparisons with `&&`",
                    );
                    return Err(());
                }
                self.higher()?;
                self.bump_op();
                rest.push((next, self.bit_expr()?));
            }
            return Ok(chain(l, rest, 0));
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
            self.bump_op();
            self.higher()?;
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
            self.higher()?;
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
            self.higher()?;
            let r = self.unary_expr()?;
            l = self.binary(op, l, r);
        }
    }

    fn unary_expr(&mut self) -> PResult<Expr> {
        let mut e = self.prefix_expr()?;
        // `value as UInt8` is `UInt8(value)`.
        while self.at_kw("as") {
            self.bump();
            self.higher()?;
            let (name, sp) = self.expect_ident("a type name")?;
            if Type::basic(&name).is_none() || name == "Bool" {
                self.diags.error_note(sp, format!("`as` cannot convert to `{name}`"), "it converts to the number types and to `String`");
                return Err(());
            }
            let span = e.span.to(sp);
            e = Expr::new(ExprKind::Call { callee: name, callee_span: sp, args: vec![e] }, span);
        }
        Ok(e)
    }

    fn prefix_expr(&mut self) -> PResult<Expr> {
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
        let inner = self.nested(1, Self::prefix_expr)?;
        let span = sp.to(inner.span);
        Ok(Expr::new(ExprKind::Unary(op, Box::new(inner)), span))
    }

    /// Parses `( args )` after the opening position; returns the args and the `)` span.
    fn call_args(&mut self) -> PResult<(Vec<Expr>, Span)> {
        self.expect_sym("(")?;
        let saved = self.no_struct;
        self.no_struct = false;
        let mut args = Vec::new();
        let res: PResult<()> = (|| {
            while !self.at_sym(")") {
                if matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek_at(1), Tok::Sym(":")) {
                    let (name, sp) = self.expect_ident("a name")?;
                    self.bump(); // `:`
                    let value = self.argument()?;
                    let span = sp.to(value.span);
                    args.push(Expr::new(ExprKind::Named(name, Box::new(value)), span));
                    if !self.eat_sym(",") {
                        break;
                    }
                    continue;
                }
                args.push(self.argument()?);
                if !self.eat_sym(",") {
                    break;
                }
            }
            Ok(())
        })();
        self.no_struct = saved;
        res?;
        let close = self.expect_sym(")")?;
        Ok((args, close))
    }

    /// The value of an argument, or `var place` for what the function can change.
    fn argument(&mut self) -> PResult<Expr> {
        if !self.at_kw("var") {
            return self.expr();
        }
        let start = self.bump().span;
        let place = self.expr()?;
        let span = start.to(place.span);
        Ok(Expr::new(ExprKind::VarArg(Box::new(place)), span))
    }

    fn postfix_expr(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        loop {
            if matches!(self.peek(), Tok::Sym("(" | "." | "[" | "?")) {
                self.higher()?;
            }
            match self.peek() {
                Tok::Sym("(") => {
                    let ExprKind::Name(callee, _) = &e.kind else {
                        let (args, close) = self.call_args()?;
                        let span = e.span.to(close);
                        e = Expr::new(ExprKind::CallValue { callee: Box::new(e), args }, span);
                        continue;
                    };
                    let callee = callee.clone();
                    let callee_span = e.span;
                    let (args, close) = self.call_args()?;
                    e = Expr::new(ExprKind::Call { callee, callee_span, args }, callee_span.to(close));
                }
                Tok::Sym(".") => {
                    self.bump();
                    // `pair.0`: a tuple's value.
                    if let Tok::Int(i) = self.peek() {
                        let i = i.to_string();
                        let isp = self.bump().span;
                        let span = e.span.to(isp);
                        e = Expr::new(ExprKind::Field(Box::new(e), i, isp), span);
                        continue;
                    }
                    let (name, name_span) = self.expect_ident("a field name")?;
                    // `geo.Point { ... }`: a struct literal of a type from an imported module, or
                    // `Shape.Rect { ... }` or `geo.Shape.Rect { ... }`: a variant with named fields.
                    if self.at_sym("{") && !self.no_struct {
                        if let Some(path) = dotted(&e) {
                            let full = format!("{path}.{name}");
                            let start = e.span;
                            e = self.struct_lit(full, start)?;
                            continue;
                        }
                    }
                    if self.at_sym("(") {
                        let (args, close) = self.call_args()?;
                        let span = e.span.to(close);
                        e = Expr::new(ExprKind::MethodCall { recv: Box::new(e), name, name_span, args }, span);
                    } else {
                        let span = e.span.to(name_span);
                        e = Expr::new(ExprKind::Field(Box::new(e), name, name_span), span);
                    }
                }
                Tok::Sym("[") => {
                    self.bump();
                    let saved = self.no_struct;
                    self.no_struct = false;
                    let index = self.expr();
                    self.no_struct = saved;
                    let index = index?;
                    let close = self.expect_sym("]")?;
                    let span = e.span.to(close);
                    e = Expr::new(ExprKind::Index(Box::new(e), Box::new(index)), span);
                }
                Tok::Sym("?") => {
                    let q = self.bump().span;
                    let span = e.span.to(q);
                    e = Expr::new(ExprKind::Try(Box::new(e)), span);
                }
                Tok::Sym("??") => {
                    self.unsupported("optional values and `?`");
                    return Err(());
                }
                Tok::Sym("|>") => {
                    self.unsupported("pipelines");
                    return Err(());
                }
                Tok::Kw("is") => {
                    let sp = self.span();
                    self.diags.error_note(
                        sp,
                        "`is` is not supported",
                        "compare with `==`, or look at a value with `match` or `if let`",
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
            Tok::Kw("self") => {
                self.bump();
                Ok(Expr::new(ExprKind::Name("self".into(), Resolved::Unresolved), sp))
            }
            Tok::Str(parts) => {
                self.bump();
                let mut out = Vec::new();
                for part in parts {
                    match part {
                        StrPart::Lit(s) => out.push(InterpPart::Lit(s)),
                        StrPart::Expr(src, offset, format) => {
                            let mut e = self.interpolation(&src, offset)?;
                            if let Some(f) = format {
                                e = self.formatted(e, &f, offset + src.len())?;
                            }
                            out.push(InterpPart::Expr(e));
                        }
                    }
                }
                Ok(Expr::new(ExprKind::Str(out), sp))
            }
            Tok::Ident(name) if name == "embed" && matches!(self.peek_at(1), Tok::Sym("(")) => self.embed(),
            Tok::Ident(name) => {
                let name = self.own_name(name);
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
                    let mut items = vec![inner];
                    let saved = std::mem::take(&mut self.no_struct);
                    let res: PResult<()> = (|| {
                        while self.eat_sym(",") && !self.at_sym(")") {
                            items.push(self.expr()?);
                        }
                        Ok(())
                    })();
                    self.no_struct = saved;
                    res?;
                    let span = sp.to(self.expect_sym(")")?);
                    if items.len() < 2 {
                        self.diags.error(span, "a tuple has at least two values");
                        return Err(());
                    }
                    return Ok(Expr::new(ExprKind::Tuple(items), span));
                }
                let close = self.expect_sym(")")?;
                Ok(Expr::new(ExprKind::Paren(Box::new(inner)), sp.to(close)))
            }
            Tok::Sym("|") | Tok::Sym("||") => self.lambda(),
            Tok::Sym("[") => {
                self.bump();
                let saved = self.no_struct;
                self.no_struct = false;
                let mut items = Vec::new();
                let mut count = None;
                let res: PResult<()> = (|| {
                    while !self.at_sym("]") {
                        items.push(self.expr()?);
                        if items.len() == 1 && self.eat_sym(";") {
                            count = Some(self.expr()?);
                            break;
                        }
                        if !self.eat_sym(",") {
                            break;
                        }
                    }
                    Ok(())
                })();
                self.no_struct = saved;
                res?;
                let close = self.expect_sym("]")?;
                let kind = match (count, items.pop()) {
                    (Some(count), Some(value)) => ExprKind::ArrayFill(Box::new(value), Box::new(count)),
                    (_, last) => {
                        items.extend(last);
                        ExprKind::ArrayLit(items)
                    }
                };
                Ok(Expr::new(kind, sp.to(close)))
            }
            Tok::Kw("match") => {
                let Stmt::Match { scrutinee, arms, span } = self.match_stmt()? else { unreachable!() };
                Ok(Expr::new(ExprKind::Match { scrutinee: Box::new(scrutinee), arms }, span))
            }
            Tok::Kw("if") => {
                let (s, has_else) = self.if_stmt()?;
                if !has_else {
                    self.diags.error_note(
                        sp,
                        "an `if` used as a value needs an `else`",
                        "add `else { ... }` with a value for the other case",
                    );
                    return Err(());
                }
                let span = sp.to(self.prev_tok_span());
                Ok(match s {
                    Stmt::If { branches, else_block: Some(else_block) } => Expr::new(ExprKind::If { branches, else_block }, span),
                    Stmt::Match { scrutinee, arms, .. } => Expr::new(ExprKind::Match { scrutinee: Box::new(scrutinee), arms }, span),
                    _ => unreachable!("an `if` with an `else`"),
                })
            }
            Tok::Kw("let") => {
                self.diags.error_note(
                    sp,
                    "`let` is not a value; it can only be a condition of an `if`, a `while` or a `match` arm",
                    "join conditions with `&&`: `if let Some(x) = value && x > 0 { ... }`",
                );
                Err(())
            }
            Tok::Kw("loop") | Tok::Kw("while") => {
                self.diags.error_note(
                    sp,
                    "loops cannot be used as a value",
                    "use a `var` and assign it in the loop",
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

    /// `|a, b: Int| expr`, `|| expr`, `|a| { ... }` or `|a| -> T { ... }`.
    fn lambda(&mut self) -> PResult<Expr> {
        let open = self.bump();
        let mut params = Vec::new();
        // `|(k, v)| ...`: the body starts by taking the parameter apart.
        let mut apart = Vec::new();
        if matches!(open.tok, Tok::Sym("|")) {
            while !self.at_sym("|") {
                let var = self.at_kw("var");
                if var {
                    self.bump();
                }
                if !var && matches!(self.peek(), Tok::Sym("(" | "[")) || !var && matches!(self.peek(), Tok::Ident(n) if n == "_") || !var && matches!(self.peek_at(1), Tok::Sym("{" | "(" | "@" | ".")) {
                    let pattern = self.pattern_one()?;
                    let name = format!("'arg{}", params.len());
                    let span = pattern.span;
                    let ty = if self.eat_sym(":") { Some(self.type_expr()?) } else { None };
                    apart.push(take_apart(&name, pattern));
                    params.push(LambdaParam { name, span, var, ty, id: 0 });
                    if !self.eat_sym(",") {
                        break;
                    }
                    continue;
                }
                let (name, span) = self.expect_ident("a parameter name or `|`")?;
                let ty = if self.eat_sym(":") { Some(self.type_expr()?) } else { None };
                params.push(LambdaParam { name, span, var, ty, id: 0 });
                if !self.eat_sym(",") {
                    break;
                }
            }
            self.expect_sym("|")?;
        }
        let ret = if self.eat_sym("->") { Some(self.type_expr()?) } else { None };
        let saved = (self.no_struct, self.in_arm);
        let body = if ret.is_some() || self.at_sym("{") {
            (self.no_struct, self.in_arm) = (false, false);
            self.block()
        } else {
            self.expr().and_then(|e| {
                let start = e.span;
                let s = self.assignment(e)?;
                let span = match &s {
                    Stmt::Assign { span, .. } | Stmt::Block(Block { span, .. }) => *span,
                    _ => start,
                };
                Ok(Block { span, stmts: vec![s] })
            })
        };
        (self.no_struct, self.in_arm) = saved;
        let mut body = body?;
        let span = open.span.to(body.span);
        body.stmts.splice(0..0, apart);
        Ok(Expr::new(ExprKind::Lambda(Box::new(Lambda { params, ret, body, captures: Vec::new() })), span))
    }

    /// `Name { field: value }`. `Name { field }` is short for `Name { field: field }`.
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
            if matches!(self.peek(), Tok::Sym("," | "}") | Tok::Newline) {
                let value = Expr::new(ExprKind::Name(fname.clone(), Resolved::Unresolved), fspan);
                fields.push((fname, fspan, value));
                continue;
            }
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

    /// `embed("file")`: the text of the file, as if it was written there.
    fn embed(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        self.bump(); // `(`
        let at = self.span();
        let Tok::Str(parts) = self.peek().clone() else {
            self.error_here("the name of a file in quotes");
            return Err(());
        };
        let [StrPart::Lit(name)] = parts.as_slice() else {
            self.diags.error(at, "`embed` needs the name of a file, and it must be known when compiling");
            return Err(());
        };
        self.bump();
        let span = start.to(self.expect_sym(")")?);
        let absolute = std::path::Path::new(name).is_absolute();
        let path = if absolute { name.clone() } else { format!("{}{name}", self.folder) };
        let Ok(bytes) = std::fs::read(&path) else {
            self.diags.error_note(at, format!("cannot find the file `{name}`"), format!("looked for the file `{path}`"));
            return Err(());
        };
        let Ok(text) = String::from_utf8(bytes) else {
            self.diags.error_note(at, format!("the file `{name}` is not text"), "`embed` takes text in UTF-8");
            return Err(());
        };
        Ok(Expr::new(ExprKind::Str(vec![InterpPart::Lit(text)]), span))
    }

    /// The value of a `{value:format}`, whose `:` is at `colon`. It becomes a call of `'format` with
    /// the value, how to write it (`crate::ast::form`), the width and the digits.
    fn formatted(&mut self, value: Expr, format: &str, colon: usize) -> PResult<Expr> {
        let src = format.as_bytes();
        let at = colon + 1;
        let span = Span::new(colon, at + src.len());
        let is = |i: usize, c: u8| src.get(i) == Some(&c);
        let (mut form, mut i) = (0, 0);
        if let Some(side) = src.first().and_then(|c| b"<>^".iter().position(|s| s == c)) {
            form = side as u64 + 1;
            i += 1;
        }
        if is(i, b'0') {
            form |= form::ZEROS;
            i += 1;
        }
        let from = i;
        let width = self.format_number(format, &mut i, at)?;
        // A side or zeros without a width would do nothing.
        let mut fits = width.is_some() || from == 0;
        let mut digits = None;
        if is(i, b'.') {
            i += 1;
            form |= form::DIGITS;
            digits = self.format_number(format, &mut i, at)?;
            fits &= digits.is_some();
        }
        if is(i, b'x') || is(i, b'X') {
            form |= if is(i, b'x') { form::HEX } else { form::CAPITALS };
            i += 1;
        }
        if !fits || i == 0 || i < src.len() {
            let note = "a format has these in this order, each if needed: `<`, `>` or `^`, `0`, a width, `.` and a number of digits, `x`; like `>8`, `03`, `8.2` or `04x`";
            self.diags.error_note(span, format!("`:{format}` is not a format"), note);
            return Ok(value);
        }
        let none = Expr::new(ExprKind::Int(0), span);
        let whole = value.span.to(span);
        let args = vec![value, Expr::new(ExprKind::Int(form), span), width.unwrap_or(none.clone()), digits.unwrap_or(none)];
        Ok(Expr::new(ExprKind::Call { callee: "'format".into(), callee_span: span, args }, whole))
    }

    /// A number in a format, or a value in braces, if there is one at `i`.
    fn format_number(&mut self, format: &str, i: &mut usize, at: usize) -> PResult<Option<Expr>> {
        let src = format.as_bytes();
        let start = *i;
        if src.get(start) == Some(&b'{') {
            *i = lexer::after_braces(src, start);
            return self.interpolation(&format[start + 1..*i - 1], at + start + 1).map(Some);
        }
        while src.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        if *i == start {
            return Ok(None);
        }
        let span = Span::new(at + start, at + *i);
        let n = format[start..*i].parse().unwrap_or(u64::MAX);
        if n > 1000 {
            self.diags.error(span, "a number in a format can be at most 1000");
        }
        Ok(Some(Expr::new(ExprKind::Int(n.min(1000)), span)))
    }

    fn interpolation(&mut self, src: &str, offset: usize) -> PResult<Expr> {
        let errors_before = self.diags.items.len();
        let toks = lexer::lex(src, offset, self.diags);
        if self.diags.items.len() > errors_before {
            return Err(());
        }
        let impl_name = self.impl_name.clone();
        let mut sub = Parser::new(toks, self.diags, self.folder, impl_name);
        sub.level = self.level;
        let e = sub.expr();
        if e.is_ok() {
            sub.skip_newlines();
            if !matches!(sub.peek(), Tok::Eof) {
                sub.error_here("`}` to end the interpolation");
                return Err(());
            }
        }
        let (height, stopped) = (sub.height, sub.stopped);
        self.height = self.height.max(height);
        if stopped.is_some() {
            self.stopped = stopped;
            return self.too_deep();
        }
        e
    }
}

/// The type of a parameter: of one that the function can change if it has a `var`, at `var`.
fn var_type(var: Option<Span>, ty: TypeExpr) -> TypeExpr {
    match var {
        Some(at) => TypeExpr { span: at.to(ty.span), kind: TypeExprKind::Var(Box::new(ty)) },
        None => ty,
    }
}
