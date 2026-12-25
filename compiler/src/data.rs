//! What the compiler writes for `impl Data for Config {}`: `to_json`, `from_json` and `__read` of a struct or an
//! enum. They are written as text and parsed, so they mean what the same functions written by hand mean.
//! `selfhost/data.cm` does the same.

use crate::ast::{EnumDecl, FnDecl, Form, Item, StructDecl, TypeExpr, TypeExprKind, TypeParam};
use crate::diag::{Diagnostics, Span};
use crate::lexer::{self, Tok};
use crate::parser;

/// The key of the trait.
pub const TRAIT: &str = "std.json.Data";

/// The name of `std.json` in the modules that have such an `impl`. Nobody can write it, and through it the
/// private functions of `std.json` can be used.
pub const JSON: &str = "'json";

/// The functions of the trait that it writes. `__read` is only there for types that can be read without a tree.
pub const FUNCTIONS: [&str; 3] = ["to_json", "from_json", "__read"];

/// `tparams` are those of the `impl`, which can have other names. `defaults` has, for each field, the function that makes its default value.
pub fn of_struct(s: &StructDecl, tparams: &[TypeParam], defaults: &[(String, Option<String>)], span: Span, diags: &mut Diagnostics) -> Vec<FnDecl> {
    let mut seen = Vec::new();
    let mut makers = Vec::new();
    // The parts of the object: the fields of the struct itself, and those with `@flatten`.
    let mut parts = String::new();
    let mut to = String::new();
    let mut from = String::new();
    let mut quick = Quick::default();
    for f in &s.fields {
        let n = &f.name;
        let default = defaults.iter().find(|(d, _)| d == n).and_then(|(_, d)| d.clone());
        let mut made = |d: String| {
            makers.push(d);
            format!("cm_default_{}()", makers.len() - 1)
        };
        if f.skipped {
            match default {
                Some(d) => {
                    let call = made(d);
                    from += &format!("{n}: {call}, ");
                    quick.made += &format!("{n}: {call}, ");
                }
                None => {
                    diags.error_note(f.span, format!("`{n}` has `@skip`, so it needs a default value"), format!("write `{n}: Type = value`"));
                }
            }
            continue;
        }
        if f.flat {
            parts += &format!("(cm_json.fields([{to}]), false), (self.{n}.to_json(), true), ");
            to.clear();
            from += &format!("{n}: cm_json.rest(all, cm_names)?, ");
            if s.form.strict {
                diags.error(f.span, "`@flatten` takes all other names, so the struct cannot have `@strict`");
            }
            continue;
        }
        let outside = outside(&f.outside, n, &s.form);
        check_name(&outside, f.span, &mut seen, diags);
        let text = quote(&outside);
        to += &format!("({text}, self.{n}.to_json(), {}), ", default.is_some());
        let read = format!("cm_json.field(all, {text})?");
        match default {
            Some(d) => {
                let call = made(d);
                from += &format!("{n}: if all.contains({text}) {{ {read} }} else {{ {call} }}, ");
                quick.field(n, &outside, &written(&f.ty, &s.tparams, tparams), Some(&call));
            }
            None => {
                from += &format!("{n}: {read}, ");
                quick.field(n, &outside, &written(&f.ty, &s.tparams, tparams), None);
            }
        }
    }
    let tree = if parts.is_empty() { format!("cm_json.fields([{to}])") } else { format!("cm_json.joined([{parts}(cm_json.fields([{to}]), false)])") };
    let names = seen.iter().map(|n| quote(n)).collect::<Vec<_>>().join(", ");
    let names = if parts.is_empty() && !s.form.strict { String::new() } else { format!("let cm_names: String[] = [{names}]\n") };
    let strict = if s.form.strict { "cm_json.only(all, cm_names)?\n" } else { "" };
    let name = &s.name;
    let read = if parts.is_empty() && seen.iter().all(|n| plain(n)) {
        let body = quick.body(name, s.form.strict);
        format!("\nfn __read(var r: cm_json.Reader) -> cm_json.Quick<Self> {{\nif !cm_json.opens(var r, 123) {{ return cm_json.no() }}\n{body}cm_json.quick(made)\n}}")
    } else {
        String::new()
    };
    let text = format!(
        "fn to_json(self) -> cm_json.Json {{ {tree} }}
fn from_json(value: cm_json.Json) -> cm_json.Read<Self> {{
let all = cm_json.object_of(value)?
{names}{strict}let made: Self = {name} {{ {from} }}
cm_json.done(made)
}}{read}"
    );
    functions(&text, &makers, span)
}

