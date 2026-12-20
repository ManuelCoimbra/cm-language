//! `cm`: the CM command-line compiler (spec §14).

mod ast;
mod cache;
mod check;
mod codegen;
mod diag;
mod lexer;
mod parser;
mod pattern;
mod tree;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use ast::{Item, Module};
use diag::{Diagnostics, SourceMap, Span};

const USAGE: &str = "\
CM 0.18 compiler

Usage:
  cm run <file.cm> [-- args...]     build and run (imported files are found automatically)
  cm build <file.cm> [-o <output>]  build a native executable
  cm check <file.cm>                check for errors only
  cm test <file.cm>... [-- words]   run the tests in the files, or in the files of a folder, and in what they import;
                                    with words, those that have one of them in the name
  cm emit-c <file.cm> [-o <out.c>]  write the generated C
  cm doctor                         check that CM can build programs here
  cm version

Options:
  --message-format=json   print diagnostics as JSON lines
  -o <path>               output path
  -L <folder>             look for the C libraries of `@link` here too (can be repeated)
  --window                with `build`: a program for Windows that opens no console

Environment:
  CM_CC     C compiler to use (default: the one that came with CM, or the first of clang, gcc, cc, and MSVC on
            Windows)
  CM_CACHE  folder where `cm run` keeps built programs; empty to keep none";

struct Options {
    command: String,
    input: Option<String>,
    /// The other files of `cm test`.
    more: Vec<String>,
    output: Option<String>,
    json: bool,
    /// Folders with C libraries.
    library_folders: Vec<String>,
    /// Whether a program for Windows opens no console.
    window: bool,
    run_args: Vec<String>,
}

fn parse_args() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or_else(|| USAGE.to_string())?;
    let mut o = Options { command, input: None, more: Vec::new(), output: None, json: false, library_folders: Vec::new(), window: false, run_args: Vec::new() };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--" => {
                o.run_args = args.by_ref().collect();
            }
            "--message-format=json" => o.json = true,
            "--message-format=human" => o.json = false,
            "--window" => o.window = true,
            "-L" => o.library_folders.push(args.next().ok_or("`-L` needs a folder")?),
            "-o" => o.output = Some(args.next().ok_or("`-o` needs a path")?),
            s if s.starts_with('-') => return Err(format!("unknown option `{s}`\n\n{USAGE}")),
            s if o.command == "test" && o.input.is_some() => o.more.push(s.to_string()),
            s => {
                if o.input.is_some() {
                    return Err(format!("unexpected argument `{s}` (pass only the main file; the files it imports are found automatically)"));
                }
                o.input = Some(s.to_string());
            }
        }
    }
    Ok(o)
}

/// The compiler calls itself for each level of nested code, and Windows gives the main thread only 1 MB.
fn main() -> ExitCode {
    match std::thread::Builder::new().stack_size(256 << 20).spawn(command_line).map(|t| t.join()) {
        Ok(Ok(code)) => code,
        Ok(Err(_)) => ExitCode::from(101), // a panic, which was shown already
        Err(e) => {
            eprintln!("error: cannot start a thread: {e}");
            ExitCode::from(2)
        }
    }
}

