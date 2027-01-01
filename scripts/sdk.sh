#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --locked -p hub-client
out="$PWD/target/sdk"
mkdir -p "$out"
cp bindings/bridge.rs bindings/include/* docs/NeuralHubHelp.html target/debug/libhub_client.a "$out/"
if [ "$(uname)" = Darwin ]; then
  swiftc -target "$(uname -m)-apple-macosx14.0" -module-name NeuralHub -parse-as-library -emit-module -emit-module-path "$out/NeuralHub.swiftmodule" -emit-library -static -I "$out" bindings/swift/NeuralHub.swift -o "$out/libNeuralHub.a"
fi
printf 'NEURAL_HUB_SDK=%s\n' "$out"
