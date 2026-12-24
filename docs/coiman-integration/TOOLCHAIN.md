# CM toolchain for Coiman development

**Status:** Proposed reproducibility requirements

## 1. Compiler source

The CM repository contains the bootstrap compiler under `compiler/`. The README documents building it with Rust stable and a C compiler.

The compiler executable is produced under `compiler/target/release/`. Use the repository's documented installation process or an explicit path. Avoid relying on an unrecorded globally installed `cm`.

## 2. Pinning

Every Coiman experiment must record:
- CM repository commit.
- CM release version.
- Compiler build mode.
- Rust toolchain version.
- C compiler and version.
- Target triple.
- Relevant environment variables, including `CM_CC` and `CM_CACHE` when used.

A moving branch or unpinned compiler is not a reproducible dependency.

## 3. Build prerequisites

The current CM README lists Rust stable and a C compiler such as clang, gcc or Visual Studio C++ tools. Platform-specific setup must follow the CM installation and packaging documentation.

Do not assume the same C compiler or flags are available on every Coiman target.

## 4. Developer workflow

The CM repository documents these core commands:
- `cm check file.cm`
- `cm build file.cm -o output`
- `cm run file.cm`
- `cm test file.cm`
- `cm doctor`
- `cm build --lib file.cm` and `cm emit-c --lib file.cm`, for a library that Rust or C calls

Use `cm doctor` to diagnose the local environment. The exact commands for each Coiman experiment belong in that experiment's README.

## 5. CI

A future Coiman integration workflow should:
- Install or build the pinned CM revision.
- Verify the compiler version.
- Run CM unit tests relevant to the component.
- Build the CM executable or library.
- Run Rust/CM contract tests.
- Preserve logs and version information.

Do not make CM a required Coiman build dependency until the integration has passed the project's approval criteria.

## 6. Package and runtime ownership

The CM project owns the correctness of its compiler, runtime and packages. The Coiman project decides how a validated CM artifact is distributed with the IDE.

Any runtime bundling, licensing, update and platform-specific packaging requirements must be reviewed before production use.
