#!/bin/bash
# Use the assembled native SDK and broker from scripts/build-macos.sh.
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
guides="$work/Contents/Resources/SuiteGuides/guides"
for page in hub {audio,video,image,vector}/manual; do
  mkdir -p "$guides/$page"
  printf '%s\n' "$page" > "$guides/$page/index.html"
done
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

# Use one custom MCP connection for all four enrolled editor processes.
# Open each editor's real set of accepted media, then switch to the Swift SDK
# test receiver for that same principal to verify the resulting inbox.
roles=(audacity ovp vektor chroma)
openers=()
receivers=()
for role in "${roles[@]}"; do
  cp "$bin/xtask" "$bin/open-$role"
  cp "$bin/intake" "$bin/receive-$role"
  openers+=("$role=$bin/open-$role")
  receivers+=("$role=$bin/receive-$role")
done
"$bin/xtask" enroll "${openers[@]}"
for role in "${roles[@]}"; do "$bin/open-$role" media-check; done
"$bin/neural-manager" media-check
"$bin/xtask" enroll "${receivers[@]}"
for role in "${roles[@]}"; do "$bin/receive-$role" "$role"; done
