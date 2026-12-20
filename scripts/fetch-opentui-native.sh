#!/usr/bin/env bash
# scripts/fetch-opentui-native.sh
#
# Download the OpenTUI native renderer matching the pinned Rust crate.
# The release archive is checksum-pinned and remains outside version control.

set -euo pipefail

readonly version="0.9.19"
readonly asset="opentui-native-v${version}-linux-x64.zip"
readonly url="https://github.com/anomalyco/opentui/releases/download/v${version}/${asset}"
readonly expected_sha256="0605fc5730ecfbd6a115ae339e1a149c03f6f65df0e3b47304d502f3110d90f3"
readonly destination="vendor/opentui-native"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  printf 'This bootstrap supports Linux x86_64 only.\n' >&2
  printf 'Use the matching official OpenTUI native archive for your platform.\n' >&2
  exit 2
fi

if ! getconf GNU_LIBC_VERSION >/dev/null 2>&1; then
  printf 'This bootstrap expects glibc. The pinned artifact is not the musl build.\n' >&2
  exit 2
fi

for command in curl unzip sha256sum find; do
  command -v "$command" >/dev/null 2>&1 || {
    printf 'Missing required command: %s\n' "$command" >&2
    exit 2
  }
done

if [[ -f "$destination/opentui.h" && -f "$destination/libopentui.a" ]]; then
  printf 'OpenTUI %s native archive already installed at %s\n' "$version" "$destination"
  exit 0
fi

temporary_dir="$(mktemp -d)"
cleanup() {
  rm -rf "$temporary_dir"
}
trap cleanup EXIT

archive="$temporary_dir/$asset"
extract_dir="$temporary_dir/extracted"
mkdir -p "$extract_dir"

printf 'Downloading OpenTUI %s native renderer…\n' "$version"
curl --fail --location --retry 3 --retry-delay 1 "$url" --output "$archive"

printf '%s  %s\n' "$expected_sha256" "$archive" | sha256sum --check --status || {
  printf 'OpenTUI native archive checksum mismatch. Nothing was installed.\n' >&2
  exit 1
}

unzip -q "$archive" -d "$extract_dir"
header_path="$(find "$extract_dir" -type f -name opentui.h -print -quit)"
if [[ -z "$header_path" ]]; then
  printf 'The native archive did not contain opentui.h.\n' >&2
  exit 1
fi

source_dir="$(dirname "$header_path")"
if [[ ! -f "$source_dir/libopentui.a" ]]; then
  printf 'The archive does not contain libopentui.a required by the default static feature.\n' >&2
  exit 1
fi

mkdir -p "$destination"
cp -a "$source_dir/." "$destination/"

if [[ ! -f "$destination/opentui.h" || ! -f "$destination/libopentui.a" ]]; then
  rm -rf "$destination"
  printf 'Native library installation incomplete; destination removed.\n' >&2
  exit 1
fi

printf 'OpenTUI native library installed and archive checksum verified.\n'
