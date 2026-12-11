#!/usr/bin/env bash
set -euo pipefail

root=$(cd -- "$(dirname -- "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/mercury-macos-capture.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
ulimit -c 0

clang=(xcrun --sdk macosx clang -mmacosx-version-min=11.0 -fobjc-arc -fobjc-arc-exceptions -Wall -Wextra -Werror)
# Check that the production adapter also compiles as a standalone object.
"${clang[@]}" -c "$root/src/voice/macos_capture.m" -o "$work/macos_capture.o"
"${clang[@]}" -framework AVFoundation -framework Foundation \
    "$root/src/voice/macos_capture_tests.m" -o "$work/test_capture"
"$work/test_capture"
