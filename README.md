# CM

CM is a general-purpose, compiled programming language: Python-like ease of writing,
native performance, static types with inference.

This repository holds the **CM bootstrap compiler**, currently at **CM 0.24**: it compiles a CM
program, one main file plus the files it imports, to a native executable with useful
diagnostics. 0.24 adds packages: code of others from Git repositories, with fixed versions and checksums; 0.23 added the calls that led to a panic, programs for a debugger, warnings about what is never used, and `cm fmt`; 0.22 added apps for Android with `cm build --android`, windows for fingers and the keyboard of a phone, bold letters from fonts with several weights, and much faster reading of JSON; 0.21 added windows with text from the right and joined letters, pictures, a title bar of the program and fingers, renaming in editors, and much faster texts, lists and sorting; 0.20 added values with a format, text on several lines, much faster patterns that also know kinds of characters, and for libraries lists, `Option` and `Result` in functions for C and calls that free what they used after a panic; 0.19 added what large programs need: builds in parts, `--quick`, methods in several files, files that import each other and constants made by the running program; 0.18 added programs with windows (`std.gui`) and closures that change variables around them; 0.17 added programs that run beside this one, connections, details of files and watching folders, and tests written in CM; 0.16 added parameters that a function can change, chained comparisons, compact bytes, and values that close themselves; 0.15 added JSON, regular expressions, `defer`, other names for types, and raw strings; 0.14 added packages that install CM with one download, a beginner guide, and files inside programs; 0.13 added C libraries and 32-bit floats; 0.12 added the C output written in CM, so CM compiles itself; 0.11 added the rest of the checker written in CM; 0.10 added the first part of the checker written in CM, characters by their number, and faster repeated runs; 0.9 added the parser written in CM itself, constant tables, and assignment to several places; 0.8 added running programs, files in parts, the environment and time, and the lexer written in CM; 0.7 added threads, traits as types, sized integers, default and named arguments, and imports of single names; 0.6 added tuples, full pattern matching (`if let`, `while let`, `let ... else`, nested and array patterns), loop labels, traits for generic types,
variants with named fields and recursive types; 0.5 added closures, `Map` and `Set`, array and string methods, and files; 0.4 added generics, `Option`/`Result` and the `?` operator; 0.3 added modules (`import`, `pub`), methods and traits (`impl`), and `match`/`if`
as values; 0.2 added arrays, enums,
`match` and automatic memory management.

<!-- CM code blocks are tagged `rust` so GitHub and other Markdown viewers colour them. Switch back to `cm` once viewers know CM. -->

```rust
// shapes.cm
pub enum Shape {
    Circle(Float)
    Rect { w: Float, h: Float }
}

impl Shape {
    pub fn area(self) -> Float {
        match self {
            Circle(r) => return 3.14159 * r * r
            Rect { w, h } => return w * h
        }
    }
}
```

```rust
// main.cm
import shapes

let all = [shapes.Shape.Circle(1.0), shapes.Shape.Rect { w: 2.0, h: 3.0 }]
var total = 0.0
for s in all {
    total += s.area()
}
print("total area: {total}")

let small = all.filter(|s| s.area() < 5.0).map(|s| String(s.area()))
print("small ones: {small.join(", ")}")

if let Some(shapes.Shape.Circle(r)) = all.first() && r > 0.5 {
    print("the first is a circle of radius {r}")
}
```

## Documents

- [`docs/GUIDE.md`](docs/GUIDE.md): **learn CM**, from installing it to a first real program.
- [`docs/CM-0.24-SPEC.md`](docs/CM-0.24-SPEC.md): what CM 0.24 accepts (normative for this compiler).
- [`docs/GITHUB-LINGUIST.md`](docs/GITHUB-LINGUIST.md): the current state and requirements for GitHub language detection, statistics and syntax highlighting.
- [`docs/CM-0.22-SPEC.md`](docs/CM-0.22-SPEC.md), [`docs/CM-0.21-SPEC.md`](docs/CM-0.21-SPEC.md), [`docs/CM-0.20-SPEC.md`](docs/CM-0.20-SPEC.md), [`docs/CM-0.19-SPEC.md`](docs/CM-0.19-SPEC.md), [`docs/CM-0.18-SPEC.md`](docs/CM-0.18-SPEC.md), [`docs/CM-0.17-SPEC.md`](docs/CM-0.17-SPEC.md), [`docs/CM-0.16-SPEC.md`](docs/CM-0.16-SPEC.md), [`docs/CM-0.15-SPEC.md`](docs/CM-0.15-SPEC.md), [`docs/CM-0.14-SPEC.md`](docs/CM-0.14-SPEC.md), [`docs/CM-0.13-SPEC.md`](docs/CM-0.13-SPEC.md), [`docs/CM-0.12-SPEC.md`](docs/CM-0.12-SPEC.md), [`docs/CM-0.11-SPEC.md`](docs/CM-0.11-SPEC.md), [`docs/CM-0.10-SPEC.md`](docs/CM-0.10-SPEC.md), [`docs/CM-0.9-SPEC.md`](docs/CM-0.9-SPEC.md), [`docs/CM-0.8-SPEC.md`](docs/CM-0.8-SPEC.md), [`docs/CM-0.7-SPEC.md`](docs/CM-0.7-SPEC.md), [`docs/CM-0.6-SPEC.md`](docs/CM-0.6-SPEC.md), [`docs/CM-0.5-SPEC.md`](docs/CM-0.5-SPEC.md), [`docs/CM-0.4-SPEC.md`](docs/CM-0.4-SPEC.md), [`docs/CM-0.3-SPEC.md`](docs/CM-0.3-SPEC.md), [`docs/CM-0.2-SPEC.md`](docs/CM-0.2-SPEC.md), [`docs/CM-0.1-SPEC.md`](docs/CM-0.1-SPEC.md):
  previous versions, for reference.
