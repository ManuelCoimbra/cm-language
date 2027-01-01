//! Lexer: turns source text into tokens, inserting statement terminators at newlines
//! (CM 0.1 spec §2.5, decision D-009).

use crate::diag::{Diagnostics, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum StrPart {
    Lit(String),
    /// Source text of an interpolated expression, the file offset where it starts, and what
    /// follows its `:`: how to write the value.
    Expr(String, usize, Option<String>),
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

pub fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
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
                b'r' if self.peek(1) == b'"' => self.string(),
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
        let note = match &self.src[lo..self.pos] {
            // In a text they need it.
            br"b'\{'" => "`{` needs no `\\` here: `b'{'`",
            br"b'\}'" => "`}` needs no `\\` here: `b'}'`",
            _ => "write one ASCII character, like `b'a'` or `b'\\n'`",
        };
        self.diags.error_note(sp, "invalid byte literal", note);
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

    fn error(&mut self, lo: usize, hi: usize, message: &str, note: &str) {
        let span = self.span(lo, hi);
        self.diags.error_note(span, message, note);
    }

    /// Where the line ends that `from` is in.
    fn line_end(&self, from: usize) -> usize {
        self.src[from..].iter().position(|c| *c == b'\n').map_or(self.src.len(), |n| from + n)
    }

    fn at_quotes(&self) -> bool {
        self.src[self.pos..].starts_with(QUOTES)
    }

    /// `"Hello, {name}"`, or `r"\d+"` where `\` and `{` mean nothing special. With three quotes it
    /// can go over several lines.
    fn string(&mut self) {
        let lo = self.pos;
        let raw = self.peek(0) == b'r';
        self.pos += raw as usize;
        let mut text = Text { raw, parts: Vec::new(), lit: String::new() };
        if self.at_quotes() {
            self.pos += 3;
            self.long_string(lo, &mut text);
        } else {
            self.pos += 1;
            loop {
                if self.pos >= self.src.len() || self.peek(0) == b'\n' {
                    let sp = self.span(lo, self.pos);
                    self.diags.error(sp, "unterminated string literal");
                    break;
                }
                if self.peek(0) == b'"' {
                    self.pos += 1;
                    break;
                }
                self.piece(&mut text);
            }
        }
        if !text.lit.is_empty() || text.parts.is_empty() {
            text.parts.push(StrPart::Lit(text.lit));
        }
        self.push(Tok::Str(text.parts), lo);
    }

    /// The text after `"""`. It starts on the next line and ends before the line of the last
    /// `"""`, whose indentation every line loses. Or all of it is on one line.
    fn long_string(&mut self, lo: usize, text: &mut Text) {
        let start = self.pos;
        let first = self.line_end(start);
        let last = self.last_line(first);
        if !blank(&self.src[start..first]) {
            while self.pos < first {
                if self.at_quotes() {
                    self.pos += 3;
                    // The last three quotes end it.
                    while self.peek(0) == b'"' {
                        self.pos += 1;
                        text.lit.push('"');
                    }
                    return;
                }
                self.piece(text);
            }
            match last {
                Some((_, end)) => {
                    self.error(start, first, "the text after `\"\"\"` starts on the next line", ONE_LINE);
                    self.pos = end + 3;
                }
                None => self.error(lo, start, "unterminated string literal", LONG_END),
            }
            return;
        }
        let Some((line, end)) = last else {
            match self.text[start..].find("\"\"\"") {
                Some(n) => {
                    self.pos = start + n + 3;
                    self.error(start + n, self.pos, LAST_LINE, LONG_END);
                }
                None => {
                    self.pos = self.src.len();
                    self.error(lo, start, "unterminated string literal", LONG_END);
                }
            }
            return;
        };
        let indent = line..end;
        let mut told = false;
        self.pos = first + 1;
        while self.pos < line {
            let from = self.pos;
            let next = self.line_end(from);
            // Without the `\r` of a line end of Windows.
            let stop = if self.src[from..next].ends_with(b"\r") { next - 1 } else { next };
            if blank(&self.src[from..stop]) {
                self.pos = stop;
            } else if self.src[from..stop].starts_with(&self.src[indent.clone()]) {
                self.pos += indent.len();
            } else {
                self.pos += self.src[from..stop].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
                if !told {
                    self.error(self.pos, stop, "this line has less space before it than the `\"\"\"` that ends the text", INDENT);
                    told = true;
                }
            }
            while self.pos < stop {
                if self.at_quotes() {
                    self.pos += 3;
                    self.error(self.pos - 3, self.pos, LAST_LINE, LONG_END);
                    return;
                }
                self.piece(text);
            }
            self.pos = next + 1;
            if self.pos < line {
                text.lit.push('\n');
            }
        }
        self.pos = end + 3;
    }

    /// The first line after `from` that starts with `"""`: where the line starts, and the quotes.
    fn last_line(&self, from: usize) -> Option<(usize, usize)> {
        let mut at = from;
        while at < self.src.len() {
            let line = at + 1;
            let quotes = line + self.src[line..].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
            if self.src[quotes..].starts_with(QUOTES) {
                return Some((line, quotes));
            }
            at = self.line_end(line);
        }
        None
    }

    /// One piece of a string: a character, an escape or a `{...}`.
    fn piece(&mut self, text: &mut Text) {
        match self.peek(0) {
            b'\\' if !text.raw => {
                let esc_lo = self.pos;
                self.pos += 1;
                let e = self.peek(0);
                self.pos += 1;
                match e {
                    b'n' => text.lit.push('\n'),
                    b't' => text.lit.push('\t'),
                    b'r' => text.lit.push('\r'),
                    b'0' => text.lit.push('\0'),
                    b'\\' => text.lit.push('\\'),
                    b'"' => text.lit.push('"'),
                    b'{' => text.lit.push('{'),
                    b'}' => text.lit.push('}'),
                    b'u' => {
                        let number = self.unicode_escape();
                        match number.and_then(char::from_u32) {
                            Some(c) => text.lit.push(c),
                            None => self.error(
                                esc_lo,
                                self.pos,
                                "`\\u` needs the number of a character",
                                "write it in hexadecimal, like `\\u{e9}` for `é`",
                            ),
                        }
                    }
                    _ => {
                        // Step back over a multi-byte character so `pos` stays on a boundary.
                        self.pos -= 1;
                        let ch = self.text[self.pos..].chars().next().unwrap_or('?');
                        self.pos += ch.len_utf8();
                        let note = "in `r\"...\"`, a `\\` is only a `\\`";
                        self.error(esc_lo, self.pos, &format!("unknown escape sequence `\\{ch}`"), note);
                    }
                }
            }
            b'{' if !text.raw => {
                if let Some(part) = self.interpolation() {
                    if !text.lit.is_empty() {
                        text.parts.push(StrPart::Lit(std::mem::take(&mut text.lit)));
                    }
                    text.parts.push(part);
                }
            }
            _ => {
                let ch = self.text[self.pos..].chars().next().unwrap();
                text.lit.push(ch);
                self.pos += ch.len_utf8();
            }
        }
    }

    /// `{expr}` or `{expr:format}` inside a string, from its `{`. `None` after an error.
    fn interpolation(&mut self) -> Option<StrPart> {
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
                    self.pos = after_string(self.src, self.pos);
                    continue;
                }
                _ => {}
            }
            self.pos += 1;
        }
        if self.peek(0) != b'}' {
            self.error(open, open + 1, "unclosed `{` in string interpolation", "write `\\{` for a literal brace");
            return None;
        }
        let inner = &self.text[start..self.pos];
        self.pos += 1;
        let (value, format) = match format_at(inner) {
            Some(n) => (&inner[..n], Some(inner[n + 1..].to_string())),
            None => (inner, None),
        };
        if value.bytes().all(|b| matches!(b, b' ' | 9..=13)) {
            self.error(open, self.pos, "empty interpolation `{}`", "write `\\{` for a literal brace");
            return None;
        }
        Some(StrPart::Expr(value.to_string(), self.base + start, format))
    }
}