pub fn of_enum(e: &EnumDecl, tparams: &[TypeParam], span: Span, diags: &mut Diagnostics) -> Vec<FnDecl> {
    let mut seen = Vec::new();
    let mut to = String::new();
    let mut from = String::new();
    let mut names = Vec::new();
    // For `__read`: the variants that are only a name, and all as an object.
    let (mut alone, mut inside) = (String::new(), String::new());
    let tag = e.form.tag.as_ref().map(|t| quote(t));
    for v in &e.variants {
        let outside = outside(&v.outside, &v.name, &e.form);
        check_name(&outside, v.span, &mut seen, diags);
        let (n, text, count) = (&v.name, quote(&outside), v.fields.len());
        // `cm_json.variant(name, ` or `cm_json.tagged(tag, name, `.
        let put = tag.as_ref().map_or(format!("cm_json.variant({text}, "), |t| format!("cm_json.tagged({t}, {text}, "));
        if let Some(t) = &e.form.tag {
            if v.names.contains(t) {
                diags.error(v.span, format!("`{n}` has a field with the name of the tag, `{t}`"));
            }
            if v.names.is_empty() && count > 1 {
                diags.error_note(
                    v.span,
                    format!("`{n}` holds {count} values without names, so they cannot be beside the tag `{t}`"),
                    format!("give them names: `{n} {{ ... }}`"),
                );
            }
        }
        names.push(text.clone());
        let path = format!("{}.{n}", e.name);
        let each = |f: &dyn Fn(usize) -> String| (0..count).map(f).collect::<Vec<_>>().join(", ");
        inside += &format!("if cm_json.named(var r, {text}) {{\n");
        if count == 0 {
            to += &if tag.is_some() { format!("{n} => {put}cm_json.fields([]))\n") } else { format!("{n} => cm_json.Json.Text({text})\n") };
            // Beside a tag, names that the variant does not have are ignored, as in a struct.
            from += &if tag.is_some() { format!("{text} => {path}\n") } else { format!("{text} => {{\ncm_json.nothing({text}, inner)?\n{path}\n}}\n") };
            alone += &format!("if cm_json.just(var r, {text}) {{\nlet made: Self = {path}\nreturn cm_json.quick(made)\n}}\n");
            inside += &format!("let made: Self = {path}\nreturn cm_json.without(var r, made)\n}}\n");
        } else if !v.names.is_empty() {
            let binds = each(&|i| format!("{}: v{i}", v.names[i]));
            let parts = each(&|i| format!("(\"{}\", v{i}.to_json(), false)", v.names[i]));
            let reads = each(&|i| format!("{}: cm_json.field_in({text}, all, \"{}\")?", v.names[i], v.names[i]));
            to += &format!("{n} {{ {binds} }} => {put}cm_json.fields([{parts}]))\n");
            from += &format!("{text} => {{\nlet all = cm_json.fields_of({text}, inner)?\n{path} {{ {reads} }}\n}}\n");
            let mut quick = Quick::default();
            for (n, t) in v.names.iter().zip(&v.fields) {
                quick.field(n, n, &written(t, &e.tparams, tparams), None);
            }
            let body = quick.body(&path, false);
            inside += &format!("if !cm_json.opens(var r, 123) {{ return cm_json.no() }}\n{body}return cm_json.ends(var r, 125, made)\n}}\n");
        } else if count == 1 {
            to += &format!("{n}(v0) => {put}v0.to_json())\n");
            from += &format!("{text} => {path}(cm_json.one({text}, inner)?)\n");
            inside += &format!("let made: Self = {path}(cm_json.next_value(var r)?)\nreturn cm_json.ends(var r, 125, made)\n}}\n");
        } else {
            let binds = each(&|i| format!("v{i}"));
            let parts = each(&|i| format!("v{i}.to_json()"));
            let reads = each(&|i| format!("cm_json.item({text}, all, {i})?"));
            to += &format!("{n}({binds}) => {put}cm_json.Json.List([{parts}]))\n");
            from += &format!("{text} => {{\nlet all = cm_json.values_of({text}, inner, {count})?\n{path}({reads})\n}}\n");
            let reads = each(&|i| format!("cm_json.nth(var r, {i})?"));
            inside += &format!("let made: Self = {path}({reads})\nreturn cm_json.ends(var r, 125, cm_json.ends(var r, 93, made)?)\n}}\n");
        }
    }
    let read = if tag.is_none() && seen.iter().all(|n| plain(n)) {
        format!(
            "
fn __read(var r: cm_json.Reader) -> cm_json.Quick<Self> {{
if cm_json.alone(var r)? {{
{alone}return cm_json.no()
}}
{inside}cm_json.no()
}}"
        )
    } else {
        String::new()
    };
    let names = names.join(", ");
    let parts = tag.map_or("cm_json.variant_of(value)".to_string(), |t| format!("cm_json.tag_of({t}, value)"));
    let text = format!(
        "fn to_json(self) -> cm_json.Json {{
match self {{
{to}}}
}}
fn from_json(value: cm_json.Json) -> cm_json.Read<Self> {{
let (name, inner) = {parts}?
let made: Self = match name {{
{from}_ => return cm_json.no_variant(name, [{names}])
}}
cm_json.done(made)
}}{read}"
    );
    functions(&text, &[], span)
}

