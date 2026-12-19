//! The programs that `cm run` has built, kept so that running an unchanged program again does not
//! need the C compiler.
//!
//! Each program has a folder with the executable and its key: the generated C, which has all of the
//! program in it, and the C compiler that was asked for. Keys are compared whole; the folder's name
//! is only a hash to find them. The cache is in a folder of the user, where nobody else can put a
//! program. Anything that goes wrong with it only means building again.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How many programs are kept.
const KEEP: usize = 64;
/// A program used less than this ago is never removed: it may be about to start.
const IN_USE: Duration = Duration::from_secs(60 * 60);

pub struct Cache {
    folder: PathBuf,
    key: String,
}

impl Cache {
    /// The place for a program. `None` without a folder for it, or with an empty `CM_CACHE`.
    /// `folders` are those where its libraries are looked for.
    pub fn open(c_code: &str, folders: &[String]) -> Option<Cache> {
        let folder = match std::env::var_os("CM_CACHE") {
            Some(f) if f.is_empty() => return None,
            Some(f) => PathBuf::from(f),
            None => user_folder()?,
        };
        std::fs::create_dir_all(&folder).ok()?;
        // A relative path would be looked for in PATH, or in another folder.
        let folder = std::path::absolute(folder).ok()?;
        let cc = std::env::var("CM_CC").unwrap_or_default();
        let folders: Vec<String> = folders.iter().filter_map(|f| Some(std::path::absolute(f).ok()?.to_string_lossy().into_owned())).collect();
        Some(Cache { folder, key: format!("{} {} {}\n{c_code}", env!("CARGO_PKG_VERSION"), cc.trim(), folders.join("|")) })
    }

    fn entry(&self) -> PathBuf {
        let mut h = DefaultHasher::new();
        self.key.hash(&mut h);
        self.folder.join(format!("{:016x}", h.finish()))
    }

    /// The program, if it was built before.
    pub fn find(&self) -> Option<PathBuf> {
        let entry = self.entry();
        let key = entry.join("key");
        if std::fs::read(&key).ok()? != self.key.as_bytes() {
            return None;
        }
        let exe = program_in(&entry);
        if !exe.is_file() {
            return None;
        }
        // The time of the last use decides what is removed.
        if let Ok(f) = std::fs::File::options().write(true).open(&key) {
            let _ = f.set_modified(SystemTime::now());
        }
        Some(exe)
    }

    /// A new folder to build the program in. It becomes the program's place with `keep`.
    pub fn build_folder(&self) -> Option<PathBuf> {
        let dir = self.folder.join(temporary_name());
        std::fs::create_dir(&dir).ok()?;
        Some(dir)
    }

    /// Keeps what was built in `dir`. `None` if it could not: then it is still in `dir`.
    pub fn keep(&self, dir: &Path) -> Option<PathBuf> {
        for left in ["program.c", "program.obj"] {
            let _ = std::fs::remove_file(dir.join(left));
        }
        std::fs::write(dir.join("key"), &self.key).ok()?;
        let entry = self.entry();
        // One with the same hash, or without all its files. The same program built by another `cm`
        // at this moment stays.
        if entry.exists() && self.find().is_none() {
            remove(&entry);
        }
        // The folder takes its place whole, so another `cm` never sees half of it.
        std::fs::rename(dir, &entry).ok()?;
        self.clean();
        Some(program_in(&entry))
    }

    /// Removes the programs not used for longest, and what an interrupted `cm` left.
    fn clean(&self) {
        let Ok(list) = std::fs::read_dir(&self.folder) else { return };
        let mut entries: Vec<(SystemTime, PathBuf)> = Vec::new();
        for e in list.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            // `CM_CACHE` may be a folder with other things in it.
            let ours = name.starts_with("new-") || (name.len() == 16 && name.bytes().all(|b| b.is_ascii_hexdigit()));
            if !ours || !path.is_dir() {
                continue;
            }
            let time = std::fs::metadata(path.join("key")).or_else(|_| e.metadata()).and_then(|m| m.modified());
            entries.push((time.unwrap_or(SystemTime::UNIX_EPOCH), path));
        }
        entries.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
        for (i, (time, path)) in entries.iter().enumerate() {
            let old = time.elapsed().is_ok_and(|t| t > IN_USE);
            let temporary = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("new-"));
            if old && (temporary || i >= KEEP) {
                remove(path);
            }
        }
    }
}

pub fn program_in(dir: &Path) -> PathBuf {
    dir.join(format!("program{}", std::env::consts::EXE_SUFFIX))
}

fn temporary_name() -> String {
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("new-{}-{nanos}", std::process::id())
}

/// Removes a program's folder. Renaming it first takes it away at once; Windows refuses that while
/// the program runs, and then it stays.
fn remove(entry: &Path) {
    let away = entry.with_file_name(temporary_name());
    if std::fs::rename(entry, &away).is_ok() {
        let _ = std::fs::remove_dir_all(&away);
    }
}

fn user_folder() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Caches")
    } else {
        var("XDG_CACHE_HOME").or_else(|| var("HOME").map(|h| h.join(".cache")))?
    };
    Some(base.join("cm").join("run"))
}
