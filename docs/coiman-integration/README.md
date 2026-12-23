# CM and Coiman IDE integration

**Status:** Working documentation  
**CM baseline reviewed:** 0.19.9  
**Related assessment:** [Can CM carry Coiman?](../COIMAN-READINESS.md)  
**Build performance:** [SPEED.md](../SPEED.md)

This folder records what the CM project must provide, verify and maintain for a possible integration into Coiman IDE.

It complements the Coiman-side integration plan. It does not replace the language specification, the design decision register or the readiness assessment.

## Existing evidence

The CM repository already contains:
- A readiness assessment based on actual Coiman code and experiments.
- Build and runtime measurements.
- A normative CM 0.19 language specification.
- A compiler and self-hosted compiler.
- Tests for programs, diagnostics, runtime failures and self-hosting.
- Android test tooling.

These documents remain authoritative for their subjects.

## Documents in this folder

- [SCOPE.md](SCOPE.md): scope, pilot choice and open alignment issue.
- [REQUIREMENTS.md](REQUIREMENTS.md): CM capabilities relevant to Coiman.
- [VALIDATION.md](VALIDATION.md): evidence required before a component is accepted.
- [TOOLCHAIN.md](TOOLCHAIN.md): reproducible compiler and runtime setup.
- [COMPATIBILITY.md](COMPATIBILITY.md): platform and release compatibility policy.

## Important alignment issue

The existing readiness assessment recommends a trial port of the text buffer, undo tree and Vim mode. The Coiman-side proposal currently identifies the search and replace engine as its first pilot.

These are different scopes. The teams must agree on one pilot before implementation begins. Neither proposal silently overrides the other.

## Principles

1. CM requirements must come from real Coiman use cases.
2. Do not add language features solely to increase the amount of CM code.
3. Keep the CM compiler and runtime independently usable.
4. Record every new requirement with a Coiman use case and a test.
5. Keep performance claims tied to reproducible measurements.
6. Do not promise platform support before testing it.
7. Keep Rust implementations available until the Coiman project approves a migration.
