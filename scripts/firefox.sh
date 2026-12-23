#!/usr/bin/env bash
# The Firefox add-on of a release: the copy `wisply` makes for Firefox is linted, then signed by Mozilla.
#   scripts/firefox.sh <wisply-full> <out dir> [sign]
# With `sign` and the secrets AMO_KEY and AMO_SECRET, <out dir> gets wisply-firefox.xpi and firefox-updates.json.
# No key, or Mozilla still checking: one notice line and exit 0, so that no release turns red for it.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
wisply=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
mkdir -p "$2"
out=$(cd "$2" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

WISPLY_SOURCE="$repo" "$wisply" setup --pack-firefox "$work"
addon="$work/extension-firefox"
web-ext lint --self-hosted --source-dir "$addon"
[ "${3:-}" = sign ] || { echo "::notice::Firefox add-on checked, not signed: only a release tag is signed"; exit 0; }

# Mozilla asks for the source of the one bundled file, extension/defuddle.js.
mkdir "$work/source"
cp -R "$repo/scripts/firefox-source/." "$work/source/"
cp -R "$repo/extension" "$repo/LICENSE" "$work/source/"
(cd "$work/source" && zip -q -r ../source.zip .)

node "$repo/scripts/firefox-sign.mjs" "$addon" "$work/source.zip" "$out/wisply-firefox.xpi"
if [ -f "$out/wisply-firefox.xpi" ]; then
  "$wisply" setup --firefox-updates "$out/wisply-firefox.xpi" "$out/firefox-updates.json"
fi
