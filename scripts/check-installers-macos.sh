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
