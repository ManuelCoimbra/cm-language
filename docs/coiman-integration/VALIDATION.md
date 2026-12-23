# Validation plan for CM components used by Coiman

**Status:** Proposed validation policy

## 1. Evidence levels

Every integration claim should identify its evidence level:

1. **Specified:** behaviour is defined in the CM specification.
2. **Unit tested:** isolated CM tests cover the behaviour.
3. **Compiler tested:** the CM test suite and self-hosting checks pass.
4. **Integration tested:** a Rust caller exercises the CM component.
5. **Platform tested:** the component runs on the named operating system and architecture.
6. **Release validated:** the exact packaged toolchain and runtime pass the integration tests.

Do not describe a feature as platform-supported based only on successful compilation on another system.

## 2. Required checks

For changes affecting integration:
- Run formatting and compiler tests.
- Run the relevant CM test cases.
- Run self-hosting equivalence tests when compiler behaviour changes.
- Run leak checks for runtime changes.
- Run Android tests when Android-specific behaviour or support is affected.
- Run integration contract tests for protocol changes.
- Record the exact CM commit and compiler version.

Use the commands and workflows documented by the repository. Do not invent a successful result when a check has not been run.

## 3. Component equivalence

For a port of an existing Coiman component:
- Build a shared set of input cases.
- Run the Rust and CM implementations against the same inputs.
- Compare outputs, error cases and edge behaviour.
- Include Unicode and platform-sensitive cases where relevant.
- Document intentional differences.

A component cannot be accepted solely because its happy path works.

## 4. Performance

Record at least:
- Compiler check time.
- Clean build time.
- Incremental build time.
- Runtime latency and throughput.
- Peak memory.
- Process start-up and communication cost, when using a separate process.
- Artifact size.

Use the same hardware, operating system, compiler settings and input data for comparisons. Include multiple runs and report the method.

The existing [SPEED.md](../SPEED.md) remains the reference for CM compiler and runtime measurements. Coiman integration benchmarks should be stored with the Coiman experiment and linked here.

## 5. Regression policy

A regression in the general CM compiler or runtime must be fixed in the CM project. A Coiman-specific adapter failure must be tracked by the Coiman project. Shared protocol failures require coordination.

Do not weaken existing CM tests to make an integration pass.

## 6. Validation record

Each component should publish:
- Component name and source revision.
- CM version and commit.
- Coiman revision.
- Platforms tested.
- Commands executed.
- Test results.
- Benchmark results.
- Known limitations.
- Reviewer and approval status.