/// The part of `__read` that reads the fields of a struct, or of a variant whose values have names, after its `{`.
/// Fields in the order of the struct are found at once, others in another round.
#[derive(Default)]
struct Quick {
    slots: String,
    reads: String,
    made: String,
    count: usize,
}

impl Quick {
    fn field(&mut self, name: &str, outside: &str, ty: &str, default: Option<&str>) {
        let i = self.count;
        self.count += 1;
        self.slots += &format!("var f{i}: cm_json.Quick<{ty}> = cm_json.no()\n");
        self.reads += &format!("if cm_json.named(var r, {}) && !cm_json.fill(var f{i}, var r)? {{ break }}\n", quote(outside));
        self.made += &match default {
            Some(d) => format!("{name}: if f{i}.is_some() {{ f{i}? }} else {{ {d} }}, "),
            None => format!("{name}: cm_json.there(f{i})?, "),
        };
    }

    fn body(&self, path: &str, strict: bool) -> String {
        let Quick { slots, reads, made, .. } = self;
        let other = if strict { "return cm_json.no()" } else { "more = cm_json.unknown(var r)?" };
        format!(
            "{slots}var more = cm_json.goes_on(var r, 125, true)?
while more {{
let start = cm_json.here(r)
{reads}if cm_json.here(r) == start {{ {other} }}
}}
let made: Self = {path} {{ {made} }}
"
        )
    }
}

/// Whether a text with this name has it as it is, without escapes.
fn plain(name: &str) -> bool {
    !name.contains(|c| c == '"' || c == '\\' || c < ' ')
}

/// A type as it is written, with the names that the `impl` gives to the parameters of the type.
fn written(ty: &TypeExpr, own: &[TypeParam], given: &[TypeParam]) -> String {
    let all = |ts: &[TypeExpr]| ts.iter().map(|t| written(t, own, given)).collect::<Vec<_>>().join(", ");
    match &ty.kind {
        TypeExprKind::Named(n) => own.iter().zip(given).find(|(o, _)| o.name == *n).map_or(n, |(_, g)| &g.name).clone(),
        TypeExprKind::Applied(n, ts) => format!("{n}<{}>", all(ts)),
        TypeExprKind::Array(t) => format!("{}[]", written(t, own, given)),
        TypeExprKind::Tuple(ts) => format!("({})", all(ts)),
        // These have no `Data`, which is reported.
        TypeExprKind::Fn(..) | TypeExprKind::Var(_) => "Int".to_string(),
    }
}

/// The name in JSON of a field or a variant.
fn outside(given: &Option<String>, name: &str, form: &Form) -> String {
    match (given, &form.names) {
        (Some(n), _) => n.clone(),
        (None, Some(style)) => styled(name, style),
        (None, None) => name.to_string(),
    }
}

/// `very_dark` or `VeryDark` in one of the ways of `@names`.
fn styled(name: &str, style: &str) -> String {
    match style {
        "lowercase" => return name.to_ascii_lowercase(),
        "UPPERCASE" => return name.to_ascii_uppercase(),
        _ => {}
    }
    let mut words: Vec<String> = vec![String::new()];
    for c in name.chars() {
        if (c == '_' || c.is_ascii_uppercase()) && !words[words.len() - 1].is_empty() {
            words.push(String::new());
        }
        if c != '_' {
            words.last_mut().unwrap().push(c.to_ascii_lowercase());
        }
    }
    let capital = |w: &String| w[..1.min(w.len())].to_ascii_uppercase() + &w[1.min(w.len())..];
    match style {
        "snake_case" => words.join("_"),
        "kebab-case" => words.join("-"),
        "SCREAMING_SNAKE_CASE" => words.join("_").to_ascii_uppercase(),
        "camelCase" => words[0].clone() + &words[1..].iter().map(capital).collect::<String>(),
        "PascalCase" => words.iter().map(capital).collect(),
        _ => name.to_string(),
    }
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
