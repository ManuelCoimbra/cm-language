//! `cm`: the CM command-line compiler (spec §14).

mod ahead;
mod android;
mod ast;
mod cache;
mod check;
mod codegen;
mod data;
mod diag;
mod fmt;
mod json;
mod lexer;
mod lsp;
mod maps;
mod packages;
mod parser;
mod parts;
mod pattern;
#[cfg(windows)]
mod pool;
mod sha256;
mod tree;
mod unfinished;
mod unused;
mod work;

use maps::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;

use ast::{Item, Module};
use diag::{Diagnostic, Diagnostics, SourceMap, Span};

#[cfg(windows)]
#[global_allocator]
static POOL: pool::Pool = pool::Pool;

const USAGE: &str = "\
CM 0.24 compiler

Usage:
  cm run <file.cm> [-- args...]     build and run (imported files are found automatically)
  cm build <file.cm> [-o <output>]  build a native executable
  cm check <file.cm>                check for errors only
  cm test <file.cm>... [-- words]   run the tests in the files, or in the files of a folder, and in what they import;
                                    with words, those that have one of them in the name
  cm fmt <file.cm>...               write the files, or those of a folder, in the usual form: how far lines are indented,
                                    and the spaces in them; with `--check`, only tell which are not in it
  cm add <address>[@1.2.0]          use a package: a Git repository or a folder; `--as <name>` to call it otherwise
  cm remove <name>                  use it no more
  cm update [<name>...]             go to newer versions of packages
  cm packages [--copy]              the packages that the program uses; with `--copy`, put them beside it, in `packages`
  cm emit-c <file.cm> [-o <out.c>]  write the generated C
  cm lsp                            tell an editor about errors as they are written (a language server)
  cm doctor                         check that CM can build programs here
  cm version

Options:
  --message-format=json   print diagnostics as JSON lines
  -o <path>               output path
  -L <folder>             look for the C libraries of `@link` here too (can be repeated)
  --quick                 build in less time, without making the program fast; a panic says which calls led to it,
                          as with `run` and `test`
  --debug                 like `--quick`, and a debugger can follow the program in its own lines
  --window                with `build`: a program for Windows that opens no console
  --lib                   with `build`: a shared library of the functions with `@export`, and its C header;
                          with `emit-c`: the C of such a library, and its header
  --android               with `build`: an app for Android (`notes.apk`), whose name, icon and permissions can be in
                          `notes.android.json`; with `--lib`, or with `-o <name>.so`, only its library

Environment:
  CM_CC     C compiler to use (default: the one that came with CM, or the first of clang, gcc, cc, and MSVC on
            Windows)
  CM_CACHE  folder for built programs and parts of programs, to use them again; empty to keep none
  ANDROID_HOME, ANDROID_NDK_HOME, JAVA_HOME
            what `--android` needs, if it is not in the usual places";

#[derive(Clone, Default)]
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
    /// Whether to make a library for C, and not a program.
    library: bool,
    /// Whether it is for Android, and not for this computer.
    android: bool,
    /// Whether the program is built fast, and not to be fast.
    quick: bool,
    /// Whether a debugger can follow the program. It is `quick` then too.
    debug: bool,
    /// Whether `cm fmt` only tells what it would do.
    check: bool,
    /// What the commands for packages were asked for.
    packages: packages::Asked,
    run_args: Vec<String>,
}

impl Options {
    /// The system that the program is for, as `@link` calls it.
    fn system(&self) -> &'static str {
        if self.android { "android" } else { std::env::consts::OS }
    }

    fn purpose(&self) -> codegen::Purpose {
        codegen::Purpose { library: self.library, calls: self.quick || matches!(self.command.as_str(), "run" | "test"), debug: self.debug }
    }
}

