# Rustine: the checks every commit must pass, and what a release is made of.
# Needs Rust with the x86_64-pc-windows-gnu target and mingw-w64 (README,
# "Build"), and Python 3 for the tests of the route importer;
# `server-image` needs Docker; the games, Godot and what scripts/game.sh
# says; `installer` NSIS (makensis) and cargo-about; `icons` rsvg-convert
# and icotool.

VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
WINDOWS := x86_64-pc-windows-gnu
DIST := dist
# Where scripts/game.sh exports the games.
GAME_WINDOWS := $(shell scripts/game.sh dir windows)
GAME_LINUX := $(shell scripts/game.sh dir linux)
NOTICES := $(DIST)/THIRD-PARTY-NOTICES.txt
INSTALLER := $(DIST)/rustine-setup-$(VERSION).exe
LINUX_ARCHIVE := $(DIST)/rustine-linux-x86_64-$(VERSION).tar.gz

.PHONY: check server-image client-windows client-linux notices installer linux-archive manifest icons test-installer test-self-update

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

# The file the download page and the game's updater read. BASE_URL is where
# the installer will be served from, and the Linux game from beside it
# (.../download/windows and .../download/linux).
manifest: installer linux-archive
	LINUX_ARCHIVE=$(LINUX_ARCHIVE) NEWS_DIR=release-notes/mail scripts/make-manifest.sh $(VERSION) $(INSTALLER) $(BASE_URL) > $(DIST)/latest.json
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
