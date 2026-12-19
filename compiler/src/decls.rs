//! What the checker knows once everything is declared, as text, for `cm decls`: what the checker
//! written in CM is compared with.

use super::{checker, short, Checker, FnSig, TraitMethodInfo};
use crate::ast::*;
use crate::diag::Diagnostics;

/// Declares what is in the modules and shows it. The order of the lines is that of their text, for
/// each kind.
pub fn show(modules: &mut [Module], diags: &mut Diagnostics) -> String {
    let mut c = checker(diags);
    c.declarations(modules);
    // The names of the constants, without their values, for the names that imports take.
    let mut consts = Vec::new();
    for m in modules.iter() {
        c.enter(&m.name);
        for item in &m.program.items {
            let Item::Stmt(Stmt::Bind { kind: BindKind::Const, name, public, .. }) = item else { continue };
            let key = c.qualify(name);
            if c.globals.contains_key(&key) {
                continue;
            }
            c.owner.insert(key.clone(), m.name.clone());
            if *public {
                c.public.insert(key.clone());
            }
            consts.push(format!("const {key}"));
            c.globals.insert(key, (super::ConstValue::Int(0), Type::Error));
        }
    }
    c.check_selected(modules);

    let mut out = String::new();
    for m in modules.iter() {
        out += &format!("module {} {}{}\n", m.name, m.start.lo, if m.prelude { " built in" } else { "" });
    }
    let groups = [imports(&c), declared_types(&c), functions(&c), traits(&c), consts, names(&c)];
    for mut lines in groups {
        lines.sort();
        for line in lines {
            out += &line.replace(PARAM_MARK, "$");
            out.push('\n');
        }
    }
    out
}

fn list(ts: &[Type]) -> String {
    ts.iter().map(Type::key).collect::<Vec<_>>().join(", ")
}

fn receiver(r: Receiver) -> &'static str {
    match r {
        Receiver::None => "",
        Receiver::Value => "self ",
        Receiver::Var => "var self ",
    }
}

fn sig(s: &FnSig) -> String {
    format!("{}({}) -> {}", receiver(s.receiver), list(&s.params), s.ret.key())
}

/// `T: Equal + Key, U`
fn bounded(names: &[String], bounds: &[Vec<String>]) -> String {
    let each = names.iter().zip(bounds).map(|(n, b)| format!("{n}: {}", b.join(" + ")));
    each.collect::<Vec<_>>().join(", ")
}

fn imports(c: &Checker) -> Vec<String> {
    let mut lines = Vec::new();
    for (what, all) in [("import", &c.all_imports), ("selected", &c.all_selected)] {
        for (m, map) in all {
            lines.extend(map.iter().map(|(local, target)| format!("{what} {m}: {local} = {target}")));
        }
    }
    lines
}

fn declared_types(c: &Checker) -> Vec<String> {
    let mut lines: Vec<String> = c.arrays.iter().map(|t| format!("array {}", t.key())).collect();
    for (key, s) in &c.structs {
        let fields = s.fields.iter().map(|(n, t)| format!(" {n}: {},", t.key()));
        lines.push(format!("struct {key} {{{} }}", fields.collect::<String>()));
    }
    for (key, e) in &c.enums {
        let variants = e.variants.iter().zip(&e.names).map(|((v, ts), n)| format!(" {v}({}) [{}],", list(ts), n.join(", ")));
        lines.push(format!("enum {key} {{{} }}", variants.collect::<String>()));
    }
    lines.extend(c.templates.iter().map(|(key, t)| format!("generic type {key}<{}> in {}", t.tparams.join(", "), t.module)));
    lines.extend(c.aliases.iter().map(|(key, a)| format!("alias {key}<{}> of {} in {}", a.tparams.join(", "), a.names.as_deref().unwrap_or(""), a.module)));
    lines.extend(c.inst_of.iter().map(|(key, (base, args))| format!("instance {key} = {base} of {}", list(args))));
    lines.extend(c.abstract_keys.iter().map(|k| format!("abstract {k}")));
    lines.extend(c.type_spans.iter().map(|(k, at)| format!("place {k} {} {}", at.lo, at.hi)));
    lines.extend(c.private_fields.iter().map(|k| format!("private {k}")));
    lines
}

fn functions(c: &Checker) -> Vec<String> {
    let mut lines: Vec<String> = c.fns.iter().map(|(key, s)| format!("fn {key} {}", sig(s))).collect();
    for (key, g) in &c.generics {
        let place = if g.prelude { " built in" } else { "" };
        lines.push(format!("generic fn {key}<{}> {} in {}{place}", bounded(&g.tparams, &g.bounds), sig(&g.sig), g.module));
    }
    for (key, info) in &c.param_info {
        let params = info.iter().map(|(n, d)| format!(" {n} = {},", d.as_deref().unwrap_or("")));
        lines.push(format!("parameters {key}{}", params.collect::<String>()));
    }
    lines.extend(c.self_types.iter().map(|(key, t)| format!("self of {key} {}", t.key())));
    lines.extend(c.fn_module.iter().map(|(key, m)| format!("default {} of {key} in {m}", short(key))));
    lines
}

fn traits(c: &Checker) -> Vec<String> {
    let method = |m: &TraitMethodInfo| {
        let default = if m.default.is_some() { " default" } else { "" };
        let (tparams, params) = (bounded(&m.tparams, &m.bounds), list(&m.params));
        format!(" {}<{tparams}> {}({params}) -> {}{default};", m.name, receiver(m.receiver), m.ret.key())
    };
    let mut lines = Vec::new();
    for (key, t) in &c.traits {
        let methods: String = t.methods.iter().map(method).collect();
        lines.push(format!("trait {key}: {} in {} {{{methods} }}", t.supers.join(" + "), t.module));
    }
    lines.extend(c.dyn_traits.iter().map(|(key, names)| format!("callable {key}: {}", names.join(", "))));
    lines.extend(c.impls.iter().map(|(key, tk)| format!("impl {tk} for {key}")));
    for ((key, tk), bounds) in &c.generic_impls {
        let bounds: Vec<String> = bounds.iter().map(|b| b.join(" + ")).collect();
        lines.push(format!("generic impl {tk} for {key}: {}", bounds.join(", ")));
    }
    lines
}

fn names(c: &Checker) -> Vec<String> {
    let mut lines: Vec<String> = c.owner.iter().map(|(key, m)| format!("owner {key} {m}")).collect();
    lines.extend(c.public.iter().map(|k| format!("public {k}")));
    lines.extend(c.prelude.iter().map(|k| format!("prelude {k}")));
    lines.extend(c.trait_names.iter().map(|k| format!("trait name {k}")));
    lines
}
