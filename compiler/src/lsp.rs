//! `cm lsp`: a language server, which tells an editor what is wrong in the files that are open, as they are written,
//! what a name is, where it is declared, what can be written where the cursor is, and how to rename a name.
//!
//! It speaks the Language Server Protocol over its input and output. After each change it checks the whole program
//! again, with the texts of the editor in place of the files.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;

use crate::ahead::imports;
use crate::check::look::{Look, Target};
use crate::{fmt, unused};
use crate::diag::{json_str, sorted, Diagnostics, SourceMap, Span};
use crate::json::{parse, Json};
use crate::maps::HashSet;
use crate::{check, load_all};

/// How long nothing must change before the program is checked.
const PAUSE: Duration = Duration::from_millis(80);

/// The texts of open files, by `key`. Empty in all other commands.
static OPEN: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// Whether this is `cm lsp`: nobody sees questions, and programs are checked again and again.
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn is_running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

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

/// The file in the usual form, as one edit of all of it. Without edits if it is in it already, or has errors.
fn formatted(path: &str) -> String {
    let text = read(Path::new(path)).unwrap_or_default();
    let src = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let path = path.replace('\\', "/");
    let folder = path.rfind('/').map_or("", |i| &path[..=i]);
    match fmt::format(src, 0, &mut Diagnostics::default(), folder) {
        Some(new) if new != src => format!(
            "[{{\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":{},\"character\":0}}}},\"newText\":{}}}]",
            src.split('\n').count(),
            json_str(&new)
        ),
        _ => "[]".to_string(),
    }
}

/// What was found when a program was checked.
#[derive(Default)]
struct Program {
    /// The keys of its files.
    files: BTreeSet<String>,
    /// The errors in each file that has some, by its URI: in the order of the source, each once.
    errors: BTreeMap<String, Vec<String>>,
    /// What it has and does not use, by file too. Only a program without errors has some.
    warnings: BTreeMap<String, Vec<String>>,
    /// The keys of its files that are in packages.
    packages: BTreeSet<String>,
    /// Its files, and where names are used and declared in them.
    sources: SourceMap,
    look: Option<Look>,
}