fn command_line() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    if matches!(opts.command.as_str(), "tokens" | "tree" | "decls" | "checked") {
        let show = match opts.command.as_str() {
            "tokens" => show_tokens,
            "tree" => show_tree,
            "checked" => show_checked,
            _ => show_decls,
        };
        let files = opts.input.iter().chain(&opts.run_args);
        for path in files {
            match std::fs::read_to_string(path) {
                Ok(src) => print!("{}", show(path, &src)),
                Err(e) => {
                    eprintln!("error: cannot read `{path}`: {e}");
                    return ExitCode::from(2);
                }
            }
        }
        return ExitCode::SUCCESS;
    }
    match opts.command.as_str() {
        "version" | "--version" | "-V" => {
            println!("cm {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "doctor" => doctor(),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        "run" | "build" | "check" | "emit-c" => match run_command(&opts) {
            Ok(code) => code,
            Err(msg) => {
                eprintln!("error: {msg}");
                ExitCode::from(2)
            }
        },
        "test" => match run_tests(&opts) {
            Ok(code) => code,
            Err(msg) => {
                eprintln!("error: {msg}");
                ExitCode::from(2)
            }
        },
        other => {
            eprintln!("unknown command `{other}`\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// The tokens of a file, one to a line: what the lexer written in CM is compared with
/// (`selfhost/main.cm`). Not in the usage text, because it is of no use for programs.
fn show_tokens(path: &str, src: &str) -> String {
    use lexer::{StrPart, Tok};
    use std::fmt::Write as _;
    use tree::quoted;
    let mut diags = Diagnostics::default();
    let mut out = format!("file {path}\n");
    for t in lexer::lex(src, 0, &mut diags) {
        let _ = write!(out, "{} {} ", t.span.lo, t.span.hi);
        let _ = match &t.tok {
            Tok::Ident(s) => writeln!(out, "ident {s}"),
            Tok::Kw(s) => writeln!(out, "keyword {s}"),
            Tok::Int(n) => writeln!(out, "int {n}"),
            Tok::Float(x) => writeln!(out, "float {x:?}"),
            Tok::Sym(s) => writeln!(out, "symbol {s}"),
            Tok::Newline => writeln!(out, "newline"),
            Tok::Eof => writeln!(out, "end"),
            Tok::Str(parts) => {
                out.push_str("string\n");
                for p in parts {
                    let _ = match p {
                        StrPart::Lit(s) => writeln!(out, "  text {}", quoted(s)),
                        StrPart::Expr(s, at) => writeln!(out, "  expression {at} {}", quoted(s)),
                    };
                }
                Ok(())
            }
        };
    }
    out + &show_errors(&diags)
}

/// The syntax tree of a file for `cm tree`, in the same form as the parser written in CM.
fn show_tree(path: &str, src: &str) -> String {
    let mut diags = Diagnostics::default();
    let tokens = lexer::lex(src, 0, &mut diags);
    let program = parser::parse(tokens, &mut diags, folder_of(&path.replace('\\', "/")));
    format!("file {path}\n{}{}", tree::show(&program), show_errors(&diags))
}

/// What a program declares, for `cm decls`, in the same form as the checker written in CM.
fn show_decls(path: &str, src: &str) -> String {
    let mut diags = Diagnostics::default();
    let display = path.replace('\\', "/");
    let mut modules = load_all(&display, src.strip_prefix('\u{feff}').unwrap_or(src), &mut SourceMap::default(), &mut diags).0;
    let decls = check::decls::show(&mut modules, &mut diags);
    format!("file {path}\n{decls}{}", show_errors(&diags))
}

/// A checked program, for `cm checked`, in the same form as the checker written in CM: the whole
/// program with its types, or the errors in it.
fn show_checked(path: &str, src: &str) -> String {
    let mut diags = Diagnostics::default();
    let display = path.replace('\\', "/");
    let mut modules = load_all(&display, src.strip_prefix('\u{feff}').unwrap_or(src), &mut SourceMap::default(), &mut diags).0;
    let checked = check::check(&mut modules, &mut diags, true);
    let program = if diags.has_errors() { String::new() } else { check::typed::show(&modules, &checked) };
    format!("file {path}\n{program}{}", show_errors(&diags))
}

fn show_errors(diags: &Diagnostics) -> String {
    let mut out = String::new();
    for d in &diags.items {
        out += &format!("{} {} error {}\n", d.span.lo, d.span.hi, d.message);
        for n in &d.notes {
            out += &format!("  note {n}\n");
        }
    }
    out
}

/// The folder of the file `path`, with the `/` at its end.
fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..=i])
}

/// What a program is linked with on this system.
#[derive(PartialEq)]
enum Linked {
    /// A file with C code.
    Source(PathBuf),
    /// A library or an object file.
    File(PathBuf),
    Library(String),
    Framework(String),
}

/// Reads and parses the main file and every module it imports, directly or not.
struct Loader<'a> {
    /// Folder of the main file: `import a.b` reads `<root>/a/b.cm`.
    root: PathBuf,
    /// How the root folder is shown in messages (`examples/` or empty).
    display_root: String,
    sm: &'a mut SourceMap,
    diags: &'a mut Diagnostics,
    /// Parsed modules, each after the modules it imports; the main file comes last.
    done: Vec<Module>,
    seen: HashSet<String>,
    /// Modules being loaded, to detect import cycles.
    stack: Vec<String>,
    links: Vec<Linked>,
}

