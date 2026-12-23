# CM and Coiman compatibility policy

**Status:** Proposed policy

## 1. Separate version numbers

CM and Coiman keep independent version numbers and release schedules.

A Coiman release must identify the exact CM version or commit it uses. It must not silently track the latest CM release.

## 2. Compatibility record

For each supported Coiman release, record:

| Field | Required value |
|---|---|
| Coiman version and commit | Exact release |
| CM version and commit | Exact compiler source |
| Protocol version | If a process boundary is used |
| Rust toolchain | Exact tested version |
| C compiler | Name and tested version |
| Operating system | Windows, Linux, macOS or Android |
| Architecture | Exact target |
| Validation | Test report link |

## 3. Platform claims

The CM README describes package targets for Windows x64, Linux x64 and macOS, and documents Android testing with the NDK and connected devices.

This does not automatically establish that a Coiman integration works on those targets. Each combination must be tested with the actual component and packaging arrangement.

## 4. Updating CM

Before updating the CM version used by Coiman:
1. Review the CM changelog and language specification changes.
2. Build the compiler and run the relevant CM tests.
3. Run the Coiman integration tests.
4. Compare performance with the previous pinned version.
5. Test every platform supported by the affected component.
6. Update the compatibility record.

## 5. Breaking changes

A breaking language, runtime or protocol change must not be introduced into a stable Coiman release without a migration plan.

If a new CM version breaks the integration, the Coiman project may remain on the previous validated version while the issue is resolved.

## 6. Support policy

The CM project guarantees the behaviour documented and tested by its own release. The Coiman project is responsible for declaring which CM releases it integrates and supports.
