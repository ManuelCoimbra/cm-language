# Can CM carry Coiman?

Coiman IDE, commit `1f9d816`, measured against CM 0.18 on 2026-12-20. The question is what CM lacks before a trial port,
and what it can do without, so that it does not grow parts that nobody needs.

**Since then:** CM has all of sections 1 and 2, the last of it since 0.20, and the trial has begun (section 6). What is
still missing for a port is in sections 3 and 4. The text below still says what was measured with 0.18. [`SPEED.md`](SPEED.md) has the new times for large
programs.

**Answer in 2026-12, with 0.18: not yet.** The language is close: ordinary code of Coiman moves over almost line by line. What stops a port of
this size is how CM treats a *large* program: five things, listed first below. The libraries and the window parts come
after them and can grow during the port.

## What was measured

| Part | Lines of Rust | Remark |
|---|---|---|
| `coiman-core` | 81,000, of which 10,000 in `tests/` | about 55,000 without the tests inside its files |
| `coiman-ide` | 71,000 | the window |
| Android, preview, plugin interface | 1,100 | |
| Extensions | 64,000 (counted on 2026-12-19) | WebAssembly programs: they need not be ported while the program that runs them stays |

Tried for real, not only read:

- **One file of Coiman in CM**: the patterns and sections of `editor/editorconfig.rs`. It has fewer lines than the Rust, and
  the section test that came with it passed at the first try. `lookup` was written but not tested, and the part that
  guesses indentation was left out.
- **tree-sitter from CM**, with Coiman's own version and the Rust grammar: it parses `buffer.rs` (93 KB) in about 22 ms,
  finds its 139 functions with a query, and leaves no memory behind. It works with clang, gcc and Visual Studio, after
  help from outside (see 5 below).
- **A program of Coiman's size**: many copies of that first file, each with a type of its own.

| Lines of CM | Check | Build |
|---|---|---|
| 12,100 | 0.5 s | 44 s |
| 60,500 | 1.9 s | 230 s |
| 121,000 | 3.8 s | not tried; at the same rate about 8 minutes |

## 1. Needed before the trial

| | What is missing | What Coiman does | Proposal |
|---|---|---|---|
| 1 | **Methods of a type in several files.** CM wants every `impl` in the file of the type. | `CodeApp`, the program's main type, has 97 `impl` blocks in 95 files. | Allow a plain `impl` for a type of another file of the same program. |
| 2 | **Files that import each other.** CM calls it an error. | 23 files of the core (13,700 lines) and 22 of the window (17,600) are in such circles. | Allow it. Files only declare things, so there is no order to get wrong. |
| 3 | **State that belongs to a file.** A `const` cannot call a function, and `let` does not reach functions. | About 110 `static`s: the current theme and language, caches, counters, and 20 patterns that are compiled once. | Let a `const` call functions, and make its value at its first use: `const NEXT = thread.Shared.new(0)`. No new word is needed. |
| 4 | **Builds that take minutes.** All C goes into one file, which one core compiles with `-O2`. | 150,000 lines, changed many times a day. | Build in parts, at the same time, and keep those that did not change. A quick build without optimization for development. |
| 5 | **Headers for C files.** A C file of `@link` cannot say where its headers are, and Visual Studio compiles it as old C. | 16 grammars and tree-sitter itself. | A folder for headers in `@link`, and C11 for all compilers. |

Measured for 4: without optimization clang needs 3.5 s where it now needs 42 s (12,100 lines). Eight such programs compiled
at once with `-O2` took 58 s, against about 335 s one after the other. In an unoptimized build, a C function that
exists on one system only may stop the program from linking on the others, so `@extern` needs an `on:` as `@link` has.

## 2. Small things that Coiman uses everywhere

Each had a way around. They were worth adding because the port would have written that way around hundreds of times.

| Missing in 0.18 | Lines in Coiman that use it | In CM since |
|---|---|---|
| `filter_map`, `flat_map`, `retain`, `sort_by_key`, `dedup`, `truncate`, `take_while` on arrays | 215, 73, 116, 59, 35, 97, 66 | 0.19.0 |
| `split_once`, the last position of a text, splitting at spaces, trimming a given text | 95, 92, 54, 43 | 0.19.0 |
| Default values for the fields of a struct | 209 derived defaults, 104 values made from another with changes | 0.19.4 |
| `to_lower` and `to_upper` beyond `a`–`z`, and what is a letter: `"ÁÉ".to_lower()` changed nothing | searching and sorting in every language that Coiman speaks | 0.19.9 |
| Numbers with a width or digits, such as `{:>4}` or `{:.1}` | 118 | 0.20 |
| Long texts on several lines, and raw texts with `"` inside | about 160 raw texts | 0.20 |
| Reading a struct from JSON or TOML, and writing it | 79 types; 117 of 148 attributes only say "use the default if it is missing" | 0.19.5, all forms 0.19.6 |
| TOML | settings, themes, languages and extensions: 58 files | 0.19.5 |
| Local time | 5 files | 0.19.9 |

