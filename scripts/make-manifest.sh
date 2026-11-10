#!/bin/sh
# Prints the release manifest (latest.json): what the download page shows
# and what the game's updater reads.
#
#   make-manifest.sh VERSION INSTALLER BASE_URL [NOTES]
#
# BASE_URL is the directory the installer is served from, e.g.
# https://rustine.example.org/download/windows
set -eu
version=${1:?usage: make-manifest.sh VERSION INSTALLER BASE_URL [NOTES]}
installer=${2:?the installer file}
base=${3:?the URL of the directory the installer is served from}
notes=${4:-}
size=$(wc -c < "$installer" | tr -d ' ')
sha256=$(sha256sum "$installer" | cut -d ' ' -f 1)
published=$(date -u +%Y-%m-%dT%H:%M:%SZ)
VERSION=$version NAME=$(basename "$installer") BASE=${base%/} NOTES=$notes \
SIZE=$size SHA256=$sha256 PUBLISHED=$published python3 - <<'PY'
import json, os
e = os.environ
print(json.dumps({
    "app": "rustine",
    "channel": "stable",
    "version": e["VERSION"],
    "published_at": e["PUBLISHED"],
    "notes": e["NOTES"],
    "assets": {
        "windows-x86_64": {
            "url": f'{e["BASE"]}/{e["NAME"]}',
            "size": int(e["SIZE"]),
            "sha256": e["SHA256"],
        },
    },
}, indent=2, ensure_ascii=False))
PY