fn parse_args() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or_else(|| USAGE.to_string())?;
    let mut o = Options { command, ..Default::default() };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--" => {
                o.run_args = args.by_ref().collect();
            }
            "--message-format=json" => o.json = true,
            "--message-format=human" => o.json = false,
            "--window" => o.window = true,
            "--lib" => o.library = true,
            "--android" => o.android = true,
            "--quick" => o.quick = true,
            "--check" if o.command == "fmt" => o.check = true,
            "--debug" => (o.quick, o.debug) = (true, true),
            "--copy" if o.command == "packages" => o.packages.copy = true,
            "--as" if o.command == "add" => o.packages.other = Some(args.next().ok_or("`--as` needs a name")?),
            s if matches!(o.command.as_str(), "add" | "remove" | "update" | "packages") && !s.starts_with('-') => o.packages.names.push(s.to_string()),
            "-L" => o.library_folders.push(args.next().ok_or("`-L` needs a folder")?),
            "-o" => o.output = Some(args.next().ok_or("`-o` needs a path")?),
            s if s.starts_with('-') => return Err(format!("unknown option `{s}`\n\n{USAGE}")),
            s if matches!(o.command.as_str(), "test" | "fmt") && o.input.is_some() => o.more.push(s.to_string()),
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
    match std::thread::Builder::new().stack_size(work::STACK).spawn(command_line).map(|t| t.join()) {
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
            match read_source(path) {
                Ok(src) => print!("{}", show(path, &src)),
                Err(e) => {
                    eprintln!("error: {e}");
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
        "lsp" => lsp::serve(),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        "run" | "build" | "check" | "emit-c" | "parts" => match run_command(&opts) {
            Ok(code) => code,
            Err(msg) => {
                eprintln!("error: {msg}");
                ExitCode::from(2)
            }
        },
        "add" | "remove" | "update" | "packages" => {
            let command = match opts.command.as_str() {
                "add" => packages::add,
                "remove" => packages::remove,
                "update" => packages::update,
                _ => packages::list,
            };
            match command(&opts.packages) {
                Ok(()) => ExitCode::SUCCESS,
                Err((message, note)) => {
                    eprintln!("error: {message}");
                    if !note.is_empty() {
                        eprintln!("  = note: {note}");
                    }
                    ExitCode::from(1)
                }
            }
        }
        "fmt" => match format_files(&opts) {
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
                        StrPart::Expr(s, at, None) => writeln!(out, "  expression {at} {}", quoted(s)),
                        StrPart::Expr(s, at, Some(f)) => writeln!(out, "  expression {at} {} format {}", quoted(s), quoted(f)),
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
    let mut modules = load_all(&display, src.strip_prefix('\u{feff}').unwrap_or(src), std::env::consts::OS, &mut SourceMap::default(), &mut diags).0;
    let decls = check::decls::show(&mut modules, &mut diags);
    format!("file {path}\n{decls}{}", show_errors(&diags))
}

/// A checked program, for `cm checked`, in the same form as the checker written in CM: the whole
/// program with its types, or the errors in it.
fn show_checked(path: &str, src: &str) -> String {
    let mut diags = Diagnostics::default();
    let display = path.replace('\\', "/");
    let mut modules = load_all(&display, src.strip_prefix('\u{feff}').unwrap_or(src), std::env::consts::OS, &mut SourceMap::default(), &mut diags).0;
    let checked = check::check(&mut modules, &mut diags, true, false);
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
    /// A file with C code, and where its headers are.
    Source(PathBuf, Vec<PathBuf>),
    /// A library or an object file.
    File(PathBuf),
    Library(String),
    Framework(String),
}

/// Reads and parses the main file and every module it imports, directly or not.
struct Loader<'a> {
    /// The program and the packages that it uses. `import a.b` in the program reads `a/b.cm` in the folder of the main file.
    packages: Vec<packages::Package>,
    sm: &'a mut SourceMap,
    diags: &'a mut Diagnostics,
    /// The system that the program is for.
    system: &'static str,
    /// Parsed modules, each after the modules it imports; the main file comes last.
    done: Vec<Module>,
    seen: HashSet<String>,
    links: Vec<Linked>,
    ahead: ahead::Ahead,
}

impl Loader<'_> {
    /// `package` is where the file is in `packages`.
    fn load(&mut self, name: String, display: String, src: &str, package: usize) {
        self.seen.insert(name.clone());
        let base = self.sm.add(&display, src);
        let mut program = self.ahead.parse(&display, src, base, folder_of(&display), self.diags);
        self.links(&program, &display);
        for item in program.items.iter_mut() {
            let Item::Import(imp) = item else { continue };
            if imp.path[0] == "std" {
                let target = imp.path.join(".");
                if !self.seen.contains(&target) {
                    self.load_std(&target, imp.span);
                }
                continue;
            }
            let (of, target, file) = self.packages[package].module(package, &self.packages, &imp.path);
            if of == 0 && target == self.packages[0].main {
                // The main file is the module without a name.
                imp.path = vec![String::new()];
                continue;
            }
            let written = std::mem::replace(&mut imp.path, target.split('.').map(str::to_string).collect()).join(".");
            if self.seen.contains(&target) {
                continue;
            }
            let shown_path = format!("{}{file}", self.packages[of].folder);
            match self.ahead.text(&shown_path).map_or_else(|| lsp::read(Path::new(&shown_path)), Ok) {
                Ok(text) => {
                    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
                    self.load(target, shown_path, &text, of);
                }
                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                    self.seen.insert(target.clone());
                    self.diags.error_note(
                        imp.span,
                        format!("cannot read module `{written}`"),
                        format!("the file `{shown_path}` is not UTF-8 text"),
                    );
                }
                Err(_) => {
                    self.seen.insert(target.clone());
                    self.diags.error_note(
                        imp.span,
                        format!("cannot find module `{written}`"),
                        format!("looked for the file `{shown_path}`"),
                    );
                }
            }
        }
        self.done.push(Module { name, program, start: Span::new(base, base), prelude: false, package: package > 0 });
    }

    /// Takes note of what the file `display` links with. Its files are looked for from its own folder.
    fn links(&mut self, program: &ast::Program, display: &str) {
        let folder = folder_of(display);
        for l in &program.links {
            if !l.on.is_empty() && !l.on.iter().any(|on| on == self.system) {
                continue;
            }
            let ending = l.name.rsplit_once('.').map_or("", |(_, e)| e);
            let linked = if ending == "framework" {
                Linked::Framework(l.name.trim_end_matches(".framework").to_string())
            } else if matches!(ending, "c" | "o" | "obj" | "a" | "lib" | "so" | "dylib" | "dll") || l.name.contains('/') {
                let from_here = |name: &String| if Path::new(name).is_absolute() { name.clone() } else { format!("{folder}{name}") };
                let shown = from_here(&l.name);
                let path = PathBuf::from(&shown);
                let include: Vec<PathBuf> = l.include.iter().map(|i| from_here(i).into()).collect();
                if !path.is_file() {
                    self.diags.error_note(l.span, format!("cannot find the file `{}`", l.name), format!("looked for the file `{shown}`"));
                }
                if let Some(missing) = include.iter().find(|i| !i.is_dir()) {
                    self.diags.error(l.span, format!("there is no folder `{}` for `include`", missing.display()));
                }
                if ending == "c" { Linked::Source(path, include) } else { Linked::File(path) }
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
        self.done.last_mut().unwrap().name = "__main".to_string();
        self.seen.insert("__main".to_string());
        for item in self.done.iter_mut().flat_map(|m| m.program.items.iter_mut()) {
            if let Item::Import(i) = item {
                if i.path == [""] {
                    i.path[0] = "__main".to_string();
                }
            }
        }
        let main = self.done.last_mut().unwrap();
        main.program.items.retain(|i| !matches!(i, Item::Stmt(s) if !matches!(s, ast::Stmt::Bind { kind: ast::BindKind::Const, .. })));
        // The signs of ASCII could mean something in a string.
        let text = |s: &str| -> String {
            let chars = s.chars().map(|c| if c.is_ascii_alphanumeric() || !c.is_ascii() { c.to_string() } else { format!("\\u{{{:02x}}}", c as u32) });
            format!("\"{}\"", chars.collect::<String>())
        };
        let (mut imports, mut tests) = (String::from("import std.testing\n"), Vec::new());
        for (i, m) in self.done.iter().enumerate().filter(|(_, m)| !m.prelude && !m.package) {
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
            self.load(String::new(), "<tests>".to_string(), &src, 0);
        }
        tests.len()
    }

    fn load_built_in(&mut self, name: &str, src: &str) {
        let shown = if name.is_empty() { "<prelude>".to_string() } else { format!("<{name}>") };
        let base = self.sm.add(&shown, src);
        let program = self.ahead.parse(&shown, src, base, "", self.diags);
        for item in &program.items {
            let Item::Import(imp) = item else { continue };
            let target = imp.path.join(".");
            if !self.seen.contains(&target) {
                self.load_std(&target, imp.span);
            }
        }
        self.done.push(Module { name: name.to_string(), program, start: Span::new(base, base), prelude: true, package: false });
    }
}

/// CM source of the prelude, compiled into every program.
const PRELUDE: &str = include_str!("prelude.cm");

/// The modules that come with the language, loaded when a program imports them.
const STD: &[(&str, &str)] = &[
    ("std.bidi", include_str!("std/bidi.cm")),
    ("std.c", include_str!("std/c.cm")),
    ("std.deflate", include_str!("std/deflate.cm")),
    ("std.dialog", include_str!("std/dialog.cm")),
    ("std.emoji", include_str!("std/emoji.cm")),
    ("std.env", include_str!("std/env.cm")),
    ("std.files", include_str!("std/files.cm")),
    ("std.font", include_str!("std/font.cm")),
    ("std.gui", include_str!("std/gui.cm")),
    ("std.image", include_str!("std/image.cm")),
    ("std.io", include_str!("std/io.cm")),
    ("std.json", include_str!("std/json.cm")),
    ("std.math", include_str!("std/math.cm")),
    ("std.net", include_str!("std/net.cm")),
    ("std.path", include_str!("std/path.cm")),
    ("std.process", include_str!("std/process.cm")),
    ("std.regex", include_str!("std/regex.cm")),
    ("std.resource", include_str!("std/resource.cm")),
    ("std.shape", include_str!("std/shape.cm")),
    ("std.svg", include_str!("std/svg.cm")),
    ("std.testing", include_str!("std/testing.cm")),
    ("std.thread", include_str!("std/thread.cm")),
    ("std.time", include_str!("std/time.cm")),
    ("std.toml", include_str!("std/toml.cm")),
    ("std.window", include_str!("std/window.cm")),
];

/// The modules of a program, with the main file last, and what they link with.
fn load_all(path: &str, src: &str, system: &'static str, sm: &mut SourceMap, diags: &mut Diagnostics) -> (Vec<Module>, Vec<Linked>) {
    let loader = load_program(path, src, system, sm, diags);
    (loader.done, loader.links)
}

fn load_program<'a>(path: &str, src: &str, system: &'static str, sm: &'a mut SourceMap, diags: &'a mut Diagnostics) -> Loader<'a> {
    let main = Path::new(path).file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let packages = packages::find(folder_of(path), &main, sm, diags);
    let mut loader = Loader {
        ahead: ahead::Ahead::new(path, src, &packages, sm.end()),
        packages,
        sm,
        diags,
        system,
        done: Vec::new(),
        seen: HashSet::default(),
        links: Vec::new(),
    };
    loader.load_prelude();
    loader.load(String::new(), path.to_string(), src, 0);
    loader
}

