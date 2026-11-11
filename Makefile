# Rustine: the checks every commit must pass, and what a release is made of.
# Needs Rust with the x86_64-pc-windows-gnu target and mingw-w64 (README,
# "Build"); `server-image` needs Docker, `installer` NSIS (makensis) and
# cargo-about, `icons` rsvg-convert and icotool.

VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
WINDOWS := x86_64-pc-windows-gnu
DIST := dist
GAME_EXE := target/$(WINDOWS)/release/rustine.exe
NOTICES := $(DIST)/THIRD-PARTY-NOTICES.txt
INSTALLER := $(DIST)/rustine-setup-$(VERSION).exe

.PHONY: check check-dlss server-image client-windows notices installer manifest icons test-installer test-self-update

# What CLAUDE.md asks of every commit.
check:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	cargo test
	cargo build --target $(WINDOWS)

# The same lints for the game built with NVIDIA DLSS (LICENSE-DLSS.md):
# `make check` cannot see that code, which the engine only compiles with
# NVIDIA's SDK at hand. DLSS_SDK is where the SDK is, VULKAN_SDK where
# Vulkan's headers are (docs/ray-tracing.md). A target directory of its
# own: the engine is not built the same.
check-dlss:
	cargo clippy -p rustine-client --features dlss --target-dir target-dlss -- -D warnings

server-image:
	docker build -f deploy/server/Dockerfile -t rustine-server:$(VERSION) .

# A few variables, read when the game is compiled, make a build an
# instance's own (docs/release.md): RUSTINE_DEFAULT_SERVER, the server
# proposed at the first start; RUSTINE_DIRECTORY_URL, the server whose
# directory of instances is offered to choose from; RUSTINE_UPDATE_URL and
# RUSTINE_UPDATE_KEYS, where its releases are announced and the keys that
# sign them. Without the last two a build never updates itself.
client-windows:
	cargo build --release --locked -p rustine-client --target $(WINDOWS)

# The licences of everything the game is built from; the build fails on a
# licence that about.toml does not accept (see CLAUDE.md, "Licence").
notices:
	mkdir -p $(DIST)
	cargo about generate --locked --fail -o $(NOTICES) about.hbs

installer: client-windows notices
	makensis -V2 -INPUTCHARSET UTF8 -DVERSION=$(VERSION) -DROOT=$(CURDIR) \
		-DEXE=$(CURDIR)/$(GAME_EXE) -DNOTICES=$(CURDIR)/$(NOTICES) \
		-DOUT=$(CURDIR)/$(INSTALLER) installer/windows/rustine.nsi
	@ls -l $(INSTALLER)

# The file the download page and the game's updater read. BASE_URL is where
# the installer will be served from.
manifest: installer
	scripts/make-manifest.sh $(VERSION) $(INSTALLER) $(BASE_URL) > $(DIST)/latest.json
	@cat $(DIST)/latest.json

icons:
	scripts/make-icons.sh

# The installer's own logic under Wine: install, update over a running
# game, uninstall.
test-installer: installer
	installer/windows/test-with-wine.sh $(INSTALLER)

# The whole self-update under Wine, from an installed game to the next
# version running. Slow: it builds the game twice.
test-self-update:
	scripts/test-self-update.sh