impl Loader<'_> {
    fn load(&mut self, name: String, display: String, src: &str) {
        self.stack.push(name.clone());
        self.seen.insert(name.clone());
        let base = self.sm.add(&display, src);
        let tokens = lexer::lex(src, base, self.diags);
        let program = parser::parse(tokens, self.diags, folder_of(&display));
        self.links(&program, &display);
        for item in &program.items {
            let Item::Import(imp) = item else { continue };
            let target = imp.path.join(".");
            if let Some(pos) = self.stack.iter().position(|m| *m == target) {
                let shown = |m: &String| if m.is_empty() { "(main file)".to_string() } else { m.clone() };
                let mut cycle: Vec<String> = self.stack[pos..].iter().map(shown).collect();
                cycle.push(shown(&target));
                self.diags.error_note(
                    imp.span,
                    format!("circular import: {}", cycle.join(" -> ")),
                    "modules cannot import each other in a cycle; move what they share into another module",
                );
                continue;
            }
            if self.seen.contains(&target) {
                continue;
            }
            if imp.path[0] == "std" {
                self.load_std(&target, imp.span);
                continue;
            }
            let rel = format!("{}.cm", imp.path.join("/"));
            let file = self.root.join(&rel);
            let shown_path = format!("{}{rel}", self.display_root);
            match std::fs::read_to_string(&file) {
                Ok(text) => {
                    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
                    self.load(target, shown_path, &text);
                }
                Err(_) => {
                    self.seen.insert(target.clone());
                    self.diags.error_note(
                        imp.span,
                        format!("cannot find module `{target}`"),
                        format!("looked for the file `{shown_path}`"),
                    );
                }
            }
        }
        self.stack.pop();
        self.done.push(Module { name, program, start: Span::new(base, base), prelude: false });
    }

    /// Takes note of what the file `display` links with. Its files are looked for from its own folder.
    fn links(&mut self, program: &ast::Program, display: &str) {
        let folder = folder_of(display);
        for l in &program.links {
            if l.on.as_ref().is_some_and(|on| on != std::env::consts::OS) {
                continue;
            }
            let ending = l.name.rsplit_once('.').map_or("", |(_, e)| e);
            let linked = if ending == "framework" {
                Linked::Framework(l.name.trim_end_matches(".framework").to_string())
            } else if matches!(ending, "c" | "o" | "obj" | "a" | "lib" | "so" | "dylib" | "dll") || l.name.contains('/') {
                let shown = if Path::new(&l.name).is_absolute() { l.name.clone() } else { format!("{folder}{}", l.name) };
                let path = PathBuf::from(&shown);
                if !path.is_file() {
                    self.diags.error_note(l.span, format!("cannot find the file `{}`", l.name), format!("looked for the file `{shown}`"));
                }
                if ending == "c" { Linked::Source(path) } else { Linked::File(path) }
            } else {
                Linked::Library(l.name.clone())
            };
            if !self.links.contains(&linked) {
                self.links.push(linked);
            }
        }
    }

    /// Parses the built-in prelude. It is the first module, keyed like the main file (its items
    /// have bare names), and the checker makes its items visible everywhere.
    fn load_prelude(&mut self) {
        self.load_built_in("", PRELUDE);
    }

    /// A module of the language itself.
    fn load_std(&mut self, target: &str, span: Span) {
        self.seen.insert(target.to_string());
        match STD.iter().find(|(n, _)| *n == target) {
            Some((n, src)) => self.load_built_in(n, src),
            None => {
                let names: Vec<String> = STD.iter().map(|(n, _)| format!("`{n}`")).collect();
                self.diags.error_note(
                    span,
                    format!("cannot find module `{target}`"),
                    format!("the modules of `std` are: {}", names.join(", ")),
                );
            }
        }
    }

    /// Makes the program of `cm test`: the main file becomes a module without its statements, and the new
    /// main file gives the tests to `std.testing`. Those of the files in `tested` are left out, and the
    /// others are added to it. Gives how many tests there are.
    fn make_tests(&mut self, path: &str, tested: &mut HashSet<String>) -> usize {
        let main = self.done.last_mut().unwrap();
        main.name = "__main".to_string();
        self.seen.insert("__main".to_string());
        main.program.items.retain(|i| !matches!(i, Item::Stmt(s) if !matches!(s, ast::Stmt::Bind { kind: ast::BindKind::Const, .. })));
        // The signs of ASCII could mean something in a string.
        let text = |s: &str| -> String {
            let chars = s.chars().map(|c| if c.is_ascii_alphanumeric() || !c.is_ascii() { c.to_string() } else { format!("\\u{{{:02x}}}", c as u32) });
            format!("\"{}\"", chars.collect::<String>())
        };
        let (mut imports, mut tests) = (String::from("import std.testing\n"), Vec::new());
        for (i, m) in self.done.iter().enumerate().filter(|(_, m)| !m.prelude) {
            let shown = self.sm.path_at(m.start.lo).to_string();
            let found: Vec<(&String, &ast::TestInfo)> =
                m.program.items.iter().filter_map(|i| if let Item::Fn(f) = i { f.test.as_ref().map(|t| (&f.name, t)) } else { None }).collect();
            if found.is_empty() || !tested.insert(shown.clone()) {
                continue;
            }
            imports += &format!("import {} as m{i}\n", m.name);
            for (name, t) in found {
                let panics = t.panics.as_ref().map_or("None".to_string(), |p| format!("Some({})", text(p)));
                tests.push(format!("({}, {}, {panics}, m{i}.{name})", text(&shown), text(&t.title)));
            }
        }
        if !tests.is_empty() {
            self.load_std("std.testing", Span::default());
            let src = format!("{imports}testing.main({}, [\n{}\n])\n", text(path), tests.join(",\n"));
            self.load(String::new(), "<tests>".to_string(), &src);
        }
        tests.len()
    }

    fn load_built_in(&mut self, name: &str, src: &str) {
        let shown = if name.is_empty() { "<prelude>".to_string() } else { format!("<{name}>") };
        let base = self.sm.add(&shown, src);
        let tokens = lexer::lex(src, base, self.diags);
        let program = parser::parse(tokens, self.diags, "");
        for item in &program.items {
            let Item::Import(imp) = item else { continue };
            let target = imp.path.join(".");
            if !self.seen.contains(&target) {
                self.load_std(&target, imp.span);
            }
        }
        self.done.push(Module { name: name.to_string(), program, start: Span::new(base, base), prelude: true });
    }
}

