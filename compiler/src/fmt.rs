//! `cm fmt`: writes a file in the usual form. Only the space between its tokens changes: how far lines are
//! indented, the spaces in a line, and how many empty lines follow each other. Where lines end stays as written, and so do
//! comments and texts. At the end the new text is checked to have the same tokens, so it is the same program.

use crate::diag::Diagnostics;
use crate::lexer::{lex, Tok, Token};
use crate::maps::HashSet;
use crate::parser;

/// A bracket that is open, or the file.
struct Frame {
    /// How far the first line in it is indented.
    inside: usize,
    /// How far the line that opened it is indented. One that starts with its end is too.
    outside: usize,
    /// How far the first line of the statement or the item is indented.
    item: usize,
    /// Whether the next token starts a statement or an item.
    fresh: bool,
    /// How far the line is indented that has the `if`, `for` or the like of the next `{`.
    head: Option<usize>,
    /// The braces of `import a.{b, c}`, which have no spaces inside.
    import: bool,
}

/// Whether a value or a type can end with this token, so that what follows can be an operator between two.
fn ends_operand(t: &Tok, compares: bool) -> bool {
    match t {
        Tok::Ident(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(_) => true,
        Tok::Kw(k) => matches!(*k, "self" | "true" | "false"),
        Tok::Sym(s) => matches!(*s, ")" | "]" | "}" | "?") || matches!(*s, ">" | ">>") && !compares,
        _ => false,
    }
}

/// What a token is, where its symbol has more than one meaning.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Other,
    /// `-x`, `!x`, `*T`.
    Prefix,
    /// The first and the last `|` of `|a, b|`.
    BarOpen,
    BarClose,
    /// `<` and `>` around types.
    Angle,
    /// `@` of `@name("x")`, and not that of `n @ 1..5`.
    Attribute,
}

/// The file in the usual form, or `None` if it has errors, which are added to `diags`.
pub fn format(src: &str, base: usize, diags: &mut Diagnostics, folder: &str) -> Option<String> {
    let all = lex(src, base, diags);
    let compares: HashSet<usize> = parser::parse_marked(all.clone(), diags, folder).1.into_iter().collect();
    if diags.has_errors() {
        return None;
    }
    let out = write(src, base, &all, &compares);
    // The same tokens, or it stays as it is: a mistake here must not change a program.
    let again = lex(&out, 0, &mut Diagnostics::default());
    let words = |src: &str, base: usize, tokens: &[Token]| -> Vec<String> {
        tokens.iter().map(|t| if matches!(t.tok, Tok::Newline | Tok::Eof) { String::new() } else { src[t.span.lo - base..t.span.hi - base].to_string() }).collect()
    };
    Some(if words(src, base, &all) == words(&out, 0, &again) { out } else { src.to_string() })
}

fn roles(tokens: &[&Token], fresh: &[bool], compares: &HashSet<usize>) -> Vec<Role> {
    let mut roles = vec![Role::Other; tokens.len()];
    let mut in_bars = false;
    for i in 0..tokens.len() {
        let Tok::Sym(s) = tokens[i].tok else { continue };
        let before = i.checked_sub(1).filter(|_| !fresh[i]);
        let operand = before.is_some_and(|b| ends_operand(&tokens[b].tok, compares.contains(&tokens[b].span.lo)));
        roles[i] = match s {
            "-" | "*" | "&" if !operand => Role::Prefix,
            "!" | "~" => Role::Prefix,
            "|" if in_bars => {
                in_bars = false;
                Role::BarClose
            }
            "|" if !operand => {
                in_bars = true;
                Role::BarOpen
            }
            "<" | ">" | ">>" if !compares.contains(&tokens[i].span.lo) => Role::Angle,
            "@" => {
                let name = before.is_some_and(|b| matches!(tokens[b].tok, Tok::Ident(_)) && !(b > 0 && roles[b - 1] == Role::Attribute));
                if name { Role::Other } else { Role::Attribute }
            }
            _ => Role::Other,
        };
    }
    roles
}

/// Whether there is a space between two tokens of a line.
fn space(a: (&Tok, Role), b: (&Tok, Role), import: bool) -> bool {
    let symbol = |t: &Tok| if let Tok::Sym(s) = t { s } else { "" };
    let (p, c) = (symbol(a.0), symbol(b.0));
    if matches!(c, ")" | "]" | "," | ";" | "?" | ":" | ".") || matches!(p, "(" | "[" | ".") {
        return false;
    }
    if p == "{" || c == "}" {
        return !import && !(p == "{" && c == "}");
    }
    if matches!(c, "{" | "=" | "=>" | "->") || matches!(p, "," | ";" | ":") {
        return true;
    }
    if matches!(p, ".." | "..=") {
        return *b.0 == Tok::Kw("if");
    }
    if matches!(a.1, Role::Prefix | Role::BarOpen | Role::Attribute) || p == "<" && a.1 == Role::Angle || matches!(b.1, Role::BarClose | Role::Angle) {
        return false;
    }
    if matches!(c, "(" | "[" | ".." | "..=") {
        let call = a.1 != Role::BarClose && ends_operand(a.0, a.1 != Role::Angle);
        return !call && !(c == "(" && *a.0 == Tok::Kw("fn"));
    }
    true
}

