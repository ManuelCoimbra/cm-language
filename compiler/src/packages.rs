//! Packages: code of others that a program names in its `cm.toml`.
//!
//! A package is a folder with a `cm.toml` that has its name, in a folder of this computer or in a Git repository, where each
//! version is a tag like `v1.2.0`. Of two versions that are needed the newer one is taken, and never one that nobody asked
//! for, so the same `cm.toml` gives the same code today and in a year. `cm.lock` has the commit and a checksum of each
//! package. CM fetches with the `git` of the computer, and nothing of a package runs then.

use crate::diag::{Diagnostics, SourceMap, Span};
use crate::maps::{HashMap, HashSet};
use crate::{cache, lexer, lsp, sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The three numbers of a version.
pub type Version = (u32, u32, u32);

/// A mistake in a file, from one byte to another, and what helps.
struct Problem {
    at: (usize, usize),
    message: String,
    note: String,
}

/// Why something with packages did not work, and what helps. The note can be empty.
pub type Failure = (String, String);

fn failure<T>(message: impl Into<String>, note: impl Into<String>) -> Result<T, Failure> {
    Err((message.into(), note.into()))
}

#[derive(Clone, PartialEq)]
enum Source {
    /// The address of a repository, and a version.
    Git(String, Version),
    /// A folder, from that of the `cm.toml`.
    Path(String),
}

/// A line of `[packages]`.
#[derive(Clone)]
struct Need {
    /// What imports call it.
    name: String,
    source: Source,
    at: (usize, usize),
    /// Where the text of the version is.
    version_at: (usize, usize),
}

/// What is in a `cm.toml`.
#[derive(Default)]
struct Manifest {
    name: String,
    version: Option<Version>,
    /// The oldest CM that it works with.
    cm: Option<Version>,
    license: String,
    needs: Vec<Need>,
    problems: Vec<Problem>,
    /// Where a line can be added to `[packages]`.
    end: Option<usize>,
}

/// What `cm.lock` has of a package from Git.
#[derive(Clone, PartialEq)]
struct Locked {
    address: String,
    version: Version,
    commit: String,
    sum: String,
}

/// A package that a program uses. The first one is the program itself.
pub struct Package {
    /// What its modules are called in this program. No other package and no file of the program has that name.
    pub name: String,
    /// Its folder, as it is shown, with a `/` at the end, or empty.
    pub folder: String,
    /// The name of its first file, without `.cm`.
    pub main: String,
    /// The packages that it can import: where they are in the list.
    pub uses: HashMap<String, usize>,
}

pub fn shown(v: Version) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

fn numbers(text: &str) -> Option<Vec<u32>> {
    text.split('.').map(|n| if n.is_empty() || n.len() > 9 || (n.len() > 1 && n.starts_with('0')) || !n.bytes().all(|b| b.is_ascii_digit()) { None } else { n.parse().ok() }).collect()
}

fn version(text: &str) -> Option<Version> {
    numbers(text).filter(|n| n.len() == 3).map(|n| (n[0], n[1], n[2]))
}

/// Whether a file of CM can have this name, and so an import.
fn is_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().enumerate().all(|(i, b)| b.is_ascii_alphabetic() || b == b'_' || (i > 0 && b.is_ascii_digit())) && name != "std" && !lexer::is_keyword(name)
}

/// What Git can fetch from without sending anything unencrypted. The rest could also be an option of `git`.
fn is_address(text: &str) -> bool {
    let plain = !text.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'));
    let by_ssh = text.starts_with("git@") && text.contains(':');
    plain && (["https://", "ssh://", "file://"].iter().any(|s| text.starts_with(s)) || by_ssh)
}

/// The same for all ways to write an address.
fn trimmed(address: &str) -> &str {
    let a = address.trim_end_matches('/');
    a.strip_suffix(".git").unwrap_or(a)
}

fn same_address(a: &str, b: &str) -> bool {
    trimmed(a).to_lowercase() == trimmed(b).to_lowercase()
}

/// The values of a line `key = "text"` or `key = { a = "text", b = "text" }`, with where their texts are.
type Values = Vec<(String, String, (usize, usize))>;

struct Line<'a> {
    text: &'a str,
    pos: usize,
}

impl Line<'_> {
    fn blank(&mut self) {
        while self.text[self.pos..].starts_with([' ', '\t']) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.blank();
        let found = self.text[self.pos..].starts_with(c);
        self.pos += usize::from(found);
        found
    }

    fn word(&mut self) -> &str {
        self.blank();
        let from = self.pos;
        while self.text[self.pos..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            self.pos += 1;
        }
        &self.text[from..self.pos]
    }

    /// A text in quotes, and where it is without them.
    fn quoted(&mut self) -> Option<(String, (usize, usize))> {
        if !self.eat('"') {
            return None;
        }
        let from = self.pos;
        let end = from + self.text[from..].find('"')?;
        self.pos = end + 1;
        let text = &self.text[from..end];
        (!text.contains('\\')).then(|| (text.to_string(), (from, end)))
    }

    fn at_end(&mut self) -> bool {
        self.blank();
        self.text[self.pos..].is_empty() || self.text[self.pos..].starts_with('#')
    }

    /// The key of the line and its values. The key of a single text is empty.
    fn values(&mut self) -> Option<(String, Values)> {
        let key = self.word().to_string();
        if key.is_empty() || !self.eat('=') {
            return None;
        }
        let mut values = Values::new();
        if self.eat('{') {
            while !self.eat('}') {
                let inner = self.word().to_string();
                if inner.is_empty() || !self.eat('=') {
                    return None;
                }
                let (text, at) = self.quoted()?;
                values.push((inner, text, at));
                if !self.eat(',') && !self.text[self.pos..].starts_with('}') {
                    return None;
                }
            }
        } else {
            let (text, at) = self.quoted()?;
            values.push((String::new(), text, at));
        }
        self.at_end().then_some((key, values))
    }
}

/// The lines of a file, with where each starts, and the section that it is in. The lines `[section]` themselves are not
/// given to `each`, but `each` gets an empty line for them.
fn lines(text: &str, mut each: impl FnMut(&str, usize, &str)) {
    let (mut section, mut start) = (String::new(), 0);
    for whole in text.split_inclusive('\n') {
        let line = whole.trim_end_matches(['\n', '\r']);
        let plain = line.trim_start();
        if plain.starts_with('[') {
            let inside = plain.trim_start_matches('[');
            section = inside.split(']').next().unwrap_or("").trim().to_string();
            each(&section, start, "");
        } else if !plain.is_empty() && !plain.starts_with('#') {
            each(&section, start, line);
        }
        start += whole.len();
    }
}

