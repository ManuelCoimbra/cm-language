# Scope and pilot alignment

**Status:** The pilot is decided: Option C, approved by the owner of both projects on 2026-12-24. The rest is a proposal.

## 1. Purpose

Define the work expected from the CM project to support a controlled Coiman integration. The CM project remains a general-purpose language project. Coiman-specific work must not distort the language roadmap without a demonstrated general benefit.

## 2. Existing readiness assessment

[COIMAN-READINESS.md](../COIMAN-READINESS.md) records an assessment against Coiman code and CM 0.18, with subsequent 0.19 updates. It identifies large-program support, standard-library gaps, GUI needs, platform needs and third-party library strategy.

It also proposes a trial port of:
- `editor/buffer.rs`
- `buffer/undo_tree.rs`
- `editor/vim.rs`

The report describes this as a demanding test of mutable data structures and editor behaviour.

## 3. Coiman-side pilot proposal

The Coiman integration plan proposes the search and replace engine in:

`crates/coiman-core/src/editor/find.rs`

This is a smaller and more isolated pilot. It can compare matching, replacement, Unicode handling, regular expressions and protocol overhead.

## 4. Decision

The owner chose **Option C** on 2026-12-24. Coiman records it as DEC-013 in its decision register. These were the choices:

### Option A. Search and replace first

Use `find.rs` to validate the Rust/CM communication boundary and a small functional component. Then decide whether to test the buffer and undo system.

### Option B. Buffer and undo first

Follow the existing readiness assessment. This tests a larger and more demanding part of CM, but requires more implementation and a clear comparison harness.

### Option C. Two-stage pilot

First validate the communication mechanism with a small search component. Then use the buffer and undo system as the first substantial language capability trial.

**Option C holds only while** the small pilot remains deliberately limited and does not become a production dependency. It separates protocol risk from the larger question of whether CM is suitable for Coiman's core editor.

The second stage starts only after the first has been evaluated. The decision does not approve CM in a Coiman release.

### What came of it

Both stages were done on 2026-12-24, and Coiman recorded what follows:
- **DEC-014, the search:** CM gives the same results. A process with JSON is too slow for work at every key, so `find.rs` stays.
- **DEC-015, the buffer and undo:** CM is fast enough for the buffer of an editor. Coiman keeps its own, because nothing would get better for the
  people who use it. What was missing was in CM: functions that Rust can call by name, which it has since 0.19.13.

They led to requirements 001 to 004, 011 and 012 of the [register](REQUIREMENTS.md#7-register), which are all in CM.

## 5. Scope boundaries

The CM project owns:
- Compiler correctness and diagnostics.
- Language specification and compatibility.
- Runtime correctness.
- Standard library behaviour.
- Toolchain and package reproducibility.
- CM-side tests and benchmarks.

The Coiman project owns:
- Which components are integrated.
- Rust-side adapters.
- Product behaviour and user experience.
- Coiman release decisions.
- Whether a CM component replaces existing Rust code.

Shared work includes protocol design, integration tests, platform validation and performance comparison.

## 6. Feature request rule

Every Coiman-driven language or standard-library request must include:
- The Coiman use case and source component.
- Why current CM cannot implement it adequately.
- A minimal proposed capability.
- A test demonstrating the need.
- Whether the capability is general-purpose or Coiman-specific.
- Compatibility and maintenance impact.

Do not add a feature solely because it would make a port more line-for-line similar to Rust.