/// CM source of the prelude, compiled into every program.
const PRELUDE: &str = include_str!("prelude.cm");

/// The modules that come with the language, loaded when a program imports them.
const STD: &[(&str, &str)] = &[
    ("std.c", include_str!("std/c.cm")),
    ("std.dialog", include_str!("std/dialog.cm")),
    ("std.env", include_str!("std/env.cm")),
    ("std.files", include_str!("std/files.cm")),
    ("std.font", include_str!("std/font.cm")),
    ("std.gui", include_str!("std/gui.cm")),
    ("std.io", include_str!("std/io.cm")),
    ("std.json", include_str!("std/json.cm")),
    ("std.math", include_str!("std/math.cm")),
    ("std.net", include_str!("std/net.cm")),
    ("std.path", include_str!("std/path.cm")),
    ("std.process", include_str!("std/process.cm")),
    ("std.regex", include_str!("std/regex.cm")),
    ("std.resource", include_str!("std/resource.cm")),
    ("std.testing", include_str!("std/testing.cm")),
    ("std.thread", include_str!("std/thread.cm")),
    ("std.time", include_str!("std/time.cm")),
    ("std.window", include_str!("std/window.cm")),
];

/// The modules of a program, with the main file last, and what they link with.
fn load_all(path: &str, src: &str, sm: &mut SourceMap, diags: &mut Diagnostics) -> (Vec<Module>, Vec<Linked>) {
    let loader = load_program(path, src, sm, diags);
    (loader.done, loader.links)
}

fn load_program<'a>(path: &str, src: &str, sm: &'a mut SourceMap, diags: &'a mut Diagnostics) -> Loader<'a> {
    let root = Path::new(path).parent().map(Path::to_path_buf).unwrap_or_default();
    let display_root = match path.rfind('/') {
        Some(i) => path[..=i].to_string(),
        None => String::new(),
    };
    let mut loader = Loader {
        root,
        display_root,
        sm,
        diags,
        done: Vec::new(),
        seen: HashSet::new(),
        stack: Vec::new(),
        links: Vec::new(),
    };
    loader.load_prelude();
    loader.load(String::new(), path.to_string(), src);
    loader
}

/// The C code of a program and what else it is made of.
struct Compiled {
    c_code: String,
    links: Vec<Linked>,
    /// Whether the program itself calls C, so a mistake there can make the C compiler fail.
    calls_c: bool,
}

/// Front end: returns generated C, or prints diagnostics and returns None.
fn compile(path: &str, src: &str, json: bool, need_entry: bool) -> Option<Compiled> {
    let mut sm = SourceMap::default();
    let mut diags = Diagnostics::default();
    let (modules, links) = load_all(path, src, &mut sm, &mut diags);
    compile_modules(modules, links, &sm, diags, json, need_entry)
}

