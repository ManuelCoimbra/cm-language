//! The C of a program, whole or in parts that the C compiler can work on at the same time.
//!
//! A part has the runtime, the functions that are at home in it, and whatever else those need:
//! - A small function is repeated, as `static`, in every part that uses it, so calling it costs no more
//!   than in one file. So are types, closures and constant texts.
//! - A bigger function and a variable have one home. Other parts only declare them.
//! - The first part has the variables of the runtime, and what only exists once, like windows.
//!
//! An unchanged part has unchanged text, so what the C compiler made of it can be used again. That is
//! why the numbers in names are given anew in each part, and why the hash of a function's name, not
//! its place, decides where a part ends.

use crate::maps::HashMap;
use crate::work;

const RUNTIME: &str = include_str!("runtime.h");
/// The part of the runtime for other programs, sockets and the like.
const SYSTEM: &str = include_str!("system.h");
/// And for programs with windows.
const WINDOW: &[&str] = &[
    include_str!("window.h"), include_str!("window_linux.h"), include_str!("window_macos.h"), include_str!("window_android.h"), include_str!("window_reader.h"),
    include_str!("window_reader_linux.h"), include_str!("window_reader_windows.h"),
];

/// A program with less code than this stays whole.
const WHOLE: usize = 400_000;
/// How much code has its home in one part, at least and at most.
const LEAST: usize = 200_000;
const MOST: usize = 600_000;
/// A longer function has a home, unless it is `inline`. The others are repeated.
const SMALL: usize = 400;

#[derive(Default)]
pub struct Code {
    /// The comments at the start, and the names of the files of the program as C texts.
    pub about: String,
    pub files: String,
    /// What the runtime has to know about the program.
    pub defines: String,
    pub system: bool,
    pub window: bool,
    /// The long texts, types and functions of the program: each starts at the start of a line.
    pub program: String,
    /// The C header of a library.
    pub header: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// What every part that needs it has: types, constant texts and tables.
    Type,
    /// `static int f(int a);`
    Declaration,
    Function,
    Variable,
}

struct Item<'a> {
    text: &'a str,
    kind: Kind,
    name: usize,
}

/// All that has one name: a type and its body, a function and its declaration.
#[derive(Default)]
struct Name<'a> {
    text: &'a str,
    items: Vec<usize>,
    /// Whether it has one home.
    home: bool,
    /// The names that declaring it needs, and those that the rest of it needs.
    declaration: Vec<usize>,
    rest: Vec<usize>,
}

impl Code {
    fn start(&self, part: Option<usize>, system: bool) -> String {
        let mut out = self.about.clone();
        out.push_str(&match part {
            None => format!("static const char *const CM_FILES[] = {{ {} }};\n", self.files),
            Some(n) => format!("#define CM_PART {}\nextern const char *const CM_FILES[];\n", n.min(1)),
        });
        out.push_str(&self.defines);
        if system {
            out.push_str("#define CM_SYSTEM\n");
        }
        out.push_str(RUNTIME);
        if system {
            out.push('\n');
            out.push_str(SYSTEM);
        }
        if self.window && !matches!(part, Some(1..)) {
            for text in WINDOW {
                out.push('\n');
                out.push_str(text);
            }
        }
        out.push('\n');
        out
    }

    /// All of the program in one file.
    pub fn whole(&self) -> String {
        let mut out = self.start(None, self.system);
        out.push_str(&self.program);
        out
    }