impl Program {
    /// The files that the editor was told something about.
    fn told_files(&self) -> impl Iterator<Item = &String> {
        self.errors.keys().chain(self.warnings.keys())
    }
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
    RUNNING.store(true, Ordering::Relaxed);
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
                        "{{\"capabilities\":{{\"textDocumentSync\":{{\"openClose\":true,\"change\":1,\"save\":true}},\"hoverProvider\":true,\"definitionProvider\":true,\"completionProvider\":{{\"triggerCharacters\":[\".\"]}},\"renameProvider\":{{\"prepareProvider\":true}},\"referencesProvider\":true,\"inlayHintProvider\":true,\"documentFormattingProvider\":true}},\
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
            ("textDocument/completion", Some((_, path))) => {
                let position = params.get("position");
                let number = |name: &str| match position.get(name) {
                    Json::Number(n) => *n as usize,
                    _ => 0,
                };
                let answer = self.offer(&path, number("line"), number("character"));
                self.answer(m, &format!("{{\"isIncomplete\":false,\"items\":[{}]}}", answer.join(",")));
            }
            ("textDocument/formatting", Some((_, path))) => self.answer(m, &formatted(&path)),
            ("textDocument/prepareRename" | "textDocument/rename", Some((_, path))) => {
                let position = params.get("position");
                let number = |name: &str| match position.get(name) {
                    Json::Number(n) => *n as usize,
                    _ => 0,
                };
                let new = (m.get("method").text() == Some("textDocument/rename")).then(|| params.get("newName").text().unwrap_or("").to_string());
                match self.rename(&path, number("line"), number("character"), new.as_deref()) {
                    Ok(answer) => self.answer(m, &answer),
                    Err(why) => {
                        if let Some(id) = id(m) {
                            tell(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32803,\"message\":{}}}}}", json_str(&why)));
                        }
                    }
                }
            }
            ("textDocument/references", Some((_, path))) => {
                let position = params.get("position");
                let number = |name: &str| match position.get(name) {
                    Json::Number(n) => *n as usize,
                    _ => 0,
                };
                let declaration = matches!(params.get("context").get("includeDeclaration"), Json::Bool(true));
                let answer = self.references(&path, number("line"), number("character"), declaration);
                self.answer(m, &format!("[{}]", answer.join(",")));
            }
            ("textDocument/inlayHint", Some((_, path))) => {
                let range = params.get("range");
                let line = |end: &str| match range.get(end).get("line") {
                    Json::Number(n) => *n as usize,
                    _ => 0,
                };
                let answer = self.hints(&path, line("start"), line("end"));
                self.answer(m, &format!("[{}]", answer.join(",")));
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
        let Picked { shown, span, declared, item, .. } = pick(sm, look, at)?;
        let range = |s: Span| range_of(sm, s);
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

    /// What can be written at a place in a file: the names that the checker finds there. The word at the place is
    /// a part of the name; where there is none, the server writes one in, so that `value.` is whole, and what else the
    /// line needs. That is a check of its own, so what changed is checked later, and who writes does not wait for both.
    fn offer(&mut self, path: &str, line: usize, column: usize) -> Vec<String> {
        let file = key(path);
        let Some(main) = self.open.get(&file).map(|f| f.main.clone()) else { return Vec::new() };
        let Some(text) = OPEN.lock().unwrap().get(&file).cloned() else { return Vec::new() };
        let Some(at) = byte_of(&text, line, column) else { return Vec::new() };
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        let bytes = text.as_bytes();
        let (mut lo, mut hi) = (at, at);
        while lo > line_start && word(bytes[lo - 1]) {
            lo -= 1;
        }
        while hi < bytes.len() && word(bytes[hi]) {
            hi += 1;
        }
        // A name does not start with a digit: `1.` is a number.
        if bytes.get(lo).is_some_and(u8::is_ascii_digit) {
            return Vec::new();
        }
        // The start of a name can be a keyword: `value.is`.
        let named = lo < hi && !crate::lexer::KEYWORDS.contains(&&text[lo..hi]);
        let asked = if named { text.clone() } else { format!("{}{OFFERED}{}", &text[..lo], &text[hi..]) };
        let hi = if named { hi } else { lo + OFFERED.len() };
        let lo_column = column - text[lo..at].encode_utf16().count();
        let hi_column = lo_column + (hi - lo);
        if let Some(written) = text[line_start..lo].trim_start().strip_prefix("import ") {
            if written.trim_start().bytes().all(|b| word(b) || b == b'.') {
                let modules = modules_after(&main, written.trim_start());
                return modules.iter().map(|m| format!("{{\"label\":{},\"kind\":9}}", json_str(m))).collect();
            }
        }
        let mut found = None;
        let tries = crate::unfinished::tries(&asked, line_start, lo, hi);
        // Not in `name @ pattern`.
        let mark = text[line_start..lo].strip_suffix('@').is_some_and(|m| !m.trim_end_matches(' ').ends_with(|c: char| c.is_ascii_alphanumeric()));
        if mark && !tries.is_empty() {
            return ATTRIBUTES.iter().map(|a| format!("{{\"label\":\"{a}\",\"kind\":14}}")).collect();
        }
        for text in tries {
            OPEN.lock().unwrap().insert(file.clone(), text);
            let p = catch_unwind(AssertUnwindSafe(|| self.check_asking(&main, Some((file.clone(), line, lo_column, hi_column)))));
            if let Ok(p) = p {
                if p.look.as_ref().is_some_and(|l| l.offered.is_some()) {
                    found = Some(p);
                    break;
                }
            }
        }
        OPEN.lock().unwrap().insert(file, text);
        let Some(p) = found else { return Vec::new() };
        let (sm, Some(look)) = (&p.sources, p.look.as_ref()) else { return Vec::new() };
        let Some(offered) = &look.offered else { return Vec::new() };
        let mut items = Vec::new();
        for (label, target) in offered {
            let (kind, detail, doc) = match target {
                Target::Local(id) => (6, look.locals.get(id).map(|l| l.1.clone()).unwrap_or_default(), String::new()),
                Target::Word => (14, String::new(), String::new()),
                Target::Item(k) => {
                    let (what, _) = k.split_once(' ').unwrap_or((k, ""));
                    let declared = look.places.get(k);
                    let whole = !matches!(what, "field" | "variant" | "param");
                    let shown = match declared {
                        Some(_) if what == "module" => k.clone(),
                        Some(d) => declaration(sm, *d, whole),
                        None => String::new(),
                    };
                    let kind = match what {
                        "fn" if shown.contains("(self") || shown.contains("(var self") => 2,
                        "fn" => 3,
                        "type" if shown.contains("enum ") => 13,
                        "type" => 22,
                        "trait" => 8,
                        "const" => 21,
                        "module" => 9,
                        "field" => 5,
                        "variant" => 20,
                        "param" => 6,
                        "tparam" => 25,
                        _ => 1,
                    };
                    let doc = match declared {
                        Some(d) if what != "module" => doc_of(sm, *d),
                        _ => String::new(),
                    };
                    (kind, shown, doc)
                }
            };
            let mut item = format!("{{\"label\":{},\"kind\":{kind}", json_str(label));
            if !detail.is_empty() {
                item += &format!(",\"detail\":{}", json_str(&detail));
            }
            if let Some(name) = label.strip_suffix(':') {
                item += &format!(",\"insertText\":\"{name}: \"");
            }
            if !doc.is_empty() {
                item += &format!(",\"documentation\":{{\"kind\":\"markdown\",\"value\":{}}}", json_str(&doc));
            }
            items.push(item + "}");
        }
        items
    }

    /// Where the name at a place is used in the files of its program, with where it is declared if asked.
    fn references(&mut self, path: &str, line: usize, column: usize, declaration: bool) -> Vec<String> {
        if !self.changed.is_empty() {
            self.check_changed();
        }
        let file = key(path);
        let Some(main) = self.open.get(&file).map(|f| f.main.clone()) else { return vec![] };
        let Some(p) = self.programs.get(&main) else { return vec![] };
        let Some(look) = p.look.as_ref() else { return vec![] };
        let sm = &p.sources;
        let Some(picked) = sm.offset(|f| key(f) == file, line, column).and_then(|at| pick(sm, look, at)) else { return vec![] };
        let group = group_of(look, &picked.key);
        // Where the names of the group are declared.
        let declared: BTreeSet<usize> = group.iter().filter_map(|k| declared_at(look, k)).map(|s| s.lo).collect();
        let mut spans: Vec<Span> = look
            .uses
            .iter()
            .filter(|(s, t)| group.contains(&target_key(t)) && (declaration || !declared.contains(&s.lo)))
            .map(|(s, _)| *s)
            .collect();
        spans.sort_by_key(|s| s.lo);
        spans
            .iter()
            .filter(|s| !sm.place(s.lo).0.starts_with('<'))
            .map(|s| {
                let there = sm.place(s.lo).0;
                let uri = self.open.get(&key(there)).map_or_else(|| uri_of(there), |f| f.uri.clone());
                format!("{{\"uri\":{},\"range\":{}}}", json_str(&uri), range_of(sm, *s))
            })
            .collect()
    }

    /// The types of the names that are declared without one, from a line of a file to another.
    fn hints(&mut self, path: &str, from: usize, to: usize) -> Vec<String> {
        if !self.changed.is_empty() {
            self.check_changed();
        }
        let file = key(path);
        let Some(main) = self.open.get(&file).map(|f| f.main.clone()) else { return vec![] };
        let Some(p) = self.programs.get(&main) else { return vec![] };
        let Some(look) = p.look.as_ref() else { return vec![] };
        let sm = &p.sources;
        // `Point { x, y }` declares `x` and `y`, where a type would read as a field's.
        let shorthand: BTreeSet<usize> = look.shorthand.iter().map(|(s, _)| s.lo).collect();
        // By where they are: generic code is checked for each type that it is used with, and then a name has more than one.
        let mut found: BTreeMap<usize, (usize, usize, BTreeSet<String>)> = BTreeMap::new();
        for (span, shown) in look.locals.values() {
            let (there, line, column) = sm.place(span.hi);
            if key(there) != file || line < from || line > to || shorthand.contains(&span.lo) {
                continue;
            }
            let Some((named, ty)) = shown.split_once(": ") else { continue };
            let name = text_of(sm, *span);
            if name.is_empty() || name == "self" || name.starts_with("__") || !named.ends_with(&name) {
                continue;
            }
            let (src, base) = sm.file_at(span.hi);
            if src.get(span.hi - base..).unwrap_or("").trim_start_matches([' ', '\t']).starts_with(':') {
                continue;
            }
            found.entry(span.hi).or_insert((line, column, BTreeSet::new())).2.insert(ty.to_string());
        }
        found
            .into_values()
            .filter(|(_, _, types)| types.len() == 1)
            .map(|(line, column, types)| {
                let label = json_str(&format!(": {}", types.first().unwrap()));
                format!("{{\"position\":{{\"line\":{line},\"character\":{column}}},\"label\":{label},\"kind\":1}}")
            })
            .collect()
    }

    /// Renames the name at a place: the edits of all files where it is used, or why it cannot be renamed. Without a
    /// new name, what `prepareRename` asks: where the name is.
    fn rename(&mut self, path: &str, line: usize, column: usize, new: Option<&str>) -> Result<String, String> {
        if !self.changed.is_empty() {
            self.check_changed();
        }
        let file = key(path);
        let nothing = || "there is no name here that can be renamed".to_string();
        let main = self.open.get(&file).map(|f| f.main.clone()).ok_or_else(nothing)?;
        let p = self.programs.get(&main).ok_or_else(nothing)?;
        let (sm, look) = (&p.sources, p.look.as_ref().ok_or_else(nothing)?);
        let at = sm.offset(|f| key(f) == file, line, column).ok_or_else(nothing)?;
        let picked = pick(sm, look, at).ok_or_else(nothing)?;
        let group = group_of(look, &picked.key);
        let file_of = |span: Span| sm.file_at(span.lo).1;
        // A name that `import … as name` gives is renamed in its file only.
        let written = text_of(sm, picked.span);
        let mut others = look.uses.iter().filter(|(s, t)| look.aliases.contains(&s.lo) && group.contains(&target_key(t)));
        let alias = others.any(|(s, _)| file_of(*s) == file_of(picked.span) && text_of(sm, *s) == written);
        let old = if alias { written.clone() } else { text_of(sm, picked.declared) };
        // The title of a test is not a name.
        if old.contains(|c: char| c != '_' && !c.is_ascii_alphanumeric()) || written == "self" {
            return Err(nothing());
        }
        if picked.key.starts_with("module ") && !alias {
            let old = picked.key.rsplit('.').next().unwrap_or("").trim_start_matches("module ");
            return Err(format!("`{old}` is a module, which is named after its file: rename the file"));
        }
        for k in group.iter().filter(|_| !alias) {
            let built_in = match look.places.get(k) {
                Some(d) => sm.place(d.lo).0.starts_with('<'),
                None => !k.starts_with("local "),
            };
            if built_in {
                return Err(format!("`{old}` is a part of the language, which cannot be renamed"));
            }
            if look.places.get(k).is_some_and(|d| p.packages.contains(&key(sm.place(d.lo).0))) {
                return Err(format!("`{old}` is in a package, whose files are not changed from here"));
            }
            if let Some(why) = look.fixed.get(k) {
                return Err(why.clone());
            }
        }
        let Some(new) = new else {
            return Ok(format!("{{\"range\":{},\"placeholder\":{}}}", range_of(sm, picked.span), json_str(&old)));
        };
        let (what, _) = picked.key.split_once(' ').unwrap_or(("", ""));
        let bytes = new.as_bytes();
        let name = !bytes.is_empty() && !bytes[0].is_ascii_digit() && bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_');
        if !name || crate::lexer::KEYWORDS.contains(&new) {
            return Err(format!("`{new}` is not a name"));
        }
        if matches!(what, "type" | "trait" | "tparam") && !bytes[0].is_ascii_uppercase() {
            return Err(format!("the name of a type starts with a capital letter: `{new}`"));
        }
        // Each place to change, and its new text.
        let mut edits: BTreeMap<usize, (Span, String)> = BTreeMap::new();
        // Where the name is used once it is renamed, also by another name: `Self`.
        let mut uses: BTreeSet<usize> = BTreeSet::new();
        for (span, target) in &look.uses {
            if group.contains(&target_key(target)) {
                uses.insert(span.lo);
                if text_of(sm, *span) == old && (!alias || file_of(*span) == file_of(picked.span)) {
                    edits.insert(span.lo, (*span, new.to_string()));
                }
            }
        }
        // A field written as `Point { x }` is a use of it once it is `Point { y: x }`, and the pattern `Point { x }`
        // declares the local.
        for (span, field) in &look.shorthand {
            let written = text_of(sm, *span);
            if group.contains(field) {
                edits.insert(span.lo, (*span, format!("{new}: {written}")));
            } else if edits.contains_key(&span.lo) || look.bound.get(&span.lo).is_some_and(|id| group.contains(&format!("local {id}"))) {
                edits.insert(span.lo, (*span, format!("{written}: {new}")));
            } else {
                continue;
            }
            uses.insert(span.lo);
        }
        // The files as they would be, to check that the program means the same.
        let mut texts: BTreeMap<String, (String, usize, String)> = BTreeMap::new(); // by key: path, start, text
        for (span, _) in edits.values() {
            let (path, _, _) = sm.place(span.lo);
            let (src, base) = sm.file_at(span.lo);
            texts.entry(key(path)).or_insert_with(|| (path.to_string(), base, src.to_string()));
        }
        for (span, text) in edits.values().rev() {
            let (path, _, _) = sm.place(span.lo);
            let entry = texts.get_mut(&key(path)).unwrap();
            entry.2.replace_range(span.lo - entry.1..span.hi - entry.1, text);
        }
        let before: usize = p.errors.values().map(Vec::len).sum();
        // Where the declaration is in the new text. An alias is not declared: any of its places will do.
        let declared = edits.values().next().filter(|_| alias).map_or(picked.declared, |(s, _)| *s);
        let (dpath, _, _) = sm.place(declared.lo);
        let (_, dbase) = sm.file_at(declared.lo);
        let shift: isize = edits.values().filter(|(s, _)| s.lo < declared.lo && key(sm.place(s.lo).0) == key(dpath)).map(|(s, t)| t.len() as isize - (s.hi - s.lo) as isize).sum();
        // `Point { x }` declares the local after `x: `.
        let after_field = edits.get(&declared.lo).filter(|(_, t)| what == "local" && t.ends_with(&format!(": {new}"))).map_or(0, |(_, t)| t.len() - new.len());
        let new_at = (declared.lo - dbase + after_field) as isize + shift;
        let dtext = texts.get(&key(dpath)).map(|t| t.2.clone()).unwrap_or_default();
        let (dline, dcolumn) = line_column(&dtext, new_at as usize);
        let saved: Vec<(String, Option<String>)> = {
            let mut open = OPEN.lock().unwrap();
            texts.iter().map(|(k, (_, _, t))| (k.clone(), open.insert(k.clone(), t.clone()))).collect()
        };
        let after = catch_unwind(AssertUnwindSafe(|| self.check(&main)));
        {
            let mut open = OPEN.lock().unwrap();
            for (k, old) in saved {
                match old {
                    Some(t) => open.insert(k, t),
                    None => open.remove(&k),
                };
            }
        }
        let after = after.map_err(|_| "the program cannot be checked".to_string())?;
        let errors: usize = after.errors.values().map(Vec::len).sum();
        if errors > before {
            let known: BTreeSet<&String> = p.errors.values().flatten().collect();
            let first = after.errors.values().flatten().find(|e| !known.contains(e)).and_then(|e| parse(e)).and_then(|j| j.get("message").text().map(str::to_string));
            return Err(format!("renaming `{old}` to `{new}` would make an error: {}", first.unwrap_or_default()));
        }
        let same = after.look.as_ref().and_then(|l| {
            let at = after.sources.offset(|f| key(f) == key(dpath), dline, dcolumn)?;
            let k = pick(&after.sources, l, at)?.key;
            let group = group_of(l, &k);
            Some(l.uses.iter().filter(|(_, t)| group.contains(&target_key(t))).count())
        });
        if same != Some(uses.len()) {
            return Err(format!("renaming `{old}` to `{new}` would change what other names stand for"));
        }
        let mut changes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (span, text) in edits.values() {
            let (path, _, _) = sm.place(span.lo);
            let uri = self.open.get(&key(path)).map_or_else(|| uri_of(path), |f| f.uri.clone());
            changes.entry(uri).or_default().push(format!("{{\"range\":{},\"newText\":{}}}", range_of(sm, *span), json_str(text)));
        }
        let files: Vec<String> = changes.iter().map(|(uri, e)| format!("{}:[{}]", json_str(uri), e.join(","))).collect();
        Ok(format!("{{\"changes\":{{{}}}}}", files.join(",")))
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
                files.extend(p.told_files().cloned());
            }
            keep
        });
        for main in wanted {
            let old = self.programs.get(&main);
            if old.is_some_and(|p| p.files.is_disjoint(&changed)) {
                continue;
            }
            files.extend(old.iter().flat_map(|p| p.told_files().cloned()));
            // A mistake in the compiler must not end the server.
            if let Ok(p) = catch_unwind(AssertUnwindSafe(|| self.check(&main))) {
                files.extend(p.told_files().cloned());
                self.programs.insert(main, p);
            }
        }
        for uri in files {
            let mut seen = HashSet::default();
            let errors = self.programs.values().flat_map(|p| [p.errors.get(&uri), p.warnings.get(&uri)]).flatten().flatten();
            let all: Vec<&str> = errors.map(String::as_str).filter(|e| seen.insert(*e)).collect();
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
        self.check_asking(main, None)
    }

    /// Checks the program of `main`. `ask` is where the editor asks what can be written: a file, a line and the
    /// columns of the word there.
    fn check_asking(&self, main: &str, ask: Option<(String, usize, usize, usize)>) -> Program {
        let mut program = Program { files: BTreeSet::from([key(main)]), ..Default::default() };
        let Ok(text) = read(Path::new(main)) else { return program };
        let (mut sm, mut diags) = (SourceMap::default(), Diagnostics::default());
        let mut modules = load_all(main, text.strip_prefix('\u{feff}').unwrap_or(&text), std::env::consts::OS, &mut sm, &mut diags).0;
        let want = ask.and_then(|(file, line, lo, hi)| Some((sm.offset(|f| key(f) == file, line, lo)?, sm.offset(|f| key(f) == file, line, hi)?)));
        program.look = check::check_looking(&mut modules, &mut diags, false, false, want, sm.places_of("Self").into_iter().collect()).look;
        if let (false, Some(look)) = (diags.has_errors(), &program.look) {
            diags.items = unused::find(&modules, look, &sm);
        }
        program.files.extend(sm.paths().into_iter().map(key));
        program.packages.extend(modules.iter().filter(|m| m.package).map(|m| key(sm.path_at(m.start.lo))));
        let mut seen = HashSet::default();
        for d in sorted(diags.items) {
            let (path, line, column) = sm.place(d.span.lo);
            let (_, end_line, end_column) = sm.place(d.span.hi);
            let uri = self.open.get(&key(path)).map_or_else(|| uri_of(path), |f| f.uri.clone());
            let notes: String = d.notes.iter().map(|n| format!("\nnote: {n}")).collect();
            let error = format!(
                "{{\"range\":{{\"start\":{{\"line\":{line},\"character\":{column}}},\"end\":{{\"line\":{end_line},\"character\":{end_column}}}}},\
                 \"severity\":{},\"source\":\"cm\",\"message\":{}}}",
                // Editors show what is of no use in a pale color.
                if d.warning { "2,\"tags\":[1]" } else { "1" },
                json_str(&(d.message + &notes))
            );
            if seen.insert((uri.clone(), error.clone())) {
                let list = if d.warning { &mut program.warnings } else { &mut program.errors };
                list.entry(uri).or_default().push(error);
            }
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

/// The name at a place that stands for something known: the smallest, and the first by what it shows if there are more.
struct Picked {
    /// `local id`, or the key of an item.
    key: String,
    shown: String,
    span: Span,
    declared: Span,
    item: bool,
}

fn pick(sm: &SourceMap, look: &Look, at: usize) -> Option<Picked> {
    let mut found: Vec<(usize, Picked)> = Vec::new();
    for (span, target) in look.uses.iter().filter(|(s, _)| s.lo <= at && at <= s.hi) {
        let (declared, shown, item) = match target {
            Target::Local(id) => {
                let Some((declared, shown)) = look.locals.get(id) else { continue };
                (*declared, shown.clone(), false)
            }
            Target::Item(k) => {
                let Some(declared) = look.places.get(k) else { continue };
                let whole = !["field ", "variant ", "param ", "tparam "].iter().any(|part| k.starts_with(part));
                let shown = if k.starts_with("module ") { k.clone() } else { declaration(sm, *declared, whole) };
                (*declared, shown, true)
            }
            Target::Word => continue,
        };
        found.push((span.hi - span.lo, Picked { key: target_key(target), shown, span: *span, declared, item }));
    }
    found.into_iter().min_by(|a, b| (a.0, &a.1.shown).cmp(&(b.0, &b.1.shown))).map(|f| f.1)
}

fn target_key(t: &Target) -> String {
    match t {
        Target::Local(id) => format!("local {id}"),
        Target::Item(k) => k.clone(),
        Target::Word => String::new(),
    }
}

/// What is renamed with `key`: the methods of the types and of the traits that are linked to it.
fn group_of(look: &Look, key: &str) -> BTreeSet<String> {
    let mut group = BTreeSet::from([key.to_string()]);
    loop {
        let more: Vec<String> = look.links.iter().filter(|(a, b)| group.contains(a) != group.contains(b)).map(|(a, b)| if group.contains(a) { b.clone() } else { a.clone() }).collect();
        if more.is_empty() {
            return group;
        }
        group.extend(more);
    }
}

fn range_of(sm: &SourceMap, s: Span) -> String {
    let (_, line, column) = sm.place(s.lo);
    let (_, end_line, end_column) = sm.place(s.hi);
    format!("{{\"start\":{{\"line\":{line},\"character\":{column}}},\"end\":{{\"line\":{end_line},\"character\":{end_column}}}}}")
}

/// Where a local (`local id`) or an item is declared.
fn declared_at(look: &Look, key: &str) -> Option<Span> {
    match key.strip_prefix("local ") {
        Some(id) => look.locals.get(&id.parse().ok()?).map(|l| l.0),
        None => look.places.get(key).copied(),
    }
}

/// The text of a span.
fn text_of(sm: &SourceMap, s: Span) -> String {
    let (src, base) = sm.file_at(s.lo);
    src.get(s.lo - base..s.hi - base).unwrap_or("").to_string()
}

/// The line and the column of UTF-16 units of a place in a text.
fn line_column(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..at.min(text.len())];
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (before.matches('\n').count(), before[start..].encode_utf16().count())
}

/// The name that the server writes where the editor asks what can be written, and nothing is written yet.
const OFFERED: &str = "cm_offered_here";

/// Where a line and a column of UTF-16 units are in a text.
fn byte_of(text: &str, line: usize, column: usize) -> Option<usize> {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let (mut at, mut units) = (start, 0);
    for c in text[start..].chars() {
        if units >= column || c == '\n' {
            break;
        }
        units += c.len_utf16();
        at += c.len_utf8();
    }
    Some(at)
}

/// What can be written after `@`.
const ATTRIBUTES: &[&str] = &["export", "extern", "flatten", "link", "name", "names", "repr", "skip", "strict", "tag"];

/// What `import` can take after `written`, which ends with `.` unless it is empty: the modules of `std`, or the files and
/// folders beside the main file, or packages and what is in them.
fn modules_after(main: &str, written: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    if written.is_empty() || written == "std." {
        let std = crate::STD.iter().filter_map(|(name, _)| name.strip_prefix("std."));
        out.extend(std.map(|name| if written.is_empty() { "std" } else { name }.to_string()));
    }
    let (names, inside) = crate::packages::offered(main, written);
    out.extend(names);
    let beside = || (format!("{}/{}", main.rsplit_once('/').map_or(".", |(folder, _)| folder), written.replace('.', "/")), main.to_string());
    let (folder, main) = inside.unwrap_or_else(beside);
    let files = |folder: &str| -> Vec<String> {
        std::fs::read_dir(folder).map(|l| l.flatten().filter_map(|f| f.file_name().into_string().ok()).collect()).unwrap_or_default()
    };
    for file in files(&folder) {
        let name = file.strip_suffix(".cm").unwrap_or(&file);
        let path = format!("{folder}{file}");
        let fits = if file.ends_with(".cm") { key(&path) != key(&main) } else { files(&path).iter().any(|f| f.ends_with(".cm")) };
        if fits && !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            out.insert(name.to_string());
        }
    }
    out.into_iter().collect()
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
            // The last parameter, or the last type parameter.
            b')' if depth == 0 && !whole => break,
            b'>' if depth == 0 && !whole && bytes[end - 1] != b'-' => break,
            b'{' if whole && depth == 0 => break,
            b'{' => depth += 1,
            b'}' if depth > 0 => depth -= 1,
            b'}' | b'\n' if depth == 0 => break,
            b',' if depth == 0 && !whole => break,
            _ => {}
        }
        end += 1;
    }
    let lines: Vec<&str> = text[at..end].lines().map(trim).filter(|l| !l.is_empty()).collect();
    lines.join(" ").replace("( ", "(").replace(", )", ")").replace(" )", ")")
}

/// A text without the spaces around it. Those of other writings stay, as in the language.
fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
}

/// The comments right above a declaration, without their `//` or `///`. Attributes may be between.
fn doc_of(sm: &SourceMap, span: Span) -> String {
    let (text, base) = sm.file_at(span.lo);
    let start = text[..span.lo - base].rfind('\n').map_or(0, |i| i + 1);
    // Not that of what is declared before it on the same line.
    if text[start..span.lo - base].contains(['{', ',', '(']) {
        return String::new();
    }
    let mut lines: Vec<&str> = Vec::new();
    for line in text[..start].lines().rev() {
        let line = trim(line);
        if line.starts_with("//") {
            let comment = line.trim_start_matches('/');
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
