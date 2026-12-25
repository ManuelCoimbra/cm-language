//! Reads and parses the files of a program at the same time, before the loader asks for them.
//!
//! The loader goes through the imports one after the other, because that gives the files their order and their
//! places. This guesses the same from the lines that start with `import`. If it is wrong about a file, the loader
//! parses that one itself, so a wrong guess only takes time.

use crate::ast::Program;
use crate::diag::{Diagnostic, Diagnostics};
use crate::maps::{HashMap, HashSet};
use crate::packages::Package;
use crate::{folder_of, lexer, lsp, parser, work, PRELUDE, STD};
use std::path::Path;

/// Programs with less text than this are parsed before threads would have started.
const SMALL: usize = 200_000;

struct Parsed {
    base: usize,
    program: Program,
    errors: Vec<Diagnostic>,
}

/// What is known about the files, by the names that they are shown with.
#[derive(Default)]
pub struct Ahead {
    texts: HashMap<String, String>,
    parsed: HashMap<String, Parsed>,
}

struct File {
    shown: String,
    text: String,
    /// The modules that it imports, by their names in the program.
    imports: Vec<Wanted>,
}

/// A module: its name, the package that it is in, and its file.
#[derive(Clone)]
struct Wanted {
    name: String,
    package: usize,
    shown: String,
}

impl Ahead {
    /// `main` is the text of the main file, shown as `path`. The first of `packages` is the program, and `start` is where
    /// the prelude starts.
    pub fn new(path: &str, main: &str, packages: &[Package], start: usize) -> Ahead {
        let file = |shown: String, text: String, package: usize| {
            let wanted = |target: String| {
                if target.starts_with("std.") {
                    return Wanted { shown: format!("<{target}>"), name: target, package };
                }
                let path: Vec<String> = target.split('.').map(str::to_string).collect();
                let (package, name, file) = packages[package].module(package, packages, &path);
                Wanted { shown: format!("{}{file}", packages[package].folder), name, package }
            };
            File { imports: imports(&text).into_iter().map(wanted).collect(), shown, text }
        };
        // The prelude is the first and the main file the second. They have no names that can be imported.
        let mut files = vec![file("<prelude>".to_string(), PRELUDE.to_string(), 0), file(path.to_string(), main.to_string(), 0)];
        let mut places: HashMap<String, usize> = HashMap::default();
        let mut looked: HashSet<String> = HashSet::from_iter([packages[0].main.clone()]);
        let mut from = 0;
        while from < files.len() {
            let mut wanted: Vec<Wanted> = Vec::new();
            for target in files[from..].iter().flat_map(|f| &f.imports) {
                if looked.insert(target.name.clone()) {
                    wanted.push(target.clone());
                }
            }
            from = files.len();
            let found = work::each(&wanted, |target| {
                if let Some((_, text)) = STD.iter().find(|(n, _)| *n == target.name) {
                    return Some(file(target.shown.clone(), text.to_string(), 0));
                }
                let text = lsp::read(Path::new(&target.shown)).ok()?;
                Some(file(target.shown.clone(), text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text), target.package))
            });
            for (target, f) in wanted.into_iter().zip(found) {
                if let Some(f) = f {
                    places.insert(target.name, files.len());
                    files.push(f);
                }
            }
        }
        let mut ahead = Ahead::default();
        if files.len() > 2 && files.iter().map(|f| f.text.len()).sum::<usize>() > SMALL {
            // The order of the loader: a file, then what it imports, if nobody did before.
            let (mut order, mut base): (Vec<(usize, usize)>, usize) = (Vec::new(), start);
            let mut seen = vec![false; files.len()];
            for first in [0, 1] {
                let mut next = vec![first];
                while let Some(i) = next.pop() {
                    if !std::mem::replace(&mut seen[i], true) {
                        order.push((i, base));
                        base += files[i].text.len() + 1;
                        next.extend(files[i].imports.iter().rev().filter_map(|t| places.get(&t.name)));
                    }
                }
            }
            let parsed = work::each(&order, |(i, base)| {
                let f = &files[*i];
                let mut errors = Diagnostics::default();
                let tokens = lexer::lex(&f.text, *base, &mut errors);
                let folder = if f.shown.starts_with('<') { "" } else { folder_of(&f.shown) };
                let program = parser::parse(tokens, &mut errors, folder);
                Parsed { base: *base, program, errors: errors.items }
            });
            ahead.parsed = order.iter().map(|(i, _)| files[*i].shown.clone()).zip(parsed).collect();
        }
        ahead.texts = files.into_iter().map(|f| (f.shown, f.text)).collect();
        ahead
    }

    /// The text of a file, if it was read already.
    pub fn text(&mut self, shown: &str) -> Option<String> {
        self.texts.remove(shown)
    }

    /// A file that starts at `base`.
    pub fn parse(&mut self, shown: &str, text: &str, base: usize, folder: &str, diags: &mut Diagnostics) -> Program {
        if let Some(p) = self.parsed.remove(shown).filter(|p| p.base == base) {
            diags.items.extend(p.errors);
            return p.program;
        }
        let tokens = lexer::lex(text, base, diags);
        parser::parse(tokens, diags, folder)
    }
}

/// What the lines that start with `import` name.
pub fn imports(text: &str) -> Vec<String> {
    let name = |line: &str| {
        let rest = line.trim_start().strip_prefix("import ")?.trim_start();
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.').unwrap_or(rest.len());
        Some(rest[..end].trim_end_matches('.').to_string())
    };
    text.lines().filter_map(name).collect()
}
