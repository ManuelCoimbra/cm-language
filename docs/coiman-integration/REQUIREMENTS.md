# CM requirements for Coiman

**Status:** Derived requirements, checked against CM 0.19.9 on 2026-12-24 and kept up to 0.24.12. The result is in the [register](#7-register).

This list consolidates the needs recorded in [COIMAN-READINESS.md](../COIMAN-READINESS.md). It is not a promise that every item will be implemented in CM.

## 1. Large programs

The readiness assessment identifies these requirements:
- Methods for a type may be implemented in files other than the file declaring the type.
- Files may import each other, including circular module relationships where declarations permit it.
- Program-level constants can represent state initialised through supported functions.
- Large builds can be split into parts, run in parallel and reuse unchanged outputs.
- A quick development build avoids expensive optimisation.
- C headers and platform-specific linking can be described for C interoperation.

CM has had all of these since 0.19 ([register](#already-in-cm)).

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

CM 0.24 has all of these ([register](#7-register)). Before asking for more, look at the current specification, and record only what is missing.

## 3. GUI and internationalisation

The readiness assessment identifies:
- Right-to-left text and joined scripts.
- Image formats and SVG.
- Window title bar and application icon control.
- Android window, touch, keyboard and system insets.
- Screen-reader validation.
- Shader support for specific UI needs.

CM 0.24 has the first four, except for the pictures that [010](#needed-later) names. Screen readers and shaders are missing.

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

## 7. Register

Checked with CM 0.19.9 (commit `720de00`) on Linux x64, with small programs and the specification. "Test" names a file
of `tests/run/` that already covers it, or the smallest one that is still to be written.

Owners and target versions are not assigned yet. A requirement stays **proposed** until a maintainer accepts it.

### Already in CM

These need no request.

| Listed above as a need | In 0.19.9 | Test |
|---|---|---|
| Methods in files other than the type's | Yes | `files_together.cm` |
| Files that import each other | Yes | `files_together.cm` |
| Constants made by functions | Yes | `constants_made.cm` |
| Builds in parts, unchanged parts kept, `--quick` | Yes | [SPEED.md](../SPEED.md) |
| C headers and linking for one system | Yes | `c_library.cm`, `c_systems.cm` |
| Array methods: filter, flatten, retain, sort, dedup, truncate | Yes | `more_methods.cm` |
| Splitting and trimming text | Yes | `more_methods.cm` |
| Default values in structs | Yes | `field_defaults.cm` |
| Structs from JSON and TOML, and back | Yes | `json_data.cm`, `toml.cm` |
| Capitals, small letters and kinds of characters in all alphabets | Yes, for `String`. Not in `std.regex`, see below | `unicode_text.cm` |
| Local time and time zones | Yes | `time_zones.cm` |

### Needed by the search pilot

The use case of all of these is `crates/coiman-core/src/editor/find.rs`, which uses the Rust crate `regex` 1.13.1.
Each case was run through both. Places are in characters for Rust and in bytes for CM.
001 to 003 are in CM since 0.19.10 ([D-098](../DECISIONS.md#d-098-patterns-know-the-letters-of-all-alphabets--owner)), with
the test `regex_unicode.cm`. The table shows what 0.19.9 gives.

| Identifier | Need | Smallest test | Rust gives | CM 0.19.9 gives | Status |
|---|---|---|---|---|---|
| COIMAN-CM-REQ-001 | `\w` and `\b` know letters of all alphabets | `\w+` in `é=2` | `é`, `2` | `2` | implemented |
| COIMAN-CM-REQ-001 | the same | `\bcaf\b` in `caféx caf café` | the second word only | a match in all three words | implemented |
| COIMAN-CM-REQ-002 | `(?i)` knows letters of all alphabets | `(?i)é` in `É é` | 2 matches | 1 match | implemented |
| COIMAN-CM-REQ-003 | A way to take `\r\n` as one line end, for `^`, `$` and `.` | `(?m)b$` in `ab\r\nb\r\n` | 2 matches | none | implemented |
| COIMAN-CM-REQ-004 | `\p{…}` for kinds of characters | `\p{Lu}` in `aÉ` | `É` | error: unknown escape | implemented |

- 001, 002 and 003 are general: any program that searches text of people needs them. 001 and 003 make tests fail that
  `find.rs` has today. 002 does not, but a person who searches for `É` would see the difference.
- 004 is in CM since 0.20 ([D-107](../DECISIONS.md#d-107-patterns-know-kinds-of-characters--provisional)), with the test
  `regex_kinds.cm`. Only patterns that a person types use it.
- 001 and 002 change what existing patterns match. Unicode is the default, and `(?-u)` asks for ASCII. The owner
  confirmed this on 2026-12-24.
- Places in bytes are not a gap: the component can count characters itself, as `find.rs` does.

### Needed by the text buffer pilot

| Identifier | Need | Smallest test | Why CM 0.19.12 is not enough | Status |
|---|---|---|---|---|
| COIMAN-CM-REQ-011 | Functions of CM that Rust can call by name | `tests/library`, and `c_exports.cm` | C can only call functions that CM gave it, so CM must have the main program (specification §13) | implemented |
| COIMAN-CM-REQ-012 | A panic in CM that Rust survives | `tests/library/panics.c`, also with a panic at every place | A panic ends the whole program, and with it unsaved text; see [PANICS.md](PANICS.md) | implemented |

- The use case is `crates/coiman-core/src/editor/buffer.rs`: Coiman stays the main program and calls a buffer written in CM.
- It is general: any program in C, Rust or another language can use a library written in CM.
- From 0.20.0 such functions can also take and give lists, `Option` and `Result`
  ([D-104](../DECISIONS.md#d-104-lists-option-and-result-in-functions-for-c--owner)), so they need fewer functions in between.
- It changes nothing for programs without `@export` ([D-100](../DECISIONS.md#d-100-c-can-call-functions-of-cm-by-name--provisional)).

### Needed later

| Identifier | Need | Why CM 0.19.9 is not enough | Status |
|---|---|---|---|
| COIMAN-CM-REQ-005 | Numbers with a width or a number of digits | `"{x:.1}"` is an error | implemented in 0.20.0, see [CM-0.20-PROPOSAL.md](../CM-0.20-PROPOSAL.md) |
| COIMAN-CM-REQ-006 | Text on several lines, and raw text with `"` in it | A string ends at the line end; `r"…"` cannot have `"` | implemented in 0.20.0, see [CM-0.20-PROPOSAL.md](../CM-0.20-PROPOSAL.md) |
| COIMAN-CM-REQ-007 | Right-to-left text and joined letters in `std.gui` | Specification §9.19, Limits | implemented in 0.21.0, see [CM-WINDOWS-PROPOSAL.md](../CM-WINDOWS-PROPOSAL.md) |
| COIMAN-CM-REQ-008 | Windows on Android | Specification §9.19, Limits | implemented in 0.22.0, tried in emulators and on one phone, see [CM-ANDROID-PROPOSAL.md](../CM-ANDROID-PROPOSAL.md) |
| COIMAN-CM-REQ-009 | Screen readers | Specification §9.19, Limits | deferred |
| COIMAN-CM-REQ-010 | Image formats, SVG, the title bar and shaders | Not in the specification of `std.gui` | the title bar, PNG, JPEG, GIF, BMP, ICO and SVG as icons use it are implemented in 0.21.0; WebP, TIFF, the text and filters of SVG, and shaders are deferred |

Neither the search pilot nor the text buffer pilot uses a window, so 007 to 010 block neither.