    /// The files of the program: one if it is small.
    pub fn parts(&self) -> Vec<String> {
        if self.program.len() < WHOLE {
            return vec![self.whole()];
        }
        let (items, names) = find(&self.program);
        let used = used(&names);
        let starts = starts(&items, &names, &used);
        let mut homes: Vec<usize> = (0..names.len()).filter(|n| used[*n] && names[*n].home).collect();
        homes.sort_by_key(|n| names[*n].text);
        let (mut ranges, mut first, mut size) = (Vec::new(), 0, 0);
        for (i, n) in homes.iter().enumerate() {
            size += names[*n].items.iter().map(|i| items[*i].text.len()).sum::<usize>();
            let end = size >= MOST || (size >= LEAST && hash(names[*n].text).is_multiple_of(8));
            if end || i + 1 == homes.len() {
                ranges.push((ranges.len() + 1, first..=i));
                (first, size) = (i + 1, 0);
            }
        }
        let mut parts = vec![self.start(Some(0), self.system)];
        parts.extend(work::each(&ranges, |(n, range)| {
            let text = part(&items, &names, &starts, &homes[range.clone()]);
            let system = self.system && ["cm_f___sys_", "cm_f___file(", "cm_f___process("].iter().any(|f| text.contains(f));
            self.start(Some(*n), system) + &text
        }));
        let mut places = format!("{}#include <stdint.h>\nconst char *const CM_FILES[] = {{ {} }};\n{START}const CmOrigin CM_ORIGINS[] = {{\n", self.about, self.files);
        for s in starts.iter().flatten() {
            places.push_str(&format!("{{ {}u, {}, {} }},\n", s.id, s.line, s.file));
        }
        places.push_str("{ 0, 0, -1 } };\n");
        parts.push(places);
        parts
    }
}

