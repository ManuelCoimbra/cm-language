# CM

CM is a general-purpose, compiled programming language: Python-like ease of writing,
native performance, static types with inference.

This repository holds the **CM 0.1 bootstrap compiler**: the first milestone from the roadmap,
compiling one CM source file to a native executable with useful diagnostics.

```cm
struct Point {
    x: Float
    y: Float
}

fn length2(p: Point) -> Float => p.x * p.x + p.y * p.y

let name = "CM"
var total = 0
for i in 1..=10 {
    total += i
}
print("Hello from {name}: total = {total}")
print(length2(Point { x: 3.0, y: 4.0 }))
```

## Documents

- [`docs/CM-0.1-SPEC.md`](docs/CM-0.1-SPEC.md): what CM 0.1 accepts (normative for this compiler).
- [`docs/DECISIONS.md`](docs/DECISIONS.md): design decisions, by the owner or provisional.

The wider design drafts (vision, full grammar, memory model, concurrency…) live in the design
conversations; `DECISIONS.md` says which documents take precedence.

## Build the compiler

Requirements: Rust (stable) and a C compiler (`clang` or `gcc`). CM 0.1 compiles through C.

```
cd compiler
cargo build --release
```

The executable is `compiler/target/release/cm` (`cm.exe` on Windows).

## Use

```
cm run examples/hello.cm          # build and run
cm build examples/tour.cm -o tour # native executable
cm check file.cm                  # errors only
cm emit-c file.cm                 # see the generated C
```

`--message-format=json` prints diagnostics as one JSON object per line, for editors and IDEs.
`CM_CC` chooses the C compiler.

## Tests

```
cd compiler
cargo test
```

The suite runs every file in `tests/`:

- `tests/run/*.cm`: must print exactly the matching `.out` file (`// exit: N` for a non-zero exit).
- `tests/fail/*.cm`: must be rejected with each `// error: <text>` message.
- `tests/panic/*.cm`: must stop at run time with each `// panic: <text>` message.

## Layout

```
compiler/src/
  lexer.rs     tokens, newline terminators
  parser.rs    syntax tree, error recovery
  check.rs     names, types, constants, entry point
  codegen.rs   C output, left-to-right evaluation
  runtime.h    runtime embedded in every program (strings, checked arithmetic, I/O)
  main.rs      command-line interface
docs/          specification and decisions
examples/      sample programs
tests/         conformance tests
```

## Known limitations of 0.1

- One source file per program; no modules or imports.
- Heap memory (strings) is never reclaimed; the planned automatic memory management is not built yet.
- Needs a GCC- or Clang-compatible C compiler (MSVC is not supported).
- Tested on Windows (MinGW gcc/clang). Linux, macOS and Android builds are untested.
