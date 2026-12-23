# CM requirements for Coiman

**Status:** Derived requirements. Verify against the current Coiman revision before implementation.

This list consolidates the needs recorded in [COIMAN-READINESS.md](../COIMAN-READINESS.md). It is not a promise that every item will be implemented in CM.

## 1. Large programs

The readiness assessment identifies these requirements:
- Methods for a type may be implemented in files other than the file declaring the type.
- Files may import each other, including circular module relationships where declarations permit it.
- Program-level constants can represent state initialised through supported functions.
- Large builds can be split into parts, run in parallel and reuse unchanged outputs.
- A quick development build avoids expensive optimisation.
- C headers and platform-specific linking can be described for C interoperation.

CM 0.19 includes several of these capabilities. Re-check the current specification before opening issues for work already completed.

## 2. Standard library and data handling

The readiness assessment identifies possible needs:
- Array operations such as filtering, flattening, retaining, sorting, deduplication and truncation.
- Text splitting and trimming helpers.
- Struct defaults and data conversion.
- Unicode-aware case conversion and character classification.
- Number formatting.
- Multiline and raw strings.
- JSON and TOML support.
- Local time support.

For each item, confirm the current CM 0.19 standard library first. Record only remaining gaps.

## 3. GUI and internationalisation

The readiness assessment identifies:
- Right-to-left text and joined scripts.
- Image formats and SVG.
- Window title bar and application icon control.
- Android window, touch, keyboard and system insets.
- Screen-reader validation.
- Shader support for specific UI needs.

These are larger platform and GUI requirements. They should not block an isolated non-GUI pilot unless the selected component needs them.

## 4. External libraries

The assessment identifies different strategies:
- Use existing C libraries where suitable.
- Keep large Rust-only libraries behind a stable boundary during early integration.
- Implement small, well-scoped utilities in CM only when maintenance and correctness justify it.
- Use an established cryptographic implementation for extension signature verification.

Do not reimplement security-sensitive primitives merely to increase CM adoption.

## 5. Requirement lifecycle

Each requirement must have:
- A unique identifier, for example `COIMAN-CM-REQ-001`.
- Status: proposed, accepted, implemented, verified, deferred or rejected.
- A linked Coiman use case.
- A minimum test.
- A target CM version, if accepted.
- A maintainer.

A requirement is not complete when code is merely merged. It is complete when tests and documentation demonstrate the behaviour.

## 6. Non-goals

Do not add language features that Coiman does not need and that have no independent value for CM users. Do not commit the CM project to implementing every Rust library used by Coiman.
