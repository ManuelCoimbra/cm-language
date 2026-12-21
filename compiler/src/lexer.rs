//! Lexer: turns source text into tokens, inserting statement terminators at newlines
//! (CM 0.1 spec §2.5, decision D-009).

use crate::diag::{Diagnostics, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum StrPart {
    Lit(String),
    /// Source text of an interpolated expression and the file offset where it starts.
    Expr(String, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Kw(&'static str),
    Int(u64),
    Float(f64),
    Str(Vec<StrPart>),
    Sym(&'static str),
    Newline,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

pub const KEYWORDS: &[&str] = &[
    "let", "var", "const", "fn", "return", "if", "else", "match", "for", "in", "while", "loop",
    "break", "continue", "struct", "class", "enum", "trait", "interface", "impl", "type",
    "module", "import", "pub", "this", "self", "async", "await", "try", "catch", "finally",
    "throw", "defer", "unsafe", "macro", "comptime", "true", "false", "null", "is", "as", "mut",
];

/// What continues the line before it when a line starts with it.
const CONTINUING: [&str; 10] = [".", "&&", "||", "==", "!=", "<=", ">=", "*", "/", "%"];

const SYMBOLS: &[&str] = &[
    "<<=", ">>=", "..=", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "&=",
    "|=", "^=", "<<", ">>", "->", "=>", "..", "??", "|>", "::", "+", "-", "*", "/", "%",
    "=", "<", ">", "!", "&", "|", "^", "~", "(", ")", "{", "}", "[", "]", ",", ";", ":", ".",
    "?", "@",
];

fn can_end_statement(t: &Tok) -> bool {
    match t {
        Tok::Ident(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(_) => true,
        Tok::Kw(k) => matches!(*k, "true" | "false" | "return" | "break" | "continue" | "self"),
        // `>` and `>>` close type arguments (`items: Option<Int>`); `?` ends `let x = f()?`.
        Tok::Sym(s) => matches!(*s, ")" | "]" | "}" | ">" | ">>" | "?"),
        _ => false,
    }
}

pub fn lex(src: &str, base: usize, diags: &mut Diagnostics) -> Vec<Token> {
    Lexer { src: src.as_bytes(), text: src, pos: 0, base, out: Vec::new(), depth: Vec::new(), diags }
        .run()
}

struct Lexer<'a, 'd> {
    src: &'a [u8],
    text: &'a str,
    pos: usize,
    base: usize,
    out: Vec<Token>,
    /// Open brackets, to suppress newlines inside `( )` and `[ ]`.
    depth: Vec<u8>,
    diags: &'d mut Diagnostics,
}

impl Lexer<'_, '_> {
    fn span(&self, lo: usize, hi: usize) -> Span {
        Span::new(self.base + lo, self.base + hi)
    }

    fn peek(&self, n: usize) -> u8 {
        *self.src.get(self.pos + n).unwrap_or(&0)
    }

    fn push(&mut self, tok: Tok, lo: usize) {
        let span = self.span(lo, self.pos);
        self.out.push(Token { tok, span });
    }

    fn newline(&mut self, at: usize) {
        let inside_parens = matches!(self.depth.last(), Some(b'(') | Some(b'['));
        if inside_parens {
            return;
        }
        if let Some(last) = self.out.last() {
            if can_end_statement(&last.tok) {
                let span = self.span(at, at + 1);
                self.out.push(Token { tok: Tok::Newline, span });
            }
        }
    }

    fn run(mut self) -> Vec<Token> {
        while self.pos < self.src.len() {
            let c = self.peek(0);
            let lo = self.pos;
            match c {
                b'\n' => {
                    self.newline(lo);
                    self.pos += 1;
                }
                b' ' | b'\t' | b'\r' => self.pos += 1,
                b'/' if self.peek(1) == b'/' => {
                    while self.pos < self.src.len() && self.peek(0) != b'\n' {
                        self.pos += 1;
                    }
                }
                b'/' if self.peek(1) == b'*' => {
                    self.pos += 2;
                    let mut had_newline = false;
                    loop {
                        if self.pos >= self.src.len() {
                            let sp = self.span(lo, lo + 2);
                            self.diags.error(sp, "unterminated block comment");
                            break;
                        }
                        if self.peek(0) == b'*' && self.peek(1) == b'/' {
                            self.pos += 2;
                            break;
                        }
                        if self.peek(0) == b'\n' {
                            had_newline = true;
                        }
                        self.pos += 1;
                    }
                    if had_newline {
                        self.newline(lo);
                    }
                }
                b'0'..=b'9' => self.number(),
                b'b' if self.peek(1) == b'\'' => self.byte(),
                b'r' if self.peek(1) == b'"' => self.raw_string(),
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' {
                        self.pos += 1;
                    }
                    let word = &self.text[lo..self.pos];
                    let tok = match KEYWORDS.iter().find(|k| k.as_bytes()[0] == c && **k == word) {
                        Some(k) => Tok::Kw(k),
                        None => Tok::Ident(word.to_string()),
                    };
                    self.push(tok, lo);
                }
                b'"' => self.string(),
                b'\'' => {
                    self.pos += 1;
                    while self.pos < self.src.len() && !matches!(self.peek(0), b'\'' | b'\n') {
                        self.pos += 1;
                    }
                    if self.peek(0) == b'\'' {
                        self.pos += 1;
                    }
                    let sp = self.span(lo, self.pos);
                    self.diags.error(sp, "character literals are not supported; write a string `\"a\"`, or `b'a'` for the value of a byte");
                    self.push(Tok::Str(vec![]), lo);
                }
                _ => {
                    let sym = SYMBOLS.iter().find(|s| s.as_bytes()[0] == c && self.src[self.pos..].starts_with(s.as_bytes()));
                    match sym {
                        Some(s) => {
                            self.pos += s.len();
                            match *s {
                                "(" => self.depth.push(b'('),
                                "[" => self.depth.push(b'['),
                                "{" => self.depth.push(b'{'),
                                ")" | "]" | "}" => {
                                    self.depth.pop();
                                }
                                _ => {}
                            }
                            // A line that starts with `.` continues the one before it, so a
                            // chain of calls can be written one call to a line. So does a line that
                            // starts with an operator that no statement starts with: `&&`, `||`, a
                            // comparison but `<` and `>`, `*`, `/` or `%`.
                            if CONTINUING.contains(s) && matches!(self.out.last(), Some(Token { tok: Tok::Newline, .. })) {
                                self.out.pop();
                            }
                            self.push(Tok::Sym(s), lo);
                        }
                        None => {
                            let ch = self.text[self.pos..].chars().next().unwrap();
                            self.pos += ch.len_utf8();
                            let sp = self.span(lo, self.pos);
                            self.diags.error(sp, format!("unexpected character `{ch}`"));
                        }
                    }
                }
            }
        }
        // A file that ends without a newline still ends its last statement.
        self.newline(self.src.len());
        let end = self.span(self.src.len(), self.src.len());
        self.out.push(Token { tok: Tok::Eof, span: end });
        self.out
    }

    /// `b'a'`: the value of an ASCII character, as an integer.
    fn byte(&mut self) {
        let lo = self.pos;
        self.pos += 2;
        let first = self.peek(0);
        let mut value = first;
        let mut ok = first.is_ascii() && !matches!(first, b'\'' | b'\n' | 0);
        if first == b'\\' {
            self.pos += 1;
            value = match self.peek(0) {
                b'n' => b'\n',
                b't' => b'\t',
                b'r' => b'\r',
                b'0' => 0,
                c @ (b'\\' | b'\'' | b'"') => c,
                _ => {
                    ok = false;
                    0
                }
            };
        }
        if ok && self.peek(1) == b'\'' {
            self.pos += 2;
            self.push(Tok::Int(value as u64), lo);
            return;
        }
        // Go on after the closing quote, if there is one on the line.
        while self.pos < self.src.len() && !matches!(self.peek(0), b'\'' | b'\n') {
            self.pos += 1;
        }
        if self.peek(0) == b'\'' {
            self.pos += 1;
        }
        let sp = self.span(lo, self.pos);
        self.diags.error_note(sp, "invalid byte literal", "write one ASCII character, like `b'a'` or `b'\\n'`");
        self.push(Tok::Int(0), lo);
    }

    fn number(&mut self) {
        let lo = self.pos;
        // After a `.`, the number is a tuple's position: `t.0.1` is not `t.` and `0.1`.
        if matches!(self.out.last(), Some(Token { tok: Tok::Sym("."), .. })) {
            while self.peek(0).is_ascii_digit() {
                self.pos += 1;
            }
            let v = self.text[lo..self.pos].parse().unwrap_or(u64::MAX);
            self.push(Tok::Int(v), lo);
            return;
        }
        let radix = if self.peek(0) == b'0' {
            match self.peek(1) {
                b'x' | b'X' => 16,
                b'b' | b'B' => 2,
                b'o' | b'O' => 8,
                _ => 10,
            }
        } else {
            10
        };
        if radix != 10 {
            self.pos += 2;
            let start = self.pos;
            while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' {
                self.pos += 1;
            }
            let digits: String = self.text[start..self.pos].chars().filter(|c| *c != '_').collect();
            let value = if digits.is_empty() { None } else { u64::from_str_radix(&digits, radix).ok() };
            match value {
                Some(v) => self.push(Tok::Int(v), lo),
                None => {
                    let sp = self.span(lo, self.pos);
                    let valid = !digits.is_empty() && digits.chars().all(|c| c.is_digit(radix));
                    let msg = if valid { "integer literal is too large" } else { "invalid integer literal" };
                    self.diags.error(sp, msg);
                    self.push(Tok::Int(0), lo);
                }
            }
            return;
        }
        while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
            self.pos += 1;
        }
        let mut is_float = false;
        if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() {
            is_float = true;
            self.pos += 1;
            while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
                self.pos += 1;
            }
        }
        if matches!(self.peek(0), b'e' | b'E') {
            let sign = matches!(self.peek(1), b'+' | b'-') as usize;
            if self.peek(1 + sign).is_ascii_digit() {
                is_float = true;
                self.pos += 1 + sign;
                while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
                    self.pos += 1;
                }
            }
        }
        let end = self.pos;
        if self.peek(0).is_ascii_alphabetic() || self.peek(0) == b'_' {
            let start = self.pos;
            while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' {
                self.pos += 1;
            }
            let sp = self.span(start, self.pos);
            self.diags.error(sp, format!("invalid suffix `{}` on number", &self.text[start..self.pos]));
        }
        let text: String = self.text[lo..end].chars().filter(|c| *c != '_').collect();
        if is_float {
            let v: f64 = text.parse().unwrap_or(0.0);
            self.push(Tok::Float(v), lo);
        } else {
            match text.parse::<u64>() {
                Ok(v) => self.push(Tok::Int(v), lo),
                Err(_) => {
                    let sp = self.span(lo, self.pos);
                    self.diags.error(sp, "integer literal is too large");
                    self.push(Tok::Int(0), lo);
                }
            }
        }
    }

    /// The number in the `{e9}` of `\u{e9}`, if it is one.
    fn unicode_escape(&mut self) -> Option<u32> {
        if self.peek(0) != b'{' {
            return None;
        }
        self.pos += 1;
        let start = self.pos;
        while self.peek(0).is_ascii_alphanumeric() {
            self.pos += 1;
        }
        let digits = &self.text[start..self.pos];
        if self.peek(0) != b'}' {
            return None;
        }
        self.pos += 1;
        if digits.len() > 6 { None } else { u32::from_str_radix(digits, 16).ok() }
    }

    /// `r"\d+"`: a string where `\` and `{` mean nothing special.
    fn raw_string(&mut self) {
        let lo = self.pos;
        self.pos += 2;
        while self.pos < self.src.len() && !matches!(self.peek(0), b'"' | b'\n') {
            self.pos += 1;
        }
        let text = self.text[lo + 2..self.pos].to_string();
        if self.pos < self.src.len() && self.peek(0) == b'"' {
            self.pos += 1;
        } else {
            let sp = self.span(lo, self.pos);
            self.diags.error(sp, "unterminated string literal");
        }
        self.push(Tok::Str(vec![StrPart::Lit(text)]), lo);
    }

    fn string(&mut self) {
        let lo = self.pos;
        self.pos += 1;
        let mut parts = Vec::new();
        let mut lit = String::new();
        loop {
            if self.pos >= self.src.len() || self.peek(0) == b'\n' {
                let sp = self.span(lo, self.pos);
                self.diags.error(sp, "unterminated string literal");
                break;
            }
            let c = self.peek(0);
            match c {
                b'"' => {
                    self.pos += 1;
                    break;
                }
                b'\\' => {
                    let esc_lo = self.pos;
                    self.pos += 1;
                    let e = self.peek(0);
                    self.pos += 1;
                    match e {
                        b'n' => lit.push('\n'),
                        b't' => lit.push('\t'),
                        b'r' => lit.push('\r'),
                        b'0' => lit.push('\0'),
                        b'\\' => lit.push('\\'),
                        b'"' => lit.push('"'),
                        b'{' => lit.push('{'),
                        b'}' => lit.push('}'),
                        b'u' => {
                            let number = self.unicode_escape();
                            match number.and_then(char::from_u32) {
                                Some(c) => lit.push(c),
                                None => {
                                    let sp = self.span(esc_lo, self.pos);
                                    self.diags.error_note(
                                        sp,
                                        "`\\u` needs the number of a character",
                                        "write it in hexadecimal, like `\\u{e9}` for `é`",
                                    );
                                }
                            }
                        }
                        _ => {
                            // Step back over a multi-byte character so `pos` stays on a boundary.
                            self.pos -= 1;
                            let ch = self.text[self.pos..].chars().next().unwrap_or('?');
                            self.pos += ch.len_utf8();
                            let sp = self.span(esc_lo, self.pos);
                            let note = "in `r\"...\"`, a `\\` is only a `\\`";
                            self.diags.error_note(sp, format!("unknown escape sequence `\\{ch}`"), note);
                        }
                    }
                }
                b'{' => {
                    let open = self.pos;
                    self.pos += 1;
                    let start = self.pos;
                    let mut depth = 1;
                    while self.pos < self.src.len() && self.peek(0) != b'\n' {
                        match self.peek(0) {
                            b'{' => depth += 1,
                            b'}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            b'"' => {
                                // Skip a nested string literal inside the interpolation.
                                let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
                                let raw = self.src[self.pos - 1] == b'r' && !word(self.src[self.pos - 2]);
                                self.pos += 1;
                                while self.pos < self.src.len() && !matches!(self.peek(0), b'"' | b'\n') {
                                    if self.peek(0) == b'\\' && !raw {
                                        self.pos += 1;
                                    }
                                    self.pos += 1;
                                }
                            }
                            _ => {}
                        }
                        self.pos += 1;
                    }
                    if self.peek(0) != b'}' {
                        let sp = self.span(open, open + 1);
                        self.diags.error_note(
                            sp,
                            "unclosed `{` in string interpolation",
                            "write `\\{` for a literal brace",
                        );
                        continue;
                    }
                    let inner = &self.text[start..self.pos];
                    self.pos += 1;
                    if inner.trim().is_empty() {
                        let sp = self.span(open, self.pos);
                        self.diags.error_note(
                            sp,
                            "empty interpolation `{}`",
                            "write `\\{` for a literal brace",
                        );
                        continue;
                    }
                    if !lit.is_empty() {
                        parts.push(StrPart::Lit(std::mem::take(&mut lit)));
                    }
                    parts.push(StrPart::Expr(inner.to_string(), self.base + start));
                }
                _ => {
                    let ch = self.text[self.pos..].chars().next().unwrap();
                    lit.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        if !lit.is_empty() || parts.is_empty() {
            parts.push(StrPart::Lit(lit));
        }
        self.push(Tok::Str(parts), lo);
    }
}
