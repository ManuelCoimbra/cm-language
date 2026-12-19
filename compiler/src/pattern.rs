//! Which values a list of patterns leaves out: used to check that a `match` covers everything,
//! that each of its arms can run, and that a `let` pattern always matches.
//!
//! This is the usual "usefulness" algorithm: a pattern is useful after some others if it matches
//! a value that none of them does, and the search gives such a value to show to the user.

use crate::ast::{Pattern, PatternKind, Type};
use crate::check::{EnumInfo, StructInfo};
use std::cell::Cell;
use std::collections::HashMap;

/// Past this many steps the search gives up and says "useful".
const MAX_STEPS: usize = 200_000;

/// A checked pattern, without names and spans.
#[derive(Clone, Debug)]
pub enum Pat {
    Any,
    Con(Con, Vec<Pat>),
    Or(Vec<Pat>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Con {
    Variant(usize),
    Bool(bool),
    /// All the integers from the first to the second, which are included.
    Range(i128, i128),
    Str(String),
    /// A number by its bits, where `-0.0` is `0.0`.
    Float(u64),
    /// An array of this length or, when it is `open`, of at least this one. A pattern has `pre`
    /// elements before its `..` and `suf` after it.
    Array { pre: usize, suf: usize, open: bool },
    /// A tuple or a struct.
    Fields,
    /// Some value that no pattern mentions.
    Other,
}

pub struct Space<'a> {
    pub structs: &'a HashMap<String, StructInfo>,
    pub enums: &'a HashMap<String, EnumInfo>,
    pub steps: Cell<usize>,
}

impl Space<'_> {
    /// `p`, already checked against the type `t`.
    pub fn lower(&self, p: &Pattern, t: &Type) -> Pat {
        match &p.kind {
            PatternKind::Wildcard | PatternKind::Ident(_) | PatternKind::Bind { .. } => Pat::Any,
            PatternKind::At { sub, .. } => self.lower(sub, t),
            PatternKind::Float(v) => Pat::Con(Con::Float((*v + 0.0).to_bits()), Vec::new()),
            PatternKind::RangeOf { .. } => Pat::Any, // only after an error
            PatternKind::Array { before, rest, after } => {
                let Type::Array(elem) = t else { return Pat::Any };
                let c = Con::Array { pre: before.len(), suf: after.len(), open: rest.is_some() };
                Pat::Con(c, before.iter().chain(after).map(|p| self.lower(p, elem)).collect())
            }
            PatternKind::Int(v) => Pat::Con(Con::Range(*v, *v), Vec::new()),
            PatternKind::Range(lo, hi) => Pat::Con(Con::Range(*lo, *hi), Vec::new()),
            PatternKind::Str(s) => Pat::Con(Con::Str(s.clone()), Vec::new()),
            PatternKind::Bool(b) => Pat::Con(Con::Bool(*b), Vec::new()),
            PatternKind::Or(alts) => Pat::Or(alts.iter().map(|a| self.lower(a, t)).collect()),
            PatternKind::Variant { subs, index, .. } => {
                let c = Con::Variant(*index);
                let tys = self.fields(&c, t);
                let subs = tys.iter().enumerate().map(|(i, ft)| subs.get(i).map_or(Pat::Any, |s| self.lower(s, ft))).collect();
                Pat::Con(c, subs)
            }
            PatternKind::Tuple(subs) => {
                let tys = self.fields(&Con::Fields, t);
                let subs = tys.iter().enumerate().map(|(i, ft)| subs.get(i).map_or(Pat::Any, |s| self.lower(s, ft))).collect();
                Pat::Con(Con::Fields, subs)
            }
            PatternKind::Struct { fields, .. } => {
                let Type::Struct(k) = t else { return Pat::Any };
                let subs = self.structs[k]
                    .fields
                    .iter()
                    .map(|(n, ft)| fields.iter().find(|(f, ..)| f == n).map_or(Pat::Any, |(_, _, s)| self.lower(s, ft)))
                    .collect();
                Pat::Con(Con::Fields, subs)
            }
        }
    }