/// FNV-1a.
fn hash(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// The first place in a function, for the places in it to be told from.
struct Start {
    id: u32,
    line: u32,
    file: u32,
}

const START: &str = "typedef struct { uint32_t id; int line, file; } CmOrigin;\n";

/// For each name, where its function starts if that has places. The numbers of the functions come from their names, so they
/// stay when others come and go. A closure has none, and gets one from the function that it is in.
fn starts(items: &[Item], names: &[Name], used: &[bool]) -> Vec<Option<Start>> {
    let mut ids: Vec<Option<u32>> = vec![None; names.len()];
    let mut taken: HashMap<u32, ()> = HashMap::default();
    let mut take = |text: &str| {
        let mut id = hash(text);
        while taken.insert(id, ()).is_some() {
            id = id.wrapping_add(1);
        }
        id
    };
    for n in 0..names.len() {
        if !used[n] || is_numbered(names[n].text) {
            continue;
        }
        ids[n] = Some(take(names[n].text));
        let (mut closures, mut next) = (0, vec![n]);
        while let Some(m) = next.pop() {
            for c in names[m].declaration.iter().chain(&names[m].rest) {
                if ids[*c].is_none() && is_numbered(names[*c].text) {
                    closures += 1;
                    ids[*c] = Some(take(&format!("{} {closures}", names[n].text)));
                    next.push(*c);
                }
            }
        }
    }
    let start = |(name, id): (&Name, Option<u32>)| {
        let (line, file) = name.items.iter().filter(|i| items[**i].kind == Kind::Function).find_map(|i| first_place(items[*i].text))?;
        Some(Start { id: id?, line, file })
    };
    names.iter().zip(ids).map(start).collect()
}

/// The line and the file of the first place in a function.
fn first_place(text: &str) -> Option<(u32, u32)> {
    text.match_indices(" << 24), ").find_map(|(at, _)| {
        let before = &text[..at];
        let digits = |s: &str| s.len() - s.bytes().rev().take_while(u8::is_ascii_digit).count();
        let before = before[..digits(before)].strip_suffix(" | (")?;
        let (line, file, _, _) = place(text, digits(before))?;
        Some((line, file))
    })
}

/// The place whose text starts at `at`: its line, file and column, and where the text ends.
fn place(text: &str, at: usize) -> Option<(u32, u32, u32, usize)> {
    let number = |s: &str| {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        Some((s[..n].parse::<u32>().ok()?, n))
    };
    let all = &text[at..];
    let (line, n) = number(all)?;
    let rest = all[n..].strip_prefix(" | (")?;
    let (file, n) = number(rest)?;
    let rest = rest[n..].strip_prefix(" << 24), ")?;
    let (column, n) = number(rest)?;
    let rest = &rest[n..];
    let more = rest.strip_prefix(" | (").and_then(|r| number(r).and_then(|(more, n)| Some((more, r[n..].strip_prefix(" << 16)")?))));
    let (more, rest) = more.unwrap_or((0, rest));
    Some((line, file | (more << 7), column, text.len() - rest.len()))
}

/// The code of the part that is the home of `homes`.
fn part(items: &[Item], names: &[Name], starts: &[Option<Start>], homes: &[usize]) -> String {
    // 1: only declared. 2: all of it.
    let mut wanted = vec![0u8; names.len()];
    let mut next: Vec<usize> = Vec::new();
    for h in homes {
        wanted[*h] = 2;
        next.push(*h);
    }
    while let Some(n) = next.pop() {
        let rest: &[usize] = if wanted[n] == 2 { &names[n].rest } else { &[] };
        for m in names[n].declaration.iter().chain(rest) {
            if wanted[*m] == 0 {
                wanted[*m] = if names[*m].home { 1 } else { 2 };
                next.push(*m);
            }
        }
    }
    let mut chosen: Vec<usize> = wanted.iter().enumerate().filter(|(_, w)| **w > 0).flat_map(|(n, _)| names[n].items.iter().copied()).collect();
    chosen.sort_unstable();
    let mut out = String::new();
    let mut numbers = HashMap::default();
    for i in chosen {
        let item = &items[i];
        let name = &names[item.name];
        let start = starts[item.name].as_ref();
        if !name.home {
            renumber(item.text, start, &mut numbers, &mut out);
            continue;
        }
        let text = item.text.strip_prefix("static ").unwrap_or(item.text);
        match item.kind {
            _ if wanted[item.name] == 2 => renumber(text, start, &mut numbers, &mut out),
            Kind::Variable => {
                out.push_str("CM_SHARED ");
                match text.split_once(" = ") {
                    Some((head, _)) => out.extend([head, ";\n"]),
                    None => out.push_str(text),
                }
            }
            Kind::Declaration => renumber(text, None, &mut numbers, &mut out),
            // One without a declaration of its own.
            Kind::Function if name.items.len() == 1 => {
                renumber(text.split_once('{').map_or(text, |(head, _)| head).trim_end(), start, &mut numbers, &mut out);
                out.push_str(";\n");
            }
            _ => {}
        }
    }
    out
}

/// Whether something outside the program calls the function: `main`, and those for C.
fn is_outside(name: &str) -> bool {
    name == "main" || name.starts_with("cm_w_")
}

/// Which names the program uses, starting from those functions.
fn used(names: &[Name]) -> Vec<bool> {
    let mut used = vec![false; names.len()];
    let mut next: Vec<usize> = (0..names.len()).filter(|n| is_outside(names[*n].text)).collect();
    while let Some(n) = next.pop() {
        if !std::mem::replace(&mut used[n], true) {
            next.extend(names[n].declaration.iter().chain(&names[n].rest).filter(|m| !used[**m]));
        }
    }
    used
}

/// What the program is made of.
fn find(program: &str) -> (Vec<Item<'_>>, Vec<Name<'_>>) {
    let mut items: Vec<Item> = Vec::new();
    let mut names: Vec<Name> = Vec::new();
    let mut known: HashMap<&str, usize> = HashMap::default();
    let mut rest = program;
    while !rest.is_empty() {
        let line = first_line(rest);
        let mut end = line.len();
        let group = line.starts_with("#if");
        if group || line.trim_end().ends_with('{') {
            while end < rest.len() {
                let l = first_line(&rest[end..]);
                end += l.len();
                if if group { l.starts_with("#endif") } else { l.starts_with('}') } {
                    break;
                }
            }
        }
        let text = &rest[..end];
        rest = &rest[end..];
        if line.trim().is_empty() || line.starts_with("/*") {
            continue;
        }
        let (kind, name) = describe(if group { first_line(&text[line.len()..]) } else { line });
        let at = *known.entry(name).or_insert_with(|| {
            names.push(Name { text: name, ..Default::default() });
            names.len() - 1
        });
        names[at].items.push(items.len());
        items.push(Item { text, kind, name: at });
    }
    let needs = work::each(&names, |n| {
        let size = n.items.iter().filter(|i| items[**i].kind == Kind::Function).map(|i| items[*i].text.len()).max();
        let home = is_outside(n.text) || n.items.iter().any(|i| items[*i].kind == Kind::Variable)
            || size.is_some_and(|s| s > SMALL && !is_numbered(n.text)) && !n.items.iter().any(|i| items[*i].text.starts_with("static inline "));
        let (mut declaration, mut rest) = (Vec::new(), Vec::new());
        for i in &n.items {
            let text = items[*i].text;
            let head = match items[*i].kind {
                Kind::Function => text.find('{'),
                Kind::Variable => text.find(" = "),
                _ => None,
            };
            let head = head.unwrap_or(text.len());
            words(&text[..head], |w, _| declaration.extend(known.get(w)));
            words(&text[head..], |w, _| rest.extend(known.get(w)));
        }
        for list in [&mut declaration, &mut rest] {
            list.sort_unstable();
            list.dedup();
        }
        (home, declaration, rest)
    });
    for (n, need) in names.iter_mut().zip(needs) {
        (n.home, n.declaration, n.rest) = need;
    }
    (items, names)
}

fn first_line(text: &str) -> &str {
    &text[..text.find('\n').map_or(text.len(), |n| n + 1)]
}

/// What starts with `line`, and its name.
fn describe(line: &str) -> (Kind, &str) {
    let ends_at = |end: usize| {
        let before = line[..end].trim_end();
        &before[before.rfind(|c: char| !is_word(c)).map_or(0, |n| n + 1)..]
    };
    if line.starts_with("typedef ") {
        return (Kind::Type, ends_at(line.rfind(';').unwrap_or(line.len())));
    }
    if line.starts_with("struct ") {
        return (Kind::Type, ends_at(line.find('{').unwrap_or(line.len())));
    }
    if line.starts_with("CM_EXTERN(") {
        let name = line.split(", ").nth(1).unwrap_or("");
        return (Kind::Type, name);
    }
    let end = line.find(['(', '[', '=', ';']).unwrap_or(line.len());
    let name = ends_at(end);
    if !line[end..].starts_with('(') {
        return (if line.starts_with("static const ") { Kind::Type } else { Kind::Variable }, name);
    }
    (if line.trim_end().ends_with(';') { Kind::Declaration } else { Kind::Function }, name)
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Gives every word of `text` that is not in quotes, with its place.
pub fn words<'a>(text: &'a str, mut f: impl FnMut(&'a str, usize)) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            i += 1;
            while i < bytes.len() && bytes[i] != b {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
        } else if b.is_ascii_alphanumeric() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            f(&text[start..i], start);
        } else {
            i += 1;
        }
    }
}