- [`docs/CM-0.20-PROPOSAL.md`](docs/CM-0.20-PROPOSAL.md): why formats and text on several lines are as they are.
- [`docs/CM-WINDOWS-PROPOSAL.md`](docs/CM-WINDOWS-PROPOSAL.md): what windows need next: text from the right, pictures, a title bar and Android. All of it is built.
- [`docs/CM-ANDROID-PROPOSAL.md`](docs/CM-ANDROID-PROPOSAL.md): the plan for windows and apps on Android. It is built, was tried on one phone, and waits for others.
- [`docs/DECISIONS.md`](docs/DECISIONS.md): design decisions, by the owner or provisional.
- [`docs/COIMAN-READINESS.md`](docs/COIMAN-READINESS.md): what CM still needs to carry a large program, the Coiman IDE.
- [`docs/coiman-integration/`](docs/coiman-integration/README.md): what CM has to provide for parts of Coiman, and how that is tested.
- [`docs/SPEED.md`](docs/SPEED.md): how long builds take, and the plan for programs of up to millions of lines.

The wider design drafts (vision, full grammar, memory model, concurrency…) live in the design
conversations; `DECISIONS.md` says which documents take precedence.

## Install

The workflow `package` makes a package for each system: `cm-windows-x64`, which has a C compiler in it, `cm-linux-x64`
and `cm-macos`. Unpack it and run `install.cmd` or `sh install.sh`; `install.cmd /remove` or `sh install.sh --remove` takes CM away again. Then `cm doctor` says whether all is well. `tools/package/` has the scripts.

## Build the compiler

Requirements: Rust (stable) and a C compiler (`clang`, `gcc`, or Visual Studio with the C++ tools).
CM compiles through C.

```
cd compiler
cargo build --release
```

The executable is `compiler/target/release/cm` (`cm.exe` on Windows). To have the command `cm` in every
terminal, install it in Cargo's folder of programs. Run this again after changing the compiler:

```
cargo install --path compiler
```

## Use

```
cm run examples/hello.cm          # build and run (imported files are found automatically)
cm run examples/words.cm -- a.txt # with arguments for the program
cm build examples/tour.cm -o tour # native executable
cm run examples/gui/editor.cm     # a small editor with a window
cm check file.cm                  # errors, and warnings about what is never used
cm test file.cm                   # run the tests in the file and in what it imports
cm build --quick file.cm          # less time to build, a slower program
cm build --debug file.cm          # for a debugger: gdb, lldb, Visual Studio
cm fmt .                          # write all files here in the usual form
cm build --android file.cm        # an app for phones and tablets: file.apk (needs the Android SDK)
cm add https://github.com/…       # use a package: a Git repository or a folder; also `remove`, `update` and `packages`
cm emit-c file.cm                 # see the generated C
cm lsp                            # errors, names, uses, completion and renames for editors
cm doctor                         # check that CM can build programs here
```

`cm run` keeps the program it built, so running it again without changes takes a fraction of the time. Large programs are
built in parts on all processors, and only the parts that changed are built again. Set
`CM_CACHE` to use another folder for that, or to nothing to always build.

`--message-format=json` prints diagnostics as one JSON object per line, for editors and IDEs.
`CM_CC` chooses the C compiler.

## C libraries

CM calls C functions once they are declared, and links the library that `@link` names:

```rust
@link("z")
@extern("C")
fn zlibVersion() -> String

print(zlibVersion())
```

C, Rust and others can call functions of CM too: `@export("C")` before the function, and `cm build --lib`. Such functions can take
and give text, lists, `Option`, `Result` and types of the program.

`examples/c/sqlite.cm` uses SQLite, if it is installed. `-L <folder>` says where else to look for libraries. Spec §9.13
has the types, structs, pointers and callbacks.

## Tests

```
cd compiler
cargo test
```

The suite runs every file in `tests/`:

- `tests/run/*.cm`: must print exactly the matching `.out` file (`// exit: N` for a non-zero exit)
  and free all memory (`CM_LEAK_CHECK=1` must report 0 live allocations).
- `tests/fail/*.cm`: must be rejected with each `// error: <text>` message.
- `tests/panic/*.cm`: must stop at run time with each `// panic: <text>` message.
- `tests/calls/`, `tests/warnings/` and `tests/fmt/`: the calls that a panic shows, what is never used, and `cm fmt` must be as the `.want` files say.
- `tests/packages/session.txt`: the commands for packages and what they must print, with repositories on this computer. It needs `git`, and no network.
- `tests/testing/`: `cm test` must say what `main.out` has.
- `tests/library/`: programs in C that call libraries made with `cm build --lib`, also when those panic.

