//! What the compiler writes for `impl Data for Config {}`: `to_json` and `from_json` of a struct or an
//! enum. They are written as text and parsed, so they mean what the same functions written by hand mean.
//! `selfhost/data.cm` does the same.

use crate::ast::{EnumDecl, FnDecl, Item, StructDecl};
use crate::diag::{Diagnostics, Span};
use crate::lexer::{self, Tok};
use crate::parser;

/// The key of the trait.
pub const TRAIT: &str = "std.json.Data";

/// The name of `std.json` in the modules that have such an `impl`. Nobody can write it, and through it the
/// private functions of `std.json` can be used.
pub const JSON: &str = "'json";

/// `defaults` has, for each field, the function that makes its default value.
pub fn of_struct(s: &StructDecl, defaults: &[(String, Option<String>)], span: Span, diags: &mut Diagnostics) -> Vec<FnDecl> {
    let mut seen = Vec::new();
    let mut makers = Vec::new();
    let mut to = String::new();
    let mut from = String::new();
    for f in &s.fields {
        let outside = f.outside.as_ref().unwrap_or(&f.name);
        check_name(outside, f.span, &mut seen, diags);
        let (n, text) = (&f.name, quote(outside));
        let default = defaults.iter().find(|(d, _)| d == n).and_then(|(_, d)| d.clone());
        to += &format!("({text}, self.{n}.to_json(), {}), ", default.is_some());
        let read = format!("cm_json.field(all, {text})?");
        if let Some(d) = default {
            from += &format!("{n}: if all.contains({text}) {{ {read} }} else {{ cm_default_{}() }}, ", makers.len());
            makers.push(d);
        } else {
            from += &format!("{n}: {read}, ");
        }
    }
    let name = &s.name;
    let text = format!(
        "fn to_json(self) -> cm_json.Json {{ cm_json.fields([{to}]) }}
fn from_json(value: cm_json.Json) -> cm_json.Read<Self> {{
let all = cm_json.object_of(value)?
let made: Self = {name} {{ {from} }}
cm_json.done(made)
}}"
    );
    functions(&text, &makers, span)
}

pub fn of_enum(e: &EnumDecl, span: Span, diags: &mut Diagnostics) -> Vec<FnDecl> {
    let mut seen = Vec::new();
    let mut to = String::new();
    let mut from = String::new();
    let mut names = Vec::new();
    for v in &e.variants {
        let outside = v.outside.as_ref().unwrap_or(&v.name);
        check_name(outside, v.span, &mut seen, diags);
        let (n, text, count) = (&v.name, quote(outside), v.fields.len());
        names.push(text.clone());
        let path = format!("{}.{n}", e.name);
        let each = |f: &dyn Fn(usize) -> String| (0..count).map(f).collect::<Vec<_>>().join(", ");
        if count == 0 {
            to += &format!("{n} => cm_json.Json.Text({text})\n");
            from += &format!("{text} => {path}\n");
        } else if !v.names.is_empty() {
            let binds = each(&|i| format!("{}: v{i}", v.names[i]));
            let parts = each(&|i| format!("(\"{}\", v{i}.to_json(), false)", v.names[i]));
            let reads = each(&|i| format!("{}: cm_json.field_in({text}, all, \"{}\")?", v.names[i], v.names[i]));
            to += &format!("{n} {{ {binds} }} => cm_json.variant({text}, cm_json.fields([{parts}]))\n");
            from += &format!("{text} => {{\nlet all = cm_json.fields_of({text}, inner)?\n{path} {{ {reads} }}\n}}\n");
        } else if count == 1 {
            to += &format!("{n}(v0) => cm_json.variant({text}, v0.to_json())\n");
            from += &format!("{text} => {path}(cm_json.one({text}, inner)?)\n");
        } else {
            let binds = each(&|i| format!("v{i}"));
            let parts = each(&|i| format!("v{i}.to_json()"));
            let reads = each(&|i| format!("cm_json.item({text}, all, {i})?"));
            to += &format!("{n}({binds}) => cm_json.variant({text}, cm_json.Json.List([{parts}]))\n");
            from += &format!("{text} => {{\nlet all = cm_json.values_of({text}, inner, {count})?\n{path}({reads})\n}}\n");
        }
    }
    let names = names.join(", ");
    let text = format!(
        "fn to_json(self) -> cm_json.Json {{
match self {{
{to}}}
}}
fn from_json(value: cm_json.Json) -> cm_json.Read<Self> {{
let (name, inner) = cm_json.variant_of(value)?
let made: Self = match name {{
{from}_ => return cm_json.no_variant(name, [{names}])
}}
cm_json.done(made)
}}"
    );
    functions(&text, &[], span)
}

fn check_name(name: &str, span: Span, seen: &mut Vec<String>, diags: &mut Diagnostics) {
    if seen.iter().any(|s| s == name) {
        diags.error(span, format!("the name `{name}` is given twice for JSON"));
    }
    seen.push(name.to_string());
}

/// The text as a literal.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' | '{' | '}' => out.extend(['\\', c]),
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Parses functions. Everything in them is at `span`.
fn functions(text: &str, makers: &[String], span: Span) -> Vec<FnDecl> {
    let mut diags = Diagnostics::default();
    let mut tokens = lexer::lex(&format!("impl Data {{\n{text}\n}}\n"), 0, &mut diags);
    for i in 0..tokens.len() {
        tokens[i].span = span;
        // Fields can have these names too, so only `cm_json.` and `cm_default_0(` count, not after a `.`.
        let field = i > 0 && tokens[i - 1].tok == Tok::Sym(".");
        let Tok::Ident(name) = &tokens[i].tok else { continue };
        let new = match &tokens[i + 1].tok {
            Tok::Sym(".") if name == "cm_json" && !field => JSON.to_string(),
            Tok::Sym("(") if !field => match name.strip_prefix("cm_default_") {
                Some(n) => makers[n.parse::<usize>().unwrap()].clone(),
                None => continue,
            },
            _ => continue,
        };
        tokens[i].tok = Tok::Ident(new);
    }
    let program = parser::parse(tokens, &mut diags, "");
    let methods = program.items.into_iter().find_map(|it| match it {
        Item::Impl(imp) => Some(imp.methods),
        _ => None,
    });
    debug_assert!(!diags.has_errors(), "{text}");
    methods.unwrap_or_default()
}