/// The C code of a program and what else it is made of.
struct Compiled {
    c_code: parts::Code,
    links: Vec<Linked>,
    /// Whether the program itself calls C, so a mistake there can make the C compiler fail.
    calls_c: bool,
}

/// Front end: returns generated C, or prints diagnostics and returns None.
fn compile(path: &str, src: &str, system: &'static str, show: Show, need_entry: bool, purpose: codegen::Purpose) -> Option<Compiled> {
    let mut sm = SourceMap::default();
    let mut diags = Diagnostics::default();
    let (modules, links) = load_all(path, src, system, &mut sm, &mut diags);
    compile_modules(modules, links, &sm, diags, show, need_entry, purpose)
}

/// How errors are shown, and whether warnings are.
#[derive(Clone, Copy, Default)]
struct Show {
    json: bool,
    warnings: bool,
}

/// Shows errors or warnings, in the order of the source.
fn tell(items: Vec<Diagnostic>, sm: &SourceMap, json: bool) {
    let items = diag::sorted(items);
    for d in &items {
        if json {
            println!("{}", sm.render_json(d));
        } else {
            eprint!("{}", sm.render(d));
        }
    }
    if let (Some(d), false) = (items.first(), json) {
        eprintln!("{} {}{} found", items.len(), d.severity(), if items.len() == 1 { "" } else { "s" });
    }
}

