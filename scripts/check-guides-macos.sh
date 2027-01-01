#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 077
export NEURAL_HUB_DEV_ROOT="$work/profile"
mkdir "$NEURAL_HUB_DEV_ROOT"
swiftc -swift-version 5 -parse-as-library -target "$(uname -m)-apple-macosx14.0" \
  -I target/sdk -L target/sdk -lhub_client -framework Security \
  bindings/swift/*.swift scripts/CheckGuides.swift -o "$work/test"
"$work/test" "$@"
