//! What a line that is being written still needs, so that `cm lsp` can check it: who writes `if tot` wants to see
//! `total` before the `{ ... }`.

use crate::diag::Diagnostics;
use crate::lexer::{lex, StrPart, Tok, Token};

/// What the words before it need after them.
#[derive(Clone, Copy, PartialEq)]
enum Head {
    Nothing,
    /// `while a`, `for x in a`, `struct A`.
    Body,
    /// `if a`, which can be a value.
    If,
    Match,
    /// `fn f`, before its parameters.
    Fn,
}

/// A bracket that is open, and what is unfinished in it. The first one is the file.
struct Open {
    close: &'static str,
    head: Head,
    /// `let a: Int`, without a value yet.
    bind: bool,
    /// In `match a { ... }`, and in an arm that has no `=>` yet.
    arms: bool,
    arm: bool,
    /// `|x`, the parameters of a closure.
    bar: bool,
    /// The `{` of an `if`, which can be a value.
    choice: bool,
}

impl Open {
    fn new(close: &'static str, arms: bool) -> Self {
        Open { close, head: Head::Nothing, bind: false, arms, arm: arms, bar: false, choice: false }
    }

    /// With `body`, the lines after it are its body.
    fn needs(&self, body: bool) -> String {
        let end = match self.head {
            _ if self.arm => " => {",
            Head::Nothing => "",
            Head::Body | Head::Match | Head::If => " {",
            Head::Fn => "() {",
        };
        let close = match self.head {
            _ if end.is_empty() || body => "",
            Head::If if !self.arm => "} else {}",
            _ => "}",
        };
        format!("{}{}{end}{close}", if self.bar { "| 0" } else { "" }, if self.bind { " = cm_unknown" } else { "" })
    }
}

/// The brackets that are open after some code.
struct Code {
    open: Vec<Open>,
    last: Option<Token>,
    /// After `@extern`: the next function has no body.
    foreign: bool,
}

impl Code {
    fn read(&mut self, tokens: Vec<Token>) {
        for t in tokens {
            self.token(&t);
            self.last = Some(t);
        }
    }

    fn token(&mut self, t: &Token) {
        let last = self.last.as_ref().map(|l| &l.tok);
        let top = self.open.last_mut().unwrap();
        match &t.tok {
            Tok::Newline if matches!(top.close, ")" | "]") => {}
            Tok::Newline | Tok::Sym(";") => {
                while self.open.len() > 1 && self.open.last().unwrap().close == ">" {
                    self.open.pop();
                }
                let top = self.open.last_mut().unwrap();
                *top = Open { choice: top.choice, ..Open::new(top.close, top.arms) };
            }
            Tok::Sym(",") => {
                (top.head, top.bind) = (Head::Nothing, false);
                top.arm = top.arms;
            }
            Tok::Sym("(") => {
                if last == Some(&Tok::Kw("fn")) {
                    top.head = Head::Nothing; // a type: `fn(Int) -> Int`
                } else if top.head == Head::Fn {
                    top.head = Head::Body;
                }
                self.open.push(Open::new(")", false));
            }
            Tok::Sym("[") => self.open.push(Open::new("]", false)),
            Tok::Sym("{") => {
                let head = std::mem::replace(&mut top.head, Head::Nothing);
                self.open.push(Open { choice: head == Head::If, ..Open::new("}", head == Head::Match) });
            }
            // Of `Map<String, Int>` and `fn f<T>`, not of `a < b`.
            Tok::Sym("<") => {
                let near = self.last.as_ref().is_some_and(|l| l.span.hi == t.span.lo);
                let named = match last {
                    Some(Tok::Ident(n)) => top.head == Head::Fn || n.starts_with(|c: char| c.is_ascii_uppercase()),
                    last => last == Some(&Tok::Kw("impl")),
                };
                if near && named {
                    self.open.push(Open::new(">", false));
                }
            }
            Tok::Sym(ends @ (">" | ">>")) if top.close == ">" => {
                for _ in 0..ends.len() {
                    if self.open.last().unwrap().close == ">" {
                        self.open.pop();
                    }
                }
            }
            Tok::Sym(close @ (")" | "]" | "}")) => {
                // What is unfinished in a bracket ends with it.
                if let Some(i) = self.open.iter().rposition(|o| o.close == *close) {
                    if *close == "}" || self.open[i..].iter().all(|o| o.close != "}") {
                        self.open.truncate(i);
                    }
                }
            }
            Tok::Sym("=") => top.bind = false,
            Tok::Sym("=>") => (top.arm, top.head) = (false, Head::Nothing),
            Tok::Sym("|") => {
                let first = match last {
                    None | Some(Tok::Newline | Tok::Kw("return")) => true,
                    Some(Tok::Sym(s)) => !matches!(*s, ")" | "]" | "}"),
                    _ => false,
                };
                top.bar = first && !top.bar && !top.arm;
            }
            Tok::Sym("->") if matches!(last, Some(Tok::Sym("|" | "||"))) => top.head = Head::Body,
            Tok::Kw("let" | "const") => top.bind = true,
            // Not in `fn f(var x: Int)` and `|var x|`.
            Tok::Kw("var") => top.bind = !top.bar && matches!(top.close, "" | "}"),
            Tok::Ident(n) if n == "extern" && last == Some(&Tok::Sym("@")) => self.foreign = true,
            Tok::Kw("if") if !top.arm => top.head = Head::If,
            Tok::Kw("while" | "for" | "else") if !top.arm => top.head = Head::Body,
            Tok::Kw("struct" | "enum" | "impl" | "trait") => top.head = Head::Body,
            Tok::Kw("match") => top.head = Head::Match,
            Tok::Kw("fn") => top.head = if std::mem::take(&mut self.foreign) { Head::Nothing } else { Head::Fn },
            _ => {}
        }
    }
}