    /// Types of the values inside a value of type `t` made with `c`.
    fn fields(&self, c: &Con, t: &Type) -> Vec<Type> {
        match (c, t) {
            (Con::Variant(i), Type::Enum(k)) => self.enums[k].variants.get(*i).map(|(_, f)| f.clone()).unwrap_or_default(),
            (Con::Array { pre, suf, .. }, Type::Array(elem)) => vec![(**elem).clone(); pre + suf],
            (Con::Fields, Type::Struct(k)) => self.structs[k].fields.iter().map(|(_, t)| t.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// A value of type `t` that none of `rows` matches, if there is one.
    pub fn missing(&self, rows: &[Pat], t: &Type) -> Option<String> {
        self.useful_after(rows, &Pat::Any, t)
    }

    /// A value that `p` matches and none of `rows` does.
    pub fn useful_after(&self, rows: &[Pat], p: &Pat, t: &Type) -> Option<String> {
        let rows: Vec<Vec<Pat>> = rows.iter().map(|r| vec![r.clone()]).collect();
        self.useful(&rows, std::slice::from_ref(p), std::slice::from_ref(t)).map(|mut w| w.remove(0))
    }

    /// The variants of enum `key` with values that none of `rows` matches.
    pub fn missing_variants(&self, rows: &[Pat], key: &str) -> Vec<String> {
        let t = Type::Enum(key.to_string());
        (0..self.enums[key].variants.len())
            .filter_map(|i| {
                let c = Con::Variant(i);
                let n = self.fields(&c, &t).len();
                self.useful_after(rows, &Pat::Con(c, vec![Pat::Any; n]), &t)
            })
            .collect()
    }

    fn useful(&self, rows: &[Vec<Pat>], q: &[Pat], tys: &[Type]) -> Option<Vec<String>> {
        self.steps.set(self.steps.get() + 1);
        if rows.is_empty() || self.steps.get() > MAX_STEPS {
            return Some(q.iter().zip(tys).map(|(p, t)| self.show(p, t)).collect());
        }
        let (head, rest) = q.split_first()?;
        let (ty, rest_tys) = tys.split_first()?;
        if let Pat::Or(alts) = head {
            return alts.iter().find_map(|a| {
                let q: Vec<Pat> = std::iter::once(a.clone()).chain(rest.iter().cloned()).collect();
                self.useful(rows, &q, tys)
            });
        }
        // Alternatives at the start of a row make several rows.
        let mut flat = Vec::new();
        for r in rows {
            flatten(r, &mut flat);
        }
        let heads: Vec<&Con> = flat.iter().filter_map(|r| if let Pat::Con(c, _) = &r[0] { Some(c) } else { None }).collect();
        let cons: Vec<Con> = match head {
            Pat::Con(Con::Range(lo, hi), _) => split(*lo, *hi, &heads),
            Pat::Con(Con::Array { pre, suf, open: true }, _) => lengths(pre + suf, &heads),
            Pat::Con(c, _) => vec![c.clone()],
            _ if heads.is_empty() => {
                let rows: Vec<Vec<Pat>> = flat.iter().map(|r| r[1..].to_vec()).collect();
                let mut w = self.useful(&rows, rest, rest_tys)?;
                w.insert(0, "_".to_string());
                return Some(w);
            }
            _ => self.constructors(ty, &heads),
        };
        for c in cons {
            let inner = self.fields(&c, ty);
            let n = inner.len();
            let mut next = Vec::new();
            for r in &flat {
                let Some(mut row) = inside(&r[0], &c, n) else { continue };
                row.extend_from_slice(&r[1..]);
                next.push(row);
            }
            let Some(mut q2) = inside(head, &c, n) else { continue };
            q2.extend_from_slice(rest);
            let mut tys2 = inner;
            tys2.extend_from_slice(rest_tys);
            if let Some(mut w) = self.useful(&next, &q2, &tys2) {
                let tail = w.split_off(n);
                let mut out = vec![self.show_con(&c, ty, &w)];
                out.extend(tail);
                return Some(out);
            }
        }
        None
    }

    /// Ways to make a value of type `t`, where those that no pattern mentions count as one.
    fn constructors(&self, t: &Type, heads: &[&Con]) -> Vec<Con> {
        match t {
            Type::Enum(k) => {
                let all = (0..self.enums[k].variants.len()).map(Con::Variant);
                let (mut used, unused): (Vec<Con>, Vec<Con>) = all.partition(|c| heads.contains(&c));
                used.extend(unused.into_iter().next());
                used
            }
            Type::Bool => vec![Con::Bool(true), Con::Bool(false)],
            Type::Int | Type::Sized(_) => {
                let (lo, hi) = t.int_range().unwrap();
                split(lo, hi, heads)
            }
            Type::Struct(_) => vec![Con::Fields],
            Type::Array(_) => lengths(0, heads),
            _ => {
                let mut cs: Vec<Con> = Vec::new();
                for h in heads {
                    if !cs.contains(h) {
                        cs.push((*h).clone());
                    }
                }
                cs.push(Con::Other);
                cs
            }
        }
    }

    fn show(&self, p: &Pat, t: &Type) -> String {
        match p {
            Pat::Any => "_".to_string(),
            Pat::Or(alts) => alts.first().map_or("_".to_string(), |a| self.show(a, t)),
            Pat::Con(c, subs) => {
                let parts: Vec<String> = subs.iter().zip(self.fields(c, t)).map(|(s, t)| self.show(s, &t)).collect();
                self.show_con(c, t, &parts)
            }
        }
    }

    fn show_con(&self, c: &Con, t: &Type, parts: &[String]) -> String {
        let named = |names: &mut dyn Iterator<Item = &String>| {
            let fs: Vec<String> = names.zip(parts).map(|(n, p)| format!("{n}: {p}")).collect();
            format!("{{ {} }}", fs.join(", "))
        };
        match (c, t) {
            (Con::Variant(i), Type::Enum(k)) => {
                let e = &self.enums[k];
                let name = &e.variants[*i].0;
                if parts.is_empty() {
                    name.clone()
                } else if e.names[*i].is_empty() {
                    format!("{name}({})", parts.join(", "))
                } else {
                    format!("{name} {}", named(&mut e.names[*i].iter()))
                }
            }
            (Con::Fields, Type::Struct(k)) if k.starts_with('(') => format!("({})", parts.join(", ")),
            (Con::Fields, Type::Struct(k)) => {
                let name = k.split('<').next().unwrap_or(k);
                format!("{name} {}", named(&mut self.structs[k].fields.iter().map(|(n, _)| n)))
            }
            (Con::Bool(b), _) => b.to_string(),
            (Con::Range(lo, hi), _) if *lo < 0 && t.int_range().is_some_and(|r| r.0 == *lo) => hi.to_string(),
            (Con::Range(lo, _), _) => lo.to_string(),
            (Con::Str(s), _) => literal(s),
            (Con::Float(b), _) => float_text(f64::from_bits(*b)),
            (Con::Array { open: false, .. }, _) => format!("[{}]", parts.join(", ")),
            (Con::Array { .. }, _) if parts.is_empty() => "_".to_string(),
            (Con::Array { .. }, _) => format!("[{}, ..]", parts.join(", ")),
            _ => "_".to_string(),
        }
    }
}

/// A text as a program writes it.
fn literal(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' | '"' | '{' | '}' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out + "\""
}

/// A number as `print` shows it, as `cm_fmt_float` in the runtime does.
pub fn float_text(x: f64) -> String {
    let short = format!("{x:e}");
    let Some((digits, exponent)) = short.split_once('e') else { return format!("{x:?}") };
    let exponent: i32 = exponent.parse().unwrap();
    if !(-5..17).contains(&exponent) {
        return short;
    }
    let after_point = digits.trim_start_matches('-').len().saturating_sub(2) as i32 - exponent;
    let text = format!("{x:.*}", after_point.max(0) as usize);
    if text.contains('.') { text } else { text + ".0" }
}

/// The patterns for the `n` values inside a value made with `c`, if `p` matches such values.
fn inside(p: &Pat, c: &Con, n: usize) -> Option<Vec<Pat>> {
    match (p, c) {
        (Pat::Any, _) => Some(vec![Pat::Any; n]),
        (Pat::Con(Con::Array { pre, suf, open }, subs), Con::Array { open: more, .. }) => {
            let len = pre + suf;
            if !(if *open { n >= len } else { n == len && !more }) {
                return None;
            }
            let mut out = subs[..*pre].to_vec();
            out.resize(n - suf, Pat::Any);
            out.extend_from_slice(&subs[*pre..]);
            Some(out)
        }
        (Pat::Con(d, subs), _) => covers(d, c).then(|| subs.clone()),
        (Pat::Or(_), _) => None,
    }
}

/// Array lengths from `from` on, as far as the patterns in `heads` tell them apart: each shorter
/// length, then all the longer ones together.
fn lengths(from: usize, heads: &[&Con]) -> Vec<Con> {
    let longest = heads.iter().map(|h| if let Con::Array { pre, suf, open } = h { pre + suf + !open as usize } else { 0 }).max();
    let longest = longest.unwrap_or(0).max(from);
    let exact = (from..longest).map(|n| Con::Array { pre: n, suf: 0, open: false });
    exact.chain([Con::Array { pre: longest, suf: 0, open: true }]).collect()
}

/// Whether every value made with `c` is one that `d` matches. Ranges are split before, so they
/// never overlap in part.
fn covers(d: &Con, c: &Con) -> bool {
    match (d, c) {
        (Con::Range(a, b), Con::Range(lo, hi)) => a <= lo && hi <= b,
        _ => d == c,
    }
}

fn flatten(row: &[Pat], out: &mut Vec<Vec<Pat>>) {
    if let Pat::Or(alts) = &row[0] {
        for a in alts {
            let mut r = vec![a.clone()];
            r.extend_from_slice(&row[1..]);
            flatten(&r, out);
        }
    } else {
        out.push(row.to_vec());
    }
}

/// Cuts `lo..=hi` wherever one of the ranges in `heads` starts or ends.
fn split(lo: i128, hi: i128, heads: &[&Con]) -> Vec<Con> {
    // First values of the pieces.
    let mut starts = vec![lo];
    for h in heads {
        if let Con::Range(a, b) = h {
            starts.push(*a);
            starts.extend(b.checked_add(1));
        }
    }
    starts.retain(|s| (lo..=hi).contains(s));
    starts.sort_unstable();
    starts.dedup();
    let ends = starts.iter().skip(1).map(|s| s - 1).chain([hi]);
    starts.iter().zip(ends).map(|(a, b)| Con::Range(*a, b)).collect()
}
