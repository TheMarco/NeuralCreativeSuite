#!/bin/bash
# Use a disposable app name so a duplicate default Help item is detectable.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
trap 'rm -rf "$work"' EXIT
dir="$work/NeuralChroma.app/Contents"
export NEURAL_HUB_DEV_ROOT="$work/profile"
mkdir -p "$dir/MacOS" "$NEURAL_HUB_DEV_ROOT"
cat >"$dir/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>NeuralChroma</string>
<key>CFBundleExecutable</key><string>Probe</string>
<key>CFBundleIdentifier</key><string>studio.neural.hub.menu-probe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
</dict></plist>
EOF
swiftc -parse-as-library -swift-version 5 -target "$(uname -m)-apple-macosx14.0" \
  -I target/sdk -L target/sdk -lNeuralHub -lhub_client -framework Security \
  scripts/CheckHelpMenu.swift -o "$dir/MacOS/Probe"
"$dir/MacOS/Probe"
"$dir/MacOS/Probe" --editor-manual