## 3. The window

`std.gui` has what most screens of Coiman use: text, buttons, panels, lists, menus, code, drawing. With 0.21 and 0.22 it also got five things that were on the list below: scripts from right to
left with joined letters, which Coiman needs for Hebrew, Arabic, Hindi and Urdu; typed text for parts that a program draws itself, like
Coiman's editor and terminal; pictures: PNG, JPEG, GIF, BMP, ICO, and SVG as its icons use it; a title bar of its own, with the icon of the program; and Android, with
fingers, the phone's keyboard and the parts of the screen that the system keeps. It lacks:

- **Other pictures**: WebP and TIFF, and the text and filters of SVG, which 20 of the 3,647 icons have. They stay with the Rust libraries at first.
- **On Android**: files of other apps, and work in the background. Coiman has both in Java (`Outside.java`, `JobsService.java`).
- **Screen readers**: Coiman has the part for them, but nobody has checked it with a reader.
- **Drawing with shaders**, for one panel (`shader_ui.rs`).

## 4. Libraries

| Kind | Which | What to do |
|---|---|---|
| In C | tree-sitter, 16 grammars | use them as they are: tried |
| Has an interface for C | wasmtime, which runs the extensions | use it: tried. A program in CM loads all 41 extension files of Coiman, and the six that were compared do the same as with Coiman's own host (`experiments/cm-extensions` of Coiman) |
| Rust only and large | oxc (TypeScript), merman (diagrams), ratex (formulas), resvg (SVG), syntect (colors) | keep them as a Rust library behind C functions at first. The first three are each used in one file of the core |
| Small enough to write in CM | the text buffer (ropey), differences, fuzzy search, terminal screen, ignore rules, XML, Markdown, base64, SHA-256, zip, encodings, spelling | part of the port, as modules of Coiman and not of `std` |
| Security | ed25519, which checks signatures of extensions | a known C library, not our own |

## 5. Not needed

Coiman's own code shows that CM can leave these out: `async` (not used), macros (4 small ones), generic traits and types
that belong to traits, operators for own types (none), references with lifetimes (87 lines), UDP and encrypted connections
(Coiman starts other programs for the network), and catching a panic (once). Local sockets are used in one place, on
Android.

Functions of CM that another language can call by name are needed if Coiman is ported piece by piece inside the Rust
program. `@export("C")` makes them ([D-100](DECISIONS.md#d-100-c-can-call-functions-of-cm-by-name--provisional)).
A panic in them does not have to end that program ([D-101](DECISIONS.md#d-101-a-program-can-go-on-after-a-panic-in-a-library-of-cm--provisional)).

## 6. Order of work

1. **0.19, large programs (done):** the five points of section 1, and the small things of section 2 that are only methods.
2. **Trial port (the buffer and undo are done, in `experiments/cm-buffer` of Coiman; Vim mode is not):** the text buffer with undo and Vim mode (`editor/buffer.rs`, `buffer/undo_tree.rs`, `editor/vim.rs`: 4,800
   lines with their tests). It is the heart of the editor, changes its data all the time, needs a replacement for
   ropey, and has exact tests to compare with. If CM is good here, it is good for the rest; if it is slow or clumsy, this
   shows it early. It also needs parts of five small files beside it.
3. **0.20, what the trial asked for (done):** faster patterns and kinds of characters, values with a format, text on several lines,
   lists, `Option` and `Result` in functions for C, and memory that is freed after a panic in a library.
4. **Data (done during 0.19):** struct defaults, structs from JSON and TOML, letters of all languages, local time.
5. **0.21 and 0.22, window (done):** right-to-left text, pictures and the title bar, after an approved [plan](CM-WINDOWS-PROPOSAL.md), and Android, after [its own](CM-ANDROID-PROPOSAL.md).
   What only a person can see on a real system has [guided tests](../tools/look/README.md). There is a report from one phone, and none from Windows and macOS yet.
6. **0.23, tools (done):** the calls that led to a panic, programs for a debugger, warnings about what is never used, and `cm fmt`.
   **0.24, packages (done):** code of others with fixed versions and checksums, after an approved [plan](CM-PACKAGES-PROPOSAL.md).
7. Measure again (begun: large programs are measured in [`SPEED.md`](SPEED.md), and one with more than 2,000 generic instances is no longer refused), then the release
   to the public, then the port.

The trial comes before the data and window versions because what it finds may change them.