fn manifest(text: &str) -> Manifest {
    let mut m = Manifest::default();
    let mut problems = Vec::new();
    lines(text, |section, start, line| {
        let line_end = start + text[start..].find('\n').map_or(text.len() - start, |n| n + 1);
        let from = start + line.len() - line.trim_start().len();
        let whole = (from, start + line.trim_end().len().max(from - start));
        let mut wrong = |at: (usize, usize), message: String, note: &str| problems.push(Problem { at, message, note: note.to_string() });
        if section == "packages" {
            m.end = Some(line_end);
        } else if section.starts_with("packages.") && line.is_empty() {
            let end = text[start..].find(['\n', '\r']).map_or(text.len(), |n| start + n);
            wrong((start, end), "a package is written in one line".to_string(), "for example: `charts = { git = \"https://github.com/ana/charts\", version = \"1.2.0\" }`");
        }
        if line.is_empty() || !matches!(section, "package" | "packages") {
            return;
        }
        let read = Line { text: line, pos: 0 }.values();
        let here = |at: (usize, usize)| (start + at.0, start + at.1);
        if section == "package" {
            // Others may be for tools, or for a newer CM.
            let Some((key, values)) = read else { return };
            let Some((_, value, at)) = values.first().filter(|v| v.0.is_empty()) else { return };
            match key.as_str() {
                "name" if is_name(value) => m.name = value.clone(),
                "name" => wrong(here(*at), format!("`{value}` cannot be the name of a package"), "a name has letters, digits and `_`, like the name of a file"),
                "version" => match version(value) {
                    Some(v) => m.version = Some(v),
                    None => wrong(here(*at), format!("`{value}` is not a version"), "a version has three numbers, like `1.2.0`"),
                },
                "cm" => match numbers(value).filter(|n| n.len() == 2 || n.len() == 3) {
                    Some(n) => m.cm = Some((n[0], n[1], n.get(2).copied().unwrap_or(0))),
                    None => wrong(here(*at), format!("`{value}` is not a version of CM"), "write it like `0.23`"),
                },
                "license" => m.license = value.clone(),
                _ => {}
            }
            return;
        }
        const FORM: &str = "write `name = { git = \"https://…\", version = \"1.2.0\" }` or `name = { path = \"../folder\" }`";
        let Some((name, values)) = read else {
            wrong(whole, "this is not a package".to_string(), FORM);
            return;
        };
        let get = |key: &str| values.iter().find(|v| v.0 == key);
        let source = match (values.len(), get("git"), get("version"), get("path")) {
            (2, Some((_, address, at)), Some((_, text, version_at)), None) => {
                if !is_address(address) {
                    wrong(here(*at), format!("CM cannot fetch from `{address}`"), "an address starts with `https://`, `ssh://`, `git@` or `file://`");
                    return;
                }
                let Some(v) = version(text) else {
                    wrong(here(*version_at), format!("`{text}` is not a version"), "a version has three numbers, like `1.2.0`");
                    return;
                };
                (Source::Git(trimmed(address).to_string(), v), here(*version_at))
            }
            (1, None, None, Some((_, path, at))) => (Source::Path(path.clone()), here(*at)),
            _ => {
                wrong(whole, format!("`{name}` does not say where the package is"), FORM);
                return;
            }
        };
        if !is_name(&name) {
            wrong(whole, format!("`{name}` cannot be the name of a package"), "a name has letters, digits and `_`, like the name of a file");
        } else if m.needs.iter().any(|n| n.name == name) {
            wrong(whole, format!("there are two packages with the name `{name}`"), "one of them can have another name here: imports use the name that is before the `=`");
        } else {
            m.needs.push(Need { name, source: source.0, at: whole, version_at: source.1 });
        }
    });
    m.problems = problems;
    m
}

const LOCK_START: &str = "# Written by CM. Keep it together with cm.toml: it says which code the program was built with.\n";

fn read_lock(text: &str) -> Vec<Locked> {
    let mut all: Vec<[String; 4]> = Vec::new();
    lines(text, |section, _, line| {
        if section != "package" {
            return;
        }
        if line.is_empty() {
            all.push(Default::default());
        } else if let (Some((key, values)), Some(last)) = (Line { text: line, pos: 0 }.values(), all.last_mut()) {
            if let Some(i) = ["git", "version", "commit", "sha256"].iter().position(|k| *k == key) {
                last[i] = values[0].1.clone();
            }
        }
    });
    all.into_iter().filter_map(|[address, v, commit, sum]| Some(Locked { address, version: version(&v)?, commit, sum })).collect()
}

fn write_lock(all: &[Locked]) -> String {
    let mut all: Vec<&Locked> = all.iter().collect();
    all.sort_by_key(|l| (l.address.to_lowercase(), l.version));
    let entry = |l: &&Locked| format!("\n[[package]]\ngit = \"{}\"\nversion = \"{}\"\ncommit = \"{}\"\nsha256 = \"{}\"\n", l.address, shown(l.version), l.commit, l.sum);
    LOCK_START.to_string() + &all.iter().map(entry).collect::<String>()
}

// ---- Files ----

/// The folders of a package that are only for whoever writes it, and files that start with a dot, stay with its author.
fn is_left_out(path: &str) -> bool {
    path == "cm.lock" || path.split('/').any(|part| part.starts_with('.')) || path.starts_with("tests/") || path.starts_with("examples/")
}

