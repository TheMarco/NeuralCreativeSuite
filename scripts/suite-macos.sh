#!/bin/bash
# Build four integrated Mac editors and their shared, mandatory Hub installers.
set -euo pipefail
if [[ "$#" != 4 ]]; then
  echo "usage: $0 CHROMA_ROOT VEKTOR_ROOT AUDACITY_ROOT OVP_ROOT" >&2
  exit 2
fi
NEURAL_SUITE_GUIDES="$(python3 "$(dirname "$0")/suite_guides.py")"
export NEURAL_SUITE_GUIDES
chroma="$(cd "$1" && pwd)"
vektor="$(cd "$2" && pwd)"
audio="$(cd "$3" && pwd)"
video="$(cd "$4" && pwd)"
cd "$(dirname "$0")/.."
suite="${NEURAL_HUB_MAC_DIR:-$PWD/dist/Neural Creative Suite}"
if [[ "$suite" != /* || -e "$suite" || -L "$suite" ]]; then
  echo "Set NEURAL_HUB_MAC_DIR to a new absolute path to preserve existing builds." >&2
  exit 1
fi
chroma_app="${CHROMA_MAC_APP:-$chroma/_build-mac15/swiftui/NeuralChroma Mac.app}"
[[ -d "$chroma_app" ]] || { echo "Set CHROMA_MAC_APP to a packaged SwiftUI runtime." >&2; exit 1; }
codesign --verify --deep --strict "$chroma_app"
scripts/sdk.sh
# SwiftPM may cache link commands when only a prebuilt .a has changed.
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
ln -s "$PWD/target/sdk" "$scratch/sdk"
export NEURAL_HUB_SDK="$scratch/sdk"
editors="$suite/Editors"
mkdir -p "$editors"
link_shell() {
  local source="$1" destination="$2" binary="$3" minimum="$4" directory="$5" version
  ditto "$source" "$destination"
  cp "$NEURAL_HUB_SDK/NeuralHubHelp.html" "$destination/Contents/Resources/"
  if [[ "$binary" == gimp-next-desktop ]]; then
    version="$(node -p 'require(process.argv[1]).version' "$chroma/modernization/desktop/src-tauri/tauri.conf.json")"
    # A cached engine runtime may predate the current app icon.
    cp "$chroma/modernization/desktop/src-tauri/icons/AppIcon.icns" "$destination/Contents/Resources/"
    cp "$chroma/modernization/desktop/src-tauri/icons/icon.png" "$destination/Contents/Resources/"
    plutil -replace CFBundleShortVersionString -string "$version" "$destination/Contents/Info.plist"
    plutil -replace CFBundleVersion -string "$version" "$destination/Contents/Info.plist"
  else
    cp "$vektor/studio/mac/Info.plist" "$destination/Contents/Info.plist"
  fi
  swiftc -swift-version 5 -parse-as-library -target "$(uname -m)-apple-macosx$minimum" \
    -I "$NEURAL_HUB_SDK" -L "$NEURAL_HUB_SDK" -lNeuralHub -lhub_client -framework Security \
    "$directory"/*.swift -o "$scratch/$binary"
  mv "$scratch/$binary" "$destination/Contents/MacOS/$binary"
  codesign --force --sign - "$destination"
  codesign --verify --deep --strict "$destination"
}
# These targets have separate source and output directories. Reap each before cleaning the SDK.
build_vektor() {
  if [[ -n "${VEKTOR_MAC_APP:-}" ]]; then
    # Reuse only a runtime already built from the matching Vektor engine.
    codesign --verify --deep --strict "$VEKTOR_MAC_APP"
    cmp "$vektor/studio/engine/host.mjs" "$VEKTOR_MAC_APP/Contents/Resources/engine/host.mjs"
    link_shell "$VEKTOR_MAC_APP" "$editors/NeuralVektor.app" NeuralVektor 14.0 "$vektor/studio/mac"
  else
    NV_MAC_DIST="$editors" bash "$vektor/studio/mac/build.sh"
  fi
}
link_shell "$chroma_app" "$editors/NeuralChroma Mac.app" gimp-next-desktop 15.0 "$chroma/modernization/macos" &
cpid=$!
build_vektor &
vpid=$!
STUDIO_DIST_DIR="$editors" bash "$audio/swiftui/scripts/build_app.sh" &
apid=$!
OVP_DIST_DIR="$editors" bash "$video/apps/macos/scripts/build_app.sh" &
opid=$!
failed=0
for pid in "$cpid" "$vpid" "$apid" "$opid"; do
  wait "$pid" || failed=1
done
if ((failed)); then
  echo "One or more editor builds failed. Enrollment was left untouched." >&2
  exit 1
fi
unset NEURAL_HUB_SDK
# Building installers must not replace the builder's own registrations.
NEURAL_HUB_DEV_ROOT="${NEURAL_HUB_DEV_ROOT:-$scratch/profile}" \
  NEURAL_HUB_MAC_DIR="$suite" scripts/build-macos.sh
python3 scripts/package-installers-macos.py --hub "$suite/Neural Hub.app" \
  --editors "$editors" --output "$suite/Installers"