/// Whether the name of a function is only a number, like `cm_l_12` of a closure.
fn is_numbered(name: &str) -> bool {
    ["cm_l_", "cm_drop_"].iter().any(|p| name.strip_prefix(p).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())))
}

/// Adds `text` to `out` with other numbers in the names that have one: `t12`, `v12_name`, `cm_l_12`.
/// `part` has those that the whole part shares.
fn renumber<'a>(text: &'a str, start: Option<&Start>, part: &mut HashMap<&'a str, usize>, out: &mut String) {
    let mut own: HashMap<&str, usize> = HashMap::default();
    let mut done = 0;
    words(text, |w, at| {
        let b = w.as_bytes();
        if b[0].is_ascii_digit() {
            let (Some(s), true) = (start, at >= done) else { return };
            let Some((line, file, column, end)) = place(text, at) else { return };
            let far = i64::from(line) - i64::from(s.line) + 8192;
            if file == s.file && (0..1 << 14).contains(&far) {
                out.push_str(&text[done..at]);
                out.push_str(&format!("{}, {column} | ({} << 16)", (i64::from(s.id & 0x1FFFF) << 14) + far - (1 << 31), s.id >> 17));
                done = end;
            }
            return;
        }
        let shared = b[0] == b'c';
        let start = match b[0] {
            b't' | b'v' => 1,
            b'c' => match ["cm_l_", "cm_env_", "cm_drop_", "cm_text_"].iter().find(|p| w.starts_with(**p)) {
                Some(p) => p.len(),
                None => return,
            },
            _ => return,
        };
        let digits = b[start..].iter().take_while(|b| b.is_ascii_digit()).count();
        let end = start + digits;
        // `v0` is a field, and `cm_drop_x_…` a function for a type.
        if digits == 0 || (end < b.len() && b[end] != b'_') || (b[0] == b'v' && end == b.len()) {
            return;
        }
        // A number stands for one thing, whatever is before it. `t1` and `v1_a` are apart.
        let numbers = if shared { &mut *part } else { &mut own };
        let key = if shared && b[3] != b't' { &w[start..end] } else { &w[..end] };
        let next = numbers.len() + 1;
        let n = *numbers.entry(key).or_insert(next);
        out.push_str(&text[done..at + start]);
        out.push_str(&n.to_string());
        done = at + end;
    });
    out.push_str(&text[done..]);
}