fn compile_modules(mut modules: Vec<Module>, links: Vec<Linked>, sm: &SourceMap, mut diags: Diagnostics, show: Show, need_entry: bool, purpose: codegen::Purpose) -> Option<Compiled> {
    // Without its packages a program has many errors that say nothing.
    let of_packages: Vec<Diagnostic> = diags.items.iter().filter(|d| sm.path_at(d.span.lo).ends_with("cm.toml")).cloned().collect();
    if !of_packages.is_empty() {
        tell(of_packages, sm, show.json);
        return None;
    }
    let checked = if show.warnings {
        check::check_looking(&mut modules, &mut diags, need_entry, purpose.library, None, sm.places_of("Self").into_iter().collect())
    } else {
        check::check(&mut modules, &mut diags, need_entry, purpose.library)
    };
    if diags.has_errors() {
        tell(diags.items, sm, show.json);
        return None;
    }
    if let Some(look) = &checked.look {
        tell(unused::find(&modules, look, sm), sm, show.json);
    }
    let calls_c = modules.iter().any(|m| !m.prelude && m.program.items.iter().any(|i| matches!(i, Item::Fn(f) if f.external.is_some())));
    // `check` does not ask for the C.
    let c_code = if need_entry { codegen::generate(&modules, &checked, sm, file_stem(sm.path_at(modules.last().unwrap().start.lo)), purpose) } else { parts::Code::default() };
    // The program ends soon, and giving back millions of small pieces of memory takes time.
    std::mem::forget((modules, checked));
    Some(Compiled { c_code, links, calls_c })
}

fn read_source(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| {
        let why = if e.kind() == std::io::ErrorKind::InvalidData { "it is not UTF-8 text".to_string() } else { e.to_string() };
        let why = why.split(" (os error").next().unwrap_or_default();
        format!("cannot read `{path}`: {why}")
    })
}