fn tokens(text: &str) -> Vec<Token> {
    let mut all = lex(text, 0, &mut Diagnostics::default());
    // The lexer ends the last line, if the text does not.
    all.retain(|t| t.tok != Tok::Eof && (t.tok != Tok::Newline || t.span.lo < text.len()));
    all
}

/// The pieces of code around a place on a line, whose code starts at `code`: the line itself, and what is in the
/// `{...}` of a string that the place is in. Each with where it ends: at the string, or at the place. `None` in a comment
/// or in the text of a string.
fn pieces(text: &str, code: usize, at: usize) -> Option<Vec<(usize, usize)>> {
    let b = text.as_bytes();
    let mut starts = vec![code];
    let mut strings = Vec::new();
    let mut braces = vec![0]; // how many are open in each piece
    let mut string = None; // whether it is one where `{` and `\` mean nothing
    let mut i = code;
    while i < at {
        match (string, b[i]) {
            (Some(false), b'\\') => i += 1,
            (Some(_), b'"') => {
                strings.pop();
                string = None;
            }
            (Some(false), b'{') => {
                starts.push(i + 1);
                braces.push(0);
                string = None;
            }
            (Some(_), _) => {}
            (None, b'"') => {
                let word = |i: usize| b[i].is_ascii_alphanumeric() || b[i] == b'_';
                let raw = i > code && b[i - 1] == b'r' && !(i > code + 1 && word(i - 2));
                strings.push(i - usize::from(raw));
                string = Some(raw);
            }
            (None, b'/') if b.get(i + 1) == Some(&b'/') => return None,
            (None, b'/') if b.get(i + 1) == Some(&b'*') => i += text[i..at].find("*/")? + 1,
            // `b'"'` and `b'\''`
            (None, b'\'') if i > code && b[i - 1] == b'b' => i += if b.get(i + 1) == Some(&b'\\') { 3 } else { 2 },
            (None, b'{') => *braces.last_mut().unwrap() += 1,
            (None, b'}') if braces.last() == Some(&0) => {
                // The end of what is in the string, or a `}` that closes a line above.
                if braces.len() > 1 {
                    braces.pop();
                    starts.pop();
                    string = Some(false);
                }
            }
            (None, b'}') => *braces.last_mut().unwrap() -= 1,
            _ => {}
        }
        i += 1;
    }
    strings.push(at);
    if string.is_some() { None } else { Some(starts.into_iter().zip(strings).collect()) }
}

