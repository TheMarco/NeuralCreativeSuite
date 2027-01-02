#!/bin/bash
# Use the assembled native SDK and broker from scripts/build-macos.sh.
set -euo pipefail
unset NEURAL_HUB_DEV_KEYCHAIN
cd "$(dirname "$0")/.."
ovp=""
suite=""
if [[ $# -gt 0 ]]; then
  if [[ "$1" == --suite && $# == 2 ]]; then
    suite="$(cd "$2" && pwd)"
    ovp="$suite/OVP-Studio"
  elif [[ "$1" == --ovp && $# == 2 ]]; then
    ovp="$(cd "$2" && pwd)"
  else
    echo "usage: $0 [--ovp OVP_ROOT | --suite PARENT_DIRECTORY]" >&2
    exit 2
  fi
  (cd "$ovp" && cargo test --locked -p ovp-mcp --lib --no-run)
fi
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
if [[ -n "$suite" ]]; then
  apps="${NEURAL_SUITE_APPS:-/Applications/Neural Creative Suite}"
  sdk="$PWD/target/sdk"
  fixture="$PWD/scripts/AgentFixture.swift"
  chroma="$work/AgentSmoke.app/Contents"
  audio="$apps/Audacity Studio.app/Contents"
  engine="$audio/Frameworks"
  mkdir -p "$chroma/MacOS" "$work/home"
  ln -s "$apps/NeuralChroma Mac.app/Contents/Resources" "$chroma/Resources"
  ln -s "$apps/NeuralChroma Mac.app/Contents/MacOS/gimp-next-worker" "$chroma/MacOS/gimp-next-worker"
  test -x "$chroma/MacOS/gimp-next-worker"
  cmp bindings/agent-tools.json "$ovp/apps/mcp/src/studio/hub-tools.json"
  cmp bindings/agent-tools.json "$suite/Neural-Vektor/studio/engine/hub-tools.json"
  common=(-parse-as-library -swift-version 5 -I "$sdk" -L "$sdk" -lNeuralHub -lhub_client -framework Security "$fixture")
  (cd "$suite/NeuralChroma/modernization/macos" && swiftc "${common[@]}" -D CHROMA_AGENT_TEST -D HUB_AGENT_TEST \
    -target "$(uname -m)-apple-macosx15.0" ./*.swift Tests/AgentSmoke.swift -o "$chroma/MacOS/AgentSmoke")
  (cd "$suite/Audacity-Studio/swiftui/app" && swiftc "${common[@]}" -target "$(uname -m)-apple-macosx14.0" \
    -I Sources/CAudacityEngine -L "$engine" -Xlinker -rpath -Xlinker "$engine" \
    Sources/AudacityStudio/MCP/HubAgent.swift Tests/HubAgentIntake.swift -o "$bin/audio-test")
fi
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

# Same broker and fixture, this time initiated by each editor's agent SDK.
if [[ -n "$suite" ]]; then
  "$bin/xtask" enroll "audacity=$bin/audio-test" "chroma=$chroma/MacOS/AgentSmoke" \
    "ovp=$bin/receive-ovp" "vektor=$bin/receive-vektor"
fi
"$bin/neural-manager" agent-check &
manager_pid=$!
pids=()
for role in "${roles[@]}"; do
  if [[ "$role" == ovp && -n "$ovp" ]]; then
    (cd "$ovp" && NEURAL_HUB_TEST_RECEIVER="$bin/receive-ovp" cargo test --locked -p ovp-mcp --lib hub_agent_to_review_movie -- --ignored) &
  elif [[ "$role" == chroma && -n "$suite" ]]; then
    HOME="$work/home" CFFIXED_USER_HOME="$work/home" "$chroma/MacOS/AgentSmoke" &
  elif [[ "$role" == audacity && -n "$suite" ]]; then
    HOME="$work/home" CFFIXED_USER_HOME="$work/home" "$bin/audio-test" "$audio/Resources/share" &
  elif [[ "$role" == vektor && -n "$suite" ]]; then
    (cd "$suite/Neural-Vektor/studio/engine" && NEURAL_HUB_TEST_RECEIVER="$bin/receive-vektor" \
      node --test --test-name-pattern='Hub agent uses' test/agent.test.mjs) &
  else
    "$bin/receive-$role" "$role" agent &
  fi
  pids+=("$!")
done
failed=0
for pid in "$manager_pid" "${pids[@]}"; do wait "$pid" || failed=1; done
exit "$failed"
