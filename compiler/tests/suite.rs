//! Runs the CM test suite in `../tests`:
//! - `run/*.cm`: must compile and print exactly `*.out` (optional `// exit: N`), and free every
//!   allocation before it ends (checked with `CM_LEAK_CHECK`).
//! - `fail/*.cm`: must fail to compile with every `// error: <text>` message.
//! - `panic/*.cm`: must compile, then panic (exit 101) with `// panic: <text>` on stderr.

use std::path::{Path, PathBuf};
use std::process::Command;

fn cm() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_cm"));
    c.env("CM_CACHE", ""); // always build
    c
}

fn cases(dir: &str) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests").join(dir);
    let mut v: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", root.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "cm"))
        .collect();
    v.sort();
    assert!(!v.is_empty(), "no tests in {dir}");
    v
}

fn directives(src: &str, key: &str) -> Vec<String> {
    let prefix = format!("// {key}:");
    src.lines()
        .filter_map(|l| l.trim().strip_prefix(&prefix).map(|r| r.trim().to_string()))
        .collect()
}

fn normalize(s: &[u8]) -> String {
    String::from_utf8_lossy(s).replace("\r\n", "\n")
}

#[test]
fn run_programs() {
    let mut failures = Vec::new();
    for path in cases("run") {
        let src = std::fs::read_to_string(&path).unwrap();
        let expected = std::fs::read_to_string(path.with_extension("out")).unwrap_or_default().replace("\r\n", "\n");
        let exit: i32 = directives(&src, "exit").first().map_or(0, |s| s.parse().unwrap());
        let out = cm().arg("run").arg(&path).current_dir(std::env::temp_dir()).env("CM_LEAK_CHECK", "1").output().unwrap();
        let stdout = normalize(&out.stdout);
        let stderr = normalize(&out.stderr);
        let leak = stderr.lines().find_map(|l| l.strip_prefix("cm: live allocations at exit: "));
        if leak.is_some_and(|n| n != "0") || (leak.is_none() && exit == 0) {
            failures.push(format!("{}: memory leak: {stderr}", path.display()));
        }
        if out.status.code() != Some(exit) || stdout != expected {
            failures.push(format!(
                "{}: exit {:?} (want {exit})\n--- stdout\n{stdout}\n--- want\n{expected}\n--- stderr\n{}",
                path.display(),
                out.status.code(),
                normalize(&out.stderr)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The programs again, with the checks of the C compiler for wrong use of memory, for what C does not define, and for threads
/// that use the same memory at the same time.
#[test]
#[cfg(target_os = "linux")]
fn checked_programs() {
    let temp = std::env::temp_dir().join(format!("cm-checked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let mut jobs: Vec<(PathBuf, &str, i32)> = Vec::new();
    for path in cases("run") {
        let src = std::fs::read_to_string(&path).unwrap();
        let exit = directives(&src, "exit").first().map_or(0, |s| s.parse().unwrap());
        jobs.push((path.clone(), "address,undefined", exit));
        if src.contains("import std.thread") {
            jobs.push((path, "thread", exit));
        }
    }
    jobs.extend(cases("panic").into_iter().map(|p| (p, "address,undefined", 101)));
    let (next, failures) = (std::sync::atomic::AtomicUsize::new(0), std::sync::Mutex::new(Vec::new()));
    let check = || {
        while let Some((path, checks, exit)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let name = path.file_stem().unwrap().to_str().unwrap();
            let folder = path.parent().unwrap();
            let exe = temp.join(format!("{}-{name}-{}", folder.file_name().unwrap().to_str().unwrap(), &checks[..6]));
            let c = exe.with_extension("c");
            let made = cm().arg("emit-c").arg(path).arg("-o").arg(&c).output().unwrap();
            let mut cc = Command::new("cc");
            cc.args(["-std=c11", "-w", "-g1", "-fno-sanitize-recover=undefined"]).arg(format!("-fsanitize={checks}")).arg(&c);
            // What a program links with.
            let own = folder.join(format!("{name}.c"));
            if own.exists() {
                cc.arg(own);
            }
            if name == "c_systems" {
                cc.arg(folder.join("native/twice.c")).arg("-I").arg(folder.join("native/include"));
            }
            let built = cc.arg("-o").arg(&exe).args(["-lm", "-pthread", "-ldl"]).output().unwrap();
            if !made.status.success() || !built.status.success() {
                failures.lock().unwrap().push(format!("{name}: {}{}", normalize(&made.stderr), normalize(&built.stderr)));
                continue;
            }
            // A panic leaves what the program had.
            let leaks = if *exit == 0 { "detect_leaks=1" } else { "detect_leaks=0" };
            let out = Command::new(&exe).current_dir(&temp).env("ASAN_OPTIONS", leaks).stdin(std::process::Stdio::null()).output().unwrap();
            let expected = std::fs::read_to_string(path.with_extension("out")).ok();
            let (stdout, stderr) = (normalize(&out.stdout), normalize(&out.stderr));
            if out.status.code() != Some(*exit)
                || expected.is_some_and(|e| stdout != normalize(e.as_bytes()))
                || stderr.contains("Sanitizer")
                || stderr.contains("runtime error")
            {
                failures.lock().unwrap().push(format!("{name} ({checks}): exit {:?} (want {exit})\n{stderr}", out.status.code()));
            }
            let _ = std::fs::remove_file(&exe);
        }
    };
    std::thread::scope(|s| (0..std::thread::available_parallelism().map_or(2, |n| n.get())).for_each(|_| drop(s.spawn(check))));
    let _ = std::fs::remove_dir_all(&temp);
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn compile_errors() {
    let mut failures = Vec::new();
    for path in cases("fail") {
        let src = std::fs::read_to_string(&path).unwrap();
        let wanted = directives(&src, "error");
        assert!(!wanted.is_empty(), "{} has no `// error:` line", path.display());
        let out = cm().arg("build").arg(&path).arg("-o").arg(std::env::temp_dir().join("cm-should-not-exist")).output().unwrap();
        let stderr = normalize(&out.stderr);
        if out.status.code() != Some(1) {
            failures.push(format!("{}: exit {:?}, want 1\n{stderr}", path.display(), out.status.code()));
            continue;
        }
        for w in &wanted {
            if !stderr.contains(w.as_str()) {
                failures.push(format!("{}: missing error `{w}`\n{stderr}", path.display()));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn runtime_panics() {
    let mut failures = Vec::new();
    for path in cases("panic") {
        let src = std::fs::read_to_string(&path).unwrap();
        let wanted = directives(&src, "panic");
        let out = cm().arg("run").arg(&path).output().unwrap();
        let stderr = normalize(&out.stderr);
        if out.status.code() != Some(101) {
            failures.push(format!("{}: exit {:?}, want 101\n{stderr}", path.display(), out.status.code()));
        }
        for w in &wanted {
            if !stderr.contains(&format!("panic: {w}")) {
                failures.push(format!("{}: missing panic `{w}`\n{stderr}", path.display()));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn json_diagnostics() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fail/undefined.cm");
    let out = cm().args(["check", "--message-format=json"]).arg(&path).output().unwrap();
    let stdout = normalize(&out.stdout);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout.contains("\"line\":2,\"column\":7"), "{stdout}");
    assert!(stdout.contains("\"message\":\"undefined name `nope`\""), "{stdout}");
}

/// The examples of the guide print what it says: a `rust` block and the `text` block after it. A block
/// that starts with a name, as in `// money.cm`, is a file for the others.
#[test]
fn guide() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/GUIDE.md")).unwrap().replace("\r\n", "\n");
    let temp = std::env::temp_dir().join(format!("cm-guide-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    let mut program = None;
    let mut tried = 0;
    let mut parts = text.split("\n```");
    parts.next();
    while let Some(block) = parts.next() {
        let (kind, body) = block.split_once('\n').unwrap_or((block, ""));
        let body = format!("{body}\n");
        match kind {
            "rust" => {
                let name = body.lines().next().and_then(|l| l.strip_prefix("// ")).filter(|n| n.ends_with(".cm") && !n.contains(' '));
                program = if name.is_none() { Some(body.clone()) } else { None };
                std::fs::write(temp.join(name.unwrap_or("example.cm")), &body).unwrap();
            }
            "text" => {
                let program = program.take().expect("a program before its output");
                let out = cm().args(["run", "example.cm"]).current_dir(&temp).output().unwrap();
                assert_eq!(normalize(&out.stdout), body, "\n{program}\n{}", normalize(&out.stderr));
                tried += 1;
            }
            _ => {}
        }
        parts.next(); // what follows the block
    }
    assert!(tried > 10, "{tried} examples");
    let out = cm().args(["check", "wrong.cm"]).current_dir(&temp).output().unwrap();
    assert!(text.contains(&normalize(&out.stderr)), "{}", normalize(&out.stderr));
    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn doctor() {
    let out = cm().arg("doctor").output().unwrap();
    assert!(out.status.success() && normalize(&out.stdout).contains("A test program: works"), "{}", normalize(&out.stdout));
}

/// The compiler written in CM (`selfhost/`) must give the tokens, the checked programs and the errors of
/// the one in Rust, for every CM file of the repository and for broken copies of them. It must make
/// the same C from every file, itself included, and working programs.
/// Programs that nobody writes on purpose: very long lines, files that are not text, and copies of `files` where some words are
/// gone, moved or in the place of others.
fn odd_files(temp: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let folder = temp.join("odd");
    std::fs::create_dir_all(&folder).unwrap();
    let mut all = Vec::new();
    let mut add = |name: &str, text: &[u8]| {
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        all.push(path);
    };
    let chain = |name: &str| format!("let x = 3\nif x == 1 {{ print(\"日本\") }}{}\n", format!(" else if x == {name} {{ print(\"é\") }}").repeat(3000));
    add("long_line.cm", chain("2").as_bytes());
    add("long_wrong_line.cm", chain("é").as_bytes());
    add("long_unknown.cm", chain("y").as_bytes());
    add("long_word.cm", format!("let a = {}\n\tprint({})", "x".repeat(2000), "é".repeat(1000)).as_bytes());
    add("not_text.cm", b"print(\"\xff\")\n");
    add("imports_not_text.cm", b"import not_text\nprint(1)\n");
    add("empty.cm", b"");
    // Always the same ones.
    let mut state = 1u64;
    let mut random = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    let texts: Vec<String> = files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).filter(|t| t.len() < 6000).collect();
    for i in 0..400 {
        let text = &texts[random(texts.len())];
        let mut pieces: Vec<&str> = text.split_inclusive(|c: char| !c.is_alphanumeric()).collect();
        for _ in 0..random(3) + 1 {
            let (a, b) = (random(pieces.len()), random(pieces.len()));
            match random(4) {
                0 => drop(pieces.remove(a)),
                1 => pieces.insert(a, pieces[b]),
                2 => pieces.swap(a, b),
                _ => pieces[a] = pieces[b],
            }
            if pieces.len() < 2 {
                break;
            }
        }
        add(&format!("damaged_{i}.cm"), pieces.concat().as_bytes());
    }
    all
}

#[test]
fn compiler_in_cm() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let temp = std::env::temp_dir().join(format!("cm-selfhost-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    let mut files = Vec::new();
    let mut folders: Vec<PathBuf> = ["tests", "examples", "selfhost", "compiler/src", "tools"].iter().map(|d| root.join(d)).collect();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|x| x == "cm") {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut whole = files.clone();
    whole.extend(odd_files(&temp, &files));
    // Broken copies: the end is missing, or some of the words and signs are.
    for (i, path) in files.clone().iter().enumerate() {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        let pieces: Vec<&str> = text.split_inclusive(|c: char| !c.is_alphanumeric()).collect();
        let cut: String = pieces[..pieces.len() * (i % 7 + 1) / 8].concat();
        let without = |step: usize| pieces.iter().enumerate().filter(|(n, _)| n % step != i % step).map(|(_, p)| *p).collect::<String>();
        for (k, broken) in [cut, without(97), without(23)].iter().enumerate() {
            let copy = temp.join(format!("{i}-{k}.cm"));
            std::fs::write(&copy, broken).unwrap();
            files.push(copy);
        }
    }
    let exe = temp.join(format!("main{}", std::env::consts::EXE_SUFFIX));
    let built = cm().arg("build").arg(root.join("selfhost/main.cm")).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "{}", normalize(&built.stderr));
    edit_with(Command::new(&exe), "cm");
    rename_with(Command::new(&exe), "cm");
    complete_with(Command::new(&exe), "cm");
    // A command line can only be so long.
    for (what, some) in ["tokens", "tree", "decls", "checked"].iter().flat_map(|w| files.chunks(100).map(move |c| (w, c))) {
        let mut ours = Command::new(&exe);
        ours.arg(what);
        let ours = ours.args(some).env("CM_LEAK_CHECK", "1").output().unwrap();
        let theirs = cm().arg(what).arg(&some[0]).arg("--").args(&some[1..]).output().unwrap();
        assert!(normalize(&ours.stderr).contains("live allocations at exit: 0"), "{}", normalize(&ours.stderr));
        let (ours, theirs) = (normalize(&ours.stdout), normalize(&theirs.stdout));
        // The two languages may write the same number differently.
        let same = |a: &str, b: &str| {
            let float = |s: &str| s.split_once(" float ").map(|(at, x)| (at.to_string(), x.parse::<f64>().ok().map(f64::to_bits)));
            a == b || (float(a).is_some_and(|(_, x)| x.is_some()) && float(a) == float(b))
        };
        let mut file = "";
        for (a, b) in ours.lines().zip(theirs.lines()) {
            if b.starts_with("file ") {
                file = b;
            }
            assert!(same(a, b), "{what} of {file}\n  in CM:   {a}\n  in Rust: {b}");
        }
        assert_eq!(ours.lines().count(), theirs.lines().count());
    }

    // The C of every program, or its errors as they are shown.
    let in_cm = |command: &str| {
        let mut c = Command::new(&exe);
        c.arg(command).env("CM_LEAK_CHECK", "1");
        c
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let compare = || {
        while let Some(path) = whole.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let name = path.display();
            let c_file = |who: &str| temp.join(format!("{who}-{:?}.c", std::thread::current().id()));
            let (our_c, their_c) = (c_file("ours"), c_file("theirs"));
            let ours = in_cm("emit-c").arg(path).arg("-o").arg(&our_c).output().unwrap();
            let theirs = cm().arg("emit-c").arg(path).arg("-o").arg(&their_c).output().unwrap();
            let errors = normalize(&ours.stderr);
            let errors = errors.strip_suffix("cm: live allocations at exit: 0\n").unwrap_or(&errors);
            assert_eq!(errors, normalize(&theirs.stderr), "errors of {name}");
            // Many errors in a long line do not show all of it each time.
            assert!(errors.len() < 20_000_000, "{name}: {} bytes of errors", errors.len());
            assert!(matches!(theirs.status.code(), Some(0..=2)), "{name}: {:?}", theirs.status.code());
            assert_eq!(ours.status.code(), theirs.status.code(), "{name}");
            if theirs.status.success() {
                assert!(normalize(&ours.stderr).contains("live allocations at exit: 0"), "{name}: {}", normalize(&ours.stderr));
                let (ours, theirs) = (std::fs::read_to_string(&our_c).unwrap(), std::fs::read_to_string(&their_c).unwrap());
                for (i, (a, b)) in ours.lines().zip(theirs.lines()).enumerate() {
                    assert_eq!(a, b, "line {} of the C of {name}", i + 1);
                }
                assert_eq!(ours.len(), theirs.len(), "the C of {name}");
                // With what a debugger needs.
                in_cm("emit-c").arg("--debug").arg(path).arg("-o").arg(&our_c).output().unwrap();
                cm().args(["emit-c", "--debug"]).arg(path).arg("-o").arg(&their_c).output().unwrap();
                assert!(std::fs::read(&our_c).unwrap() == std::fs::read(&their_c).unwrap(), "the C of {name} for a debugger");
            } else {
                let ours = in_cm("check").arg("--message-format=json").arg(path).output().unwrap();
                let theirs = cm().args(["check", "--message-format=json"]).arg(path).output().unwrap();
                assert_eq!(normalize(&ours.stdout), normalize(&theirs.stdout), "errors of {name} as JSON");
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            s.spawn(compare);
        }
    });

    // The C of a library and its header.
    let big = temp.join("big.cm");
    std::fs::write(&big, big_library()).unwrap();
    for library in [&root.join("tests/library/shapes.cm"), &root.join("tests/library/panics.cm"), &root.join("tests/library/lists.cm"), &big] {
        let made = |mut command: Command, who: &str| {
            let folder = temp.join(who);
            std::fs::create_dir_all(&folder).unwrap();
            let out = command.arg("--lib").arg(library).arg("-o").arg(folder.join("library.c")).output().unwrap();
            assert!(out.status.success(), "{}", normalize(&out.stderr));
            let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
            (read("library.c"), read(&format!("{}.h", library.file_stem().unwrap().to_str().unwrap())))
        };
        let mut command = cm();
        command.arg("emit-c");
        assert!(made(in_cm("emit-c"), "our-library") == made(command, "their-library"), "{}", library.display());
    }
    for text in ["fn f() {}\n", "@export(\"C\")\nfn f() {}\nlet a = 1\nf()\n"] {
        let file = temp.join("wrong.cm");
        std::fs::write(&file, text).unwrap();
        let ours = in_cm("check").args(["--lib", "--message-format=json"]).arg(&file).output().unwrap();
        let theirs = cm().args(["check", "--lib", "--message-format=json"]).arg(&file).output().unwrap();
        assert_eq!(normalize(&ours.stdout), normalize(&theirs.stdout));
        assert_eq!(theirs.status.code(), Some(1));
    }

    // Both make the same parts of a big program.
    let parts = |mut command: Command, who: &str| {
        let folder = temp.join(who);
        std::fs::create_dir_all(&folder).unwrap();
        let out = command.arg(root.join("selfhost/main.cm")).arg("-o").arg(&folder).output().unwrap();
        assert!(out.status.success(), "{}", normalize(&out.stderr));
        read_parts(&folder)
    };
    let mut command = cm();
    command.arg("parts");
    let (ours, theirs) = (parts(in_cm("parts"), "our-parts"), parts(command, "their-parts"));
    assert!(theirs.len() > 5, "{} parts", theirs.len());
    assert!(ours == theirs, "the parts of the compiler in CM");

    // It runs the C compiler by itself.
    let source = temp.join("arguments.cm");
    std::fs::write(&source, "for a in args() { print(a) }\nexit(args().len())\n").unwrap();
    let ran = in_cm("run").arg(&source).args(["--", "one", "two words"]).output().unwrap();
    assert_eq!(ran.status.code(), Some(2), "{}", normalize(&ran.stderr));
    assert_eq!(normalize(&ran.stdout), "one\ntwo words\n");
    let program = temp.join(format!("built{}", std::env::consts::EXE_SUFFIX));
    let built = in_cm("build").arg(&source).arg("-o").arg(&program).output().unwrap();
    assert!(built.status.success(), "{}", normalize(&built.stderr));
    assert_eq!(normalize(&Command::new(&program).arg("three").output().unwrap().stdout), "three\n");
    check_tests(|| Command::new(&exe));
    check_calls(|| Command::new(&exe));
    check_warnings(|| Command::new(&exe));
    check_format(|| Command::new(&exe), "cm");
    check_packages(|| Command::new(&exe), "cm");
    // Both give every file the same form, also those that are broken, and it means the same as before.
    let forms = ["our-form", "their-form"].map(|who| temp.join(who));
    for (folder, mut command) in forms.iter().zip([Command::new(&exe), cm()]) {
        std::fs::create_dir_all(folder).unwrap();
        for (i, path) in files.iter().enumerate() {
            std::fs::copy(path, folder.join(format!("{i}.cm"))).unwrap();
        }
        command.args(["fmt", "."]).current_dir(folder).output().unwrap();
    }
    let read = |folder: &Path, i: usize| std::fs::read(folder.join(format!("{i}.cm"))).unwrap();
    for (i, path) in files.iter().enumerate() {
        assert!(read(&forms[0], i) == read(&forms[1], i), "the form of {}", path.display());
    }
    assert!((0..files.len()).any(|i| read(&forms[0], i) != std::fs::read(&files[i]).unwrap()));
    let again = Command::new(&exe).args(["fmt", "."]).current_dir(&forms[0]).output().unwrap();
    assert!(normalize(&again.stderr).contains(": error: "));
    for (i, path) in files.iter().enumerate() {
        assert!(read(&forms[0], i) == read(&forms[1], i), "the form of {}, once more", path.display());
    }
    #[cfg(unix)]
    assert!(check_apps(|| Command::new(&exe), "ours") == check_apps(cm, "theirs"), "the apps for Android");
    let _ = std::fs::remove_dir_all(&temp);
}

/// `cm test`: what it says of tests that pass, fail, panic and end the program.
#[test]
fn tests_in_cm() {
    check_tests(cm);
}

fn check_tests(compiler: impl Fn() -> Command) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/testing");
    let test = |args: &[&str]| {
        let out = compiler().arg("test").args(args).current_dir(&folder).env_remove("CM_LEAK_CHECK").output().unwrap();
        (out.status.code(), normalize(&out.stdout), normalize(&out.stderr))
    };
    let wanted = normalize(&std::fs::read(folder.join("main.out")).unwrap());
    assert_eq!(test(&["main.cm"]), (Some(1), wanted, String::new()));
    // A folder, and only some of the tests. Those of a module run once.
    assert_eq!(test(&[".", "main.cm", "--", "circle", "half"]), (Some(0), "main.cm: 1 passed\nsecond.cm: 1 passed\n".to_string(), String::new()));
    assert!(test(&["none.cm"]).2.contains("there are no tests"));
}

/// The calls that led to a panic, and the warnings and form of programs, as the files in `tests` say.
#[test]
fn calls() {
    check_calls(cm);
}

fn check_calls(compiler: impl Fn() -> Command) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/calls");
    let wanted = normalize(&std::fs::read(folder.join("main.want")).unwrap());
    let mut shown = String::new();
    for word in ["", "trait", "closure", "after"] {
        let out = compiler().args(["run", "main.cm", "--", word]).current_dir(&folder).output().unwrap();
        assert_eq!(out.status.code(), Some(101));
        shown += &format!("== {word}\n{}", normalize(&out.stderr));
    }
    let out = compiler().args(["test", "main.cm"]).current_dir(&folder).output().unwrap();
    shown += &format!("== test\n{}", normalize(&out.stdout));
    assert_eq!(shown, wanted);
}

/// `cm build --debug`: a debugger knows the lines and names of the program, if there is one here.
#[cfg(target_os = "linux")]
#[test]
fn debuggers() {
    let temp = std::env::temp_dir().join(format!("cm-debug-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    std::fs::write(temp.join("sum.cm"), "fn add(a: Int, b: Int) -> Int {\n    let total = a + b\n    print(total)\n    total\n}\nprint(add(40, 2))\n").unwrap();
    let built = cm().args(["build", "--debug", "sum.cm", "-o", "sum"]).current_dir(&temp).output().unwrap();
    assert!(built.status.success(), "{}", normalize(&built.stderr));
    let commands = ["-ex", "break sum.cm:3", "-ex", "run", "-ex", "info locals", "-ex", "up", "-ex", "kill"];
    if let Ok(out) = Command::new("gdb").args(["-nx", "-batch"]).args(commands).arg("./sum").current_dir(&temp).output() {
        let out = normalize(&out.stdout);
        // Where programs may not be watched, as in some containers, only the lines are known.
        assert!(out.contains("Breakpoint 1 at") && out.contains("sum.cm, line 3."), "{out}");
        if out.contains("Breakpoint 1, ") {
            assert!(out.contains("_total = 42") && out.contains("sum.cm:6"), "{out}");
        }
    }
    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn warnings() {
    check_warnings(cm);
}

fn check_warnings(compiler: impl Fn() -> Command) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/warnings");
    let check = |args: &[&str]| compiler().arg("check").args(args).current_dir(&folder).output().unwrap();
    let out = check(&["main.cm"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(normalize(&out.stderr), normalize(&std::fs::read(folder.join("main.want")).unwrap()));
    let json = normalize(&check(&["--message-format=json", "main.cm"]).stdout);
    assert_eq!(json.matches("\"severity\":\"warning\"").count(), json.lines().count(), "{json}");
    assert_eq!(normalize(&out.stderr).matches(": warning: ").count(), json.lines().count(), "{json}");
    // With an error in the program there are only errors: what is not used may be what is missing.
    let errors = normalize(&compiler().args(["check", "../fail/undefined.cm"]).current_dir(&folder).output().unwrap().stderr);
    assert!(errors.contains(": error: ") && !errors.contains("warning"), "{errors}");
}

#[test]
fn formats() {
    check_format(cm, "rust");
}

fn check_format(compiler: impl Fn() -> Command, name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let temp = std::env::temp_dir().join(format!("cm-fmt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join("in/.hidden")).unwrap();
    let fmt = |args: &[&str]| {
        let out = compiler().arg("fmt").args(args).current_dir(&temp).output().unwrap();
        (out.status.code(), normalize(&out.stdout), normalize(&out.stderr))
    };
    let read = |name: &str| normalize(&std::fs::read(root.join("tests/fmt").join(name)).unwrap());
    let (odd, want) = (read("odd.cm"), read("odd.want"));
    let write = |name: &str, text: &str| std::fs::write(temp.join(name), text).unwrap();
    write("in/odd.cm", &odd);
    write("in/same.cm", &read("same.cm"));
    write("in/.hidden/odd.cm", &odd);
    write("wrong.cm", "let  a = \n");
    write("empty.cm", "");
    // Lines that end as on Windows, and the mark that some editors write.
    write("windows.cm", &format!("\u{feff}{}", odd.replace('\n', "\r\n")));
    assert_eq!(fmt(&["--check", "in"]), (Some(1), "in/odd.cm\n".into(), String::new()));
    assert_eq!(std::fs::read_to_string(temp.join("in/odd.cm")).unwrap(), odd);
    let (code, out, errors) = fmt(&["in", "wrong.cm", "empty.cm", "windows.cm"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(errors.contains("wrong.cm:2:") && errors.contains("1 error found"), "{errors}");
    let text = |name: &str| std::fs::read_to_string(temp.join(name)).unwrap();
    assert_eq!(text("in/odd.cm"), want);
    assert_eq!(text("in/.hidden/odd.cm"), odd);
    assert_eq!((text("wrong.cm").as_str(), text("empty.cm").as_str()), ("let  a = \n", ""));
    assert_eq!(text("windows.cm"), format!("\u{feff}{}", want.replace('\n', "\r\n")));
    // Once is enough, and what is written here is in this form.
    assert_eq!(fmt(&["--check", "in", "windows.cm"]), (Some(0), String::new(), String::new()));
    let ours: Vec<String> = ["selfhost", "examples", "compiler/src"].iter().map(|f| root.join(f).to_string_lossy().into_owned()).collect();
    assert_eq!(fmt(&["--check", &ours[0], &ours[1], &ours[2]]), (Some(0), String::new(), String::new()));
    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn packages() {
    check_packages(cm, "rust");
}

/// The commands of `tests/packages/session.txt`, which says how they are written, and what they print.
fn check_packages(compiler: impl Fn() -> Command, name: &str) {
    let temp = std::env::temp_dir().join(format!("cm-packages-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join("repos")).unwrap();
    let root = temp.to_string_lossy().replace('\\', "/");
    let repos = format!("file://{}{root}/repos", if root.starts_with('/') { "" } else { "/" });
    // What is another one on each computer: addresses, checksums, and what `git` says.
    let plain = |text: &str| {
        let text = text.replace(&repos, "REPOS").replace(&format!("{root}/"), "").replace(concat!("this is ", env!("CARGO_PKG_VERSION")), "this is VERSION");
        let mut out = String::new();
        // Empty lines are only between the commands.
        for line in text.lines().filter(|l| !l.is_empty()) {
            let line = line.split_once("git says: ").map_or(line.to_string(), |(before, _)| format!("{before}git says: …"));
            let mut hex = 0;
            let mut short = String::new();
            for c in line.chars().chain(['\n']) {
                if hex > 0 && !matches!(c, '0'..='9' | 'a'..='f') {
                    if matches!(hex, 8 | 10 | 40 | 64) {
                        short.truncate(short.len() - hex);
                        short.push('*');
                    }
                    hex = 0;
                }
                hex += usize::from(matches!(c, '0'..='9' | 'a'..='f'));
                if c != '^' || !short.ends_with('^') {
                    short.push(c);
                }
            }
            out += short.trim_end();
            out.push('\n');
        }
        out
    };
    // A path can have a `*` for a checksum.
    let place = |path: &str| {
        let Some((before, after)) = path.split_once('*') else { return temp.join(path) };
        let (folder, start) = before.rsplit_once('/').unwrap();
        let found = std::fs::read_dir(temp.join(folder)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).find(|f| f.starts_with(start));
        temp.join(format!("{folder}/{}{after}", found.unwrap()))
    };
    let git = |folder: &str, args: &[&str]| {
        let mut git = Command::new("git");
        for who in ["AUTHOR", "COMMITTER"] {
            git.env(format!("GIT_{who}_NAME"), "x").env(format!("GIT_{who}_EMAIL"), "x@example.com").env(format!("GIT_{who}_DATE"), "2026-01-01T00:00:00Z");
        }
        let out = git.args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"]).args(args).current_dir(temp.join("repos").join(folder)).output();
        let out = out.expect("the tests of packages need git");
        assert!(out.status.success(), "{}", normalize(&out.stderr));
    };
    let want = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/packages/session.txt")).unwrap().replace("\r\n", "\n");
    let mut got = String::new();
    let mut lines = want.lines().peekable();
    // Comments are up to the first command after a title.
    let mut comment = true;
    while let Some(line) = lines.next() {
        if line.starts_with("===") || line.is_empty() {
            comment |= line.starts_with("===");
            got += &format!("{line}\n");
            continue;
        }
        let Some(command) = line.strip_prefix("$ ") else {
            if comment {
                got += &format!("{line}\n");
            }
            continue;
        };
        comment = false;
        got += &format!("{line}\n");
        let mut text = String::new();
        while let Some(more) = lines.next_if(|l| l.starts_with('|')) {
            text += &format!("{}\n", more[1..].strip_prefix(' ').unwrap_or(""));
            got += &format!("{more}\n");
        }
        let text = text.replace("REPOS", &repos);
        let words: Vec<String> = command.split(' ').map(|w| w.replace("REPOS", &repos)).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words[..] {
            ["cm", ..] => {
                let out = compiler().args(&words[1..]).current_dir(&temp).env("CM_CACHE", temp.join("cache")).output().unwrap();
                got += &plain(&(normalize(&out.stdout) + &normalize(&out.stderr)));
                if !out.status.success() {
                    got += &format!("exit code {}\n", out.status.code().unwrap_or(-1));
                }
            }
            ["write", path] => {
                std::fs::create_dir_all(place(path).parent().unwrap()).unwrap();
                std::fs::write(place(path), text).unwrap();
            }
            ["append", path] => std::fs::write(place(path), std::fs::read_to_string(place(path)).unwrap() + &text).unwrap(),
            // `_` is a space.
            ["replace", path, old, new] => {
                let before = std::fs::read_to_string(place(path)).unwrap();
                let after = before.replace(&old.replace('_', " "), &new.replace('_', " "));
                assert_ne!(before, after, "{line}");
                std::fs::write(place(path), after).unwrap();
            }
            ["remove", path] if place(path).is_dir() => std::fs::remove_dir_all(place(path)).unwrap(),
            ["remove", path] => std::fs::remove_file(place(path)).unwrap(),
            ["move", from, to] => std::fs::rename(place(from), place(to)).unwrap(),
            ["show", path] => got += &plain(&std::fs::read_to_string(place(path)).unwrap()),
            ["list", path] => {
                let list = std::fs::read_dir(place(path)).map(|l| l.map(|f| f.unwrap().file_name().into_string().unwrap()).collect());
                let mut names: Vec<String> = list.unwrap_or_default();
                names.sort();
                names.iter().for_each(|n| got += &plain(n));
            }
            ["tag", repo, version] => {
                git(repo, &["init", "-q"]);
                git(repo, &["add", "-A"]);
                git(repo, &["commit", "-qm", version]);
                git(repo, &["tag", "-f", &format!("v{version}")]);
            }
            _ => panic!("{line}"),
        }
    }
    // An editor shows what is in packages, but it changes, fetches and writes nothing there.
    let write = |path: &str, text: &str| std::fs::write(temp.join(path), text).unwrap();
    write("cm.toml", &format!("[packages]\nutil = {{ git = \"{repos}/ana/util\", version = \"1.0.0\" }}\none = {{ git = \"{repos}/one\", version = \"9.0.0\" }}\n"));
    let _ = std::fs::remove_file(temp.join("cm.lock"));
    let root = format!("file://{}{root}", if root.starts_with('/') { "" } else { "/" });
    let (mut server, mut send, mut next) = start_server(compiler().env("CM_CACHE", temp.join("cache")));
    let mut ask = |id: usize, method: &str, text: &str| {
        let text = text.replace("MAIN", &format!("\"textDocument\":{{\"uri\":\"{root}/main.cm\""));
        let id = if id == 0 { String::new() } else { format!("\"id\":{id},") };
        send(format!("{{\"jsonrpc\":\"2.0\",{id}\"method\":\"{method}\",\"params\":{{{text}}}}}"));
    };
    let mut until = |what: &str| loop {
        let text = next();
        if text.contains(what) {
            break text;
        }
    };
    ask(1, "initialize", &format!("\"rootUri\":\"{root}\""));
    until("\"id\":1");
    ask(0, "textDocument/didOpen", "MAIN,\"text\":\"import util\\nprint(util.who())\\nimport \\n\"}");
    let told = until("cm.toml");
    assert!(told.contains("one 9.0.0 is not on this computer yet") && told.contains("`cm packages` fetches it"), "{told}");
    write("cm.toml", &format!("[packages]\nutil = {{ git = \"{repos}/ana/util\", version = \"1.0.0\" }}\n"));
    ask(2, "textDocument/completion", "MAIN},\"position\":{\"line\":2,\"character\":7}");
    let offered = until("\"id\":2");
    assert!(offered.contains("\"label\":\"util\"") && offered.contains("\"label\":\"lib\""), "{offered}");
    ask(0, "textDocument/didChange", "MAIN},\"contentChanges\":[{\"text\":\"import util\\nprint(util.who())\\n\"}]");
    ask(3, "textDocument/rename", "MAIN},\"position\":{\"line\":1,\"character\":11},\"newName\":\"other\"");
    let answer = until("\"id\":3");
    assert!(answer.contains("`who` is in a package"), "{answer}");
    ask(0, "exit", "");
    let _ = server.wait();
    assert!(!temp.join("cm.lock").exists());
    let _ = std::fs::remove_dir_all(&temp);
    if got != want {
        let at = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(want.lines().count().min(got.lines().count()));
        // The whole session as it is now, to compare and to take over what is right.
        let file = std::env::temp_dir().join(format!("cm-session-{name}.txt"));
        std::fs::write(&file, &got).unwrap();
        let line = |text: &str| text.lines().nth(at).unwrap_or("").to_string();
        panic!("line {}:\n  want: {}\n  got:  {}\nall is in {}", at + 1, line(&want), line(&got), file.display());
    }
}

/// `cm build --android`, with small scripts in place of the tools of Android.
#[cfg(unix)]
#[test]
fn apps_for_android() {
    check_apps(cm, "app");
}

/// The files of a package, after a check of everything around them.
#[cfg(unix)]
fn unpacked(apk: &[u8]) -> Vec<(String, Vec<u8>)> {
    let number = |at: usize, size: usize| apk[at..at + size].iter().rev().fold(0, |n, b| n << 8 | *b as usize);
    let crc = |bytes: &[u8]| !bytes.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
    let end = apk.len() - 22;
    assert_eq!(&apk[end..end + 4], b"PK\x05\x06");
    let (count, mut at) = (number(end + 10, 2), number(end + 16, 4));
    assert_eq!(at + number(end + 12, 4), end);
    let mut files = Vec::new();
    for _ in 0..count {
        assert_eq!(&apk[at..at + 4], b"PK\x01\x02");
        let (length, start) = (number(at + 28, 2), number(at + 42, 4));
        let name = std::str::from_utf8(&apk[at + 46..at + 46 + length]).unwrap().to_string();
        assert_eq!(&apk[start..start + 4], b"PK\x03\x04");
        // What is said twice is the same, and nothing is packed.
        assert_eq!(apk[start + 4..start + 28], apk[at + 6..at + 30], "{name}");
        assert_eq!((&apk[start + 30..start + 30 + length], number(start + 8, 2)), (name.as_bytes(), 0));
        let data = start + 30 + length + number(start + 28, 2);
        assert_eq!(data % if name.ends_with(".so") { 16384 } else { 4 }, 0, "{name}");
        let bytes = apk[data..data + number(start + 22, 4)].to_vec();
        assert_eq!(crc(&bytes) as usize, number(start + 14, 4), "{name}");
        files.push((name, bytes));
        at += 46 + length;
    }
    assert_eq!(at, end);
    files
}

#[cfg(unix)]
fn check_apps(compiler: impl Fn() -> Command, name: &str) -> Vec<u8> {
    use std::os::unix::fs::PermissionsExt;
    let temp = std::env::temp_dir().join(format!("cm-android-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    let write = |path: &str, text: &str| {
        let path = temp.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let clang = format!("toolchains/llvm/prebuilt/{}-x86_64/bin/clang", if cfg!(target_os = "macos") { "darwin" } else { "linux" });
    let build = |args: &[&str], sdk: &str| {
        let mut command = compiler();
        command.arg("build").arg("--android").args(args).current_dir(&temp).env("CM_CACHE", "").env("LOG", temp.join("log"));
        for name in ["ANDROID_SDK_ROOT", "ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"] {
            command.env_remove(name);
        }
        command.env("ANDROID_HOME", temp.join(sdk)).env("ANDROID_USER_HOME", temp.join("user")).env("HOME", temp.join("home"));
        let out = command.env("JAVA_HOME", temp.join("java")).output().unwrap();
        let says = normalize(&out.stderr).replace(temp.to_str().unwrap(), "TEMP");
        (out.status.code() == Some(0), says)
    };
    let fine = (true, String::new());
    let failed = |text: &str| (false, format!("error: {text}\n"));
    let log = || {
        let text = std::fs::read_to_string(temp.join("log")).unwrap_or_default();
        let _ = std::fs::remove_file(temp.join("log"));
        text
    };

    // What an app cannot be is said before anything is looked for.
    write("notes.cm", "import std.gui\ngui.run(\"Notes\", |var ui| { ui.label(\"Hello\") }).unwrap()\n");
    write("plain.cm", "print(1)\n");
    let no_window = "an app for Android needs a window, and `plain.cm` has none: it uses neither `std.gui` nor `std.window`";
    assert_eq!(build(&["plain.cm"], "none"), failed(no_window));
    write("not.png", "GIF");
    for (settings, message) in [
        ("{\"name\": \"a\",}", "is not JSON: maybe a comma is missing, or there is one too many"),
        ("[]", "has to be an object, like {\"name\": \"Notes\"}"),
        ("{\"nme\": 1}", "`nme` in FILE is not known: there are `name`, `id`, `version`, `icon`, `background`, `permissions`, `abis`"),
        ("{\"name\": 1}", "`name` in FILE has to be a text"),
        ("{\"name\": \" \"}", "`name` in FILE has to be one line of text"),
        ("{\"name\": \"a\\nb\"}", "`name` in FILE has to be one line of text"),
        ("{\"id\": \"notes\"}", "`id` in FILE has to be like `org.example.notes`: names of `a` to `z`, digits and `_`, with a dot between them"),
        ("{\"id\": \"a.1b\"}", "`id` in FILE has to be like `org.example.notes`: names of `a` to `z`, digits and `_`, with a dot between them"),
        ("{\"version\": \"1.1000\"}", "`version` in FILE has to be like `1.2.0`: up to three numbers, the first at most 2099 and the others at most 999"),
        ("{\"version\": \"0.0\"}", "`version` in FILE has to be like `1.2.0`: up to three numbers, the first at most 2099 and the others at most 999"),
        ("{\"icon\": \"none.png\"}", "cannot read `none.png`, the `icon` in FILE"),
        ("{\"icon\": \"not.png\"}", "`not.png`, the `icon` in FILE, is not a PNG picture"),
        ("{\"background\": \"#12345g\"}", "`background` in FILE has to be a color like `#204060`"),
        ("{\"permissions\": \"INTERNET\"}", "`permissions` in FILE has to be a list of texts"),
        ("{\"permissions\": [\"A B\"]}", "`A B` in FILE is not a permission: they are like `INTERNET`"),
        ("{\"abis\": [\"arm\"]}", "`abis` in FILE has to be a list of `arm64-v8a` and `x86_64`"),
        ("{\"abis\": []}", "`abis` in FILE has to be a list of `arm64-v8a` and `x86_64`"),
    ] {
        write("notes.android.json", settings);
        let file = "`notes.android.json`";
        let message = if message.contains("FILE") || message.contains("PNG") { message.replace("FILE", file) } else { format!("{file} {message}") };
        assert_eq!(build(&["notes.cm"], "none"), failed(&message), "{settings}");
    }
    std::fs::remove_file(temp.join("notes.android.json")).unwrap();
    assert_eq!(build(&["notes.cm"], "none"), failed("there is no folder `TEMP/none`, which `ANDROID_HOME` says is the Android SDK"));

    // What is missing, all at once. Those that are too old, broken, or for trying out are not used.
    for file in ["build-tools/36.0.0-rc1/aapt2", "platforms/android-33/android.jar", "ndk/27.1.1/README"] {
        write(&format!("sdk/{file}"), "#!/bin/sh\nexit 1\n");
    }
    write("java/bin/java", "#!/bin/sh\necho \"java $*\" >> \"$LOG\"\nwhile [ \"$1\" != --out ]; do shift; done\ncp \"$3\" \"$2\"\n");
    let missing = "the Android SDK in `TEMP/sdk` is not complete. What is missing:\n  the C compiler: `ndk;27.3.13750724`, or a newer one\n";
    let how = "Android Studio gets these in its settings, under `Android SDK`, and `sdkmanager` by their names.";
    let more = "  the tools for packages: `build-tools;35.0.1`, or newer ones\n  a platform: `platforms;android-35`, or another one from 34 on\n";
    assert_eq!(build(&["notes.cm"], "sdk"), failed(&format!("{missing}{more}{how}")));
    assert_eq!(build(&["notes.cm", "-o", "notes.so"], "sdk"), failed(&format!("{missing}{how}")));

    // The newest of each is used, by its numbers.
    for old in ["ndk/9.0.1", "ndk/26.9.0"] {
        write(&format!("sdk/{old}/{clang}"), "#!/bin/sh\nexit 1\n");
    }
    write(
        &format!("sdk/ndk/27.0.1/{clang}"),
        "#!/bin/sh\n[ \"$1\" = --version ] && exit\necho \"clang $*\" >> \"$LOG\"\nwhile [ \"$1\" != -o ]; do shift; done\necho library > \"$2\"\n",
    );
    write(
        "sdk/build-tools/35.0.1/aapt2",
        "#!/bin/sh\necho \"aapt2 $*\" >> \"$LOG\"\nwhat=$1\n\
         while [ $# -gt 0 ]; do case $1 in -o) out=$2;; --manifest) manifest=$2;; *.zip) icon=1;; --dir) dir=$2;; esac; shift; done\n\
         [ $what = compile ] && { cat \"$dir\"/*/icon.xml \"$dir\"/*/picture.png > \"$out\"; cp \"$out\" \"$dir/../made\"; exit; }\n\
         cp \"$manifest\" \"$out/AndroidManifest.xml\"\necho table > \"$out/resources.arsc\"\n\
         [ -z \"$icon\" ] || { mkdir \"$out/res\"; mv \"$out/resources.zip\" \"$out/res/icon.xml\"; }\n",
    );
    write("sdk/build-tools/35.0.1/lib/apksigner.jar", "");
    write("sdk/build-tools/9.0.0/lib/apksigner.jar", "");
    write("sdk/platforms/android-35/android.jar", "");
    write("java/bin/keytool", "#!/bin/sh\necho \"keytool $*\" >> \"$LOG\"\nwhile [ \"$1\" != -keystore ]; do shift; done\necho key > \"$2\"\n");
    log();
    assert_eq!(build(&["notes.cm"], "sdk"), fine);
    let used = log();
    for part in [
        "--target=aarch64-linux-android26 -c ",
        "/libmain.so ",
        "--target=aarch64-linux-android26 -shared -Wl,-z,max-page-size=16384 -Wl,-soname,libmain.so -s",
        "/sdk/platforms/android-35/android.jar",
        "/sdk/build-tools/35.0.1/lib/apksigner.jar sign --ks ",
        "keytool -genkeypair ",
    ] {
        assert!(used.contains(part), "`{part}` is not in\n{used}");
    }
    assert_eq!(std::fs::read_to_string(temp.join("user/debug.keystore")).unwrap(), "key\n");
    let files = unpacked(&std::fs::read(temp.join("notes.apk")).unwrap());
    let names = |files: &[(String, Vec<u8>)]| files.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&files), ["AndroidManifest.xml", "classes.dex", "lib/arm64-v8a/libmain.so", "resources.arsc"]);
    let manifest = normalize(&files[0].1);
    for part in ["package=\"cm.app.notes\" android:versionCode=\"1000000\" android:versionName=\"1.0\"", "<application android:label=\"notes\" android:ex"] {
        assert!(manifest.contains(part), "`{part}` is not in\n{manifest}");
    }
    assert!(!manifest.contains("permission"));
    // The classes say themselves how long they are, and what their sum is.
    let classes = &files[1].1;
    let number = |at: usize| u32::from_le_bytes(classes[at..at + 4].try_into().unwrap());
    let sum = classes[12..].iter().fold((1u32, 0u32), |(a, b), byte| ((a + *byte as u32) % 65521, (b + a + *byte as u32) % 65521));
    assert_eq!((&classes[..4], number(32) as usize, number(8)), (&b"dex\n"[..], classes.len(), sum.1 << 16 | sum.0));

    // Everything that can be said about an app, and a key that is there already.
    write("app/icon.png", "\u{0}");
    std::fs::write(temp.join("app/icon.png"), b"\x89PNG\r\n\x1a\nicon").unwrap();
    write("app/Größe 1.cm", "import std.gui\nimport std.net\nlet _ = net.connect(\"a\", 1)\ngui.run(\"Notes\", |var ui| {}).unwrap()\n");
    let settings = "\u{feff}{\"name\": \"@ <Tom> & \\\"J\\\\\", \"version\": \"2.10.3\", \"icon\": \"icon.png\", \"background\": \"#20ff60\", \"abis\": [\"x86_64\", \"arm64-v8a\", \"x86_64\"]";
    write("app/Größe 1.android.json", &format!("{settings}}}"));
    let hint = "note: Android lets this program use the network only with \"permissions\": [\"INTERNET\"] in `app/Größe 1.android.json`\n";
    assert_eq!(build(&["app/Größe 1.cm"], "sdk"), (true, hint.to_string()));
    write("app/Größe 1.android.json", &format!("{settings}, \"permissions\": [\"INTERNET\", \"org.example.OWN\"]}}"));
    assert_eq!(build(&["app/Größe 1.cm", "--quick", "-o", "app/out.apk"], "sdk"), fine);
    let used = log();
    assert!(!used.contains("keytool") && used.contains(" -O0 ") && used.contains("--target=x86_64-linux-android26"), "{used}");
    let apk = std::fs::read(temp.join("app/out.apk")).unwrap();
    let files = unpacked(&apk);
    let all = ["AndroidManifest.xml", "classes.dex", "lib/arm64-v8a/libmain.so", "lib/x86_64/libmain.so", "res/icon.xml", "resources.arsc"];
    assert_eq!(names(&files), all);
    let manifest = normalize(&files[0].1);
    for part in [
        "package=\"cm.app.gruf6udfe_1\" android:versionCode=\"2010003\" android:versionName=\"2.10.3\"",
        "<application android:label=\"\\@ &lt;Tom> &amp; &quot;J\\\\\" android:icon=\"@mipmap/icon\" ",
        "    <uses-permission android:name=\"android.permission.INTERNET\" />\n    <uses-permission android:name=\"org.example.OWN\" />\n    <uses-feature",
    ] {
        assert!(manifest.contains(part), "`{part}` is not in\n{manifest}");
    }
    let icon = String::from_utf8_lossy(&files[4].1);
    assert!(icon.contains("<color android:color=\"#20ff60\" />") && icon.contains("inset=\"16.67%\"") && icon.ends_with("icon"), "{icon}");

    // Only a library: that of an app, and one for programs in other languages, with its header.
    assert_eq!(build(&["notes.cm", "-o", "main.so"], "sdk"), fine);
    assert!(log().contains("-soname,main.so") && temp.join("main.so").is_file());
    write("shapes.cm", "@link(\"none.a\", on: \"linux\")\n@link(\"none.a\", on: \"macos\")\n@link(\"log\", on: \"android\")\n@extern(\"C\")\nfn abs(n: Int32) -> Int32\n\n@export(\"C\")\nfn half(n: Int32) -> Int32 { abs(n) / 2 }\n");
    assert_eq!(build(&["--lib", "shapes.cm"], "sdk"), fine);
    let used = log();
    assert!(used.contains("-soname,libshapes.so") && used.contains(" -llog ") && !used.contains("java"), "{used}");
    assert!(std::fs::read_to_string(temp.join("shapes.h")).unwrap().contains("half("));
    write("shapes.android.json", "{\"abis\": [\"arm64-v8a\", \"x86_64\"]}");
    assert_eq!(build(&["--lib", "shapes.cm"], "sdk"), failed("a library is for one kind of processor, and `abis` in `shapes.android.json` has several"));

    // What a tool says when it fails, and nothing is left of the build.
    write("java/bin/java", "#!/bin/sh\necho no >&2\nexit 1\n");
    std::fs::remove_file(temp.join("notes.apk")).unwrap();
    assert_eq!(build(&["notes.cm"], "sdk"), failed("`apksigner` failed:\nno\n"));
    assert!(!temp.join("notes.apk").exists());
    let run = compiler().args(["run", "--android", "notes.cm"]).current_dir(&temp).output().unwrap();
    assert!(normalize(&run.stderr).contains("a program for Android does not run here"));
    let _ = std::fs::remove_dir_all(&temp);
    apk
}

/// `classes.txt` is made from the Java files as they are. `tools/android-classes.sh` makes it, and says it with `cksum`.
#[test]
fn classes_for_android() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/android");
    let read = |name: &str| normalize(&std::fs::read(folder.join(name)).unwrap());
    let sources = read("CmActivity.java") + &read("CmTyping.java");
    let length = std::iter::successors(Some(sources.len()), |n| Some(n >> 8)).take_while(|n| *n > 0).map(|n| n as u8);
    let sum = !sources.bytes().chain(length).fold(0u32, |sum, byte| {
        (0..8).fold(sum ^ (byte as u32) << 24, |c, _| if c >> 31 == 1 { c << 1 ^ 0x04c1_1db7 } else { c << 1 })
    });
    let made = read("classes.txt");
    assert_eq!(made.lines().next(), Some(format!("cksum {sum} {}", sources.len()).as_str()), "run tools/android-classes.sh");
}

/// `cm run` keeps what it builds, and never runs an old program.
#[test]
fn run_keeps_programs() {
    let temp = std::env::temp_dir().join(format!("cm-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let (cache, main, part) = (temp.join("cache"), temp.join("main.cm"), temp.join("part.cm"));
    let run = |args: &[&str]| {
        let out = cm().arg("run").arg(&main).arg("--").args(args).env("CM_CACHE", &cache).output().unwrap();
        assert!(out.status.success(), "{}", normalize(&out.stderr));
        normalize(&out.stdout)
    };
    let entries = || {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&cache).unwrap().map(|e| e.unwrap().path()).filter(|p| !p.ends_with("parts")).collect();
        v.sort();
        v
    };
    std::fs::write(&part, "pub fn word() -> String { \"one\" }\n").unwrap();
    std::fs::write(&main, "import part\nprint(\"{part.word()} {args().len()}\")\n").unwrap();
    // Several at once: each must work, whichever keeps its program.
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| assert_eq!(run(&[]), "one 0\n"));
        }
    });
    let first = entries();
    assert_eq!(first.len(), 1, "{first:?}");
    // The same program, with other arguments: nothing is built. The time of the
    // executable tells.
    let exe = first[0].join(format!("program{}", std::env::consts::EXE_SUFFIX));
    let built = std::fs::metadata(&exe).unwrap().modified().unwrap();
    assert_eq!(run(&["a", "b"]), "one 2\n");
    assert_eq!(std::fs::metadata(&exe).unwrap().modified().unwrap(), built);
    // A change in an imported file makes another program; taking it back finds the first.
    std::fs::write(&part, "pub fn word() -> String { \"two\" }\n").unwrap();
    assert_eq!(run(&[]), "two 0\n");
    assert_eq!(entries().len(), 2);
    std::fs::write(&part, "pub fn word() -> String { \"one\" }\n").unwrap();
    assert_eq!(run(&[]), "one 0\n");
    assert_eq!(entries().len(), 2);
    // Damaged entries are built again.
    std::fs::remove_file(&exe).unwrap();
    assert_eq!(run(&[]), "one 0\n");
    std::fs::write(first[0].join("key"), "something else").unwrap();
    assert_eq!(run(&[]), "one 0\n");
    assert_eq!(entries().len(), 2);
    let _ = std::fs::remove_dir_all(&temp);
}

fn read_parts(folder: &Path) -> Vec<String> {
    (0..).map_while(|i| std::fs::read_to_string(folder.join(format!("part{i}.c"))).ok()).collect()
}

/// A big program is built in parts, and what did not change is not compiled again.
#[test]
fn builds_in_parts() {
    let temp = std::env::temp_dir().join(format!("cm-parts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let (cache, main, part) = (temp.join("cache"), temp.join("main.cm"), temp.join("part.cm"));
    let function = |i: usize, more: &str| {
        format!(
            "pub fn f{i}(names: String[], n: Int) -> String {{\n    var all: String[] = []\n    for name in names {{\n        if name.len() > n {{ all.push(\"{{name}} {{n}}{more}\") }} else {{ all.push(name.repeat({i} % 3 + 1)) }}\n    }}\n    all.sort_by(|a, b| a.len() < b.len())\n    all.join(\",\")\n}}\n"
        )
    };
    let calls: String = (0..300).map(|i| format!("size += part.f{i}([\"abc\", \"d\"], 2).len()\n")).collect();
    std::fs::write(&main, format!("import part\nvar size = 0\n{calls}print(size)\nprint(part.f299([\"abc\"], 1))\n")).unwrap();
    let write = |more: &str| {
        let text: String = (0..300).map(|i| function(i, if i == 299 { more } else { "" })).collect();
        std::fs::write(&part, text).unwrap();
    };
    let exe = temp.join(format!("main{}", std::env::consts::EXE_SUFFIX));
    let build = |options: &[&str]| {
        let out = cm().arg("build").args(options).arg(&main).arg("-o").arg(&exe).env("CM_CACHE", &cache).output().unwrap();
        assert!(out.status.success(), "{}", normalize(&out.stderr));
        let objects = std::fs::read_dir(cache.join("parts")).unwrap().count();
        (normalize(&Command::new(&exe).output().unwrap().stdout), objects)
    };
    write("");
    let (text, objects) = build(&["--quick"]);
    assert!(text.ends_with("\nabc 1\n"), "{text}");
    assert!(objects > 2, "{objects} parts");
    assert_eq!(build(&["--quick"]), (text.clone(), objects));
    // One function changes, and with it one part.
    write("!");
    let (changed, more) = build(&["--quick"]);
    assert!(changed.ends_with("\nabc 1!\n"), "{changed}");
    assert_eq!(more, objects + 1);
    // Other options make other objects.
    write("");
    assert_eq!(build(&[]), (text, more + objects));
    let _ = std::fs::remove_dir_all(&temp);
}

/// In a big program too, a panic says where it was. Lines that only move do not have their functions compiled again.
#[test]
fn places_in_parts() {
    let temp = std::env::temp_dir().join(format!("cm-places-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let (cache, main, part) = (temp.join("cache"), temp.join("main.cm"), temp.join("part.cm"));
    let calls: String = (0..300).map(|i| format!("size += part.f{i}([\"abc\", \"d\"], 2).len()\n")).collect();
    std::fs::write(&main, format!("import part\nvar size = 0\nif let Some(how) = args().get(0) {{\n    print(part.fail(how, [1, 2], None)) // called\n}}\n{calls}print(size)\n")).unwrap();
    let many: String = (0..300)
        .map(|i| format!("pub fn f{i}(names: String[], n: Int) -> String {{\n    var all: String[] = []\n    for name in names {{ all.push(\"{{name}} {{n + {i}}}\") }}\n    all.sort_by(|a, b| a.len() * 2 < b.len())\n    let first = all[n - 2]\n    let size = first.len() * n - {i}\n    \"{{first}} {{size}} {{all.join(\", \")}}\"\n}}\n"))
        .collect();
    // The last one is too far from the first place in its function to be told from there, so this function has to stay where it is.
    let fail = format!(
        "pub fn fail(how: String, all: Int[], none: Option<Int>) -> Int {{\n    match how {{\n        \"index\" => all[2] // index\n        \"moved\" => f7([\"a\"], 9).len()\n        \"own\" => panic(\"own\") // own\n        \"unwrap\" => none.unwrap() // unwrap\n        \"closure\" => all.map(|x| {{\n            let f = |y: Int| all[y] // closure\n            f(x) + 1\n        }}).len()\n        \"text\" => \"5 | (2 << 24), 3\".len() / (all.len() - 2) // text\n        _ => {{{}            all[3] // far\n        }}\n    }}\n}}\n",
        "\n".repeat(9000)
    );
    let line_of = |path: &Path, what: &str| {
        let text = std::fs::read_to_string(path).unwrap();
        1 + text.lines().position(|l| l.ends_with(&format!("// {what}"))).unwrap_or_else(|| panic!("no `{what}`"))
    };
    let exe = temp.join(format!("main{}", std::env::consts::EXE_SUFFIX));
    let build = |options: &[&str]| {
        let out = cm().arg("build").args(options).arg(&main).arg("-o").arg(&exe).env("CM_CACHE", &cache).output().unwrap();
        assert!(out.status.success(), "{}", normalize(&out.stderr));
        for what in ["index", "own", "unwrap", "closure", "text", "far"] {
            let out = Command::new(&exe).arg(what).output().unwrap();
            let error = normalize(&out.stderr).replace('\\', "/");
            assert_eq!(out.status.code(), Some(101), "{what}: {error}");
            assert!(error.contains(&format!("part.cm:{}:", line_of(&part, what))), "{what}: {error}");
            assert!(options.is_empty() || error.contains(&format!("main.cm:{}:", line_of(&main, "called"))), "{what}: {error}");
        }
        // In the eighth of the functions whose lines move.
        let out = Command::new(&exe).arg("moved").output().unwrap();
        let text = std::fs::read_to_string(&part).unwrap();
        let line = text.lines().enumerate().skip_while(|(_, l)| !l.starts_with("pub fn f7(")).find(|(_, l)| l.contains("all[n - 2]")).unwrap().0;
        assert!(normalize(&out.stderr).contains(&format!("part.cm:{}:", line + 1)), "{}", normalize(&out.stderr));
        assert_eq!(out.status.code(), Some(101));
        std::fs::read_dir(cache.join("parts")).unwrap().count()
    };
    std::fs::write(&part, format!("{fail}{many}")).unwrap();
    let objects = build(&["--quick"]);
    assert!(objects > 3, "{objects} parts");
    // Only the file with the places of the functions is another one.
    std::fs::write(&part, format!("{fail}// one\n\n// two\n{many}")).unwrap();
    assert_eq!(build(&["--quick"]), objects + 1);
    // And now the part with the function too, which has more variables than before.
    let other = many.replacen("    let first = all[n - 2]\n", "    let other = all.get(0)\n    if other.is_none() { return \"\" }\n    let first = all[n - 2]\n", 1);
    std::fs::write(&part, format!("{fail}// one\n\n// two\n{other}")).unwrap();
    assert_eq!(build(&["--quick"]), objects + 3);
    build(&[]);
    let _ = std::fs::remove_dir_all(&temp);
}

/// What a program with the C of a library is linked with. On Windows the runtime loads the rest by itself.
fn libraries() -> &'static [&'static str] {
    if cfg!(windows) { &["-lm", "-pthread"] } else { &["-lm", "-pthread", "-ldl"] }
}

/// `--lib`: C programs call the library, as a shared one and with its C compiled in, small and in parts.
#[cfg(unix)]
#[test]
fn libraries_for_c() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/library");
    let temp = std::env::temp_dir().join(format!("cm-library-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let make = |command: &mut Command| {
        let out = command.output().unwrap();
        assert!(out.status.success(), "{}{}", normalize(&out.stdout), normalize(&out.stderr));
    };
    let run = |exe: &Path, args: &[&str]| {
        let out = Command::new(exe).args(args).output().unwrap();
        (out.status.code(), normalize(&out.stdout), normalize(&out.stderr))
    };
    let (shared, c) = (temp.join("libshapes.so"), temp.join("shapes.c"));
    make(cm().args(["build", "--lib"]).arg(folder.join("shapes.cm")).arg("-o").arg(&shared));
    make(cm().args(["emit-c", "--lib"]).arg(folder.join("shapes.cm")).arg("-o").arg(&c));
    // On macOS a program looks for a library where it is told to, and not where the library was when it was linked.
    let rpath = format!("-Wl,-rpath,{}", temp.display());
    let beside: &[&str] = if cfg!(target_os = "macos") { &[&rpath] } else { &[] };
    let host = |library: &Path, options: &[&str], name: &str| {
        let exe = temp.join(name);
        let mut cc = Command::new("cc");
        cc.args(["-w"]).args(options).arg("-I").arg(&temp).arg(folder.join("host.c")).arg(library).arg("-o").arg(&exe);
        make(cc.args(beside).args(libraries()));
        exe
    };
    let wanted = normalize(&std::fs::read(folder.join("host.out")).unwrap());
    let ours = [host(&shared, &[], "shared"), host(&c, &[], "inside"), host(&c, &["-fsanitize=address,undefined"], "checked")];
    for exe in &ours {
        assert_eq!(run(exe, &[]), (Some(0), wanted.clone(), String::new()), "{}", exe.display());
        for (arg, message) in [
            ("panic", "3 is odd"),
            ("null", "`counter_names` was given a null pointer"),
            ("same", "`counter_merge` was given the same value twice, to change it"),
        ] {
            let (code, _, stderr) = run(exe, &[arg]);
            assert_eq!(code, Some(101), "{stderr}");
            assert!(stderr.contains(&format!("panic: {message}\n  at ")), "{stderr}");
        }
    }

    // Lists, `Option` and `Result`, also from a library that the C compiler reads with every warning.
    let (shared, c) = (temp.join("liblists.so"), temp.join("lists.c"));
    make(cm().args(["build", "--lib"]).arg(folder.join("lists.cm")).arg("-o").arg(&shared));
    make(cm().args(["emit-c", "--lib"]).arg(folder.join("lists.cm")).arg("-o").arg(&c));
    let wanted = normalize(&std::fs::read(folder.join("lists.out")).unwrap());
    let host = |library: &Path, options: &[&str], name: &str| {
        let (exe, object) = (temp.join(name), temp.join(format!("{name}.o")));
        make(Command::new("cc").args(["-Wall", "-Wextra", "-Werror", "-c"]).args(options).arg("-I").arg(&temp).arg(folder.join("lists.c")).arg("-o").arg(&object));
        make(Command::new("cc").arg("-w").args(options).arg(&object).arg(library).arg("-o").arg(&exe).args(beside).args(libraries()));
        exe
    };
    for exe in [host(&shared, &[], "lists-shared"), host(&c, &["-fsanitize=address,undefined"], "lists-checked")] {
        assert_eq!(run(&exe, &[]), (Some(0), wanted.clone(), String::new()), "{}", exe.display());
        for (arg, message) in [
            ("list", "C gave a list that is not valid"),
            ("negative", "C gave a list that is not valid"),
            ("text", "C gave text that is not valid"),
            ("handle", "C gave a null pointer in place of a `Token`"),
            ("error", "C gave text that is not valid"),
        ] {
            let (code, _, stderr) = run(&exe, &[arg]);
            assert_eq!(code, Some(101), "{stderr}");
            assert!(stderr.contains(&format!("panic: {message}\n  at ")), "{stderr}");
        }
    }

    // Only the functions for C are seen from outside, also of a library that is built in parts.
    let big = temp.join("big.cm");
    std::fs::write(&big, big_library()).unwrap();
    let library = temp.join("libbig.so");
    make(cm().args(["build", "--lib", "--quick"]).arg(&big).arg("-o").arg(&library));
    std::fs::write(
        temp.join("big.c"),
        "#include \"big.h\"\n#include <stdio.h>\nint main(void) {\n    cm_text t = all_of(3);\n    \
         cm_list_String l = names_of(2);\n    printf(\"%d %.*s\\n\", (int)l.len, (int)l.ptr[1].len, l.ptr[1].ptr);\n    \
         big_list_String_free(l);\n    printf(\"%.*s %d\\n\", (int)t.len, t.ptr, (int)size(\"abc\"[0]));\n    big_text_free(t);\n    return 0;\n}\n",
    )
    .unwrap();
    let exe = temp.join("big");
    make(Command::new("cc").arg("-I").arg(&temp).arg(temp.join("big.c")).arg(&library).arg("-o").arg(&exe).args(beside));
    assert_eq!(run(&exe, &[]), (Some(0), "2 b1\n1 2 3 abc 3 297\n".to_string(), String::new()));
    if cfg!(target_os = "linux") {
        let out = Command::new("nm").args(["-D", "--defined-only"]).arg(&library).output().unwrap();
        let mut names: Vec<String> = normalize(&out.stdout).lines().filter_map(|l| l.split(' ').nth(2).map(str::to_string)).collect();
        names.sort();
        assert_eq!(names, ["all_of", "big_catch_panics", "big_list_String_free", "big_take_panic", "big_text_free", "names_of", "size"]);
    }

    // What a library cannot be.
    let wrong = |text: &str, message: &str| {
        let file = temp.join("wrong.cm");
        std::fs::write(&file, text).unwrap();
        let out = cm().args(["check", "--lib"]).arg(&file).output().unwrap();
        assert!(out.status.code() == Some(1) && normalize(&out.stderr).contains(message), "{}", normalize(&out.stderr));
    };
    wrong("fn f() {}\n", "this library has no function for C");
    wrong("@export(\"C\")\nfn f() {}\nf()\n", "a library cannot run statements");
    wrong("@export(\"C\")\nfn a_take_panic() {}\n", "a_take_panic");
    let _ = std::fs::remove_dir_all(&temp);
}

/// Several libraries can be parts of one program: none gives a name to it that another could have too.
#[test]
fn several_libraries_in_a_program() {
    let temp = std::env::temp_dir().join(format!("cm-libraries-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let made = |command: &mut Command| {
        let out = command.output().unwrap();
        assert!(out.status.success(), "{}", normalize(&out.stderr));
        normalize(&out.stdout)
    };
    // Letters and time zones call the runtime by name, and so do windows.
    let uses = "import std.time\n\n@export(\"C\")\nfn NAME_letters(text: String) -> Int {\n    \
                assert(time.local().offset_at(time.now()) > -99999999)\n    if text.is_letter() { 1 } else { 0 }\n}\n";
    let window = "import std.window\n\n@export(\"C\")\nfn view_open() -> Bool { window.Window.open(\"a\", 9, 9).is_ok() }\n";
    let mut objects = Vec::new();
    for (name, text) in [("one", uses.replace("NAME", "one")), ("two", uses.replace("NAME", "two")), ("view", window.to_string())] {
        let (cm_file, c, object) = (temp.join(format!("{name}.cm")), temp.join(format!("{name}.c")), temp.join(format!("{name}.o")));
        std::fs::write(&cm_file, text).unwrap();
        made(cm().args(["emit-c", "--lib"]).arg(&cm_file).arg("-o").arg(&c));
        made(Command::new("cc").args(["-w", "-fexceptions", "-DCM_OWN_PERSONALITY", "-c"]).arg(&c).arg("-o").arg(&object));
        if cfg!(target_os = "linux") {
            let names = made(Command::new("nm").args(["-g", "--defined-only"]).arg(&object));
            // `W` and `V` are for whoever has them first.
            let clashes: Vec<&str> = names.lines().filter(|l| !l.contains(" W ") && !l.contains(" V ") && !l.contains(&format!(" {name}_"))).collect();
            assert!(clashes.is_empty() && names.contains(&format!(" {name}_cm_uni_kind")), "{names}");
        }
        objects.push(object);
    }
    std::fs::write(
        temp.join("host.c"),
        "#include \"one.h\"\n#include \"two.h\"\n#include \"view.h\"\n#include <stdio.h>\nint main(int n, char **a) {\n    \
         cm_text t = { \"a\\xC3\\xA9\", 3, NULL };\n    one_catch_panics();\n    \
         if (n > 5) view_open();\n    printf(\"%d %d\\n\", (int)one_letters(t), (int)two_letters(t));\n    return 0;\n}\n",
    )
    .unwrap();
    let exe = temp.join("host");
    made(Command::new("cc").arg("-I").arg(&temp).arg(temp.join("host.c")).args(&objects).arg("-o").arg(&exe).args(libraries()));
    assert_eq!(made(&mut Command::new(&exe)), "1 1\n");
    let _ = std::fs::remove_dir_all(&temp);
}

/// What a program does not use of a library is not in the program.
#[cfg(unix)]
#[test]
fn unused_parts_of_a_library() {
    let temp = std::env::temp_dir().join(format!("cm-unused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    std::fs::write(temp.join("used.c"), "int used(void) { return 7; }\n").unwrap();
    std::fs::write(temp.join("unused.c"), "const char unused_table[9000000] = { 1 };\nconst char *unused(void) { return unused_table; }\n").unwrap();
    let file = temp.join("main.cm");
    std::fs::write(&file, "@link(\"used.c\")\n@link(\"unused.c\")\n@extern(\"C\")\nfn used() -> Int32\n\nprint(\"{used()}\")\n").unwrap();
    let exe = temp.join("main");
    for quick in [&[][..], &["--quick"]] {
        let out = cm().arg("build").args(quick).arg(&file).arg("-o").arg(&exe).output().unwrap();
        assert!(out.status.success(), "{}", normalize(&out.stderr));
        assert_eq!(normalize(&Command::new(&exe).output().unwrap().stdout), "7\n");
        let size = std::fs::metadata(&exe).unwrap().len();
        assert!(size < 9_000_000, "{size} bytes");
    }
    let _ = std::fs::remove_dir_all(&temp);
}

/// `tests/run/rounding.cm` with processors that can do `a * b + c` in one step, and with both GCC and Clang where there are both.
#[test]
fn numbers_round_the_same() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/run");
    let temp = std::env::temp_dir().join(format!("cm-rounding-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let c = temp.join("rounding.c");
    let out = cm().arg("emit-c").arg(folder.join("rounding.cm")).arg("-o").arg(&c).output().unwrap();
    assert!(out.status.success(), "{}", normalize(&out.stderr));
    let wanted = normalize(&std::fs::read(folder.join("rounding.out")).unwrap());
    let mut kinds = vec![vec!["-O2"]];
    // On ARM it is always there.
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("fma") {
        kinds.push(vec!["-O2", "-mfma"]);
    }
    let there = |cc: &&str| Command::new(cc).arg("--version").output().is_ok_and(|o| o.status.success());
    for cc in ["cc", "gcc", "clang"].iter().filter(|cc| there(cc)) {
        // Clang on Windows uses the linker of Visual Studio, which has all of it anyway.
        let linked = if cfg!(windows) && *cc == "clang" { &[] } else { libraries() };
        for options in &kinds {
            let exe = temp.join("rounding");
            let out = Command::new(cc).args(["-std=c11", "-w"]).args(options).arg(&c).arg("-o").arg(&exe).args(linked).output().unwrap();
            assert!(out.status.success(), "{cc}: {}", normalize(&out.stderr));
            let out = Command::new(&exe).output().unwrap();
            assert_eq!(normalize(&out.stdout), wanted, "{cc} {options:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&temp);
}

/// The program around a library goes on after a panic in it.
#[test]
fn panics_in_a_library() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/library");
    let temp = std::env::temp_dir().join(format!("cm-library-panics-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let c = temp.join("panics.c");
    let out = cm().args(["emit-c", "--lib"]).arg(folder.join("panics.cm")).arg("-o").arg(&c).output().unwrap();
    assert!(out.status.success(), "{}", normalize(&out.stderr));
    let everywhere = temp.join("everywhere.c");
    std::fs::write(&everywhere, with_panics(&std::fs::read_to_string(&c).unwrap())).unwrap();
    let wanted = normalize(&std::fs::read(folder.join("panics.out")).unwrap());
    // The functions in between let go of what they have, if the C compiler knows how: `cm build` asks for it.
    let left = wanted.replacen("\n0 open\n", "\n8 open\n", 1).replacen("\n0 open\n", "\n10 open\n", 1);
    assert_ne!(left, wanted);
    let run = |exe: &Path, args: &[&str]| Command::new(exe).args(args).output().unwrap();
    std::thread::scope(|s| {
        for (name, file, options, more) in [
            ("plain", &c, &["-O2", "-fexceptions"][..], ""),
            ("left", &c, &["-O2"], ""),
            ("checked", &c, &["-fexceptions", "-fsanitize=address,undefined"], ""),
            ("threads", &c, &["-fexceptions", "-fsanitize=thread"], ""),
            ("everywhere", &everywhere, &["-fexceptions", "-DCM_FUSE", "-fsanitize=address,undefined"], "panics at many places\n"),
            // With the function that CM brings for systems whose programs may be linked without that of the C compiler, like Android.
            ("own", &c, &["-O2", "-fexceptions", "-DCM_OWN_PERSONALITY"], ""),
            ("own-everywhere", &everywhere, &["-fexceptions", "-DCM_FUSE", "-DCM_OWN_PERSONALITY", "-fsanitize=address,undefined"], "panics at many places\n"),
        ] {
            // GCC for Windows has no sanitizers, and there memory stays in use after a panic.
            if cfg!(windows) && options.iter().any(|o| o.starts_with("-fsanitize")) {
                continue;
            }
            let wanted = if name == "left" || cfg!(windows) { &left } else { &wanted };
            let (exe, folder, temp, run) = (temp.join(name), &folder, &temp, &run);
            s.spawn(move || {
                let mut cc = Command::new("cc");
                cc.arg("-w").args(options).arg("-I").arg(temp).arg(folder.join("panics.c")).arg(file).arg("-o").arg(&exe);
                let out = cc.args(libraries()).output().unwrap();
                assert!(out.status.success(), "{}", normalize(&out.stderr));
                let out = run(&exe, &[]);
                assert_eq!((normalize(&out.stdout), normalize(&out.stderr)), (format!("{wanted}{more}"), String::new()), "{name}");
                assert_eq!(out.status.code(), Some(0), "{name}");
                // Without `panics_catch_panics`, and in a function that C calls back.
                for arg in ["without", "back"] {
                    let out = run(&exe, &[arg]);
                    assert_eq!(out.status.code(), Some(101), "{name}");
                    assert!(normalize(&out.stderr).starts_with("panic: 3 is odd\n  at "), "{}", normalize(&out.stderr));
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&temp);
}

/// The C of a library in which each function, sum and index can panic: `cm_fuse` says how many do not before one does.
fn with_panics(c: &str) -> String {
    let (runtime, rest) = c.split_once("/* Where `unwrap` and the like were called").unwrap();
    let mut out = format!(
        "{runtime}_Thread_local long cm_fuse = 0;\n\
         static void cm_burn(void) {{ if (cm_fuse && --cm_fuse == 0) cm_panic(0, 0, \"fuse\"); }}\n/* "
    );
    let (mut places, mut program) = (0, false);
    for line in rest.lines() {
        out.push_str(line);
        out.push('\n');
        program |= line.starts_with("#define CM_BROKEN(");
        let sums = ["cm_add(", "cm_sub(", "cm_mul("].iter().any(|f| line.starts_with(&format!("static int64_t {f}")));
        let name = line.split('(').next().unwrap().rsplit([' ', '*']).next().unwrap();
        let ours = program && ["cm_f_", "cm_l_"].iter().any(|s| name.starts_with(s)) || program && ["_get", "_at"].iter().any(|s| name.ends_with(s));
        if line.starts_with("static ") && line.ends_with(") {") && (sums || ours) {
            out.push_str("    cm_burn();\n");
            places += 1;
        }
    }
    assert!(places > 50, "{places}");
    out
}

/// A library that is so big that it is built in parts.
fn big_library() -> String {
    let mut text = String::from(
        "const NUMBERS = [1, 2, 3]\n\n@export(\"C\")\nfn all_of(n: Int) -> String { NUMBERS.map(|x| \"{x}\").join(\" \") + \" \" + f2([\"abc\"], 2) }\n\n\
         @export(\"C\")\nfn names_of(n: Int) -> String[] { NUMBERS.slice(0, n).map(|x| \"b{x - 1}\") }\n\n",
    );
    for i in 0..300 {
        text += &format!(
            "fn f{i}(names: String[], n: Int) -> String {{\n    var all: String[] = []\n    for name in names {{\n        if name.len() > n {{ all.push(\"{{name}} {{n + 1}}\") }} else {{ all.push(name.repeat({i} % 3 + 1)) }}\n    }}\n    all.sort_by(|a, b| a.len() < b.len())\n    all.join(\",\")\n}}\n"
        );
    }
    let calls: String = (0..300).map(|i| format!("    size += f{i}([\"a\"], 0).len() - 2\n")).collect();
    text + &format!("\n@export(\"C\")\nfn size(start: Int) -> Int {{\n    var size = start - 100\n{calls}    size\n}}\n")
}

/// The examples, and the programs in `tools/look`, which only a person can judge, have no errors.
#[test]
fn examples() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut tried = 0;
    for folder in ["examples", "examples/c", "examples/gui", "tools/look"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "cm") {
                let out = cm().arg("check").arg(&path).output().unwrap();
                assert!(out.status.success(), "{}{}", normalize(&out.stdout), normalize(&out.stderr));
                tried += 1;
            }
        }
    }
    assert!(tried > 8, "{tried} programs");
}

/// A program with more files than one byte can count: their order, and the place of a panic and of an error.
#[test]
fn many_files() {
    let temp = std::env::temp_dir().join(format!("cm-many-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join("lib")).unwrap();
    // Each is long enough that together they are parsed at the same time.
    let long = "// text\n".repeat(150);
    for i in 1..=300 {
        let next = if i < 300 { format!("import lib.m{}\n", i + 1) } else { String::new() };
        std::fs::write(temp.join(format!("lib/m{i}.cm")), format!("{next}{long}pub fn f(n: Int) -> Int {{\n    {i} / n\n}}\n")).unwrap();
    }
    let main = temp.join("main.cm");
    std::fs::write(&main, "/*\nimport lib.m7\n*/\nimport lib.m1\nimport lib.m300\nprint(m1.f(1))\nprint(m300.f(0))\n").unwrap();
    let out = cm().arg("run").arg("--quick").arg(&main).env("CM_CACHE", "").output().unwrap();
    assert_eq!(normalize(&out.stdout), "1\n");
    let text = normalize(&out.stderr);
    assert!(text.contains("panic: division by zero\n  at ") && text.contains("lib/m300.cm:152:5"), "{text}");
    std::fs::write(temp.join("lib/m200.cm"), format!("import lib.m201\n{long}pub fn f(n: Int) -> Int {{\n    n +\n}}\nfn g() {{ h() }}\n")).unwrap();
    let out = cm().arg("check").arg(&main).output().unwrap();
    let text = normalize(&out.stderr);
    assert!(text.contains("lib/m200.cm:154:1: error") && text.contains("3 errors found"), "{text}");
    let _ = std::fs::remove_dir_all(&temp);
}

/// `cm lsp` as an editor uses it: texts that are not saved, a module that a program imports, what a name is and
/// where it is declared, and the end.
#[test]
fn language_server() {
    edit_with(cm(), "rust");
}

#[test]
fn renames() {
    rename_with(cm(), "rust");
}

#[test]
fn completes() {
    complete_with(cm(), "rust");
}

/// A running language server: the program, what sends it a message, and what waits for its next one.
fn start_server(server: &mut Command) -> (std::process::Child, impl FnMut(String), impl FnMut() -> String) {
    use std::io::{BufRead, BufReader, Read, Write};
    let mut server = server.arg("lsp").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut input = server.stdin.take().unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    let send = move |text: String| {
        write!(input, "Content-Length: {}\r\n\r\n{text}", text.len()).unwrap();
        input.flush().unwrap();
    };
    let next = move || {
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let length: u64 = line.trim().strip_prefix("Content-Length: ").expect(&line).parse().unwrap();
        output.read_line(&mut line).unwrap();
        let mut text = String::new();
        (&mut output).take(length).read_to_string(&mut text).unwrap();
        text
    };
    (server, send, next)
}

/// The programs of `tests/editor/rename.txt`, which says how they are marked: each marked name is renamed from each of
/// its places.
fn rename_with(mut server: Command, name: &str) {
    let temp = std::env::temp_dir().join(format!("cm-rename-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join("lib")).unwrap();
    std::fs::write(temp.join("lib/one.cm"), "pub fn f(n: Int) -> Int { n }\n").unwrap();
    let root = temp.to_string_lossy().replace('\\', "/");
    let root = format!("file://{}{root}", if root.starts_with('/') { "" } else { "/" });
    let (mut server, mut send, mut next) = start_server(&mut server);
    send(format!("{{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{{\"rootUri\":\"{root}\"}}}}"));
    next();
    let cases = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/editor/rename.txt")).unwrap().replace("\r\n", "\n");
    let mut wrong = Vec::new();
    let mut id = 0;
    for (number, case) in cases.split("\n=== ").skip(1).enumerate() {
        let (title, marked) = case.split_once('\n').unwrap();
        // The program without the marks, and each mark: its line, column and name, and what stands there afterwards.
        let mut text = String::new();
        let mut marks = Vec::new();
        for (i, part) in marked.split(['«', '»']).enumerate() {
            let (written, after) = part.split_once(['|', '!']).filter(|_| i % 2 == 1).unwrap_or((part, "NEW"));
            if i % 2 == 1 {
                let line = text.rfind('\n').map_or(0, |n| n + 1);
                marks.push((text.matches('\n').count(), text.len() - line, written, after, part.contains('!')));
            }
            text += if i % 2 == 1 { written } else { part };
        }
        let uri = format!("{root}/case{number}.cm");
        let sent = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        send(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\",\"text\":\"{sent}\"}}}}}}"));
        for (line, column, written, after, refused) in &marks {
            if *after != "NEW" && !refused {
                continue; // it stands for two names
            }
            let new = if written.starts_with(|c: char| c.is_uppercase()) { "Zz_new" } else { "zz_new" };
            id += 1;
            send(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/rename\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\"}},\"position\":{{\"line\":{line},\"character\":{column}}},\"newName\":\"{new}\"}}}}"));
            let answer = loop {
                let text = next();
                if text.contains(&format!("\"id\":{id}")) {
                    break text;
                }
                // What is never used is told too, but the programs should have no mistakes.
                if text.contains("\"severity\":1") {
                    wrong.push(format!("{title}: {text}"));
                }
            };
            let good = if *refused {
                answer.contains("-32803") && answer.contains(after)
            } else {
                let edit = |(line, column, written, after, _): &(usize, usize, &str, &str, bool)| {
                    let end = column + written.len();
                    let range = format!("{{\"start\":{{\"line\":{line},\"character\":{column}}},\"end\":{{\"line\":{line},\"character\":{end}}}}}");
                    format!("{{\"range\":{range},\"newText\":\"{}\"}}", after.replace("NEW", new))
                };
                answer.matches("\"newText\"").count() == marks.len() && marks.iter().all(|m| answer.contains(&edit(m)))
            };
            if !good {
                wrong.push(format!("{title}: `{written}` at {}:{}: {answer}", line + 1, column + 1));
            }
        }
    }
    send("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string());
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&temp);
    assert!(id > 90, "{id} names were renamed");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The lines of `tests/editor/complete.txt`, which says how they are written: what is offered in each of them.
fn complete_with(mut server: Command, name: &str) {
    let temp = std::env::temp_dir().join(format!("cm-complete-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join("lib")).unwrap();
    std::fs::write(temp.join("lib/one.cm"), "pub fn f(n: Int) -> Int { n }\nfn hidden() {}\n").unwrap();
    let root = temp.to_string_lossy().replace('\\', "/");
    let root = format!("file://{}{root}", if root.starts_with('/') { "" } else { "/" });
    let (mut server, mut send, mut next) = start_server(&mut server);
    send(format!("{{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{{\"rootUri\":\"{root}\"}}}}"));
    next();
    let cases = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/editor/complete.txt")).unwrap().replace("\r\n", "\n");
    let parts: Vec<&str> = cases.split("\n=== ").skip(1).map(|p| p.split_once('\n').unwrap().1).collect();
    let [program, inside, between, over] = parts[..] else { panic!("{} parts", parts.len()) };
    let (first, rest) = program.split_once("HERE\n").unwrap();
    let (second, third) = rest.split_once("HERE\n").unwrap();
    let mut wrong = Vec::new();
    let mut id = 0;
    // The last part has several lines for each case, which end at the arrow.
    let mut cases: Vec<(usize, String)> = Vec::new();
    cases.extend(inside.lines().map(|l| (0, l.to_string())));
    cases.extend(between.lines().map(|l| (1, l.to_string())));
    let mut lines = Vec::new();
    for line in over.lines() {
        lines.push(line);
        if line.contains(" ⇒ ") {
            cases.push((1, std::mem::take(&mut lines).join("\n")));
        }
    }
    for (n, case) in &cases {
        let Some((written, names)) = case.split_once(" ⇒ ") else { continue };
        let (left, right) = written.split_once('¦').unwrap();
        let before = if *n == 0 { format!("{first}{second}{left}") } else { format!("{first}{left}") };
        let text = if *n == 0 { format!("{before}{right}\n{third}") } else { format!("{before}{right}\n{second}{third}") };
        id += 1;
        let uri = format!("{root}/case{id}.cm");
        let sent = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        send(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\",\"text\":\"{sent}\"}}}}}}"));
        let line = before.matches('\n').count();
        let column = before.rsplit('\n').next().unwrap().chars().count();
        send(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/completion\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\"}},\"position\":{{\"line\":{line},\"character\":{column}}}}}}}"));
        // The mistakes of the unfinished program may come first.
        let answer = loop {
            let text = next();
            if text.contains(&format!("\"id\":{id},")) {
                break text;
            }
        };
        let offered = |name: &str| answer.contains(&format!("\"label\":\"{name}\""));
        let good = |name: &str| match name.strip_prefix('-') {
            Some(name) => !offered(name),
            None => offered(name),
        };
        let bad: Vec<&str> = if names == "nothing" {
            if answer.contains("\"label\"") { vec![names] } else { Vec::new() }
        } else {
            names.split(' ').filter(|n| !good(n)).collect()
        };
        if !bad.is_empty() {
            wrong.push(format!("{written}: {}", bad.join(" ")));
        }
        send(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didClose\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\"}}}}}}"));
    }
    send("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string());
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&temp);
    assert!(id > 120, "{id} lines were completed");
    assert!(wrong.is_empty(), "{} of {id} lines:\n{}", wrong.len(), wrong.join("\n"));
}

fn edit_with(mut server: Command, name: &str) {
    let temp = std::env::temp_dir().join(format!("cm-lsp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join("a b/lib")).unwrap();
    let file = |name: &str, text: &str| std::fs::write(temp.join("a b").join(name), text).unwrap();
    file("main.cm", "import lib.one\nlet x = one.f(1)\nprint(x)\n");
    file("lib/one.cm", "import lib.two\npub fn f(n: Int) -> Int { two.g(n) }\n");
    file("lib/two.cm", "// Gives what it is given.\npub fn g(n: Int) -> Int { n }\n");
    let root = temp.to_string_lossy().replace('\\', "/");
    let root = format!("file://{}{root}/a%20b", if root.starts_with('/') { "" } else { "/" });

    let (mut server, mut send, mut next) = start_server(&mut server);
    let about = |method: &str, name: &str, more: &str| {
        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/{method}\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/{name}\"{more}}}")
    };
    send(format!("{{\"jsonrpc\":\"2.0\",\"id\":\"first\",\"method\":\"initialize\",\"params\":{{\"rootUri\":\"{root}\"}}}}"));
    let text = next();
    assert!(text.contains("\"id\":\"first\"") && text.contains("\"change\":1"), "{text}");
    // Not saved: the error is after a character that is two units of UTF-16.
    send(about("didOpen", "lib/two.cm", ",\"text\":\"pub fn g(n: Int) -> Int { /* \\ud83d\\ude00 */ m }\\n\"") + "}}");
    let text = next();
    assert!(text.contains("lib/two.cm\"") && text.contains("\"start\":{\"line\":0,\"character\":35}"), "{text}");
    assert!(text.contains("undefined name `m`"), "{text}");
    // A module finds what it imports, and a change in one file shows an error in another.
    send(about("didOpen", "lib/one.cm", ",\"text\":\"import lib.two\\npub fn f(n: Int) -> Int { two.g(n) }\\n\"") + "}}");
    send(about("didChange", "lib/two.cm", "},\"contentChanges\":[{\"text\":\"pub fn g(n: String) -> Int { 1 }\"}]") + "}");
    let (a, b) = (next(), next());
    let (one, two) = if a.contains("lib/one.cm") { (a, b) } else { (b, a) };
    assert!(one.contains("\"line\":1") && one.contains("String"), "{one}");
    assert!(two.contains("lib/two.cm") && two.contains("\"diagnostics\":[]"), "{two}");
    // After the file is closed, what is saved counts.
    send(about("didClose", "lib/two.cm", "") + "}}");
    let text = next();
    assert!(text.contains("lib/one.cm") && text.contains("\"diagnostics\":[]"), "{text}");
    // What is never used is shown paler, and a file gets its usual form.
    send(about("didOpen", "pale.cm", ",\"text\":\"fn  f( ) {\\nlet a=1 }\\nf()\\n\"") + "}}");
    let text = next();
    assert!(text.contains("\"severity\":2") && text.contains("\"tags\":[1]") && text.contains("`a` is never used"), "{text}");
    send(format!("{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/formatting\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/pale.cm\"}},\"options\":{{\"tabSize\":4}}}}}}"));
    let text = next();
    assert!(text.contains("\"line\":4,\"character\":0}},\"newText\":\"fn f() {\\n    let a = 1 }\\nf()\\n\""), "{text}");
    // What a name is, and where it is declared: `g` and `n` in `pub fn f(n: Int) -> Int { two.g(n) }`.
    let at = |method: &str, id: u32, character: u32| {
        format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/{method}\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/lib/one.cm\"}},\"position\":{{\"line\":1,\"character\":{character}}}}}}}")
    };
    send(at("hover", 3, 30));
    let text = next();
    assert!(text.contains("pub fn g(n: Int) -> Int") && text.contains("Gives what it is given."), "{text}");
    send(at("definition", 4, 30));
    let text = next();
    assert!(text.contains("lib/two.cm") && text.contains("\"start\":{\"line\":1,\"character\":7}"), "{text}");
    send(at("hover", 5, 32));
    let text = next();
    assert!(text.contains("n: Int") && text.contains("\"character\":32"), "{text}");
    send(at("hover", 6, 22));
    assert!(next().contains("\"result\":null"));
    // What can be written after `two.`, and where `g` is used.
    send(at("completion", 10, 30));
    let text = next();
    assert!(text.contains("\"label\":\"g\"") && text.contains("pub fn g(n: Int) -> Int"), "{text}");
    send(at("references", 11, 30).replace("}}}", "},\"context\":{\"includeDeclaration\":true}}}"));
    let text = next();
    assert!(text.contains("lib/two.cm\",\"range\":{\"start\":{\"line\":1,\"character\":7}"), "{text}");
    assert!(text.contains("lib/one.cm\",\"range\":{\"start\":{\"line\":1,\"character\":30}"), "{text}");
    // Renaming `g` changes it in both files, and a keyword is not a name.
    send(at("prepareRename", 12, 30));
    assert!(next().contains("\"placeholder\":\"g\""));
    send(at("rename", 13, 30).replace("}}}", "},\"newName\":\"give\"}}"));
    let text = next();
    assert!(text.contains("lib/one.cm\":[{") && text.contains("lib/two.cm\":[{") && text.contains("\"newText\":\"give\""), "{text}");
    send(at("rename", 14, 30).replace("}}}", "},\"newName\":\"let\"}}"));
    let text = next();
    assert!(text.contains("-32803") && text.contains("`let` is not a name"), "{text}");
    // The type of `x` in `let x = one.f(1)`, which is not written. What the server says about errors comes first.
    send(about("didOpen", "main.cm", ",\"text\":\"import lib.one\\nlet x = one.f(1)\\nprint(x)\\n\"") + "}}");
    send(format!("{{\"jsonrpc\":\"2.0\",\"id\":15,\"method\":\"textDocument/inlayHint\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/main.cm\"}},\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":9,\"character\":0}}}}}}}}"));
    let text = loop {
        let text = next();
        if text.contains("\"id\":15") {
            break text;
        }
    };
    assert!(text.contains("{\"position\":{\"line\":1,\"character\":5},\"label\":\": Int\",\"kind\":1}"), "{text}");
    // In a program with errors a rename still finds every place: a pattern without its value, and a method of a type that
    // is not there. The errors are in the order of the source.
    let broken = "enum S { Circle(Int) }\\nlet s = S.Circle(1)\\nmatch s { Circle => print(1) }\\nimpl Gone { fn size(self) -> Int { 1 } }\\n\\n\\n\\n\\n\\n\\nprint(nothing)\\n";
    send(about("didOpen", "broken.cm", &format!(",\"text\":\"{broken}\"")) + "}}");
    let text = loop {
        let text = next();
        if text.contains("broken.cm") {
            break text;
        }
    };
    let order = ["\"line\":2,", "\"line\":3,", "\"line\":10,"].map(|l| text.find(l).unwrap_or_else(|| panic!("{text}")));
    assert!(order.is_sorted(), "{text}");
    let mut rename = |id: u32, line: u32, character: u32, new: &str| {
        send(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/rename\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/broken.cm\"}},\"position\":{{\"line\":{line},\"character\":{character}}},\"newName\":\"{new}\"}}}}"));
        next()
    };
    let text = rename(16, 0, 10, "Round");
    assert_eq!(text.matches("\"newText\":\"Round\"").count(), 3, "{text}");
    let text = rename(17, 3, 16, "length");
    assert_eq!(text.matches("\"newText\":\"length\"").count(), 1, "{text}");
    // The method of a trait is renamed in all types, and `T[]` is one of them.
    let many = "trait Named { fn name(self) -> Int }\\nimpl Named for Int { fn name(self) -> Int { 1 } }\\nimpl<T: Named> Named for T[] { fn name(self) -> Int { self[0].name() } }\\nprint([1].name())\\n";
    send(about("didOpen", "many.cm", &format!(",\"text\":\"{many}\"")) + "}}");
    send(format!("{{\"jsonrpc\":\"2.0\",\"id\":22,\"method\":\"textDocument/rename\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/many.cm\"}},\"position\":{{\"line\":0,\"character\":18}},\"newName\":\"called\"}}}}"));
    let text = next();
    assert_eq!(text.matches("\"newText\":\"called\"").count(), 5, "{text}");
    // For `x?`, `assert` and a loop over a map the compiler makes names that nobody wrote, and it does not show them.
    let made = "fn size() -> Result<Int, String> {\\n    let t = read_file(\\\"a\\\")?\\n    assert(t.len() > 1)\\n    for (k, v) in map(1) { print(k + v) }\\n    Ok(1)\\n}\\n/// Gives nothing.\\nfn map(n: Int) -> Map<Int, Int> { Map.new() }\\n";
    send(about("didOpen", "made.cm", &format!(",\"text\":\"{made}\"")) + "}}");
    let none = "\"result\":null";
    for (id, line, character, shown) in [(23, 1, 23, none), (24, 2, 6, none), (25, 3, 22, none), (26, 3, 18, "```\\n\\nGives nothing.")] {
        send(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/hover\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/made.cm\"}},\"position\":{{\"line\":{line},\"character\":{character}}}}}}}"));
        // What is never used in it may come first.
        let mut text = next();
        while !text.contains(&format!("\"id\":{id}")) {
            text = next();
        }
        assert!(text.contains(shown), "{text}");
    }
    // Nothing is offered inside a text on several lines, but after it. A name in a format is a name.
    let long = "let wide = 8\\nlet t = \\\"\\\"\\\"\\n    some wi\\n    \\\"\\\"\\\" + wi\\nprint(\\\"{t:>{wide}}\\\")\\n";
    send(about("didOpen", "long.cm", &format!(",\"text\":\"{long}\"")) + "}}");
    while !next().contains("long.cm") {}
    let mut ask = |method: &str, id: u32, line: u32, character: u32| {
        send(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/{method}\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/long.cm\"}},\"position\":{{\"line\":{line},\"character\":{character}}}}}}}"));
        next()
    };
    let text = ask("completion", 18, 2, 11);
    assert!(!text.contains("\"label\""), "{text}");
    let text = ask("completion", 19, 3, 12);
    assert!(text.contains("\"label\":\"wide\""), "{text}");
    let text = ask("hover", 20, 4, 14);
    assert!(text.contains("let wide: Int"), "{text}");
    // What can be written is offered in a text that was not checked yet, and its errors are told too.
    send(about("didChange", "long.cm", "") + ",\"contentChanges\":[{\"text\":\"let wide = 8\\nprint(wi)\\n\"}]}}");
    send(format!("{{\"jsonrpc\":\"2.0\",\"id\":21,\"method\":\"textDocument/completion\",\"params\":{{\"textDocument\":{{\"uri\":\"{root}/long.cm\"}},\"position\":{{\"line\":1,\"character\":8}}}}}}"));
    let both = [next(), next()];
    assert!(both.iter().any(|t| t.contains("\"id\":21") && t.contains("\"label\":\"wide\"")), "{both:?}");
    assert!(both.iter().any(|t| t.contains("long.cm") && t.contains("undefined name `wi`")), "{both:?}");
    send("{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"textDocument/unknown\",\"params\":{}}".to_string());
    let text = next();
    assert!(text.contains("\"id\":7") && text.contains("-32601"), "{text}");
    send("{\"jsonrpc\":\"2.0\",\"id\":8,\"method\":\"shutdown\"}".to_string());
    assert!(next().contains("\"result\":null"));
    send("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string());
    assert_eq!(server.wait().unwrap().code(), Some(0));
    let _ = std::fs::remove_dir_all(&temp);
}
