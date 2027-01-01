#!/bin/bash
set -euo pipefail
suite="$(cd "$(dirname "$0")" && pwd)"
contents="$suite/Neural Hub.app/Contents"
codesign --verify --strict --deep "$suite/Neural Hub.app"
if [[ $# -eq 0 ]]; then
  for spec in 'vektor=NeuralVektor.app' 'chroma=NeuralChroma Mac.app' 'audacity=Audacity Studio.app' 'ovp=OVP Studio.app'; do
    app="$suite/Editors/${spec#*=}"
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