/// What a string has so far: its parts, and the text since the last `{...}`.
struct Text {
    raw: bool,
    parts: Vec<StrPart>,
    lit: String,
}

const QUOTES: &[u8] = b"\"\"\"";
const LONG_END: &str = "a text that starts with `\"\"\"` ends with a `\"\"\"` at the start of a line";
const LAST_LINE: &str = "the `\"\"\"` that ends the text has to be on a line of its own";
const ONE_LINE: &str = "only a text that ends on the same line can start there: `\"\"\"say \"hi\" to them\"\"\"`";
const INDENT: &str = "the spaces before the last `\"\"\"` are taken away from every line";

fn blank(line: &[u8]) -> bool {
    line.iter().all(|c| matches!(c, b' ' | b'\t' | b'\r'))
}

/// Where the string ends whose quote is at `at`, or its line if it does not end there.
fn after_string(src: &[u8], at: usize) -> usize {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let raw = at > 0 && src[at - 1] == b'r' && (at < 2 || !word(src[at - 2]));
    let long = src[at..].starts_with(QUOTES);
    let mut i = at + if long { 3 } else { 1 };
    while i < src.len() && src[i] != b'\n' {
        if src[i] == b'\\' && !raw && i + 1 < src.len() && src[i + 1] != b'\n' {
            i += 2;
        } else if long && src[i..].starts_with(QUOTES) {
            i += 3;
            while i < src.len() && src[i] == b'"' {
                i += 1;
            }
            return i;
        } else if !long && src[i] == b'"' {
            return i + 1;
        } else {
            i += 1;
        }
    }
    i
}

