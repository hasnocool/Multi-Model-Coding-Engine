# OpenTUI

The terminal interface uses the official OpenTUI Rust binding.

- Rust crate version: 0.9.19
- Minimum Rust version: 1.88
- Native renderer: matching OpenTUI v0.9.19 release archive
- Runtime: Rust only; no JavaScript or Bun process is required.

OpenTUI's Rust binding links the native renderer separately. The bootstrap script downloads the Linux x86_64 glibc native archive and verifies its pinned SHA-256 before extraction:

    ./scripts/fetch-opentui-native.sh

Then launch:

    cargo run -- tui

The dashboard displays the local model registry, qualification state, runtime health, free evidence, verified capabilities, benchmarked tasks, and last error. Press R to refresh catalogs and run a quota-bounded batch of live probes. Press Q to exit.

The bundled bootstrap currently targets Linux x86_64 glibc. For other platforms and architectures, obtain the matching official native archive for the exact crate version and set OPENTUI_LIB_DIR to the extracted directory. Do not mix a native archive and Rust crate from different releases.

Official references:

- https://opentui.com/docs/bindings/rust/
- https://opentui.com/docs/bindings/rust/install/
- https://github.com/anomalyco/opentui/releases/tag/v0.9.19