/// The text with what the line needs after the word that ends at `hi`, in place of the rest of the line.
fn finish(text: &str, pieces: &[(usize, usize)], hi: usize) -> String {
    let mut code = Code { open: vec![Open::new("", false)], last: None, foreign: false };
    code.read(tokens(&text[..pieces[0].0]));
    for (i, &(lo, end)) in pieces.iter().enumerate() {
        if i > 0 {
            code.open.push(Open::new("}\"", false));
        }
        code.last = None;
        code.read(tokens(&text[lo..if i + 1 == pieces.len() { hi } else { end }]));
    }
    let rest = text[hi..].find('\n').map_or(text.len(), |n| hi + n);
    let after = tokens(&text[rest..]);
    // The brackets that the lines after close.
    let mut own = Vec::new();
    let mut closed = Vec::new();
    for t in &after {
        match t.tok {
            Tok::Sym("(") => own.push(")"),
            Tok::Sym("[") => own.push("]"),
            Tok::Sym("{") => own.push("}"),
            Tok::Sym(close @ (")" | "]" | "}")) => {
                if own.last() == Some(&close) {
                    own.pop();
                } else if close == "}" && own.contains(&close) {
                    while own.pop() != Some(close) {}
                } else if close == "}" || own.is_empty() {
                    own.clear();
                    closed.push(close);
                }
            }
            _ => {}
        }
    }
    // They are those that were opened first; the line has to close the others.
    let mut keep = 1;
    for close in closed.iter().rev() {
        if code.open.get(keep).is_some_and(|o| o.close == *close) {
            keep += 1;
        }
    }
    let body = closed.len() == keep && closed[0] == "}";
    let mut out = text[..hi].to_string();
    while code.open.len() > keep {
        let o = code.open.pop().unwrap();
        out += &o.needs(false);
        out += o.close;
        out += if o.choice { " else {}" } else { "" };
    }
    let top = code.open.last().unwrap();
    out += &top.needs(body);
    // `f(a` and `b)` on the next line.
    if matches!(top.close, ")" | "]") {
        match after.iter().map(|t| &t.tok).find(|t| **t != Tok::Newline) {
            None | Some(Tok::Sym(")" | "]" | "}" | "," | ".") | Tok::Kw("else")) => {}
            Some(Tok::Sym(s)) if !matches!(*s, "(" | "|" | "{") => {}
            _ => out += ",",
        }
    }
    out + &text[rest..]
}

/// The texts to check for the names that can be written in place of the word at `lo..hi`, which is on the line that starts at
/// `line`: as it is, and with what the line still needs, the likelier one first. None where no name can be written.
pub fn tries(text: &str, line: usize, lo: usize, hi: usize) -> Vec<String> {
    let mut code = line;
    for t in tokens(text) {
        // A text over several lines.
        if let Tok::Str(parts) = &t.tok {
            if t.span.lo < line && t.span.hi > line {
                if lo >= t.span.hi && t.span.hi < text.len() {
                    code = t.span.hi;
                    break;
                }
                let inside = |p: &StrPart| matches!(p, StrPart::Expr(value, at, _) if *at <= lo && hi <= at + value.len());
                return if parts.iter().any(inside) { vec![text.to_string()] } else { Vec::new() };
            }
        }
    }
    let Some(pieces) = pieces(text, code, lo) else { return Vec::new() };
    // The name of something new.
    let new = &text[lo..hi];
    let first = new.bytes().next().unwrap_or(b'_');
    let before = tokens(&text[pieces[pieces.len() - 1].0..lo]);
    let for_type = before.iter().any(|t| t.tok == Tok::Kw("impl"));
    match before.last().map(|t| &t.tok) {
        Some(Tok::Kw("const" | "enum" | "fn" | "struct" | "trait" | "type")) => return Vec::new(),
        // One with a capital can be the start of a pattern: `let Point { x, y } = p`.
        Some(Tok::Kw("let" | "var" | "for")) if !first.is_ascii_uppercase() && !for_type => return Vec::new(),
        _ => {}
    }
    let finished = finish(text, &pieces, hi);
    let blank = text[hi..].bytes().take_while(|b| *b != b'\n').all(|b| matches!(b, b' ' | 9..=13));
    match (finished == text, blank) {
        (true, _) => vec![finished],
        (false, true) => vec![finished, text.to_string()],
        (false, false) => vec![text.to_string(), finished],
    }
}
