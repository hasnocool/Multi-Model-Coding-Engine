#!/usr/bin/env bash
# scripts/ci.sh
#
# Local CI for registry, availability gates, routing, and OpenTUI integration.

set -euo pipefail
cd "$(dirname "$0")/.."

./scripts/fetch-opentui-native.sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