fn compile_modules(mut modules: Vec<Module>, links: Vec<Linked>, sm: &SourceMap, mut diags: Diagnostics, json: bool, need_entry: bool) -> Option<Compiled> {
    let checked = check::check(&mut modules, &mut diags, need_entry);
    if diags.has_errors() {
        let mut items = diags.items;
        items.sort_by_key(|d| d.span.lo);
        items.dedup_by(|a, b| a.span == b.span && a.message == b.message);
        for d in &items {
            if json {
                println!("{}", sm.render_json(d));
            } else {
                eprint!("{}", sm.render(d));
            }
        }
        if !json {
            let n = items.len();
            eprintln!("{n} error{} found", if n == 1 { "" } else { "s" });
        }
        return None;
    }
    let calls_c = modules.iter().any(|m| !m.prelude && m.program.items.iter().any(|i| matches!(i, Item::Fn(f) if f.external.is_some())));
    Some(Compiled { c_code: codegen::generate(&modules, &checked, sm), links, calls_c })
}

fn run_command(opts: &Options) -> Result<ExitCode, String> {
    let input = opts.input.as_deref().ok_or_else(|| format!("missing input file\n\n{USAGE}"))?;
    let src = std::fs::read_to_string(input).map_err(|e| format!("cannot read `{input}`: {e}"))?;
    let src = src.strip_prefix('\u{feff}').unwrap_or(&src).to_string();
    let display = input.replace('\\', "/");

    let need_entry = opts.command != "check";
    let Some(program) = compile(&display, &src, opts.json, need_entry) else {
        return Ok(ExitCode::from(1));
    };

    match opts.command.as_str() {
        "check" => Ok(ExitCode::SUCCESS),
        "emit-c" => {
            let out = opts.output.clone().unwrap_or_else(|| with_ext(input, "c"));
            std::fs::write(&out, program.c_code).map_err(|e| format!("cannot write `{out}`: {e}"))?;
            Ok(ExitCode::SUCCESS)
        }
        "build" => {
            let exe = opts.output.clone().unwrap_or_else(|| default_exe(input));
            let dir = build_dir()?;
            let built = build_c(&program, &opts.library_folders, opts.window, &dir, Path::new(&exe));
            let _ = std::fs::remove_dir_all(&dir);
            built?;
            Ok(ExitCode::SUCCESS)
        }
        "run" => Ok(ExitCode::from(run_program(&program, opts)?)),
        _ => unreachable!(),
    }
}

/// Builds and runs a program, and gives its exit code.
fn run_program(program: &Compiled, opts: &Options) -> Result<u8, String> {
    let (exe, temporary) = built_program(program, &opts.library_folders)?;
    let mut command = Command::new(&exe);
    find_libraries(&mut command, &opts.library_folders);
    let status = command
        .args(&opts.run_args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("cannot start the program: {e}"));
    if let Some(dir) = temporary {
        let _ = std::fs::remove_dir_all(&dir);
    }
    let code = status?.code().unwrap_or(1);
    Ok((code & 0xff) as u8)
}

/// The files that `cm test` gets. A folder stands for the files in it that have tests.
fn test_files(opts: &Options) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    for path in opts.input.iter().chain(&opts.more) {
        let path = if path.len() > 2 { path.strip_prefix("./").or(path.strip_prefix(".\\")).unwrap_or(path) } else { path };
        if !Path::new(path).is_dir() {
            files.push(path.to_string());
            continue;
        }
        let entries = std::fs::read_dir(path).map_err(|e| format!("cannot read `{path}`: {e}"))?;
        let mut names: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(".cm")).collect();
        names.sort();
        let folder = path.trim_end_matches(['/', '\\']);
        for file in names.into_iter().map(|n| if folder == "." { n } else { format!("{folder}/{n}") }) {
            let src = std::fs::read_to_string(&file).unwrap_or_default();
            let program = parser::parse(lexer::lex(&src, 0, &mut Diagnostics::default()), &mut Diagnostics::default(), "");
            if program.items.iter().any(|i| matches!(i, Item::Fn(f) if f.test.is_some())) {
                files.push(file);
            }
        }
    }
    Ok(files)
}

