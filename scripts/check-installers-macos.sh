#!/bin/bash
set -euo pipefail
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
root="$(cd "$(dirname "$0")/.." && pwd)"
swiftc -swift-version 5 -parse-as-library -module-cache-path "$work/cache" \
  "$root/apps/installer/Package.swift" "$root/apps/installer/Installation.swift" "$root/apps/installer/Recovery.swift" \
  "$root/apps/macos/AppLibrary.swift" "$root/apps/macos/PublishedApps.swift" \
  "$root/scripts/CheckInstaller.swift" -o "$work/check-installer"
"$work/check-installer" "${1:?Pass a directory of local installers}"
# The install engine also builds on its own. When the native SDK is present,
# exercise window-level review and editor routing with the same Hub package.
if [[ -f "$root/target/sdk/libhub_client.a" && -d "$1/Install Neural Hub.app" ]]; then
  manager=()
  for source in "$root"/apps/macos/*.swift; do
    [[ "$source" == */NeuralHubApp.swift ]] || manager+=("$source")
  done
  swiftc -swift-version 5 -parse-as-library -target "$(uname -m)-apple-macosx14.0" \
    -module-cache-path "$work/cache" -I "$root/target/sdk" -L "$root/target/sdk" \
    -lhub_client -framework Security "$root"/apps/installer/{Package,Installation,Recovery}.swift \
    "${manager[@]}" "$root/scripts/CheckAppReviews.swift" -o "$work/check-app-reviews"
  NEURAL_HUB_DEV_ROOT="$work/app-review" "$work/check-app-reviews" "$1"
fi
