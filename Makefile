# Rustine: the checks every commit must pass, and what a release is made of.
# Needs Rust with the x86_64-pc-windows-gnu target and mingw-w64 (README,
# "Build"), and Python 3 for the tests of the route importer;
# `server-image` needs Docker; the games, Godot and what scripts/game.sh
# says; the companion, what scripts/companion.sh says; `installer` NSIS (makensis) and cargo-about; `icons` rsvg-convert
# and icotool.

VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
WINDOWS := x86_64-pc-windows-gnu
DIST := dist
# Where scripts/game.sh exports the games.
GAME_WINDOWS := $(shell scripts/game.sh dir windows)
GAME_LINUX := $(shell scripts/game.sh dir linux)
GAME_ANDROID := $(shell scripts/game.sh dir android)
NOTICES := $(DIST)/THIRD-PARTY-NOTICES.txt
INSTALLER := $(DIST)/rustine-setup-$(VERSION).exe
LINUX_ARCHIVE := $(DIST)/rustine-linux-x86_64-$(VERSION).tar.gz
# The Android game, as built (unsigned), and once scripts/sign-apk.sh
# has signed it.
ANDROID_UNSIGNED := $(DIST)/rustine-android-$(VERSION)-unsigned.apk
ANDROID_APK := $(DIST)/rustine-android-$(VERSION).apk
# The companion, a phone's app, the same way.
COMPANION := $(shell scripts/companion.sh dir)
COMPANION_UNSIGNED := $(DIST)/rustine-companion-$(VERSION)-unsigned.apk
COMPANION_APK := $(DIST)/rustine-companion-$(VERSION).apk

.PHONY: check server-image client-windows client-linux notices installer linux-archive android-apk companion-apk manifest icons test-installer test-self-update

# What CLAUDE.md asks of every commit.
check:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	cargo test
	cargo check --release
	cargo build --target $(WINDOWS)
	python3 -m unittest discover -s scripts/tests

server-image:
	docker build -f deploy/server/Dockerfile -t rustine-server:$(VERSION) .

# A few variables, read when the game is compiled, make a build an
# instance's own (docs/release.md): RUSTINE_DEFAULT_SERVER, the server
# proposed at the first start; RUSTINE_DIRECTORY_URL, the server whose
# directory of instances is offered to choose from, and RUSTINE_DIRECTORY_KEYS
# the keys its list is signed with; RUSTINE_UPDATE_URL and
# RUSTINE_UPDATE_KEYS, where its releases are announced and the keys that
# sign them. Without the last two a build never updates itself.
client-windows:
	scripts/game.sh windows --locked

client-linux:
	scripts/game.sh linux --locked

# The licences of everything the game is built from, then Godot's; the
# build fails on a licence that about.toml does not accept (see CLAUDE.md,
# "Licence").
notices:
	mkdir -p $(DIST)
	cargo about generate --locked --fail -o $(NOTICES) about.hbs
	printf '\n%s\n%s\n%s\n\n' "================================================================================" \
		"Godot Engine, which the game is made with, and what it is made of" \
		"================================================================================" >> $(NOTICES)
	cat godot/GODOT-COPYRIGHT.txt >> $(NOTICES)
	printf '\n%s\n%s\n%s\n\n' "================================================================================" \
		"The names of the countries, from the Unicode CLDR" \
		"================================================================================" >> $(NOTICES)
	cat crates/game/locales/COUNTRIES-LICENSE.txt >> $(NOTICES)
	printf '\n%s\n%s\n%s\n\n' "================================================================================" \
		"The countries' flags, from flag-icons (crates/godot/assets/flags.png)" \
		"================================================================================" >> $(NOTICES)
	cat crates/godot/assets/FLAGS-LICENSE.txt >> $(NOTICES)
	printf '\n%s\n%s\n%s\n\n' "================================================================================" \
		"On Android, the Java libraries of Android Jetpack and Kotlin, under the Apache License 2.0 (above)" \
		"================================================================================" >> $(NOTICES)
	grep -v '^#' crates/godot/android/JAVA-LIBRARIES.txt >> $(NOTICES)
	printf '\n%s\n%s\n%s\n\n' "================================================================================" \
		"In the companion, a phone's app, the Java libraries of Android Jetpack, Kotlin and JetBrains, under the Apache License 2.0 (above)" \
		"================================================================================" >> $(NOTICES)
	grep -v '^#' companion/JAVA-LIBRARIES.txt >> $(NOTICES)

