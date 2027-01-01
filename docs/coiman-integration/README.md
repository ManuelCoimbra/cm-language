# CM and Coiman IDE integration

**Status:** Working documentation  
**CM reviewed:** 0.19.9 at first; the pages have been kept up to 0.24.13  
**Related assessment:** [Can CM carry Coiman?](../COIMAN-READINESS.md)  
**Build performance:** [SPEED.md](../SPEED.md)

This folder records what the CM project must provide, verify and maintain for a possible integration into Coiman IDE.

It complements the Coiman-side integration plan. It does not replace the language specification, the design decision register or the readiness assessment.

## Existing evidence

The CM repository already contains:
- A readiness assessment based on actual Coiman code and experiments.
- Build and runtime measurements.
- A normative CM 0.24 language specification.
- A compiler and self-hosted compiler.
- Tests for programs, diagnostics, runtime failures and self-hosting.
- Android test tooling.

These documents remain authoritative for their subjects.

## Documents in this folder

- [SCOPE.md](SCOPE.md): scope and pilot choice.
- [REQUIREMENTS.md](REQUIREMENTS.md): CM capabilities relevant to Coiman, which of them CM has, and since when.
- [PANICS.md](PANICS.md): what happens when a library of CM panics inside another program.
- [VALIDATION.md](VALIDATION.md): evidence required before a component is accepted.
- [TOOLCHAIN.md](TOOLCHAIN.md): reproducible compiler and runtime setup.
- [COMPATIBILITY.md](COMPATIBILITY.md): platform and release compatibility policy.

## The pilot

The readiness assessment recommended the text buffer, undo tree and Vim mode as a trial port. The Coiman plan proposed
the search and replace engine. The owner chose both, in two stages, on 2026-12-24: first a small search component, which
tests how Rust and CM talk to each other, then the buffer and undo, which test the language. Both are written and measured, on Linux x64.
Coiman keeps its own search and buffer. See [SCOPE.md](SCOPE.md#4-decision).

## Principles

1. CM requirements must come from real Coiman use cases.
2. Do not add language features solely to increase the amount of CM code.
3. Keep the CM compiler and runtime independently usable.
4. Record every new requirement with a Coiman use case and a test.
5. Keep performance claims tied to reproducible measurements.
6. Do not promise platform support before testing it.
7. Keep Rust implementations available until the Coiman project approves a migration.
