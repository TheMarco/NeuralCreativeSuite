#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mode=debug
out="$PWD/target/sdk"
flags=""
case "$#" in
  0) MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --locked -p hub-client ;;
  2)
    [ "$1" = "--distribution" ] && [ "$(uname)" = Darwin ] && [ "$(uname -m)" = arm64 ] ||
      { echo "Use --distribution OUTPUT on an Apple silicon Mac." >&2; exit 1; }
    out="$2"
    mode=release
    flags=-O
    export HUB_APPLE_TEAM=3ML6V62AF5
    HUB_RELEASE_KEY="$(sed -n 's/^ *static let publicKey = "\([a-f0-9]*\)".*/\1/p' apps/installer/Package.swift)"
    [ "$(printf %s "$HUB_RELEASE_KEY" | wc -c)" -eq 64 ] || exit 1
    export HUB_RELEASE_KEY
    MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --locked --release -p hub-client -p neural-hubd
    ;;
  *) echo "usage: scripts/sdk.sh [--distribution OUTPUT]" >&2; exit 1 ;;
esac
mkdir -p "$out"
cp bindings/bridge.rs bindings/include/* docs/NeuralHubHelp.html "target/$mode/libhub_client.a" "$out/"
if [ "$(uname)" = Darwin ]; then
  if [ "$mode" = release ]; then
    xcrun clang -Wall -Werror -O2 -target arm64-apple-macosx14.0 -c bindings/mac-app-lease.c -o "$out/MacAppLease.o"
  fi
  swiftc $flags -target "$(uname -m)-apple-macosx14.0" -module-name NeuralHub -parse-as-library -emit-module -emit-module-path "$out/NeuralHub.swiftmodule" -emit-library -static -I "$out" bindings/swift/*.swift -o "$out/libNeuralHub.a"
fi
printf 'NEURAL_HUB_SDK=%s\n' "$out"