fn write(src: &str, base: usize, all: &[Token], compares: &HashSet<usize>) -> String {
    let tokens: Vec<&Token> = all.iter().filter(|t| !matches!(t.tok, Tok::Newline)).collect();
    let mut fresh = vec![true];
    fresh.extend(all.windows(2).filter(|w| !matches!(w[1].tok, Tok::Newline)).map(|w| matches!(w[0].tok, Tok::Newline)));
    for i in 1..tokens.len() {
        // A line can end with `>`, which the lexer takes for the end of a type.
        if compares.contains(&tokens[i - 1].span.lo) {
            fresh[i] = false;
        }
    }
    let roles = roles(&tokens, &fresh, compares);
    let frame = |inside, outside, import| Frame { inside, outside, item: inside, fresh: true, head: None, import };
    let mut frames = vec![frame(0, 0, false)];
    let newline = if src.find('\n').is_some_and(|i| src[..i].ends_with('\r')) { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(src.len() + src.len() / 16);
    let mut indent = 0;
    let mut end = 0; // of the last token
    let mut starts = false; // whether the last token is the first of its line
    for (i, t) in tokens.iter().enumerate() {
        let top = frames.last_mut().expect("the file is never closed");
        // An `else` goes on with the `if` before it.
        let other = fresh[i] && t.tok == Tok::Kw("else");
        if fresh[i] && !other {
            (top.fresh, top.head) = (true, None);
        }
        let closes = match t.tok {
            Tok::Sym(")" | "]" | "}") => 1,
            Tok::Sym(">") if roles[i] == Role::Angle => 1,
            Tok::Sym(">>") if roles[i] == Role::Angle => 2,
            _ => 0,
        };
        let last = t.tok == Tok::Eof;
        let inside = if top.fresh || closes > 0 {
            top.inside
        } else if other && starts {
            indent
        } else {
            top.item + 1
        };
        // The comments before the token, and the lines.
        let mut gap = &src[end..t.span.lo - base];
        let mut started = false; // whether a line has started
        let mut after_comment = false;
        loop {
            let rest = gap.trim_start_matches([' ', '\t', '\r', '\n']);
            let blank = &gap[..gap.len() - rest.len()];
            let lines = blank.matches('\n').count();
            let first = out.is_empty();
            let comment = rest.starts_with('/');
            if lines > 0 && !first && (comment || !last) {
                out.push_str(newline);
                let opened = i > 0 && !after_comment && matches!(tokens[i - 1].tok, Tok::Sym("(" | "[" | "{"));
                if lines > 1 && !opened && (comment || closes == 0) {
                    out.push_str(newline);
                }
            }
            if !comment {
                started |= lines > 0 || first;
                break;
            }
            if lines > 0 || first {
                indent = inside;
                out.push_str(&"    ".repeat(inside));
            } else {
                // How far it is from the code can put it in a column with others.
                out.push_str(&" ".repeat(blank.chars().count().max(1)));
            }
            let len = if rest.starts_with("//") { rest.find('\n').unwrap_or(rest.len()) } else { rest.find("*/").map_or(rest.len(), |n| n + 2) };
            out.push_str(rest[..len].trim_end());
            gap = &rest[len..];
            after_comment = true;
            started = false;
        }
        if last {
            break;
        }
        for _ in 1..closes {
            frames.pop();
        }
        if started {
            indent = if closes > 0 { frames.last().unwrap().outside } else { inside };
            out.push_str(&"    ".repeat(indent));
        } else if after_comment || i > 0 && space((&tokens[i - 1].tok, roles[i - 1]), (&t.tok, roles[i]), frames.last().unwrap().import) {
            out.push(' ');
        }
        if closes > 0 && frames.len() > 1 {
            frames.pop();
        }
        out.push_str(&src[t.span.lo - base..t.span.hi - base]);
        (end, starts) = (t.span.hi - base, started);
        let top = frames.last_mut().unwrap();
        if closes == 0 && top.fresh {
            (top.item, top.fresh) = (indent, false);
        }
        match t.tok {
            Tok::Sym("," | ";") => (top.fresh, top.head) = (true, None),
            Tok::Sym(s @ ("(" | "[" | "{")) => {
                let outside = if s == "{" { top.head.take().unwrap_or(indent) } else { indent };
                let import = s == "{" && i > 0 && tokens[i - 1].tok == Tok::Sym(".");
                frames.push(frame(outside + 1, outside, import));
            }
            Tok::Sym("<") if roles[i] == Role::Angle => frames.push(frame(indent + 1, indent, false)),
            Tok::Kw("if" | "while" | "for" | "match" | "loop" | "else" | "impl" | "struct" | "enum" | "trait") => top.head = Some(indent),
            Tok::Kw("fn") if matches!(tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Ident(_))) => top.head = Some(indent),
            _ => {}
        }
    }
    if !out.is_empty() {
        out.push_str(newline);
    }
    out
}