/// Where the braces end that start at `at`. A `{...}` in a string has as many of both.
pub fn after_braces(src: &[u8], at: usize) -> usize {
    let (mut depth, mut i) = (0, at);
    while i < src.len() {
        match src[i] {
            b'{' => depth += 1,
            b'}' if depth == 1 => return i + 1,
            b'}' => depth -= 1,
            b'"' => {
                i = after_string(src, i);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

/// Where the `:` is in the `value:format` of a `{...}`: the last one outside brackets.
fn format_at(inner: &str) -> Option<usize> {
    let src = inner.as_bytes();
    let (mut depth, mut found, mut i) = (0, None, 0);
    while i < src.len() {
        match src[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'"' => {
                i = after_string(src, i);
                continue;
            }
            // `b':'`.
            b'\'' => i += if i + 1 < src.len() && src[i + 1] == b'\\' { 3 } else { 2 },
            b':' if src[i..].starts_with(b"::") => i += 1,
            b':' if depth == 0 => found = Some(i),
            _ => {}
        }
        i += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    /// The grammar editors color CM with knows every keyword of the compiler, and nothing that is no keyword now.
    #[test]
    fn the_grammar_has_the_keywords() {
        let grammar = include_str!("../../editors/vscode/syntaxes/cm.tmLanguage.json");
        let words = |start: &str| {
            let rest = &grammar[grammar.find(start).expect(start)..];
            rest.split("\\\\b(").skip(1).filter_map(|p| p.split_once(")\\\\b")).flat_map(|(all, _)| all.split('|')).collect::<Vec<_>>()
        };
        let known = words("\"keywords\": {");
        for word in super::KEYWORDS {
            assert!(known.contains(word) || grammar.contains(&format!("\\\\b{word}\\\\b")), "`{word}` has no color");
        }
        let section = &grammar[grammar.find("\"keywords\": {").unwrap()..grammar.find("\"constants\": {").unwrap()];
        for list in section.split("\"match\": \"\\\\b(").skip(1).filter_map(|p| p.split_once(")\\\\b\"")) {
            for word in list.0.split('|') {
                assert!(super::is_keyword(word), "`{word}` is no keyword");
            }
        }
    }
}
