//! `cm lsp`: a language server, which tells an editor what is wrong in the files that are open, as they are written.
//!
//! It speaks the Language Server Protocol over its input and output. After each change it checks the whole program
//! again, with the texts of the editor in place of the files.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;

use crate::ahead::imports;
use crate::check::look::{Look, Target};
use crate::diag::{json_str, sorted, Diagnostics, SourceMap, Span};
use crate::json::{parse, Json};
use crate::{check, load_all};

/// How long nothing must change before the program is checked.
const PAUSE: Duration = Duration::from_millis(80);

/// The texts of open files, by `key`. Empty in all other commands.
static OPEN: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// The text of a source file: that of the editor, if it is open there.
pub fn read(path: &Path) -> std::io::Result<String> {
    {
        let open = OPEN.lock().unwrap();
        if !open.is_empty() {
            if let Some(text) = open.get(&key(&path.to_string_lossy())) {
                return Ok(text.clone());
            }
        }
    }
    std::fs::read_to_string(path)
}

/// The same for all names of a file: Windows takes `\` and `/`, and does not care about capital letters.
fn key(path: &str) -> String {
    if cfg!(windows) { path.replace('\\', "/").to_lowercase() } else { path.to_string() }
}

fn path_of(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let (mut bytes, mut i) = (Vec::new(), 0);
    while i < rest.len() {
        let hex = rest.get(i + 1..i + 3).filter(|_| rest.as_bytes()[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
        bytes.push(hex.unwrap_or(rest.as_bytes()[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    let path = String::from_utf8(bytes).ok()?;
    // `/c:/folder`
    let drive = cfg!(windows) && path.as_bytes().get(2) == Some(&b':');
    Some(if drive { path[1..].to_string() } else { path })
}

fn uri_of(path: &str) -> String {
    let mut out = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}

struct OpenFile {
    uri: String,
    path: String,
    /// The main file of the program that it is checked with.
    main: String,
}

/// What was found when a program was checked.
#[derive(Default)]
struct Program {
    /// The keys of its files.
    files: BTreeSet<String>,
    /// The errors in each file that has some, by its URI.
    errors: BTreeMap<String, BTreeSet<String>>,
    /// Its files, and where names are used and declared in them.
    sources: SourceMap,
    look: Option<Look>,
}

#[derive(Default)]
struct Server {
    /// The folders that the editor shows.
    folders: Vec<String>,
    open: BTreeMap<String, OpenFile>,
    /// By the path of the main file.
    programs: BTreeMap<String, Program>,
    /// The keys of files that changed since they were checked.
    changed: BTreeSet<String>,
    /// What the editor was told last about each file.
    told: BTreeMap<String, String>,
    ending: bool,
}

pub fn serve() -> ExitCode {
    let (send, messages) = channel();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        while let Some(text) = message(&mut input) {
            if send.send(text).is_err() {
                break;
            }
        }
    });
    let mut server = Server::default();
    loop {
        let next = if server.changed.is_empty() { messages.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { messages.recv_timeout(PAUSE) };
        match next {
            Ok(text) => {
                let Some(m) = parse(&text) else { continue };
                if m.get("method").text() == Some("exit") {
                    return ExitCode::from(if server.ending { 0 } else { 1 });
                }
                server.take(&m);
            }
            Err(RecvTimeoutError::Timeout) => server.check_changed(),
            Err(RecvTimeoutError::Disconnected) => return ExitCode::from(1), // the editor is gone
        }
    }
}

/// The next message of the editor: lines that say how long it is, an empty one, and the text.
fn message(input: &mut impl BufRead) -> Option<String> {
    let mut length = 0;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().ok()?;
            }
        }
    }
    let mut text = Vec::new();
    input.take(length).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

fn tell(text: &str) {
    let mut out = std::io::stdout().lock();
    // If the editor is gone, the input ends too.
    let _ = write!(out, "Content-Length: {}\r\n\r\n{text}", text.len()).and_then(|_| out.flush());
}

impl Server {
    fn take(&mut self, m: &Json) {
        let params = m.get("params");
        let file = params.get("textDocument").get("uri").text().and_then(|uri| Some((uri, path_of(uri)?)));
        match (m.get("method").text().unwrap_or(""), file) {
            ("textDocument/didOpen", Some((uri, path))) => {
                let text = params.get("textDocument").get("text").text().unwrap_or("");
                OPEN.lock().unwrap().insert(key(&path), text.to_string());
                let main = self.main_of(&path);
                self.changed.insert(key(&path));
                self.open.insert(key(&path), OpenFile { uri: uri.to_string(), path, main });
            }
            ("textDocument/didChange", Some((_, path))) => {
                // The server asked for whole texts.
                if let Some(text) = params.get("contentChanges").list().last().and_then(|c| c.get("text").text()) {
                    OPEN.lock().unwrap().insert(key(&path), text.to_string());
                    self.changed.insert(key(&path));
                }
            }
            ("textDocument/didSave", Some((_, path))) => {
                // Imports may have changed, and with them what belongs together.
                let mains: Vec<_> = self.open.iter().map(|(k, f)| (k.clone(), self.main_of(&f.path))).collect();
                for (k, main) in mains {
                    self.open.get_mut(&k).unwrap().main = main;
                }
                self.changed.insert(key(&path));
            }
            ("textDocument/didClose", Some((_, path))) => {
                OPEN.lock().unwrap().remove(&key(&path));
                self.open.remove(&key(&path));
                self.changed.insert(key(&path));
            }
            ("initialize", _) => {
                let folders = params.get("workspaceFolders").list().iter().map(|f| f.get("uri"));
                self.folders = folders.chain([params.get("rootUri")]).filter_map(|u| path_of(u.text()?)).map(|p| key(&p)).collect();
                self.answer(
                    m,
                    &format!(
                        "{{\"capabilities\":{{\"textDocumentSync\":{{\"openClose\":true,\"change\":1,\"save\":true}},\"hoverProvider\":true,\"definitionProvider\":true}},\
                         \"serverInfo\":{{\"name\":\"cm\",\"version\":\"{}\"}}}}",
                        env!("CARGO_PKG_VERSION")
                    ),
                );
            }
            ("textDocument/hover" | "textDocument/definition", Some((_, path))) => {
                let position = params.get("position");
                let number = |name: &str| match position.get(name) {
                    Json::Number(n) => *n as usize,
                    _ => 0,
                };
                let hover = m.get("method").text() == Some("textDocument/hover");
                let answer = self.look_at(&path, number("line"), number("character"), hover);
                self.answer(m, &answer.unwrap_or_else(|| "null".into()));
            }
            ("shutdown", _) => {
                self.ending = true;
                self.answer(m, "null");
            }
            // A question that this server does not know. What only tells it something has no `id`.
            (method, _) if !method.is_empty() => {
                if let Some(id) = id(m) {
                    tell(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32601,\"message\":\"unknown method\"}}}}"));
                }
            }
            _ => {}
        }
    }

    /// What is at a place in a file: what to show about it, or where it is declared.
    fn look_at(&mut self, path: &str, line: usize, column: usize, hover: bool) -> Option<String> {
        // What is asked about is in the text as it is now.
        if !self.changed.is_empty() {
            self.check_changed();
        }
        let file = key(path);
        let p = self.programs.get(&self.open.get(&file)?.main)?;
        let (sm, look) = (&p.sources, p.look.as_ref()?);
        let at = sm.offset(|f| key(f) == file, line, column)?;
        // The smallest name there that stands for something known, and the first by its text if there are more.
        let mut found: Vec<(usize, String, Span, Span, bool)> = Vec::new();
        for (span, target) in look.uses.iter().filter(|(s, _)| s.lo <= at && at <= s.hi) {
            let (declared, shown, item) = match target {
                Target::Local(id) => {
                    let Some((declared, shown)) = look.locals.get(id) else { continue };
                    (*declared, shown.clone(), false)
                }
                Target::Item(k) => {
                    let Some(declared) = look.places.get(k) else { continue };
                    let whole = !k.starts_with("field ") && !k.starts_with("variant ");
                    let shown = if k.starts_with("module ") { k.clone() } else { declaration(sm, *declared, whole) };
                    (*declared, shown, true)
                }
            };
            found.push((span.hi - span.lo, shown, *span, declared, item));
        }
        let (_, shown, span, declared, item) = found.into_iter().min_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)))?;
        let range = |s: Span| {
            let (_, line, column) = sm.place(s.lo);
            let (_, end_line, end_column) = sm.place(s.hi);
            format!("{{\"start\":{{\"line\":{line},\"character\":{column}}},\"end\":{{\"line\":{end_line},\"character\":{end_column}}}}}")
        };
        if hover {
            let doc = if item { doc_of(sm, declared) } else { String::new() };
            let text = format!("```cm\n{shown}\n```{}", if doc.is_empty() { String::new() } else { format!("\n\n{doc}") });
            return Some(format!("{{\"contents\":{{\"kind\":\"markdown\",\"value\":{}}},\"range\":{}}}", json_str(&text), range(span)));
        }
        let (path, _, _) = sm.place(declared.lo);
        // A part of the language, which is not a file.
        if path.starts_with('<') {
            return None;
        }
        let uri = self.open.get(&key(path)).map_or_else(|| uri_of(path), |f| f.uri.clone());
        Some(format!("{{\"uri\":{},\"range\":{}}}", json_str(&uri), range(declared)))
    }

    fn answer(&self, m: &Json, result: &str) {
        if let Some(id) = id(m) {
            tell(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}"));
        }
    }

    /// Checks the programs that have a changed file, and tells the editor what is different.
    fn check_changed(&mut self) {
        let changed = std::mem::take(&mut self.changed);
        let wanted: BTreeSet<String> = self.open.values().map(|f| f.main.clone()).collect();
        let mut files: BTreeSet<String> = BTreeSet::new(); // where something may be different
        self.programs.retain(|main, p| {
            let keep = wanted.contains(main);
            if !keep {
                files.extend(p.errors.keys().cloned());
            }
            keep
        });
        for main in wanted {
            let old = self.programs.get(&main);
            if old.is_some_and(|p| p.files.is_disjoint(&changed)) {
                continue;
            }
            files.extend(old.iter().flat_map(|p| p.errors.keys().cloned()));
            // A mistake in the compiler must not end the server.
            if let Ok(p) = catch_unwind(AssertUnwindSafe(|| self.check(&main))) {
                files.extend(p.errors.keys().cloned());
                self.programs.insert(main, p);
            }
        }
        for uri in files {
            let all: BTreeSet<&String> = self.programs.values().filter_map(|p| p.errors.get(&uri)).flatten().collect();
            let all: Vec<&str> = all.into_iter().map(String::as_str).collect();
            let text = format!(
                "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[{}]}}}}",
                json_str(&uri),
                all.join(",")
            );
            if self.told.get(&uri) != Some(&text) {
                tell(&text);
                self.told.insert(uri, text);
            }
        }
    }

    fn check(&self, main: &str) -> Program {
        let mut program = Program { files: BTreeSet::from([key(main)]), ..Default::default() };
        let Ok(text) = read(Path::new(main)) else { return program };
        let (mut sm, mut diags) = (SourceMap::default(), Diagnostics::default());
        let mut modules = load_all(main, text.strip_prefix('\u{feff}').unwrap_or(&text), &mut sm, &mut diags).0;
        program.look = check::check_looking(&mut modules, &mut diags).look;
        program.files.extend(sm.paths().into_iter().map(key));
        for d in sorted(diags.items) {
            let (path, line, column) = sm.place(d.span.lo);
            let (_, end_line, end_column) = sm.place(d.span.hi);
            let uri = self.open.get(&key(path)).map_or_else(|| uri_of(path), |f| f.uri.clone());
            let notes: String = d.notes.iter().map(|n| format!("\nnote: {n}")).collect();
            program.errors.entry(uri).or_default().insert(format!(
                "{{\"range\":{{\"start\":{{\"line\":{line},\"character\":{column}}},\"end\":{{\"line\":{end_line},\"character\":{end_column}}}}},\
                 \"severity\":1,\"source\":\"cm\",\"message\":{}}}",
                json_str(&(d.message + &notes))
            ));
        }
        program.sources = sm;
        program
    }

    /// The main file of the program that a file is in. A module alone would look for what it imports in the wrong
    /// folder. So this looks for a file that imports it, directly or not, in its folder and in those above, as far
    /// as the editor shows them.
    fn main_of(&self, path: &str) -> String {
        let path = path.replace('\\', "/");
        let this = key(&path);
        let mut known: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut folder = path.as_str();
        while let Some((above, _)) = folder.rsplit_once('/') {
            folder = above;
            let inside = |f: &String| key(folder) == *f || key(folder).starts_with(&format!("{}/", f.trim_end_matches('/')));
            if folder.len() + 1 + path.rsplit('/').next().unwrap().len() != path.len() && !self.folders.iter().any(inside) {
                break;
            }
            let Ok(list) = std::fs::read_dir(format!("{folder}/")) else { break };
            let mut mains: Vec<String> = list.flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| n.ends_with(".cm")).collect();
            mains.sort_by_key(|n| (n != "main.cm", n.clone()));
            known.clear(); // names of modules count from this folder
            let mut reaching: Vec<String> = Vec::new();
            for name in &mains {
                let first = format!("{folder}/{name}");
                let (mut next, mut seen) = (vec![first.clone()], BTreeSet::from([key(&first)]));
                while let Some(file) = next.pop() {
                    let to = known.entry(key(&file)).or_insert_with(|| {
                        let text = read(Path::new(&file)).unwrap_or_default();
                        imports(&text).iter().filter(|i| !i.starts_with("std.")).map(|i| format!("{folder}/{}.cm", i.replace('.', "/"))).collect()
                    });
                    next.extend(to.iter().filter(|f| seen.insert(key(f))).cloned());
                }
                if key(&first) != this && seen.contains(&this) {
                    reaching.push(first);
                }
            }
            // One that no other imports, or just the first if they import each other.
            let imported: BTreeSet<String> = reaching.iter().flat_map(|f| &known[&key(f)]).map(|f| key(f)).collect();
            if let Some(main) = reaching.iter().find(|f| !imported.contains(&key(f))).or(reaching.first()) {
                let cycle = known.get(&this).is_some_and(|to| to.iter().any(|f| key(f) == key(main)));
                return if cycle && !main.ends_with("/main.cm") { path } else { main.clone() };
            }
        }
        path
    }
}

