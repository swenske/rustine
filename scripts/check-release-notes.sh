#!/bin/sh
# A release tells players what is new, in the game's three languages:
# release-notes/fr.txt, en.txt and de.txt, a line or two each, which the
# manifest carries and the game shows when it offers the update; and
# release-notes/mail/, what the server's weekly mail says of it. This
# refuses a release whose notes are those of the one before.
#
#   check-release-notes.sh [TAG OF THE LAST RELEASE]
set -eu
last=${1:-}
cd "$(dirname "$0")/.."
# The emoji a line of the mail starts with, one for each theme (CLAUDE.md
# says which): those the game's own fonts draw, as it lists the same
# lines when it offers the update. Another one first goes here, once the
# update page of a debug build (`--preview update`) is seen to draw it.
# A line that starts with 🛠️ is for the administrators of a server alone:
# their own Monday mail says it, the players' mail and the game do not.
palette="🏆 🏅 📊 🚴 🎯 📅 📡 📱 🎮 🎨 👥 🗺️ 🏡 ⛪ 🚧 🚦 🌳 🌊 ⛅ 🌙 🚗 🔊 📸 🖼️ 🖥️ ⚡ ⚙️ 🔐 🔒 🌐 ✉️ 📖 👋 ⬆️ 🛠️ 🔧"
for lang in fr en de; do
    file=release-notes/$lang.txt
    [ -s "$file" ] || { echo "$file is missing or empty" >&2; exit 1; }
    # One paragraph: the game shows it under the version, in a small box.
    [ "$(grep -c . "$file")" -le 3 ] || { echo "$file: three lines at most" >&2; exit 1; }
    if [ -n "$last" ] && git rev-parse -q --verify "$last^{commit}" >/dev/null &&
        git diff --quiet "$last" HEAD -- "$file"; then
        echo "$file still says what $last said: say what is new in this release" >&2
        exit 1
    fi
    # What the weekly mail says of it (`crates/server/src/news.rs`): a
    # line a thing, its emoji first, a dozen lines at most.
    mail=release-notes/mail/$lang.txt
    [ -s "$mail" ] || { echo "$mail is missing or empty" >&2; exit 1; }
    [ "$(grep -c . "$mail")" -le 12 ] || { echo "$mail: twelve lines at most" >&2; exit 1; }
    while IFS= read -r line; do
        [ -n "$line" ] || continue
        case " $palette " in
            *" ${line%% *} "*) ;;
            *)
                echo "$mail: a line starts with \"${line%% *}\", which is none of: $palette" >&2
                exit 1
                ;;
        esac
    done <"$mail"
    if [ -n "$last" ] && git rev-parse -q --verify "$last^{commit}" >/dev/null &&
        git cat-file -e "$last:$mail" 2>/dev/null &&
        git diff --quiet "$last" HEAD -- "$mail"; then
        echo "$mail still says what $last said: say what is new in this release" >&2
        exit 1
    fi
done
echo "release notes: fr, en and de are new since ${last:-the beginning}"