/// `cm test`. Each file is a program of its own, and the tests of a module that several of them import run
/// with the first one.
fn run_tests(opts: &Options) -> Result<ExitCode, String> {
    if opts.input.is_none() {
        return Err(format!("missing input file\n\n{USAGE}"));
    }
    let (mut result, mut any, mut tested) = (0, false, HashSet::new());
    for input in test_files(opts)? {
        let src = std::fs::read_to_string(&input).map_err(|e| format!("cannot read `{input}`: {e}"))?;
        let src = src.strip_prefix('\u{feff}').unwrap_or(&src);
        let display = input.replace('\\', "/");
        // First the program as it is written, for the errors in it.
        let (mut sm, mut diags) = (SourceMap::default(), Diagnostics::default());
        let (modules, links) = load_all(&display, src, &mut sm, &mut diags);
        if compile_modules(modules, links, &sm, diags, opts.json, false).is_none() {
            result = 1;
            continue;
        }
        let (mut sm, mut diags) = (SourceMap::default(), Diagnostics::default());
        let mut loader = load_program(&display, src, &mut sm, &mut diags);
        if loader.make_tests(&display, &mut tested) == 0 {
            continue;
        }
        any = true;
        let (modules, links) = (loader.done, loader.links);
        match compile_modules(modules, links, &sm, diags, opts.json, true) {
            Some(program) => result = result.max(run_program(&program, opts)?),
            None => result = 1,
        }
    }
    if !any && result == 0 {
        eprintln!("there are no tests: write them as `test \"what it does\" {{ assert(1 + 1 == 2) }}`");
    }
    Ok(ExitCode::from(result))
}

/// The executable of a program for `cm run`: the one built before, or a new one. Also the folder to
/// remove after it ran, when it could not be kept.
fn built_program(program: &Compiled, folders: &[String]) -> Result<(PathBuf, Option<PathBuf>), String> {
    // A linked file can change, and so can what it includes: such a program is built every time.
    let files = program.links.iter().any(|l| matches!(l, Linked::Source(_) | Linked::File(_)));
    let cache = if files { None } else { cache::Cache::open(&program.c_code, folders) };
    if let Some(exe) = cache.as_ref().and_then(|c| c.find()) {
        return Ok((exe, None));
    }
    let dir = match cache.as_ref().and_then(|c| c.build_folder()) {
        Some(dir) => dir,
        None => build_dir()?,
    };
    if let Err(e) = build_c(program, folders, false, &dir, &cache::program_in(&dir)) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    match cache.and_then(|c| c.keep(&dir)) {
        Some(exe) => Ok((exe, None)),
        None => Ok((cache::program_in(&dir), Some(dir))),
    }
}

/// Lets a program find the shared libraries in `folders` when it starts.
fn find_libraries(command: &mut Command, folders: &[String]) {
    if folders.is_empty() {
        return;
    }
    let name = if cfg!(windows) {
        "PATH"
    } else if cfg!(target_os = "macos") {
        "DYLD_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let mut paths: Vec<PathBuf> = folders.iter().filter_map(|f| std::path::absolute(f).ok()).collect();
    paths.extend(std::env::var_os(name).iter().flat_map(std::env::split_paths));
    if let Ok(all) = std::env::join_paths(paths) {
        command.env(name, all);
    }
}

fn with_ext(input: &str, ext: &str) -> String {
    Path::new(input).with_extension(ext).to_string_lossy().into_owned()
}

fn default_exe(input: &str) -> String {
    let p = Path::new(input).with_extension("");
    format!("{}{}", p.to_string_lossy(), std::env::consts::EXE_SUFFIX)
}

fn build_dir() -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("cm-build-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create build folder: {e}"))?;
    Ok(dir)
}

/// A C compiler and the environment it needs.
struct Cc {
    program: String,
    /// Whether it takes the options of Microsoft's `cl`.
    msvc: bool,
    env: Vec<(String, String)>,
    /// What gives a program as much stack as Linux and macOS do.
    stack: Option<&'static str>,
}

impl Cc {
    /// The compiler `program`, if it works.
    fn gnu(program: &str) -> Option<Cc> {
        let out = Command::new(program).arg("--version").stderr(Stdio::null()).output().ok()?;
        let stack = if !cfg!(windows) {
            None
        } else if String::from_utf8_lossy(&out.stdout).contains("windows-msvc") {
            Some("-Wl,/STACK:8388608") // a `clang` that uses the linker of Visual Studio
        } else {
            Some("-Wl,--stack,8388608")
        };
        out.status.success().then(|| Cc { program: program.to_string(), msvc: false, env: Vec::new(), stack })
    }
}

