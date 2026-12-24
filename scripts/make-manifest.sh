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
# NEWS_DIR=DIR (release-notes/mail) adds what is new at more length, a
# line a thing with its emoji, from DIR/fr.txt, en.txt and de.txt: what a
# game from 0.81 on shows when it offers the update (an older one reads
# the notes). Without the mark that asks a mail reader for an emoji's
# colour picture (U+FE0F): the game's fonts have one picture of each, and
# game 0.81.0 drew that mark as a little box after some. Without what is
# for the administrators of a server alone either (a line that starts with
# 🛠️): their own Monday mail says it, players do not run servers.
#
# LINUX_ARCHIVE=FILE adds the Linux game (make linux-archive), served
# from beside the installer's directory (.../download/linux). Games on
# Linux tell their players it is out; they do not install it themselves.
#
# ANDROID_APK=FILE adds the Android game, signed (make android-apk, then
# scripts/sign-apk.sh), served from beside it too (.../download/android):
# games on Android download it and hand it to Android, which installs it.
#
# COMPANION_APK=FILE adds the companion, a phone's app, signed (make
# companion-apk, then scripts/sign-apk.sh), served from the same place:
# it updates itself the same way.
set -eu
version=${1:?usage: make-manifest.sh VERSION INSTALLER BASE_URL [NOTES [NOTES_EN [NOTES_DE]]]}
installer=${2:?the installer file}
base=${3:?the URL of the directory the installer is served from}
notes=${4:-}
notes_en=${5:-}
notes_de=${6:-}
linux=${LINUX_ARCHIVE:-}
android=${ANDROID_APK:-}
companion=${COMPANION_APK:-}
published=$(date -u +%Y-%m-%dT%H:%M:%SZ)
VERSION=$version INSTALLER=$installer LINUX=$linux ANDROID=$android COMPANION=$companion BASE=${base%/} NOTES=$notes \
NOTES_EN=$notes_en NOTES_DE=$notes_de MIN_VERSION=${RUSTINE_MIN_VERSION:-} \
NEWS_DIR=${NEWS_DIR:-} \
PUBLISHED=$published python3 - <<'PY'
import hashlib, json, os
e = os.environ
required = {"min_version": e["MIN_VERSION"]} if e["MIN_VERSION"] else {}

def asset(path, base):
    with open(path, "rb") as f:
        data = f.read()
    return {
        "url": f"{base}/{os.path.basename(path)}",
        "size": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
    }

# A line that starts with this is for the administrators of a server
# alone (rustine_net::version::FOR_ADMINISTRATORS): not the players'.
FOR_ADMINISTRATORS = "\U0001f6e0"

def players(text):
    lines = (line.strip() for line in text.splitlines())
    return "\n".join(line for line in lines
                     if line and line.split()[0] != FOR_ADMINISTRATORS)

def news():
    said = {}
    for lang in ("fr", "en", "de"):
        path = os.path.join(e["NEWS_DIR"], f"{lang}.txt")
        if e["NEWS_DIR"] and os.path.exists(path):
            with open(path, encoding="utf-8") as f:
                text = players(f.read().replace("\ufe0f", ""))
            if text:
                said[lang] = text
    return {"news": said} if said else {}

assets = {"windows-x86_64": asset(e["INSTALLER"], e["BASE"])}
if e["LINUX"]:
    assets["linux-x86_64"] = asset(e["LINUX"], e["BASE"].rsplit("/", 1)[0] + "/linux")
if e["ANDROID"]:
    assets["android-arm64"] = asset(e["ANDROID"], e["BASE"].rsplit("/", 1)[0] + "/android")
if e["COMPANION"]:
    assets["companion-android-arm64"] = asset(e["COMPANION"], e["BASE"].rsplit("/", 1)[0] + "/android")
print(json.dumps({
    "app": "rustine",
    "channel": "stable",
    "version": e["VERSION"],
    **required,
    "published_at": e["PUBLISHED"],
    "notes": e["NOTES"],
    "notes_i18n": {lang: text for lang, text in
                   (("fr", e["NOTES"]), ("en", e["NOTES_EN"]), ("de", e["NOTES_DE"])) if text},
    **news(),
    "assets": assets,
}, indent=2, ensure_ascii=False))
PY
