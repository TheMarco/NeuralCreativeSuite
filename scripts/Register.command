#!/bin/bash
set -euo pipefail
pilot="$(cd "$(dirname "$0")" && pwd)"
contents="$pilot/Neural Hub.app/Contents"
codesign --verify --strict --deep "$pilot/Neural Hub.app"
if [[ $# -eq 0 ]]; then
  for spec in 'vektor=NeuralVektor.app' 'chroma=NeuralChroma Mac.app' 'audacity=Audacity Studio.app' 'ovp=OVP Studio.app'; do
    app="$pilot/Editors/${spec#*=}"
    if [[ -d "$app" ]]; then
      codesign --verify --deep --strict "$app"
      exe=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
      nm -g "$app/Contents/MacOS/$exe" | grep ' _hub_compose$' >/dev/null || { echo "Missing Hub SDK in $app" >&2; exit 1; }
      set -- "$@" "${spec%%=*}=$app/Contents/MacOS/$exe"
    fi
  done
fi
"$contents/MacOS/xtask" enroll "$@"
printf 'Neural Hub for Mac · %s enrolled editors\n' "$#"
