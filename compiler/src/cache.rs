//! The programs that `cm run` has built, kept so that running an unchanged program again does not
//! need the C compiler.
//!
//! Each program has a folder with the executable and its key: the generated C, which has all of the
//! program in it, and the C compiler that was asked for. Keys are compared whole; the folder's name
//! is only a hash to find them. The cache is in a folder of the user, where nobody else can put a
//! program. Anything that goes wrong with it only means building again.
//!
//! In the folder `parts` is what the C compiler made of the parts of big programs and of C files that
//! programs link with. The names are hashes of all that it was made from.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How many programs are kept.
const KEEP: usize = 64;
/// A program used less than this ago is never removed: it may be about to start.
const IN_USE: Duration = Duration::from_secs(60 * 60);
/// How many objects are kept, and how long one that nothing uses.
const KEEP_OBJECTS: usize = 4000;
const UNUSED: Duration = Duration::from_secs(30 * 24 * 60 * 60);

pub struct Cache {
    folder: PathBuf,
    key: String,
}

impl Cache {
    /// The place for a program. `None` without a folder for it, or with an empty `CM_CACHE`.
    /// `folders` are those where its libraries are looked for.
    pub fn open(c_code: &str, folders: &[String], mode: &str) -> Option<Cache> {
        let folder = cache_folder()?;
        let cc = std::env::var("CM_CC").unwrap_or_default();
        let folders: Vec<String> = folders.iter().filter_map(|f| Some(std::path::absolute(f).ok()?.to_string_lossy().into_owned())).collect();
        Some(Cache { folder, key: format!("{} {}{mode} {}\n{c_code}", env!("CARGO_PKG_VERSION"), cc.trim(), folders.join("|")) })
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
        for left in std::fs::read_dir(dir).ok()?.flatten().filter(|f| f.path() != program_in(dir)) {
            let _ = std::fs::remove_file(left.path());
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

pub fn temporary_name() -> String {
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

fn cache_folder() -> Option<PathBuf> {
    let folder = match std::env::var_os("CM_CACHE") {
        Some(f) if f.is_empty() => return None,
        Some(f) => PathBuf::from(f),
        None => user_folder()?,
    };
    std::fs::create_dir_all(&folder).ok()?;
    // A relative path would be looked for in PATH, or in another folder.
    std::path::absolute(folder).ok()
}

/// The folder for packages from Git. `None` if nothing is kept.
pub fn packages_folder() -> Option<PathBuf> {
    let folder = cache_folder()?.join("packages");
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// The folder for objects. `None` if they are not kept.
pub fn objects() -> Option<PathBuf> {
    let folder = cache_folder()?.join("parts");
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// The name of the object that is made from all of `from`.
pub fn object_name(from: &[&[u8]]) -> String {
    // Two hashes, so that two objects never have the same name.
    let hash = |seed: u8| {
        let mut h = DefaultHasher::new();
        (seed, env!("CARGO_PKG_VERSION"), from).hash(&mut h);
        h.finish()
    };
    format!("{:016x}{:016x}.o", hash(0), hash(1))
}

/// Whether the object is there. It counts as used now.
pub fn has_object(path: &Path) -> bool {
    // The file is only written whole, see `keep_object`.
    std::fs::File::options().write(true).open(path).is_ok_and(|f| f.set_modified(SystemTime::now()).is_ok())
}

/// Where to make the object `path` before `keep_object`, so that another `cm` never sees half of it.
pub fn new_object(path: &Path) -> PathBuf {
    path.with_file_name(format!("{}-{}", temporary_name(), path.file_name().unwrap_or_default().to_string_lossy()))
}

pub fn keep_object(made: &Path, path: &Path) -> Result<(), String> {
    // Another `cm` may have made the same one meanwhile, and its linker may be reading it.
    std::fs::rename(made, path).or_else(|e| if path.is_file() { std::fs::remove_file(made) } else { Err(e) }).map_err(|e| format!("cannot write `{}`: {e}", path.display()))
}

/// Removes the objects that nothing used for long.
pub fn clean_objects(folder: &Path) {
    let Ok(list) = std::fs::read_dir(folder) else { return };
    let time = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let mut files: Vec<(SystemTime, PathBuf)> = list.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "o")).map(|e| (time(&e), e.path())).collect();
    files.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    for (i, (time, path)) in files.iter().enumerate() {
        let age = time.elapsed().unwrap_or_default();
        let temporary = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("new-"));
        if age > UNUSED || (age > IN_USE && (temporary || i >= KEEP_OBJECTS)) {
            let _ = std::fs::remove_file(path);
        }
    }
}
