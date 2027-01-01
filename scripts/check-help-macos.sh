#!/bin/bash
# Test real peer identities, cancellation, independent opt-ins and the SDK
# against an existing, separately licensed model in a private disposable root.
set -euo pipefail
cd "$(dirname "$0")/.."
test -f "$HUB_TEST_GGUF"
test -f target/help-runtime/neural-help-model
work="$(mktemp -d)"
work="$(cd "$work" && pwd -P)"
bin="$work/Contents/MacOS"
export NEURAL_HUB_DEV_ROOT="$work/profile"
umask 077
mkdir -p "$bin" "$NEURAL_HUB_DEV_ROOT"
cleanup() {
  if [[ -n "$broker" ]]; then kill -INT "$broker" || true; wait "$broker" || true; fi
  rm -rf "$work"
}
broker=""
trap cleanup EXIT
touch "$NEURAL_HUB_DEV_ROOT/test-only"
if [[ -n "${HUB_TEST_STUDIO:-}" ]]; then
  python3 scripts/studio-vectors.py "$HUB_TEST_STUDIO" \
    "${HUB_TEST_ENGINE:-$HUB_TEST_STUDIO/target/debug/libovp_engine.dylib}" >"$NEURAL_HUB_DEV_ROOT/ovp-questions.json"
fi
scripts/sdk.sh
cargo build --locked -p neural-hubd -p xtask
cp target/debug/{xtask,neural-hubd} target/help-runtime/neural-help-model "$bin/"
swiftc -parse-as-library -swift-version 5 -target "$(uname -m)-apple-macosx14.0" \
  -I target/sdk -L target/sdk -lNeuralHub -lhub_client -framework Security \
  scripts/CheckHelp.swift scripts/CheckGuideBooks.swift apps/macos/Broker.swift -o "$bin/neural-manager"
for role in chroma vektor audacity ovp;do cp "$bin/neural-manager" "$bin/$role";done
for role in chroma vektor audacity; do
  case "$role" in
    chroma) editor="${HUB_TEST_CHROMA:-}";;
    vektor) editor="${HUB_TEST_VEKTOR:-}";;
    audacity) editor="${HUB_TEST_AUDACITY:-}";;
  esac
  if [[ -n "$editor" ]]; then
    python3 scripts/sync-guides.py "$editor" --test-fixtures "$NEURAL_HUB_DEV_ROOT"
    "$bin/$role" --collect
  fi
done
python3 - <<'PY'
from pathlib import Path
import os,json,shutil
source=Path('licenses/help')
m=json.loads((source/'model.json').read_bytes())
dest=Path(os.environ['NEURAL_HUB_DEV_ROOT'])/'Help'/m['sha256']
dest.mkdir(parents=True)
for filename in ['model.json','LFM-Open-License-v1.0.txt']:
    shutil.copyfile(source/filename,dest/filename)
try: os.link(os.environ['HUB_TEST_GGUF'],dest/m['file'])
except OSError: shutil.copyfile(os.environ['HUB_TEST_GGUF'],dest/m['file'])
PY
"$bin/xtask" enroll chroma="$bin/chroma" vektor="$bin/vektor" audacity="$bin/audacity" ovp="$bin/ovp"
"$bin/neural-hubd" &
broker=$!
# Wait for the listening socket before testing automatic SDK connections.
for attempt in {1..150}; do
  if [[ -f "$NEURAL_HUB_DEV_ROOT/hub.sqlite3" ]]; then break; fi
  sleep 0.02
done
"$bin/ovp"
"$bin/chroma" & a=$!
"$bin/vektor" & b=$!
"$bin/audacity" & c=$!
wait_for_all() {
  local pid result=0
  for pid in "$@"; do wait "$pid" || result=1; done
  return "$result"
}
wait_for_all "$a" "$b" "$c"
# Run the actual book workloads concurrently, after the cancellation probes.
workers=()
for role in ovp chroma vektor audacity; do
  if [[ -f "$NEURAL_HUB_DEV_ROOT/$role-questions.json" ]]; then
    "$bin/$role" --questions &
    workers+=("$!")
  fi
done
if (( ${#workers[@]} )); then wait_for_all "${workers[@]}"; fi
"$bin/neural-manager"
"$bin/ovp" --revoked