/// The files of a package, with `/` between folders, in the order of their bytes.
fn files_of(folder: &Path) -> Vec<String> {
    let (mut found, mut next) = (Vec::new(), vec![String::new()]);
    while let Some(inside) = next.pop() {
        for f in std::fs::read_dir(folder.join(&inside)).into_iter().flatten().flatten() {
            let path = format!("{inside}{}", f.file_name().to_string_lossy());
            if f.path().is_dir() {
                if !is_left_out(&format!("{path}/")) {
                    next.push(path + "/");
                }
            } else if !is_left_out(&path) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The checksum of a package: of the names, the sizes and the contents of its files.
fn sum_of(folder: &Path) -> String {
    let mut all = Vec::new();
    for name in files_of(folder) {
        let bytes = std::fs::read(folder.join(&name)).unwrap_or_default();
        all.extend(format!("{name}\0{}\0", bytes.len()).bytes());
        all.extend(bytes);
    }
    sha256::hex(&all)
}

/// The words and signs of a file, also those inside of texts like `"{f(x)}"`. A text itself is a `"` and what it says.
fn words(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    for t in lexer::lex(text, 0, &mut Diagnostics::default()) {
        let lexer::Tok::Str(parts) = &t.tok else {
            all.push(text.get(t.span.lo..t.span.hi).unwrap_or("").to_string());
            continue;
        };
        let mut said = "\"".to_string();
        for p in parts {
            match p {
                lexer::StrPart::Lit(s) => said += s,
                lexer::StrPart::Expr(code, ..) => all.extend(words(code)),
            }
        }
        all.push(said);
    }
    all
}

/// What a package can do besides computing, as far as its files show.
fn abilities(folder: &Path) -> Vec<&'static str> {
    const ALL: [&str; 5] = ["reads or writes files", "uses the network", "starts programs", "reads the environment", "has C, which can do anything"];
    const FILES: [&str; 13] = [
        "append_file", "copy_file", "create_dir", "file_exists", "is_dir", "list_dir", "read_bytes", "read_file", "remove_dir", "remove_file", "rename_file", "write_bytes", "write_file",
    ];
    let mut can = [false; 5];
    for name in files_of(folder).iter().filter(|n| n.ends_with(".cm")) {
        let text = std::fs::read_to_string(folder.join(name)).unwrap_or_default();
        let words = words(&text);
        let mut has_io = false;
        for (i, w) in words.iter().enumerate() {
            match (i.checked_sub(1).map_or("", |b| &words[b]), w.as_str()) {
                ("import", "std") => match words.get(i + 2).map_or("", |w| w) {
                    "io" => has_io = true,
                    "files" => can[0] = true,
                    "net" => can[1] = true,
                    "process" => can[2] = true,
                    "env" => can[3] = true,
                    "c" => can[4] = true,
                    _ => {}
                },
                ("@", "extern" | "link") => can[4] = true,
                (_, "open" | "create" | "append") if has_io => can[0] = true,
                (before, w) if FILES.contains(&w) && !matches!(before, "." | "fn") => can[0] = true,
                _ => {}
            }
        }
    }
    ALL.iter().zip(can).filter(|(_, c)| *c).map(|(a, _)| *a).collect()
}

// ---- Git ----

/// Runs `git`, and gives what it prints, or the reason why it failed.
fn git(args: &[&str], input: Option<&Path>) -> Result<Vec<u8>, String> {
    // Nothing else than these is allowed, also when a server sends the program elsewhere.
    let allowed = ["protocol.allow=never", "protocol.https.allow=always", "protocol.ssh.allow=always", "protocol.file.allow=always"];
    let mut command = Command::new("git");
    command.args(allowed.iter().flat_map(|a| ["-c", a])).args(args).env("LC_ALL", "C").env_remove("GIT_DIR");
    command.stdin(input.and_then(|i| std::fs::File::open(i).ok()).map_or(Stdio::null(), Stdio::from));
    let out = command.output().map_err(|_| "CM fetches packages with `git`, which is not installed here".to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let why = said.lines().find_map(|l| l.strip_prefix("fatal: ")).or(said.lines().last()).unwrap_or("");
    Err(format!("git says: {why}"))
}

/// The versions that a repository has, the newest first.
fn versions(address: &str) -> Result<Vec<Version>, Failure> {
    let listed = git(&["ls-remote", "--tags", "--refs", "--", address], None).map_err(|why| (format!("cannot look into {address}"), why))?;
    let text = String::from_utf8_lossy(&listed).into_owned();
    let mut all: Vec<Version> = text.lines().filter_map(|l| version(l.split_once("\trefs/tags/v")?.1)).collect();
    all.sort();
    all.reverse();
    Ok(all)
}

/// Whether a file with this name can be written on every system, inside its folder.
fn is_safe(path: &str) -> bool {
    path.split('/').all(|p| !p.is_empty() && p != "." && p != "..") && !path.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// Fetches a version into the new folder `to`, and gives its commit. `known` is the commit it had before.
fn fetch(address: &str, v: Version, known: Option<&str>, to: &Path) -> Result<String, Failure> {
    let name = format!("{} {}", last_of(address), shown(v));
    let cannot = format!("cannot fetch {name} from {address}");
    let on_disk = |e: std::io::Error| (cannot.clone(), format!("{e}").split(" (os error").next().unwrap_or("").to_string());
    std::fs::create_dir_all(to.join(".git-files")).map_err(on_disk)?;
    let store = to.join(".git-files");
    let dir = format!("--git-dir={}", store.display());
    let say = |why: String| (cannot.clone(), why);
    eprintln!("fetching {name}");
    git(&["init", "-q", "--bare", "--template=", "--", &store.to_string_lossy()], None).map_err(say)?;
    let get = |what: &str| git(&[&dir, "fetch", "-q", "--depth=1", "--no-tags", "--", address, what], None);
    if let Err(why) = get(&format!("refs/tags/v{}", shown(v))) {
        // The author may have removed the tag. The code can be there still.
        if known.is_none_or(|k| get(k).is_err()) {
            return Err(say(why));
        }
    }
    let commit = String::from_utf8_lossy(&git(&[&dir, "rev-parse", "FETCH_HEAD^{commit}"], None).map_err(say)?).trim().to_string();
    if let Some(known) = known.filter(|k| *k != commit) {
        return failure(
            format!("{name} from {address} is not the code that it was"),
            format!("the author moved the tag `v{}`: it was at commit {} and is at {} now. `cm add {address}@{}` takes the new code", shown(v), short(known), short(&commit), shown(v)),
        );
    }
    // The contents as they are in the repository. `git checkout` could change them, as the settings of this computer say.
    let listed = git(&[&dir, "ls-tree", "-r", "-z", &commit], None).map_err(say)?;
    let listed = String::from_utf8_lossy(&listed).into_owned();
    let mut files: Vec<(&str, &str)> = Vec::new();
    let mut seen = HashSet::default();
    for entry in listed.split('\0').filter(|e| !e.is_empty()) {
        let (about, path) = entry.split_once('\t').unwrap_or_default();
        let about: Vec<&str> = about.split(' ').collect();
        // Links and other repositories inside are not fetched: they lead out of the package.
        if about.len() != 3 || !about[0].starts_with("100") || is_left_out(path) {
            continue;
        }
        if !is_safe(path) {
            return failure(cannot, format!("not every system can have a file with the name `{}`", path.escape_debug()));
        }
        if !seen.insert(path.to_lowercase()) {
            return failure(cannot, format!("the names of two files differ only in capital letters: `{path}`"));
        }
        files.push((path, about[2]));
    }
    let wanted = store.join("wanted");
    std::fs::write(&wanted, files.iter().map(|(_, id)| format!("{id}\n")).collect::<String>()).map_err(on_disk)?;
    let all = git(&[&dir, "cat-file", "--batch"], Some(&wanted)).map_err(say)?;
    let mut at = 0;
    for (path, _) in &files {
        // A line with the size, the contents, and the end of a line.
        let line = at + all[at..].iter().position(|b| *b == b'\n').ok_or_else(|| say("git gave less than it has".to_string()))?;
        let size = String::from_utf8_lossy(&all[at..line]).rsplit(' ').next().and_then(|n| n.parse::<usize>().ok());
        let contents = size.and_then(|n| all.get(line + 1..line + 1 + n)).ok_or_else(|| say("git gave less than it has".to_string()))?;
        let file = to.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).map_err(on_disk)?;
        std::fs::write(&file, contents).map_err(on_disk)?;
        at = line + 2 + contents.len();
    }
    remove_all(&store);
    std::fs::write(to.join(".commit"), &commit).map_err(on_disk)?;
    let text = std::fs::read_to_string(to.join("cm.toml")).map_err(|_| (format!("{name} from {address} is not a package"), "it has no `cm.toml`".to_string()))?;
    let m = manifest(&text);
    let wrong = |why: String| failure(format!("{name} from {address} is not a package"), why);
    if let Some(p) = m.problems.first() {
        return wrong(format!("its `cm.toml` has a mistake: {}", p.message));
    }
    if m.name.is_empty() {
        return wrong("its `cm.toml` has no `name` in `[package]`".to_string());
    }
    if m.version != Some(v) {
        return wrong(format!("the tag is `v{}`, and its `cm.toml` says {}", shown(v), m.version.map_or("nothing".to_string(), shown)));
    }
    if !to.join(format!("{}.cm", m.name)).is_file() {
        return wrong(format!("it has no file `{}.cm`", m.name));
    }
    if m.needs.iter().any(|n| matches!(n.source, Source::Path(_))) {
        return wrong("its `cm.toml` names a folder of its author's computer".to_string());
    }
    for name in files_of(to).iter().filter(|n| n.ends_with(".cm")) {
        if let Some(outside) = embeds_outside(name, &std::fs::read_to_string(to.join(name)).unwrap_or_default()) {
            return wrong(format!("its file `{name}` wants to put `{outside}` of this computer into the program"));
        }
    }
    Ok(commit)
}

/// What a file of a package embeds that is not in the package.
fn embeds_outside(name: &str, text: &str) -> Option<String> {
    let words = words(text);
    let paths = words.windows(3).filter(|w| w[0] == "embed" && w[1] == "(").filter_map(|w| w[2].strip_prefix('"'));
    paths.map(str::to_string).find(|p| {
        let mut depth = name.matches('/').count() as i32;
        let up = p.split('/').any(|part| {
            depth += match part {
                ".." => -1,
                "" | "." => 0,
                _ => 1,
            };
            depth < 0
        });
        up || p.starts_with('/') || p.contains(['\\', ':'])
    })
}

fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

/// The files of Git are read-only, which Windows does not remove.
fn remove_all(folder: &Path) {
    if cfg!(windows) {
        let mut next = vec![folder.to_path_buf()];
        while let Some(f) = next.pop() {
            for f in std::fs::read_dir(f).into_iter().flatten().flatten().map(|f| f.path()) {
                if f.is_dir() {
                    next.push(f);
                } else if let Ok(about) = std::fs::metadata(&f) {
                    let mut p = about.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    p.set_readonly(false);
                    let _ = std::fs::set_permissions(&f, p);
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(folder);
}

/// The last part of an address, for people.
fn last_of(address: &str) -> &str {
    address.rsplit(['/', ':']).next().unwrap_or(address)
}

/// The folder that a version has among the others.
fn folder_name(address: &str, v: Version) -> String {
    let name: String = last_of(address).chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    format!("{name}-{}-{}", shown(v), &sha256::hex(address.to_lowercase().as_bytes())[..8])
}

// ---- What a program uses ----

/// A program with a `cm.toml`, and the packages that it names.
struct Project {
    /// The folder of the `cm.toml`, as it is shown, with a `/` at the end, or empty.
    folder: String,
    text: String,
    manifest: Manifest,
    locked: Vec<Locked>,
    /// Those of `locked` that the program uses.
    looked: Vec<Locked>,
    /// Whether this is a command, and not an editor that shows a file. Only then checksums are looked at, code is fetched
    /// and `cm.lock` is written.
    check: bool,
}

fn absolute(folder: &str) -> String {
    let path = if folder.is_empty() { "." } else { folder };
    let whole = std::path::absolute(path).unwrap_or(PathBuf::from(path)).to_string_lossy().replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in whole.split('/') {
        match part {
            "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            "" if !parts.is_empty() => {}
            _ => parts.push(part),
        }
    }
    parts.join("/") + "/"
}

/// Where the `cm.toml` is that counts for a folder: in it, or in one above.
fn project_folder(folder: &str) -> Option<String> {
    if Path::new(&format!("{folder}cm.toml")).is_file() {
        return Some(folder.to_string());
    }
    let whole = absolute(folder);
    let mut above = whole.trim_end_matches('/');
    while let Some((up, _)) = above.rsplit_once('/') {
        if Path::new(&format!("{up}/cm.toml")).is_file() {
            return Some(format!("{up}/"));
        }
        above = up;
    }
    None
}

/// What stands for a package while it is found out what a program uses.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    /// Without capital letters, and the first number of the version.
    Git(String, u32),
    /// The whole path.
    Path(String),
}

struct Found {
    key: Key,
    folder: String,
    version: Option<Version>,
    address: String,
    manifest: Manifest,
    /// The line of the program's `cm.toml` that it comes from.
    root: usize,
}

impl Project {
    fn open(folder: String, check: bool) -> Project {
        let text = lsp::read(Path::new(&format!("{folder}cm.toml"))).unwrap_or_default();
        let locked = read_lock(&std::fs::read_to_string(format!("{folder}cm.lock")).unwrap_or_default());
        Project { manifest: manifest(&text), folder, text, locked, looked: Vec::new(), check }
    }

    /// The folder of a version of a package, which is fetched if it is not on this computer.
    fn obtain(&mut self, address: &str, v: Version) -> Result<String, Failure> {
        let known = self.locked.iter().find(|l| same_address(&l.address, address) && l.version == v).cloned();
        let name = folder_name(address, v);
        let copied = format!("{}packages/{name}/", self.folder);
        let mut keep = |folder: String, commit: String, sum: String| {
            let entry = Locked { address: address.to_string(), version: v, commit, sum };
            if !self.looked.contains(&entry) {
                self.looked.push(entry);
            }
            Ok(folder)
        };
        if Path::new(&copied).is_dir() {
            let sum = if self.check || known.is_none() { sum_of(Path::new(&copied)) } else { String::new() };
            return match known {
                Some(k) if self.check && k.sum != sum => failure(
                    format!("the files in `{copied}` were changed"),
                    "`cm packages --copy` puts back what the package has. To change it, copy it elsewhere and name it with `path`",
                ),
                Some(k) => keep(copied, k.commit, k.sum),
                None => keep(copied.clone(), std::fs::read_to_string(format!("{copied}.commit")).unwrap_or_default(), sum),
            };
        }
        let Some(store) = cache::packages_folder() else {
            return failure("there is no folder to keep packages in", "`CM_CACHE` is empty. `cm packages --copy`, run with it, puts them beside the program");
        };
        let place = store.join(&name);
        let shown_place = format!("{}/", place.to_string_lossy().replace('\\', "/"));
        if place.is_dir() {
            let commit = std::fs::read_to_string(place.join(".commit")).unwrap_or_default();
            let sum = if self.check || known.is_none() { sum_of(&place) } else { String::new() };
            match &known {
                Some(k) if !self.check || k.sum == sum => return keep(shown_place, k.commit.clone(), k.sum.clone()),
                None if commit.len() >= 40 => return keep(shown_place, commit, sum),
                // Somebody changed it, or the program knows other code by this name: what the author has decides.
                _ => {}
            }
        }
        let new = store.join(cache::temporary_name());
        if !self.check {
            return failure(format!("{} {} is not on this computer yet", last_of(address), shown(v)), format!("`cm packages` fetches it from {address}"));
        }
        let fetched = fetch(address, v, known.as_ref().map(|k| k.commit.as_str()), &new).and_then(|commit| {
            let sum = sum_of(&new);
            if known.as_ref().is_some_and(|k| k.sum != sum) {
                return failure(format!("{} {} from {address} is not the code that it was", last_of(address), shown(v)), "its checksum is not the one in `cm.lock`");
            }
            Ok((commit, sum))
        });
        if let Ok((_, sum)) = &fetched {
            // Another `cm` may have been faster, and use its folder already. Only one with other files makes room.
            if std::fs::rename(&new, &place).is_err() && sum_of(&place) != *sum {
                let old = new.with_extension("old");
                let _ = std::fs::rename(&place, &old);
                remove_all(&old);
                let _ = std::fs::rename(&new, &place);
            }
            if !place.is_dir() {
                remove_all(&new);
                return failure(format!("cannot keep a package in `{}`", store.display()), "");
            }
        }
        remove_all(&new);
        let (commit, sum) = fetched?;
        keep(shown_place, commit, sum)
    }

    /// All packages that the program uses, also through others, each with the version that is enough for all. A failure
    /// comes with the line of the `cm.toml` that led to it.
    fn all(&mut self) -> Result<Vec<Found>, (usize, Failure)> {
        // First everything that anybody asks for, and then of each package the newest of that.
        let mut found: Vec<Found> = Vec::new();
        let mut next: Vec<(String, Need, usize)> = self.manifest.needs.iter().cloned().enumerate().map(|(i, n)| (self.folder.clone(), n, i)).collect();
        next.reverse();
        while let Some((from, need, root)) = next.pop() {
            let failed = |f: Failure| (root, f);
            let key = key_of(&from, &need);
            let version = if let Source::Git(_, v) = need.source { Some(v) } else { None };
            if found.iter().any(|f| f.key == key && (version.is_none() || f.version == version)) {
                continue;
            }
            let (folder, address) = match &need.source {
                Source::Git(address, v) => (self.obtain(address, *v).map_err(failed)?, address.clone()),
                Source::Path(p) => (folder_in(&from, p), String::new()),
            };
            let Ok(text) = lsp::read(Path::new(&format!("{folder}cm.toml"))) else {
                return Err(failed((format!("there is no package in `{folder}`"), format!("looked for the file `{folder}cm.toml`"))));
            };
            let m = manifest(&text);
            if let Some(p) = m.problems.first() {
                let line = text[..p.at.0].matches('\n').count() + 1;
                return Err(failed((format!("`{folder}cm.toml` has a mistake in line {line}: {}", p.message), p.note.clone())));
            }
            if m.name.is_empty() {
                return Err(failed((format!("`{folder}cm.toml` has no name for the package"), "write `name = \"…\"` in the section `[package]`".to_string())));
            }
            let own = version_of_cm();
            if let Some(cm) = m.cm.filter(|cm| *cm > own) {
                return Err(failed((format!("`{}` needs CM {}.{}, and this is {}", m.name, cm.0, cm.1, shown(own)), "a newer CM is at https://github.com/ManuelCoimbra/cm-language".to_string())));
            }
            next.extend(m.needs.iter().rev().map(|n| (folder.clone(), n.clone(), root)));
            found.push(Found { key, folder, version: version.or(m.version), address, manifest: m, root });
        }
        // From the program on, only the newest of each.
        let newest = |key: &Key, found: &[Found]| (0..found.len()).filter(|i| found[*i].key == *key).max_by_key(|i| found[*i].version).unwrap();
        let mut order: Vec<usize> = Vec::new();
        let mut next: Vec<usize> = self.manifest.needs.iter().map(|n| newest(&key_of(&self.folder, n), &found)).collect();
        next.reverse();
        while let Some(i) = next.pop() {
            if !order.contains(&i) {
                order.push(i);
                next.extend(found[i].manifest.needs.iter().rev().map(|n| newest(&key_of(&found[i].folder, n), &found)));
            }
        }
        for (n, i) in order.iter().enumerate() {
            let Key::Git(address, first) = &found[*i].key else { continue };
            for k in &order[..n] {
                if let Key::Git(a, other) = &found[*k].key {
                    if a == address && other != first {
                        let (a, b) = (found[*k].version.unwrap(), found[*i].version.unwrap());
                        let who = |v: Version| {
                            // One that needs exactly this version, or else one with the same first number.
                            let all = std::iter::once(("the program".to_string(), &self.manifest)).chain(order.iter().map(|i| (format!("`{}`", found[*i].manifest.name), &found[*i].manifest)));
                            let needs = all.flat_map(|(who, m)| m.needs.iter().map(move |n| (who.clone(), &n.source)));
                            let mut fits = Vec::from_iter(needs.filter_map(|(who, s)| match s {
                                Source::Git(x, w) if same_address(x, address) && w.0 == v.0 => Some((*w != v, format!("{who} needs {}", shown(*w)))),
                                _ => None,
                            }));
                            fits.sort_by_key(|(other, _)| *other);
                            fits.into_iter().next().map_or(String::new(), |f| f.1)
                        };
                        let text = format!("the program would have `{}` twice, {} and {}", found[*i].manifest.name, shown(a), shown(b));
                        return Err((found[*i].root, (text, format!("{}, and {}. A new first number means that programs may have to change", who(a), who(b)))));
                    }
                }
            }
        }
        let mut taken: Vec<Option<Found>> = found.into_iter().map(Some).collect();
        Ok(order.into_iter().map(|i| taken[i].take().unwrap()).collect())
    }

    /// Writes `cm.lock` if it does not have exactly what the program uses.
    fn write_lock(&self) -> Result<(), Failure> {
        let path = format!("{}cm.lock", self.folder);
        let before = std::fs::read_to_string(&path).ok();
        let now = write_lock(&self.looked);
        if before.as_deref().map(|b| b.replace("\r\n", "\n")) == Some(now.clone()) || (before.is_none() && self.looked.is_empty()) {
            return Ok(());
        }
        std::fs::write(&path, now).map_err(|e| (format!("cannot write `{path}`"), e.to_string()))
    }
}

fn version_of_cm() -> Version {
    version(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

fn folder_in(from: &str, path: &str) -> String {
    let path = path.trim_end_matches('/');
    if Path::new(path).is_absolute() { format!("{path}/") } else { format!("{from}{path}/") }
}

fn key_of(from: &str, need: &Need) -> Key {
    match &need.source {
        Source::Git(address, v) => Key::Git(address.to_lowercase(), v.0),
        Source::Path(p) => Key::Path(absolute(&folder_in(from, p))),
    }
}

/// The packages of a program whose main file is in `folder` and has the name `main`. The first is the program. Mistakes in
/// its `cm.toml` are added to `diags`, and the file to `sm`.
pub fn find(folder: &str, main: &str, sm: &mut SourceMap, diags: &mut Diagnostics) -> Vec<Package> {
    let program = Package { name: String::new(), folder: folder.to_string(), main: main.to_string(), uses: HashMap::default() };
    let mut packages = vec![program];
    let Some(home) = project_folder(folder) else { return packages };
    let mut project = Project::open(home, !lsp::is_running());
    let base = sm.add(&format!("{}cm.toml", project.folder), &project.text);
    let span = |at: (usize, usize)| Span::new(base + at.0, base + at.1);
    for p in &project.manifest.problems {
        diags.error_note(span(p.at), p.message.clone(), p.note.clone());
    }
    let exists = |name: &str| Path::new(&format!("{folder}{name}.cm")).is_file() || Path::new(&format!("{folder}{name}")).is_dir();
    // A program beside the package, such as an example, imports it as others do.
    let itself = &project.manifest.name;
    let beside = !itself.is_empty() && absolute(folder) != absolute(&project.folder) && !exists(itself);
    let found = match project.all() {
        Ok(found) => found,
        Err((root, (message, note))) => {
            let at = span(project.manifest.needs[root].at);
            if note.is_empty() { diags.error(at, message) } else { diags.error_note(at, message, note) }
            return packages;
        }
    };
    if let Err((message, note)) = if project.check { project.write_lock() } else { Ok(()) } {
        diags.error_note(Span::new(base, base), message, note);
    }
    for need in &project.manifest.needs {
        // The folder can be that of the package.
        let own = matches!(&need.source, Source::Path(p) if absolute(&folder_in(&project.folder, p)) == absolute(&format!("{folder}{}/", need.name)));
        if exists(&need.name) && !own {
            let message = format!("`{}` is a package and also a file or folder of the program", need.name);
            diags.error_note(span(need.at), message, "one of them needs another name: imports use the name that is before the `=`");
        }
    }
    let mut names: HashSet<String> = HashSet::default();
    let mut unique = |name: &str| {
        let mut made = name.to_string();
        let mut n = 1;
        // What the program names in its `cm.toml` hides a folder with that name.
        while (exists(&made) && !project.manifest.needs.iter().any(|n| n.name == made)) || made == main || !names.insert(made.clone()) {
            n += 1;
            made = format!("{name}_{n}");
        }
        made
    };
    let at = |key: Key| found.iter().position(|f| f.key == key).map(|i| i + 1);
    let uses = |from: &str, m: &Manifest| -> HashMap<String, usize> { m.needs.iter().filter_map(|n| Some((n.name.clone(), at(key_of(from, n))?))).collect() };
    packages[0].uses = uses(&project.folder, &project.manifest);
    for f in &found {
        let m = &f.manifest;
        let name = unique(&m.name);
        packages.push(Package { name, folder: f.folder.clone(), main: m.name.clone(), uses: uses(&f.folder, m) });
    }
    if beside {
        let m = &project.manifest;
        let uses = packages[0].uses.clone();
        let last = packages.len();
        packages[0].uses.insert(m.name.clone(), last);
        packages.push(Package { name: unique(&m.name), folder: project.folder.clone(), main: m.name.clone(), uses });
    }
    packages
}

impl Package {
    /// The module that `path` names in a file of this package: which package it is in, its name in the program, and its file
    /// without the folder of the package.
    pub fn module(&self, own: usize, all: &[Package], path: &[String]) -> (usize, String, String) {
        let (at, rest) = match self.uses.get(&path[0]) {
            Some(i) => (*i, &path[1..]),
            None => (own, path),
        };
        let p = &all[at];
        let first = at > 0 && (rest.is_empty() || (rest.len() == 1 && rest[0] == p.main));
        let file = if first { format!("{}.cm", p.main) } else { format!("{}.cm", rest.join("/")) };
        let name = match (at, first) {
            (0, _) => rest.join("."),
            (_, true) => p.name.clone(),
            _ => format!("{}.{}", p.name, rest.join(".")),
        };
        (at, name, file)
    }
}

/// What `import` can take after `written`, which ends with `.` unless it is empty, because the program of the file `main` uses
/// packages: their names, or a folder of one of them and the file in it that is the package itself.
pub fn offered(main: &str, written: &str) -> (Vec<String>, Option<(String, String)>) {
    let (folder, file) = main.rsplit_once('/').map_or(("", main), |(folder, file)| (&main[..=folder.len()], file));
    let all = find(folder, file.trim_end_matches(".cm"), &mut SourceMap::default(), &mut Diagnostics::default());
    let Some((name, rest)) = written.split_once('.') else { return (all[0].uses.keys().cloned().collect(), None) };
    let inside = all[0].uses.get(name).map(|i| (format!("{}{}", all[*i].folder, rest.replace('.', "/")), format!("{}{}.cm", all[*i].folder, all[*i].main)));
    (Vec::new(), inside)
}

// ---- Commands ----

/// What `cm add`, `remove`, `update` and `packages` were asked for.
#[derive(Clone, Default)]
pub struct Asked {
    pub names: Vec<String>,
    /// What the program calls the package, with `--as`.
    pub other: Option<String>,
    pub copy: bool,
}

fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn listed(all: &[&str]) -> String {
    match all {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => all.concat(),
    }
}

fn about(folder: &str) -> String {
    let can = abilities(Path::new(folder));
    let files = counted(files_of(Path::new(folder)).len(), "file");
    if can.is_empty() { files } else { format!("{files}; it {}", listed(&can)) }
}

fn here() -> Project {
    Project::open(project_folder("").unwrap_or_default(), true)
}

impl Project {
    /// Stops at the first mistake in the `cm.toml`.
    fn right(self) -> Result<Project, Failure> {
        match self.manifest.problems.first() {
            Some(p) => failure(format!("`{}cm.toml` has a mistake in line {}: {}", self.folder, self.text[..p.at.0].matches('\n').count() + 1, p.message), p.note.clone()),
            None => Ok(self),
        }
    }

    /// Gives the `cm.toml` another text. It is written only when all of its packages are there.
    fn change(self, text: String) -> Result<Vec<Found>, Failure> {
        let mut new = Project { manifest: manifest(&text), text, looked: Vec::new(), ..self }.right()?;
        let found = new.all().map_err(|(_, f)| f)?;
        let path = format!("{}cm.toml", new.folder);
        std::fs::write(&path, &new.text).map_err(|e| (format!("cannot write `{path}`"), e.to_string()))?;
        new.write_lock()?;
        Ok(found)
    }

    fn need(&self, name: &str) -> Result<&Need, Failure> {
        let names: Vec<String> = self.manifest.needs.iter().map(|n| format!("`{}`", n.name)).collect();
        let note = if names.is_empty() { "it uses none".to_string() } else { format!("it uses {}", names.join(", ")) };
        self.manifest.needs.iter().find(|n| n.name == name).ok_or((format!("the program does not use a package `{name}`"), note))
    }
}

/// `cm add`: a version of a repository, or a folder.
pub fn add(asked: &Asked) -> Result<(), Failure> {
    let [what] = &asked.names[..] else { return failure("`cm add` needs the address of a package", "for example `cm add https://github.com/ana/charts`, or a folder: `cm add ../charts`") };
    let mut project = here().right()?;
    let newline = if project.text.contains("\r\n") { "\r\n" } else { "\n" };
    let (written, wanted) = match what.rsplit_once('@') {
        Some((a, v)) if is_address(a) => (a, Some(version(v).ok_or((format!("`{v}` is not a version"), "a version has three numbers, like `1.2.0`".to_string()))?)),
        _ => (what.as_str(), None),
    };
    let (address, source, line) = if is_address(written) {
        let address = trimmed(written).to_string();
        let v = match wanted {
            Some(v) => v,
            None => *versions(&address)?.first().ok_or((format!("{address} has no version yet"), "a version is a tag like `v1.2.0`".to_string()))?,
        };
        // Asking for it again accepts what the author has now.
        project.locked.retain(|l| !(same_address(&l.address, &address) && l.version == v));
        if let Some(store) = cache::packages_folder().filter(|_| wanted.is_some()) {
            remove_all(&store.join(folder_name(&address, v)));
        }
        let line = format!("{{ git = \"{address}\", version = \"{}\" }}", shown(v));
        (address.clone(), Source::Git(address, v), line)
    } else {
        let path = written.replace('\\', "/").trim_end_matches('/').to_string();
        if !Path::new(&path).is_dir() {
            return failure(format!("there is no folder `{path}`"), "an address starts with `https://`, `ssh://`, `git@` or `file://`");
        }
        // The path counts from the `cm.toml`, which can be in a folder above.
        let from = if project.folder.is_empty() || Path::new(&path).is_absolute() { path } else { absolute(&path).trim_end_matches('/').to_string() };
        (from.clone(), Source::Path(from.clone()), format!("{{ path = \"{from}\" }}"))
    };
    let folder = match &source {
        Source::Git(a, v) => project.obtain(a, *v)?,
        Source::Path(p) => folder_in(&project.folder, p),
    };
    let Ok(text) = std::fs::read_to_string(format!("{folder}cm.toml")) else {
        return failure(format!("there is no package in `{folder}`"), format!("looked for the file `{folder}cm.toml`"));
    };
    let its = manifest(&text);
    let name = asked.other.clone().unwrap_or(its.name.clone());
    if !is_name(&name) {
        return failure(format!("`{name}` cannot be the name of a package"), "a name has letters, digits and `_`, like the name of a file");
    }
    let mut text = project.text.clone();
    if let Some(old) = project.manifest.needs.iter().find(|n| n.name == name) {
        let same = match (&old.source, &source) {
            (Source::Git(a, _), Source::Git(b, _)) => same_address(a, b),
            (a, b) => a == b,
        };
        if !same {
            return failure(format!("the program has another package `{name}`"), format!("`cm add {address} --as {name}_2` gives this one another name in the program"));
        }
        text.replace_range(old.at.0..old.at.1, &format!("{name} = {line}"));
    } else {
        let line = format!("{name} = {line}{newline}");
        match project.manifest.end {
            Some(end) => text.insert_str(end, &if text[..end].ends_with('\n') { line } else { format!("{newline}{line}") }),
            None => {
                if !text.is_empty() {
                    text += if text.ends_with('\n') { newline } else { "\n\n" };
                }
                text += &format!("[packages]{newline}{line}");
            }
        }
    }
    let before: Vec<Key> = Project { manifest: manifest(&project.text), text: String::new(), locked: project.locked.clone(), looked: Vec::new(), folder: project.folder.clone(), check: true }
        .all()
        .map_or(Vec::new(), |all| all.into_iter().map(|f| f.key).collect());
    let asked_version = if let Source::Git(_, v) = &source { Some(*v) } else { None };
    let key = key_of(&project.folder, &Need { name: name.clone(), source, at: (0, 0), version_at: (0, 0) });
    let all = project.change(text)?;
    for f in &all {
        let version = f.version.map_or(String::new(), |v| format!(" {}", shown(v)));
        if f.key == key {
            println!("added {name}{version} ({})", about(&f.folder));
            if let (Key::Git(..), Some(v)) = (&key, f.version.filter(|v| Some(*v) != asked_version)) {
                println!("  {} is needed by another package", shown(v));
            }
        }
    }
    for f in all.iter().filter(|f| f.key != key && !before.contains(&f.key)) {
        println!("  with {}{} ({})", f.manifest.name, f.version.map_or(String::new(), |v| format!(" {}", shown(v))), about(&f.folder));
    }
    Ok(())
}

/// `cm remove`.
pub fn remove(asked: &Asked) -> Result<(), Failure> {
    let project = here().right()?;
    if asked.names.is_empty() {
        return failure("`cm remove` needs the name of a package", "");
    }
    let mut text = project.text.clone();
    let mut lines = asked.names.iter().map(|n| project.need(n).map(|n| n.at)).collect::<Result<Vec<_>, _>>()?;
    lines.sort();
    lines.dedup();
    for (from, _) in lines.into_iter().rev() {
        let start = text[..from].rfind('\n').map_or(0, |n| n + 1);
        let end = text[from..].find('\n').map_or(text.len(), |n| from + n + 1);
        text.replace_range(start..end, "");
    }
    project.change(text)?;
    for n in &asked.names {
        println!("removed {n}");
    }
    Ok(())
}

/// `cm update`: the newest versions with the same first number.
pub fn update(asked: &Asked) -> Result<(), Failure> {
    let mut project = here().right()?;
    let mut text = project.text.clone();
    let names: Vec<String> = if asked.names.is_empty() { project.manifest.needs.iter().map(|n| n.name.clone()).collect() } else { asked.names.clone() };
    let mut told = Vec::new();
    let mut needs = names.iter().map(|n| project.need(n).cloned()).collect::<Result<Vec<_>, _>>()?;
    needs.sort_by_key(|n| std::cmp::Reverse(n.at.0));
    for n in needs {
        let Source::Git(address, v) = &n.source else { continue };
        let all = versions(address)?;
        let new = all.iter().copied().find(|w| w.0 == v.0).filter(|w| w > v);
        let mut line = Vec::new();
        if let Some(w) = new {
            let (old, now) = (project.obtain(address, *v)?, project.obtain(address, w)?);
            let before = abilities(Path::new(&old));
            let more: Vec<&str> = abilities(Path::new(&now)).into_iter().filter(|a| !before.contains(a)).collect();
            line.push(format!("{} {} -> {}{}", n.name, shown(*v), shown(w), if more.is_empty() { String::new() } else { format!(" (it now also {})", listed(&more)) }));
            text.replace_range(n.version_at.0..n.version_at.1, &shown(w));
        }
        if let Some(w) = all.first().filter(|w| w.0 > v.0) {
            line.push(format!("{} {} is there too, and programs may have to change for it: `cm add {address}@{}`", n.name, shown(*w), shown(*w)));
        }
        told.push(line);
    }
    let changed = text != project.text;
    if changed {
        project.change(text)?;
    }
    if !changed {
        println!("all packages are the newest");
    }
    for line in told.into_iter().rev().flatten() {
        println!("{line}");
    }
    Ok(())
}

/// `cm packages`: all that the program uses, and with `--copy` a copy of them beside it.
pub fn list(asked: &Asked) -> Result<(), Failure> {
    let mut project = here().right()?;
    if asked.copy {
        let target = format!("{}packages", project.folder);
        let new = format!("{target}/.new");
        // What was changed there is replaced, and what is not used any more goes at the end.
        for l in &project.locked {
            let there = PathBuf::from(format!("{target}/{}", folder_name(&l.address, l.version)));
            if there.is_dir() && sum_of(&there) != l.sum {
                remove_all(&there);
            }
        }
        let all = project.all().map_err(|(_, f)| f)?;
        let copy = |from: &str, to: &str| -> std::io::Result<()> {
            for name in files_of(Path::new(from)).into_iter().chain([".commit".to_string()]) {
                let file = PathBuf::from(format!("{to}/{name}"));
                std::fs::create_dir_all(file.parent().unwrap())?;
                std::fs::write(file, std::fs::read(format!("{from}{name}"))?)?;
            }
            Ok(())
        };
        let cannot = |e: std::io::Error| (format!("cannot copy packages to `{target}`"), e.to_string());
        let mut used = Vec::new();
        // All that were looked at are needed to find out again which versions are enough.
        for l in project.looked.clone() {
            let from = project.obtain(&l.address, l.version)?;
            let name = folder_name(&l.address, l.version);
            if !Path::new(&format!("{target}/{name}")).is_dir() {
                remove_all(Path::new(&new));
                copy(&from, &new).map_err(cannot)?;
                std::fs::rename(&new, format!("{target}/{name}")).map_err(cannot)?;
            }
            used.push(name);
        }
        let count = used.len();
        for there in std::fs::read_dir(&target).into_iter().flatten().flatten() {
            let name = there.file_name().to_string_lossy().into_owned();
            if is_copy(&name) && !used.contains(&name) {
                remove_all(&there.path());
            }
        }
        if count > 0 {
            // Git would write other ends of lines on some computers, and the checksums would be wrong.
            std::fs::write(format!("{target}/.gitattributes"), "* -text\n").map_err(cannot)?;
        }
        project.write_lock()?;
        let paths = all.iter().filter(|f| matches!(f.key, Key::Path(_))).count();
        println!("copied {} to `{target}`{}", counted(count, "package"), if paths > 0 { ". Those with `path` stay where they are" } else { "" });
        return Ok(());
    }
    let all = project.all().map_err(|(_, f)| f)?;
    project.write_lock()?;
    if all.is_empty() {
        println!("the program uses no packages");
    }
    for f in &all {
        let version = f.version.map_or(String::new(), |v| format!(" {}", shown(v)));
        let from = if f.address.is_empty() { f.folder.trim_end_matches('/') } else { &f.address };
        println!("{}{version}  {from}", f.manifest.name);
        let license = if f.manifest.license.is_empty() { "no license" } else { &f.manifest.license };
        println!("    {license}; {}", about(&f.folder));
    }
    Ok(())
}

/// Whether a folder in `packages` has a name that `folder_name` gives.
fn is_copy(name: &str) -> bool {
    let parts: Vec<&str> = name.rsplitn(3, '-').collect();
    parts.len() == 3 && parts[0].len() == 8 && parts[0].bytes().all(|b| b.is_ascii_hexdigit()) && version(parts[1]).is_some()
}