/// How an item is declared, as its text shows it: up to its body for a function or a type (`whole`), and up to the
/// next one for a field or a variant.
fn declaration(sm: &SourceMap, span: Span, whole: bool) -> String {
    let (text, base) = sm.file_at(span.lo);
    let bytes = text.as_bytes();
    let mut at = span.lo - base;
    // From the start of the line, or from what ends the declaration before it on the same line.
    if whole {
        while at > 0 && !b"\n{};".contains(&bytes[at - 1]) {
            at -= 1;
        }
    }
    let mut end = at;
    let mut depth = 0;
    while end < bytes.len() {
        match bytes[end] {
            b'(' | b'[' | b'<' => depth += 1,
            // Not the `>` of `->`.
            b'>' if depth > 0 && bytes[end - 1] != b'-' => depth -= 1,
            b')' | b']' if depth > 0 => depth -= 1,
            b'{' if whole && depth == 0 => break,
            b'{' => depth += 1,
            b'}' if depth > 0 => depth -= 1,
            b'}' | b'\n' if depth == 0 => break,
            b',' if depth == 0 && !whole => break,
            _ => {}
        }
        end += 1;
    }
    let lines: Vec<&str> = text[at..end].lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.join(" ").replace("( ", "(").replace(", )", ")").replace(" )", ")")
}

/// The comments right above a declaration, without their `//`. Attributes may be between.
fn doc_of(sm: &SourceMap, span: Span) -> String {
    let (text, base) = sm.file_at(span.lo);
    let start = text[..span.lo - base].rfind('\n').map_or(0, |i| i + 1);
    // Not that of what is declared before it on the same line.
    if text[start..span.lo - base].contains(['{', ',', '(']) {
        return String::new();
    }
    let mut lines: Vec<&str> = Vec::new();
    for line in text[..start].lines().rev() {
        let line = line.trim();
        if let Some(comment) = line.strip_prefix("//") {
            lines.push(comment.strip_prefix(' ').unwrap_or(comment));
        } else if !line.starts_with('@') {
            break;
        }
    }
    lines.reverse();
    lines.join("\n")
}

/// The `id` of a question, as it goes into the answer.
fn id(m: &Json) -> Option<String> {
    match m.get("id") {
        Json::Number(n) => Some(n.to_string()),
        Json::Text(s) => Some(json_str(s)),
        _ => None,
    }
}