The suite also runs the examples of the guide. It tests `cm build --android` with small scripts in place of the tools of Android.

`tools/android-test.sh` runs the same programs on every Android device connected with USB debugging. It needs the
Android NDK. `tools/cross-test.sh windows` and `tools/cross-test.sh arm64` run them on Linux as programs for Windows and for ARM64, with Wine and QEMU.
That finds mistakes without those systems, but does not replace a test on them.

The suite also builds `selfhost/` and compares its tokens, syntax trees, declarations, checked programs, errors and
C output with those of the Rust compiler, for every `.cm` file here. One of them is the compiler in CM itself.

Modules imported by tests live in subfolders (`tests/run/lib/`), which the suite does not run on
their own.

## The compiler in CM

`selfhost/` is the same compiler written in CM. It builds itself:

```
cm build selfhost/main.cm -o cm2
cm2 build selfhost/main.cm -o cm3
cm3 run examples/hello.cm
```

It takes the same commands as `cm` and has everything it needs inside. Building it takes about 15 seconds on 12 processors, and 4 with `--quick`, nearly all of it in the C compiler. Unlike `cm`,
its `run` keeps the parts of large programs, but not whole programs.

## Layout

```
compiler/src/
  lexer.rs     tokens, newline terminators
  ast.rs       what the parser makes
  parser.rs    syntax tree, error recovery
  check.rs     names, modules and visibility, types, generics, methods, constants, entry point
  keeps.rs     which closures outlive the call that they are given to
  decls.rs     what a program declares as text, to compare with the compiler in CM
  typed.rs     the checked program as text, for the same
  pattern.rs   which values the patterns of a `match` leave out
  codegen.rs   C output, left-to-right evaluation
  ahead.rs     files read and parsed at the same time
  parts.rs     the C in parts that are compiled at the same time
  std/         modules of the language that programs import (`std.thread`, `std.io`...)
  prelude.cm   the library in CM: `Option`, `Result`, `Map`, `Set`, array and string methods, files
  runtime.h    runtime embedded in every program (strings, reference counting, checked arithmetic, I/O)
  system.h     the part for programs that use it: other programs, connections, details of files
  library.h    the start of the header of a library
  window*.h    the part for programs with windows: one file for Windows and all, one for Linux, one for macOS
  data.rs      what `impl Data` writes: values from JSON and to JSON
  cache.rs     the programs and parts that are kept
  packages.rs, sha256.rs  packages: `cm.toml`, `cm.lock`, versions, checksums, and fetching with `git`
  tree.rs      the syntax tree as text, to compare with the compiler in CM
  work.rs      the same work for many things at the same time
  maps.rs, pool.rs  faster maps, and faster memory on Windows
  lsp.rs, look.rs, json.rs  the language server for editors, and what it knows about names
  diag.rs      errors, and where they are
  android.rs, android/  apps for Android, and the Java classes in them
  main.rs      command-line interface, module loader, the C compiler and the linker
docs/          specification and decisions
editors/       editor support (VS Code syntax highlighting)
examples/      sample programs
tests/         conformance tests
selfhost/      the compiler in CM
tools/         guided tests of windows for a person (`look/`), the test runs on Android, with Wine and with QEMU, the packages, and what makes the Java classes of apps and the tables of `\p{…}`, `std.bidi` and `std.shape`
```

## Editor support

`editors/vscode/` is a Visual Studio Code extension that shows errors as you type and highlights `.cm` files: comments,
strings with `{expr}` interpolation, numbers, keywords, types, function names and operators. It
also colors ` ```cm ` code blocks in Markdown. It is a TextMate grammar, so other editors that read TextMate grammars can use it too. See
[`editors/vscode/README.md`](editors/vscode/README.md) to install it.

## Known limitations of 0.24

- What the drafts have and CM 0.24 does not is in the spec's §13.
- `.github/workflows/test.yml` tests Linux, macOS, and Windows with GCC and Visual Studio. It last ran for 0.19.9, on 2026-12-23: Linux and
  Windows passed, and macOS was cancelled before the end; that passed last with 0.19.4. **What came since, 0.19.10 to 0.24, was tested on Linux x64,
  and with Wine and QEMU in place of Windows and ARM64, but not on real Windows and not on macOS.** Android is tested by hand with `tools/android-test.sh`. What only a person can see is in
  [`tools/look/`](tools/look/README.md).
- Windows on Android were tried in an emulator, with Android 9, 14 and 17, and on one phone, with Android 17: fingers, the keyboard, pictures, turning
  and the whole screen are right there. In 0.22.0 emoji were empty boxes on it, and texts from the right stayed at the left. Both are right with 0.22.1,
  also with the emoji of that phone's maker. Phones of other makers have not been tried. The spec's
  §9.19 has the limits of windows.

## Licence

CM is licensed under either of the [MIT licence](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your choice.