fn run_command(opts: &Options) -> Result<ExitCode, String> {
    let input = opts.input.as_deref().ok_or_else(|| format!("missing input file\n\n{USAGE}"))?;
    let src = read_source(input)?;
    let src = src.strip_prefix('\u{feff}').unwrap_or(&src).to_string();
    let display = input.replace('\\', "/");

    if opts.library && opts.command == "run" {
        return Err("a library does not run: use `--lib` with `build`, `emit-c` or `check`".into());
    }
    if opts.android && opts.command == "run" {
        return Err(ONLY_BUILT.into());
    }
    let need_entry = opts.command != "check";
    let show = Show { json: opts.json, warnings: matches!(opts.command.as_str(), "check" | "build") };
    let Some(program) = compile(&display, &src, opts.system(), show, need_entry, opts.purpose()) else {
        return Ok(ExitCode::from(1));
    };

    match opts.command.as_str() {
        "check" => Ok(ExitCode::SUCCESS),
        "emit-c" => {
            let out = opts.output.clone().unwrap_or_else(|| with_ext(input, "c"));
            std::fs::write(&out, program.c_code.whole()).map_err(|e| format!("cannot write `{out}`: {e}"))?;
            write_header(&program, opts, input, &out)?;
            Ok(ExitCode::SUCCESS)
        }
        // For the tests: each part in a file of the folder.
        "parts" => {
            let out = opts.output.clone().unwrap_or_else(|| ".".into());
            for (i, text) in program.c_code.parts().iter().enumerate() {
                std::fs::write(format!("{out}/part{i}.c"), text).map_err(|e| format!("cannot write into `{out}`: {e}"))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        "build" if opts.android => {
            let dir = build_dir()?;
            let built = build_android(&program, opts, input, &dir);
            let _ = std::fs::remove_dir_all(&dir);
            built?;
            Ok(ExitCode::SUCCESS)
        }
        "build" => {
            let exe = opts.output.clone().unwrap_or_else(|| if opts.library { default_library(input) } else { default_exe(input) });
            let dir = build_dir()?;
            let built = find_cc().and_then(|cc| build_c(&program, opts, &cc, &dir, Path::new(&exe)));
            let _ = std::fs::remove_dir_all(&dir);
            built?;
            write_header(&program, opts, input, &exe)?;
            Ok(ExitCode::SUCCESS)
        }
        "run" => Ok(ExitCode::from(run_program(&program, opts)?)),
        _ => unreachable!(),
    }
}

/// `cm build --android`. `dir` is a folder for the files of the build.
fn build_android(program: &Compiled, opts: &Options, input: &str, dir: &Path) -> Result<(), String> {
    let app = android::App::read(input)?;
    let window = opts.library || program.c_code.window;
    if !window {
        return Err(format!("an app for Android needs a window, and `{input}` has none: it uses neither `std.gui` nor `std.window`"));
    }
    let only_library = opts.library || opts.output.as_ref().is_some_and(|o| o.ends_with(".so"));
    let (ndk, sdk) = android::find_tools(!only_library)?;
    let Some(sdk) = sdk else {
        let library = Path::new(input).with_file_name(format!("lib{}.so", file_stem(input))).to_string_lossy().into_owned();
        let library = opts.output.clone().unwrap_or(library);
        build_c(program, opts, &android::compiler(&ndk, app.abi()?)?, dir, Path::new(&library))?;
        return write_header(program, opts, input, &library);
    };
    if program.c_code.program.contains("cm_f___sys_socket(") {
        app.check_network();
    }
    let mut libraries = Vec::new();
    for abi in &app.abis {
        let library = dir.join(abi).join("libmain.so");
        std::fs::create_dir_all(dir.join(abi)).map_err(|e| format!("cannot create build folder: {e}"))?;
        build_c(program, opts, &android::compiler(&ndk, abi)?, dir, &library)?;
        libraries.push((format!("lib/{abi}/libmain.so"), library));
        // Those that it needs when it runs have to be in the package too.
        for l in &program.links {
            match l {
                Linked::File(path) if path.extension().is_some_and(|e| e == "so") => {
                    libraries.push((format!("lib/{abi}/{}", path.file_name().unwrap_or_default().to_string_lossy()), path.clone()));
                }
                _ => {}
            }
        }
    }
    app.pack(&sdk, dir, libraries, Path::new(&opts.output.clone().unwrap_or_else(|| with_ext(input, "apk"))))
}

/// Writes the C header of a library next to `out`, with the name of the source file.
fn write_header(program: &Compiled, opts: &Options, input: &str, out: &str) -> Result<(), String> {
    if !opts.library {
        return Ok(());
    }
    let header = Path::new(out).with_file_name(format!("{}.h", file_stem(input)));
    std::fs::write(&header, &program.c_code.header).map_err(|e| format!("cannot write `{}`: {e}", header.display()))
}

const ONLY_BUILT: &str = "a program for Android does not run here: use `--android` with `build`, `emit-c` or `check`";

/// Builds and runs a program, and gives its exit code.
fn run_program(program: &Compiled, opts: &Options) -> Result<u8, String> {
    let (exe, temporary) = built_program(program, opts)?;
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

/// The `.cm` files in a folder and in those inside it, but not in hidden ones or in copies of packages.
fn all_files(folder: &Path, found: &mut Vec<String>) -> Result<(), String> {
    let list = std::fs::read_dir(folder).map_err(|e| format!("cannot read `{}`: {e}", folder.display()))?;
    let mut paths: Vec<PathBuf> = list.flatten().filter(|f| !f.file_name().to_string_lossy().starts_with('.')).map(|f| f.path()).collect();
    paths.sort();
    for path in paths {
        // A link could lead back here.
        if path.is_dir() {
            if !path.is_symlink() && !path.join(".commit").exists() {
                all_files(&path, found)?;
            }
        } else if path.extension().is_some_and(|e| e == "cm") && path.is_file() {
            found.push(path.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// `cm fmt`. A file with errors stays as it is.
fn format_files(opts: &Options) -> Result<ExitCode, String> {
    if opts.input.is_none() {
        return Err(format!("missing input file\n\n{USAGE}"));
    }
    let mut files = Vec::new();
    for path in opts.input.iter().chain(&opts.more) {
        if Path::new(path).is_dir() {
            all_files(Path::new(path), &mut files)?;
        } else {
            files.push(path.replace('\\', "/"));
        }
    }
    let mut result = 0;
    for path in files {
        let text = read_source(&path)?;
        let src = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let (mut sm, mut diags) = (SourceMap::default(), Diagnostics::default());
        let base = sm.add(&path, src);
        let Some(new) = fmt::format(src, base, &mut diags, folder_of(&path)) else {
            tell(diags.items, &sm, opts.json);
            result = 1;
            continue;
        };
        if new == src {
            continue;
        }
        if opts.check {
            println!("{path}");
            result = 1;
        } else {
            let mark = &text[..text.len() - src.len()];
            std::fs::write(&path, format!("{mark}{new}")).map_err(|e| format!("cannot write `{path}`: {e}"))?;
        }
    }
    Ok(ExitCode::from(result))
}

/// `cm test`. Each file is a program of its own, and the tests of a module that several of them import run
/// with the first one.
fn run_tests(opts: &Options) -> Result<ExitCode, String> {
    if opts.input.is_none() {
        return Err(format!("missing input file\n\n{USAGE}"));
    }
    if opts.android {
        return Err(ONLY_BUILT.into());
    }
    let (mut result, mut any, mut tested) = (0, false, HashSet::default());
    for input in test_files(opts)? {
        let src = read_source(&input)?;
        let src = src.strip_prefix('\u{feff}').unwrap_or(&src);
        let display = input.replace('\\', "/");
        // First the program as it is written, for the errors in it.
        let (mut sm, mut diags) = (SourceMap::default(), Diagnostics::default());
        let (modules, links) = load_all(&display, src, opts.system(), &mut sm, &mut diags);
        if compile_modules(modules, links, &sm, diags, Show { json: opts.json, warnings: false }, false, codegen::Purpose::default()).is_none() {
            result = 1;
            continue;
        }
        let (mut sm, mut diags) = (SourceMap::default(), Diagnostics::default());
        let mut loader = load_program(&display, src, opts.system(), &mut sm, &mut diags);
        if loader.make_tests(&display, &mut tested) == 0 {
            continue;
        }
        any = true;
        let (modules, links) = (loader.done, loader.links);
        match compile_modules(modules, links, &sm, diags, Show { json: opts.json, warnings: false }, true, opts.purpose()) {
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
fn built_program(program: &Compiled, opts: &Options) -> Result<(PathBuf, Option<PathBuf>), String> {
    // A linked file can change, and so can what it includes: such a program is built every time.
    let files = program.links.iter().any(|l| matches!(l, Linked::Source(..) | Linked::File(_)));
    let cache = if files { None } else { cache::Cache::open(&program.c_code.whole(), &opts.library_folders, if opts.debug { " debug" } else if opts.quick { " quick" } else { "" }) };
    if let Some(exe) = cache.as_ref().and_then(|c| c.find()) {
        return Ok((exe, None));
    }
    let dir = match cache.as_ref().and_then(|c| c.build_folder()) {
        Some(dir) => dir,
        None => build_dir()?,
    };
    let options = Options { window: false, ..opts.clone() };
    if let Err(e) = find_cc().and_then(|cc| build_c(program, &options, &cc, &dir, &cache::program_in(&dir))) {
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

/// The name of a file without its folder and its ending.
fn file_stem(path: &str) -> &str {
    Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("")
}

fn default_library(input: &str) -> String {
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    Path::new(input).with_file_name(format!("{DLL_PREFIX}{}{DLL_SUFFIX}", file_stem(input))).to_string_lossy().into_owned()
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
    /// What it says it is. Two compilers do not make the same objects.
    version: String,
    /// Whether it takes the options of Microsoft's `cl`.
    msvc: bool,
    /// What it makes programs for, if that is Android.
    target: Option<&'static str>,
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
        out.status.success().then(|| Cc { program: program.to_string(), version: String::from_utf8_lossy(&out.stdout).into_owned(), msvc: false, target: None, env: Vec::new(), stack })
    }
}

/// Visual Studio's `cl`, with the environment that its "Developer Command Prompt" sets up.
#[cfg(windows)]
fn find_msvc() -> Option<Cc> {
    use std::os::windows::process::CommandExt;
    let version = std::env::var("VCToolsInstallDir").unwrap_or_default();
    let cl = |env| Some(Cc { program: "cl".into(), version, msvc: true, target: None, env, stack: None });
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
    Some(Cc { program: program.to_string_lossy().into_owned(), version: String::new(), msvc: true, target: None, env, stack: None })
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
        let program = compile("test.cm", "print(\"works\")", std::env::consts::OS, Show::default(), true, codegen::Purpose::default()).ok_or("CM cannot compile it")?;
        let dir = build_dir()?;
        let exe = cache::program_in(&dir);
        let out = build_c(&program, &Options::default(), &cc, &dir, &exe).and_then(|()| Command::new(&exe).output().map_err(|e| format!("it does not start: {e}")));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(String::from_utf8_lossy(&out?.stdout).trim().to_string())
    };
    match test() {
        Ok(text) if text == "works" => {
            println!("A test program: works\nCM is ready.\n{}", android::state());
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

/// A run of the C compiler that makes the object `object`.
struct Job {
    command: Command,
    object: PathBuf,
    made: PathBuf,
    /// The file of the user that it is made from. `None` for what CM wrote.
    from: Option<PathBuf>,
}

/// Does the jobs, as many at the same time as the computer has processors.
fn do_jobs(cc: &Cc, jobs: Vec<Job>, calls_c: bool) -> Result<(), String> {
    let count = std::thread::available_parallelism().map_or(1, |n| n.get()).min(jobs.len());
    let (jobs, errors) = (Mutex::new(jobs.into_iter()), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..count {
            s.spawn(|| loop {
                let Some(mut job) = jobs.lock().unwrap().next() else { return };
                let done = run_cc(cc, &mut job.command).map_err(|e| match &job.from {
                    Some(path) => format!("the C compiler `{}` cannot compile `{}`:\n{e}", cc.program, path.display()),
                    None => cc_failed(cc, calls_c, &e),
                });
                if let Err(e) = done.and_then(|()| cache::keep_object(&job.made, &job.object)) {
                    errors.lock().unwrap().push(e);
                    // The others would only take time.
                    jobs.lock().unwrap().by_ref().for_each(drop);
                }
            });
        }
    });
    errors.into_inner().unwrap().into_iter().next().map_or(Ok(()), Err)
}

fn cc_failed(cc: &Cc, calls_c: bool, e: &str) -> String {
    let why = if calls_c {
        "check the names in `@extern` and the libraries in `@link`; `-L` says where else to look for libraries"
    } else {
        "this is a bug in the CM compiler"
    };
    format!("the C compiler `{}` failed ({why}):\n{e}", cc.program)
}

/// The C file `path` and all the files of the program that it includes, with what is in them, for the
/// name of its object. `None` if they cannot all be known.
fn included(path: &Path, folders: &[PathBuf]) -> Option<Vec<u8>> {
    let (mut found, mut next, mut all) = (HashSet::from_iter([path.to_path_buf()]), vec![path.to_path_buf()], Vec::new());
    while let Some(file) = next.pop() {
        let text = std::fs::read(&file).ok()?;
        all.extend_from_slice(file.as_os_str().as_encoded_bytes());
        all.push(0);
        for line in text.split(|b| *b == b'\n') {
            let line = String::from_utf8_lossy(line);
            let Some(rest) = line.trim_start().strip_prefix('#').and_then(|l| l.trim_start().strip_prefix("include")) else { continue };
            let rest = rest.trim_start();
            let (end, from) = match rest.chars().next() {
                Some('"') => ('"', file.parent()),
                Some('<') => ('>', None),
                // A macro has the name.
                _ => return None,
            };
            let name = &rest[1..1 + rest[1..].find(end)?];
            // What is in none of these folders belongs to the C compiler.
            let file = from.into_iter().chain(folders.iter().map(PathBuf::as_path)).map(|f| f.join(name)).find(|f| f.is_file());
            next.extend(file.filter(|f| found.insert(f.clone())));
        }
        all.extend_from_slice(&text);
        all.push(0);
    }
    Some(all)
}

fn build_c(program: &Compiled, opts: &Options, cc: &Cc, dir: &Path, exe: &Path) -> Result<(), String> {
    let windows = cfg!(windows) && cc.target.is_none();
    let full = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    // The linker gets the objects by their names in this folder: a big program has many, and the line of a
    // command has an end.
    let kept = cache::objects();
    let folder = kept.clone().unwrap_or_else(|| full(dir));
    let start = || {
        let mut command = Command::new(&cc.program);
        command.envs(cc.env.iter().map(|(k, v)| (k, v))).current_dir(&folder);
        command
    };
    let level = match (cc.msvc, opts.quick) {
        (true, true) => "/Od",
        (true, false) => "/O2",
        (false, true) => "-O0",
        (false, false) => "-O2",
    };
    let mut jobs: Vec<Job> = Vec::new();
    let mut add = |options: &[String], text: Option<&[u8]>, source: &Path, from: Option<PathBuf>| {
        let name = match text {
            Some(text) => cache::object_name(&[cc.program.as_bytes(), cc.version.as_bytes(), options.join(" ").as_bytes(), text]),
            None => format!("new-{}-{}.o", std::process::id(), jobs.len()),
        };
        let object = folder.join(&name);
        // The same object twice: two files with the same text.
        if (text.is_none() || !cache::has_object(&object)) && !jobs.iter().any(|j| j.object == object) {
            let made = cache::new_object(&object);
            let mut command = start();
            command.args(options);
            if cc.msvc {
                command.arg(format!("/Fo{}", made.display())).arg("/c").arg(source);
            } else {
                command.args(["-c", "-o"]).arg(&made).arg(source);
            }
            jobs.push(Job { command, object, made, from });
            return (name, true);
        }
        (name, false)
    };
    // In a library only the functions for C can be seen from outside, and a panic can go back over its functions.
    // An app is a library too, and has marked what Android calls.
    let shared: &[&str] = match (opts.library, cc.target) {
        (true, _) if !cc.msvc && !windows => &["-fPIC", "-fvisibility=hidden", "-fexceptions"],
        (_, Some(_)) => &["-fPIC", "-fvisibility=hidden"],
        _ => &[],
    };
    let target = cc.target.map(|t| format!("--target={t}"));
    let words = |w: &[&str]| w.iter().chain(shared).map(|w| w.to_string()).chain(target.clone()).collect::<Vec<String>>();
    let mut objects: Vec<String> = Vec::new();
    let mut linked: Vec<std::ffi::OsString> = Vec::new();
    let mut passing: Vec<String> = Vec::new();
    for l in &program.links {
        match l {
            // The program's own C files are compiled with what their compiler does by default.
            Linked::Source(path, include) => {
                let (path, include): (PathBuf, Vec<PathBuf>) = (full(path), include.iter().map(|i| full(i)).collect());
                let mut options = words(if cc.msvc { &["/nologo", "/std:c11", "/O2", "/utf-8"] } else { &["-O2"] });
                options.extend(include.iter().map(|i| format!("{}{}", if cc.msvc { "/I" } else { "-I" }, i.display())));
                let text = kept.as_ref().and_then(|_| included(&path, &include));
                let (name, _) = add(&options, text.as_deref(), &path, Some(path.clone()));
                if text.is_none() {
                    passing.push(name.clone());
                }
                objects.push(name);
            }
            Linked::File(path) => linked.push(full(path).into()),
            // Part of the C library there.
            Linked::Library(name) if cc.msvc && matches!(name.as_str(), "c" | "m" | "pthread") => {}
            Linked::Library(name) if cc.msvc => linked.push(format!("{name}.lib").into()),
            Linked::Library(name) => linked.push(format!("-l{name}").into()),
            Linked::Framework(name) => linked.extend(["-framework".into(), name.into()]),
        }
    }
    let parts = program.c_code.parts();
    let mut options = if cc.msvc { words(&["/nologo", "/std:c11", level, "/w", "/utf-8"]) } else { words(&["-std=c11", level, "-w"]) };
    if opts.debug {
        options.push(if cc.msvc { "/Z7" } else { "-g" }.into());
    }
    for (i, text) in parts.iter().enumerate() {
        let file = full(&dir.join(format!("program{i}.c")));
        // A small program has one part, and it is kept as a program.
        let (name, new) = add(&options, (parts.len() > 1).then_some(text.as_bytes()), &file, None);
        if parts.len() == 1 {
            passing.push(name.clone());
        }
        if new {
            std::fs::write(&file, text).map_err(|e| format!("cannot write generated C: {e}"))?;
        }
        objects.push(name);
    }
    if objects.len() > 200 {
        // Too many for the line of a command. Their names are only letters and digits.
        let list = full(&dir.join("objects"));
        std::fs::write(&list, objects.join("\n")).map_err(|e| format!("cannot write `{}`: {e}", list.display()))?;
        objects = vec![format!("@{}", list.display())];
    }
    let passing: Vec<PathBuf> = passing.iter().map(|n| folder.join(n)).collect();
    let built = do_jobs(cc, jobs, program.calls_c).and_then(|()| {
        let mut command = start();
        let folders: Vec<PathBuf> = opts.library_folders.iter().map(|f| full(Path::new(f))).collect();
        if cc.msvc {
            command.arg("/nologo").args(&objects).arg(format!("/Fe{}", full(exe).display()));
            if opts.library {
                command.arg("/LD").arg("/link").args(&linked);
            } else {
                // As much stack as Linux and macOS give.
                command.args(["/link", "/STACK:8388608"]).args(&linked);
            }
            if opts.debug {
                command.arg("/DEBUG");
            }
            if opts.window && !opts.library {
                command.args(["/SUBSYSTEM:WINDOWS", "/ENTRY:mainCRTStartup"]);
            }
            if program.calls_c {
                // `printf` and its like are only inline code in the headers.
                command.arg("legacy_stdio_definitions.lib");
            }
            command.args(folders.iter().map(|f| format!("/LIBPATH:{}", f.display())));
        } else {
            command.arg("-o").arg(full(exe)).args(&objects);
            if opts.debug {
                command.arg("-g");
            }
            if let Some(target) = &target {
                // The biggest pages of memory that a phone can have are of 16 KB.
                command.args([target, "-shared", "-Wl,-z,max-page-size=16384"]);
                command.arg(format!("-Wl,-soname,{}", exe.file_name().unwrap_or_default().to_string_lossy()));
                if !opts.quick {
                    command.arg("-s"); // without the names that only a debugger reads
                }
            } else if opts.library {
                command.arg("-shared");
                if cfg!(target_os = "macos") {
                    // Where programs look for it, whatever folder it is made in.
                    command.arg(format!("-Wl,-install_name,@rpath/{}", exe.file_name().unwrap_or_default().to_string_lossy()));
                }
            } else {
                command.args(cc.stack);
            }
            command.args(folders.iter().map(|f| format!("-L{}", f.display()))).args(&linked);
            // A library can be much larger than what the program uses of it. The linker of Microsoft leaves the rest out by itself.
            if !program.links.is_empty() && !cc.stack.is_some_and(|s| s.contains("/STACK")) {
                command.arg(if cfg!(target_os = "macos") && target.is_none() { "-Wl,-dead_strip" } else { "-Wl,--gc-sections" });
            }
            if opts.window && !opts.library && windows {
                // One that makes programs for the linker of Microsoft has its option for the stack too.
                let microsoft = cc.stack.is_some_and(|s| s.contains("/STACK"));
                command.arg(if microsoft { "-Wl,/SUBSYSTEM:WINDOWS,/ENTRY:mainCRTStartup" } else { "-mwindows" });
            }
            if !windows {
                command.args(["-lm", "-ldl"]); // on Windows they are part of the C library
                if cc.target.is_none() {
                    command.arg("-pthread");
                }
            }
        }
        run_cc(cc, &mut command).map_err(|e| cc_failed(cc, program.calls_c, &e))
    });
    if opts.debug && cfg!(target_os = "macos") && cc.target.is_none() && built.is_ok() {
        // There the lines stay in the objects, and this puts them next to the program.
        let _ = Command::new("dsymutil").arg(full(exe)).stderr(Stdio::null()).status();
    }
    passing.iter().for_each(|p| drop(std::fs::remove_file(p)));
    if let Some(kept) = kept.filter(|_| built.is_ok()) {
        cache::clean_objects(&kept);
    }
    built
}
