#!/bin/bash
# Use the assembled native SDK and broker from scripts/pilot-macos.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
export NEURAL_HUB_DEV_ROOT="$work/profile"
bin="$work/Contents/MacOS"
mkdir -p "$bin"
broker=""
cleanup() {
  if [[ -n "$broker" ]]; then
    kill "$broker" 2>/dev/null || true
    wait "$broker" 2>/dev/null || true
  fi
  rm -rf "$work"
}
trap cleanup EXIT
cp target/debug/{neural-hubd,xtask} "$bin"
cp "$bin/xtask" "$bin/neural-manager"
cp "$bin/xtask" "$bin/audio"
swiftc -parse-as-library -target "$(uname -m)-apple-macosx14.0" -I target/sdk -L target/sdk \
  -lNeuralHub -lhub_client -framework Security scripts/CheckIntake.swift -o "$bin/intake"
"$bin/xtask" enroll "audacity=$bin/audio"
"$bin/neural-hubd" &
broker=$!
for ((i=0; i<150; i++)); do
  [[ -e "$NEURAL_HUB_DEV_ROOT/hub.sqlite3" ]] && break
  sleep 0.02
done
"$bin/audio" sample
# Installing a second editor must work without restarting the running broker.
"$bin/xtask" enroll "audacity=$bin/audio" "ovp=$bin/intake"
"$bin/neural-manager" sample
"$bin/intake"
