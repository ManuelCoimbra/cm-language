//! `cm`: the CM command-line compiler (spec §14).

mod ast;
mod check;
mod codegen;
mod diag;
mod lexer;
mod parser;
mod pattern;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use ast::{Item, Module};
use diag::{Diagnostics, SourceMap, Span};

const USAGE: &str = "\
CM 0.6 compiler

Usage:
  cm run <file.cm> [-- args...]     build and run (imported files are found automatically)
  cm build <file.cm> [-o <output>]  build a native executable
  cm check <file.cm>                check for errors only
  cm emit-c <file.cm> [-o <out.c>]  write the generated C
  cm version

Options:
  --message-format=json   print diagnostics as JSON lines
  -o <path>               output path

Environment:
  CM_CC   C compiler to use (default: first of clang, gcc, cc)";

struct Options {
    command: String,
    input: Option<String>,
    output: Option<String>,
    json: bool,
    run_args: Vec<String>,
}

fn parse_args() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or_else(|| USAGE.to_string())?;
    let mut o = Options { command, input: None, output: None, json: false, run_args: Vec::new() };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--" => {
                o.run_args = args.by_ref().collect();
            }
            "--message-format=json" => o.json = true,
            "--message-format=human" => o.json = false,
            "-o" => o.output = Some(args.next().ok_or("`-o` needs a path")?),
            s if s.starts_with('-') => return Err(format!("unknown option `{s}`\n\n{USAGE}")),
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

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    match opts.command.as_str() {
        "version" | "--version" | "-V" => {
            println!("cm {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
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
        other => {
            eprintln!("unknown command `{other}`\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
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
}

impl Loader<'_> {
    fn load(&mut self, name: String, display: String, src: &str) {
        self.stack.push(name.clone());
        self.seen.insert(name.clone());
        let base = self.sm.add(&display, src);
        let tokens = lexer::lex(src, base, self.diags);
        let program = parser::parse(tokens, self.diags);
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

    /// Parses the built-in prelude. It is the first module, keyed like the main file (its items
    /// have bare names), and the checker makes its items visible everywhere.
    fn load_prelude(&mut self) {
        let src = PRELUDE;
        let base = self.sm.add("<prelude>", src);
        let tokens = lexer::lex(src, base, self.diags);
        let program = parser::parse(tokens, self.diags);
        self.done.push(Module { name: String::new(), program, start: Span::new(base, base), prelude: true });
    }
}

/// CM source of the prelude, compiled into every program.
const PRELUDE: &str = include_str!("prelude.cm");

/// Front end: returns generated C, or prints diagnostics and returns None.
fn compile(path: &str, src: &str, json: bool, need_entry: bool) -> Option<String> {
    let mut sm = SourceMap::default();
    let mut diags = Diagnostics::default();
    let root = Path::new(path).parent().map(Path::to_path_buf).unwrap_or_default();
    let display_root = match path.rfind('/') {
        Some(i) => path[..=i].to_string(),
        None => String::new(),
    };
    let mut loader = Loader {
        root,
        display_root,
        sm: &mut sm,
        diags: &mut diags,
        done: Vec::new(),
        seen: HashSet::new(),
        stack: Vec::new(),
    };
    loader.load_prelude();
    loader.load(String::new(), path.to_string(), src);
    let mut modules = loader.done;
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
    Some(codegen::generate(&modules, &checked, &sm))
}

fn run_command(opts: &Options) -> Result<ExitCode, String> {
    let input = opts.input.as_deref().ok_or_else(|| format!("missing input file\n\n{USAGE}"))?;
    let src = std::fs::read_to_string(input).map_err(|e| format!("cannot read `{input}`: {e}"))?;
    let src = src.strip_prefix('\u{feff}').unwrap_or(&src).to_string();
    let display = input.replace('\\', "/");

    let need_entry = opts.command != "check";
    let Some(c_code) = compile(&display, &src, opts.json, need_entry) else {
        return Ok(ExitCode::from(1));
    };

    match opts.command.as_str() {
        "check" => Ok(ExitCode::SUCCESS),
        "emit-c" => {
            let out = opts.output.clone().unwrap_or_else(|| with_ext(input, "c"));
            std::fs::write(&out, c_code).map_err(|e| format!("cannot write `{out}`: {e}"))?;
            Ok(ExitCode::SUCCESS)
        }
        "build" => {
            let exe = opts.output.clone().unwrap_or_else(|| default_exe(input));
            let dir = build_dir()?;
            build_c(&c_code, &dir, Path::new(&exe))?;
            let _ = std::fs::remove_dir_all(&dir);
            Ok(ExitCode::SUCCESS)
        }
        "run" => {
            let dir = build_dir()?;
            let exe = dir.join(format!("program{}", std::env::consts::EXE_SUFFIX));
            build_c(&c_code, &dir, &exe)?;
            let status = Command::new(&exe)
                .args(&opts.run_args)
                .stdin(Stdio::inherit())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit())
                .status()
                .map_err(|e| format!("cannot start the program: {e}"));
            let _ = std::fs::remove_dir_all(&dir);
            let code = status?.code().unwrap_or(1);
            Ok(ExitCode::from((code & 0xff) as u8))
        }
        _ => unreachable!(),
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

fn find_cc() -> Result<String, String> {
    if let Ok(cc) = std::env::var("CM_CC") {
        if !cc.trim().is_empty() {
            return Ok(cc);
        }
    }
    for cc in ["clang", "gcc", "cc"] {
        let ok = Command::new(cc)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Ok(cc.to_string());
        }
    }
    Err("no C compiler found: install clang or gcc, or set CM_CC (CM compiles through C)".into())
}

fn build_c(c_code: &str, dir: &Path, exe: &Path) -> Result<(), String> {
    let cc = find_cc()?;
    let c_file = dir.join("program.c");
    std::fs::write(&c_file, c_code).map_err(|e| format!("cannot write generated C: {e}"))?;
    let output = Command::new(&cc)
        .arg("-std=c11")
        .arg("-O2")
        .arg("-w")
        .arg("-o")
        .arg(exe)
        .arg(&c_file)
        .arg("-lm")
        .output()
        .map_err(|e| format!("cannot run C compiler `{cc}`: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "the C compiler `{cc}` failed (this is a bug in the CM compiler):\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}
