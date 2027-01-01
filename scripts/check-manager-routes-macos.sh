#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
work="$(cd "$work" && pwd -P)"
trap 'rm -rf "$work"' EXIT
export NEURAL_HUB_DEV_ROOT="$work/profile"
mkdir -m 700 "$NEURAL_HUB_DEV_ROOT"
sources=()
for source in apps/macos/*.swift; do
  [[ "$source" == apps/macos/NeuralHubApp.swift ]] || sources+=("$source")
done
swiftc -parse-as-library -swift-version 5 -target "$(uname -m)-apple-macosx14.0" \
  -I target/sdk -L target/sdk -lhub_client -framework Security \
  apps/installer/{Package,Installation,Recovery}.swift "${sources[@]}" \
  scripts/CheckManagerRoutes.swift -o "$work/manager-routes"
"$work/manager-routes"
