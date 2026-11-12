#!/bin/sh
# Prints the release manifest (latest.json): what the download page shows
# and what the game's updater reads.
#
#   make-manifest.sh VERSION INSTALLER BASE_URL [NOTES [NOTES_EN [NOTES_DE]]]
#
# BASE_URL is the directory the installer is served from, e.g.
# https://rustine.example.org/download/windows
# NOTES say what is new, in French; NOTES_EN and NOTES_DE say it in English
# and in German. A game reads its own language, and French without it.
#
# RUSTINE_MIN_VERSION=x.y.z in the environment makes the release one that
# games older than x.y.z do not go on without: they offer the update, and
# "later" is not on offer. For the day an old game can no longer play.
#
# DLSS=1 says the installer is one of a game built with NVIDIA DLSS: the
# download page then tells whoever downloads it what it contains.
set -eu
version=${1:?usage: make-manifest.sh VERSION INSTALLER BASE_URL [NOTES [NOTES_EN [NOTES_DE]]]}
installer=${2:?the installer file}
base=${3:?the URL of the directory the installer is served from}
notes=${4:-}
notes_en=${5:-}
notes_de=${6:-}
size=$(wc -c < "$installer" | tr -d ' ')
sha256=$(sha256sum "$installer" | cut -d ' ' -f 1)
published=$(date -u +%Y-%m-%dT%H:%M:%SZ)
VERSION=$version NAME=$(basename "$installer") BASE=${base%/} NOTES=$notes \
NOTES_EN=$notes_en NOTES_DE=$notes_de MIN_VERSION=${RUSTINE_MIN_VERSION:-} \
CONTAINS=${DLSS:+nvidia-dlss} \
SIZE=$size SHA256=$sha256 PUBLISHED=$published python3 - <<'PY'
import json, os
e = os.environ
required = {"min_version": e["MIN_VERSION"]} if e["MIN_VERSION"] else {}
# What is in the installer that is not free software, if anything.
contains = {"contains": [e["CONTAINS"]]} if e["CONTAINS"] else {}
print(json.dumps({
    "app": "rustine",
    "channel": "stable",
    "version": e["VERSION"],
    **required,
    **contains,
    "published_at": e["PUBLISHED"],
    "notes": e["NOTES"],
    "notes_i18n": {lang: text for lang, text in
                   (("fr", e["NOTES"]), ("en", e["NOTES_EN"]), ("de", e["NOTES_DE"])) if text},
    "assets": {
        "windows-x86_64": {
            "url": f'{e["BASE"]}/{e["NAME"]}',
            "size": int(e["SIZE"]),
            "sha256": e["SHA256"],
        },
    },
}, indent=2, ensure_ascii=False))
PY
