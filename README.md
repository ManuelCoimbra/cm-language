# CM

CM is a general-purpose, compiled programming language: Python-like ease of writing,
native performance, static types with inference.

This repository holds the **CM bootstrap compiler**, currently at **CM 0.2**: it compiles one CM
source file to a native executable with useful diagnostics. 0.2 adds arrays, enums and `match`.

```cm
enum Shape {
    Circle(Float)
    Rect(Float, Float)
}

fn area(s: Shape) -> Float {
    match s {
        Circle(r) => return 3.14159 * r * r
        Rect(w, h) => return w * h
    }
}

let shapes = [Shape.Circle(1.0), Shape.Rect(2.0, 3.0)]
var total = 0.0
for s in shapes {
    total += area(s)
}
print("total area: {total}")
```

## Documents

- [`docs/CM-0.2-SPEC.md`](docs/CM-0.2-SPEC.md): what CM 0.2 accepts (normative for this compiler).
- [`docs/CM-0.1-SPEC.md`](docs/CM-0.1-SPEC.md): the previous version, for reference.
- [`docs/DECISIONS.md`](docs/DECISIONS.md): design decisions, by the owner or provisional.

The wider design drafts (vision, full grammar, memory model, concurrency…) live in the design
conversations; `DECISIONS.md` says which documents take precedence.

## Build the compiler

Requirements: Rust (stable) and a C compiler (`clang` or `gcc`). CM compiles through C.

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

## Known limitations of 0.2

- One source file per program; no modules or imports.
- Heap memory (strings, arrays) is never reclaimed; reference counting is planned for 0.3.
- Copying an array is O(n); copy-on-write is planned.
- Needs a GCC- or Clang-compatible C compiler (MSVC is not supported).
- Tested on Windows (MinGW gcc/clang). Linux, macOS and Android builds are untested.