/// Visual Studio's `cl`, with the environment that its "Developer Command Prompt" sets up.
#[cfg(windows)]
fn find_msvc() -> Option<Cc> {
    use std::os::windows::process::CommandExt;
    let cl = |env| Some(Cc { program: "cl".into(), msvc: true, env, stack: None });
    // Already inside such a prompt.
    if std::env::var_os("INCLUDE").is_some() && std::env::var_os("VCToolsInstallDir").is_some() {
        return cl(Vec::new());
    }
    let base = std::env::var("ProgramFiles(x86)").ok()?;
    let vswhere = Path::new(&base).join("Microsoft Visual Studio/Installer/vswhere.exe");
    let out = Command::new(vswhere)
        .args(["-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64"])
        .args(["-utf8", "-property", "installationPath"])
        .output()
        .ok()?;
    let root = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().to_string();
    let setup = Path::new(&root).join(r"VC\Auxiliary\Build\vcvars64.bat");
    if !setup.exists() {
        return None;
    }
    // `/u` makes `set` write UTF-16, so a path with any letters arrives whole.
    let out = Command::new("cmd")
        .raw_arg(format!("/d /u /c \"call \"{}\" >nul 2>&1 && set\"", setup.display()))
        .output()
        .ok()?;
    let units: Vec<u16> = out.stdout.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    let env: Vec<(String, String)> = String::from_utf16_lossy(&units)
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| ["PATH", "INCLUDE", "LIB", "LIBPATH"].contains(&k.to_uppercase().as_str()))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    // Windows looks for a program in this process's own PATH, so find `cl` in the new one.
    let path = env.iter().find(|(k, _)| k.eq_ignore_ascii_case("PATH"))?.1.clone();
    let program = std::env::split_paths(&path).map(|d| d.join("cl.exe")).find(|p| p.is_file())?;
    Some(Cc { program: program.to_string_lossy().into_owned(), msvc: true, env, stack: None })
}

#[cfg(not(windows))]
fn find_msvc() -> Option<Cc> {
    None
}

/// The C compiler in the package of CM: in the folder `cc`, next to this program.
fn packaged_cc() -> Option<Cc> {
    let program = std::env::current_exe().ok()?;
    let program = if cfg!(windows) { program } else { program.canonicalize().ok()? };
    let cc = program.parent()?.join("cc").join("bin").join(format!("clang{}", std::env::consts::EXE_SUFFIX));
    if cc.is_file() { Cc::gnu(&cc.to_string_lossy()) } else { None }
}

/// How to get a C compiler on this system.
fn cc_advice() -> &'static str {
    match std::env::consts::OS {
        "windows" => "use the package of CM that has one, or install LLVM, MinGW or the C++ tools of Visual Studio",
        "macos" => "run `xcode-select --install`",
        _ => "install `gcc` or `clang`: `sudo apt install gcc` on Debian and Ubuntu, `sudo dnf install gcc` on Fedora",
    }
}

/// Says whether programs can be built here, by building one.
fn doctor() -> ExitCode {
    println!("cm {}", env!("CARGO_PKG_VERSION"));
    let cc = match find_cc() {
        Ok(cc) => cc,
        Err(e) => {
            println!("C compiler: {e}\nTo get one: {}", cc_advice());
            return ExitCode::from(2);
        }
    };
    println!("C compiler: {}", cc.program);
    let test = || -> Result<String, String> {
        let program = compile("test.cm", "print(\"works\")", false, true).ok_or("CM cannot compile it")?;
        let dir = build_dir()?;
        let exe = cache::program_in(&dir);
        let out = build_c(&program, &[], false, &dir, &exe).and_then(|()| Command::new(&exe).output().map_err(|e| format!("it does not start: {e}")));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(String::from_utf8_lossy(&out?.stdout).trim().to_string())
    };
    match test() {
        Ok(text) if text == "works" => {
            println!("A test program: works\nCM is ready.");
            ExitCode::SUCCESS
        }
        Ok(text) => {
            println!("A test program: it printed `{text}` and not `works`");
            ExitCode::from(2)
        }
        Err(e) => {
            println!("A test program: {e}\nIf the C compiler does not work, get another one: {}", cc_advice());
            ExitCode::from(2)
        }
    }
}

