#!/bin/bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
suite="${NEURAL_HUB_MAC_DIR:-$root/dist/Neural Creative Suite}"
[[ "$suite" == /* ]] || suite="$root/$suite"
contents="$suite/Neural Hub.app/Contents"
# Validate in the caller's directory before touching a previously signed bundle.
NEURAL_SUITE_GUIDES="$(python3 "$root/scripts/suite_guides.py" --preflight "$contents/Resources")"
export NEURAL_SUITE_GUIDES
cd "$root"
scripts/sdk.sh
cargo build --locked -p neural-hubd -p xtask
mkdir -p "$contents/MacOS" "$contents/Resources"
for bin in neural-hubd xtask; do
  cp "target/debug/$bin" "$contents/MacOS/$bin.new"
  mv "$contents/MacOS/$bin.new" "$contents/MacOS/$bin"
done
python3 scripts/help_runtime.py --install "$contents/MacOS" "$contents/Resources"
codesign --force --sign - "$contents/MacOS/neural-help-model"
mkdir -p target/Hub.iconset
swift scripts/Icon.swift target/Hub.iconset apps/manager/icons/hub.png
iconutil -c icns target/Hub.iconset -o "$contents/Resources/Hub.icns"
swiftc -swift-version 5 -parse-as-library -target "$(uname -m)-apple-macosx14.0" -I target/sdk -L target/sdk -lhub_client -framework Security \
  apps/installer/{Package,Installation,Recovery}.swift apps/macos/*.swift -o "$contents/MacOS/neural-manager.new"
mv "$contents/MacOS/neural-manager.new" "$contents/MacOS/neural-manager"
mkdir -p "$contents/Resources/Lucide"
node - "$contents/Resources/Lucide" <<'JS'
const fs = require('node:fs')
for (const [name, body] of Object.entries(require('./catalog/lucide.json'))) {
  if (!/^[a-z]+$/.test(name)) throw Error("Unexpected icon name")
  fs.writeFileSync(process.argv[2]+'/'+name+'.svg','<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24">'+body+'</svg>')
}
JS
cat > "$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>neural-manager</string>
<key>CFBundleName</key><string>Neural Hub</string>
<key>CFBundleDisplayName</key><string>Neural Hub</string>
<key>CFBundleIdentifier</key><string>studio.neural.hub.development</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>10</string>
<key>NeuralHubProtocol</key><string>1.0</string>
<key>CFBundleShortVersionString</key><string>0.2.0</string>
<key>CFBundleIconFile</key><string>Hub</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
cp catalog/LICENSE-lucide docs/NeuralHubHelp.html "$contents/Resources/"
python3 scripts/suite_guides.py --stage "$contents/Resources"
codesign --force --sign - "$contents/.."
codesign --verify --deep --strict "$contents/.."
cp scripts/Register.command "$suite/Register.command"
cp "docs/Using Neural Hub.md" "$suite/Read Me.md"
"$suite/Register.command" "$@"