installer: client-windows notices
	makensis -V2 -INPUTCHARSET UTF8 -DVERSION=$(VERSION) -DROOT=$(CURDIR) \
		-DGAME=$(CURDIR)/$(GAME_WINDOWS) -DNOTICES=$(CURDIR)/$(NOTICES) \
		-DOUT=$(CURDIR)/$(INSTALLER) installer/windows/rustine.nsi
	@ls -l $(INSTALLER)

# The Linux game: a directory, rustine/, to unpack anywhere and run from.
linux-archive: client-linux notices
	rm -rf $(DIST)/linux
	mkdir -p $(DIST)/linux/rustine
	cp $(GAME_LINUX)/rustine $(GAME_LINUX)/librustine_godot.so $(DIST)/linux/rustine/
	cp LICENSE $(DIST)/linux/rustine/LICENSE.txt
	cp $(NOTICES) $(DIST)/linux/rustine/
	cp godot/icon.png $(DIST)/linux/rustine/rustine.png
	tar -C $(DIST)/linux --sort=name --owner=0 --group=0 --numeric-owner -czf $(LINUX_ARCHIVE) rustine
	@ls -l $(LINUX_ARCHIVE)

# The Android game, for tablets (arm64), with the notices, unsigned:
# scripts/sign-apk.sh signs it, where the release key is.
android-apk: notices
	ANDROID_ABIS=arm64-v8a ANDROID_UNSIGNED=1 NOTICES=$(NOTICES) scripts/game.sh android --locked
	cp $(GAME_ANDROID)/rustine.apk $(ANDROID_UNSIGNED)
	@ls -l $(ANDROID_UNSIGNED)

# The companion, a phone's app (arm64), with the notices, unsigned:
# scripts/sign-apk.sh signs it, where the release key is, the game's.
companion-apk: notices
	ANDROID_ABIS=arm64-v8a ANDROID_UNSIGNED=1 NOTICES=$(NOTICES) scripts/companion.sh --locked
	cp $(COMPANION)/rustine-companion.apk $(COMPANION_UNSIGNED)
	@ls -l $(COMPANION_UNSIGNED)

# The file the download page and the game's updater read. BASE_URL is where
# the installer will be served from, and the Linux game from beside it
# (.../download/windows and .../download/linux), and the Android game and
# the companion, where they are signed (.../download/android).
manifest: installer linux-archive
	LINUX_ARCHIVE=$(LINUX_ARCHIVE) ANDROID_APK=$(wildcard $(ANDROID_APK)) COMPANION_APK=$(wildcard $(COMPANION_APK)) NEWS_DIR=release-notes/mail scripts/make-manifest.sh $(VERSION) $(INSTALLER) $(BASE_URL) > $(DIST)/latest.json
	@cat $(DIST)/latest.json

icons:
	scripts/make-icons.sh

# The installer's own logic under Wine: install, update over a running
# game, uninstall.
test-installer: installer
	installer/windows/test-with-wine.sh $(INSTALLER)

# The whole self-update under Wine, from an installed game to the next
# version running. Slow: it builds the game twice. FROM=v0.26.0 installs
# that version first instead (built from its tag, by its own Makefile):
# the passage from the Bevy game to the Godot game.
test-self-update:
	FROM=$(FROM) scripts/test-self-update.sh