fn find_cc() -> Result<Cc, String> {
    if let Ok(cc) = std::env::var("CM_CC") {
        let name = Path::new(cc.trim()).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name == "cl" {
            let found = find_msvc().ok_or("CM_CC is `cl`, but no Visual Studio with the C++ tools was found")?;
            return Ok(found);
        }
        if !cc.trim().is_empty() {
            return Cc::gnu(&cc).ok_or(format!("cannot run C compiler `{cc}`"));
        }
    }
    if let Some(cc) = packaged_cc() {
        return Ok(cc);
    }
    for cc in ["clang", "gcc", "cc"] {
        if let Some(found) = Cc::gnu(cc) {
            return Ok(found);
        }
    }
    if let Some(cc) = find_msvc() {
        return Ok(cc);
    }
    Err("no C compiler found, and CM compiles through C (`cm doctor` says how to get one)".into())
}

/// Runs the C compiler; the error is what it wrote.
fn run_cc(cc: &Cc, command: &mut Command) -> Result<(), String> {
    let output = command.output().map_err(|e| format!("cannot run C compiler `{}`: {e}", cc.program))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
}

fn build_c(program: &Compiled, folders: &[String], window: bool, dir: &Path, exe: &Path) -> Result<(), String> {
    let cc = find_cc()?;
    let c_file = dir.join("program.c");
    std::fs::write(&c_file, &program.c_code).map_err(|e| format!("cannot write generated C: {e}"))?;
    let start = || {
        let mut command = Command::new(&cc.program);
        command.envs(cc.env.iter().map(|(k, v)| (k, v)));
        command
    };
    // The program's own C files are compiled apart, with what their compiler does by default.
    let mut linked: Vec<std::ffi::OsString> = Vec::new();
    for (i, l) in program.links.iter().enumerate() {
        match l {
            Linked::Source(path) => {
                let object = dir.join(format!("linked{i}.{}", if cc.msvc { "obj" } else { "o" }));
                let mut command = start();
                if cc.msvc {
                    command.args(["/nologo", "/O2", "/utf-8", "/c"]).arg(path).arg(format!("/Fo{}", object.display()));
                } else {
                    command.args(["-O2", "-c", "-o"]).arg(&object).arg(path);
                }
                run_cc(&cc, &mut command).map_err(|e| format!("the C compiler `{}` cannot compile `{}`:\n{e}", cc.program, path.display()))?;
                linked.push(object.into());
            }
            Linked::File(path) => linked.push(path.into()),
            // Part of the C library there.
            Linked::Library(name) if cc.msvc && matches!(name.as_str(), "c" | "m" | "pthread") => {}
            Linked::Library(name) if cc.msvc => linked.push(format!("{name}.lib").into()),
            Linked::Library(name) => linked.push(format!("-l{name}").into()),
            Linked::Framework(name) => linked.extend(["-framework".into(), name.into()]),
        }
    }
    let mut command = start();
    if cc.msvc {
        command.args(["/nologo", "/std:c11", "/O2", "/w", "/utf-8"]).arg(&c_file);
        command.arg(format!("/Fo{}", dir.join("program.obj").display())).arg(format!("/Fe{}", exe.display()));
        // As much stack as Linux and macOS give.
        command.args(["/link", "/STACK:8388608"]).args(linked);
        if window {
            command.args(["/SUBSYSTEM:WINDOWS", "/ENTRY:mainCRTStartup"]);
        }
        if program.calls_c {
            // `printf` and its like are only inline code in the headers.
            command.arg("legacy_stdio_definitions.lib");
        }
        command.args(folders.iter().map(|f| format!("/LIBPATH:{f}")));
    } else {
        command.args(["-std=c11", "-O2", "-w", "-o"]).arg(exe).arg(&c_file).args(cc.stack);
        command.args(folders.iter().map(|f| format!("-L{f}"))).args(linked);
        if window && cfg!(windows) {
            // One that makes programs for the linker of Microsoft has its option for the stack too.
            let microsoft = cc.stack.is_some_and(|s| s.contains("/STACK"));
            command.arg(if microsoft { "-Wl,/SUBSYSTEM:WINDOWS,/ENTRY:mainCRTStartup" } else { "-mwindows" });
        }
        if !cfg!(windows) {
            command.args(["-lm", "-pthread", "-ldl"]); // on Windows they are part of the C library
        }
    }
    run_cc(&cc, &mut command).map_err(|e| {
        let why = if program.calls_c {
            "check the names in `@extern` and the libraries in `@link`; `-L` says where else to look for libraries"
        } else {
            "this is a bug in the CM compiler"
        };
        format!("the C compiler `{}` failed ({why}):\n{e}", cc.program)
    })
}
