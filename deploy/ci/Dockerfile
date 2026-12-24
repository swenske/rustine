# syntax=docker/dockerfile:1
# What Rustine's checks and its releases are built with (.gitlab-ci.yml):
# Rust and its Windows and Android targets, the cross toolchains, Godot
# and its export templates, what makes and tests the installer, a Java
# for the Android game, and Gradle for the companion's app. Free software
# only. The Windows game also takes
# Microsoft's C runtime and Windows SDK, which cargo-xwin fetches under
# Microsoft's terms, and the Android game Google's SDK and NDK, under
# Google's: they are for whoever builds to bring (docs/release.md), and
# never in this image.
#
#   docker build -t rustine-ci deploy/ci

# Godot, which the game is exported with (scripts/game.sh), and its
# templates for the platforms a release has, from Godot's own release,
# checked against the sums it publishes. The templates are kept beside
# the editor (self-contained: _sc_), where it finds them whoever runs it.
FROM debian:trixie-slim AS godot
ARG GODOT_VERSION=4.7.2
ARG GODOT_EDITOR_SHA512=9aa00f7a605200940bce3027a567b782f49bd8e940dd06ae9e987bd65aee1b1467edd56ed84fcdcbdd44354bf613bdbb4e5d2913e925850368e150c59ed54c65
ARG GODOT_TEMPLATES_SHA512=ca4d71c4d7b81dfc15d1a98baa07534aa95b03fdda78a0075b06672e1648d2e5f40980c9adc28d23e1b92e732ee7bf3461997aa804af74ec2fcd7a93ccb84079
SHELL ["/bin/bash", "-o", "pipefail", "-c"]
# hadolint ignore=DL3008
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl unzip \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /opt/godot
RUN base="https://github.com/godotengine/godot/releases/download/${GODOT_VERSION}-stable" \
 && curl -fsSLo editor.zip "$base/Godot_v${GODOT_VERSION}-stable_linux.x86_64.zip" \
 && echo "$GODOT_EDITOR_SHA512  editor.zip" | sha512sum -c - \
 && curl -fsSLo templates.tpz "$base/Godot_v${GODOT_VERSION}-stable_export_templates.tpz" \
 && echo "$GODOT_TEMPLATES_SHA512  templates.tpz" | sha512sum -c - \
 && unzip -q editor.zip \
 && mv "Godot_v${GODOT_VERSION}-stable_linux.x86_64" godot \
 && templates="editor_data/export_templates/${GODOT_VERSION}.stable" \
 && mkdir -p "$templates" \
 && unzip -q -j -d "$templates" templates.tpz templates/version.txt \
        templates/linux_release.x86_64 templates/windows_release_x86_64.exe \
        templates/android_source.zip \
 && touch _sc_ \
 && rm editor.zip templates.tpz

# Gradle, which builds the companion, a phone's app (scripts/companion.sh;
# the Android game's is Godot's own, which its template fetches), from
# Gradle's own release, checked against the sum it publishes: a new
# version takes its sum too (the .sha256 beside the file).
FROM debian:trixie-slim AS gradle
# renovate: datasource=gradle-version depName=gradle
ARG GRADLE_VERSION=9.9.4
ARG GRADLE_SHA256=b2e9488498a2495d12f499d55c9a16fc48b1961ef051d384e13276e333de9f9b
SHELL ["/bin/bash", "-o", "pipefail", "-c"]
# hadolint ignore=DL3008
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl unzip \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /opt
RUN curl -fsSLo gradle.zip "https://services.gradle.org/distributions/gradle-${GRADLE_VERSION}-bin.zip" \
 && echo "$GRADLE_SHA256  gradle.zip" | sha256sum -c - \
 && unzip -q gradle.zip \
 && mv "gradle-${GRADLE_VERSION}" gradle \
 && rm gradle.zip

FROM rust:1.100.1-trixie

# cargo-xwin builds for Microsoft's toolchain from Linux, cargo-ndk for
# Android with Google's NDK; cargo-about lists the licences of what the
# game is made of (`make notices`).
# renovate: datasource=crate depName=cargo-xwin
ARG CARGO_XWIN_VERSION=0.25.0
# renovate: datasource=crate depName=cargo-ndk
ARG CARGO_NDK_VERSION=4.1.2
# renovate: datasource=crate depName=cargo-about
ARG CARGO_ABOUT_VERSION=0.9.3

# In the order of what they are for: the Linux game (D-Bus, which BlueZ is
# reached through) and the tests; the Windows game, for the checks
# (mingw-w64) and for a release (Microsoft's toolchain: clang-cl, lld-link
# and llvm-rc, which cargo-xwin drives); the installer, the manifest and
# its signature; the installer and the game under Wine, without a screen
# nor a graphics card; the icons; a release on its way to a server; the
# Android game's Java, built by Godot's Gradle and signed, and the
# companion's Kotlin, by the Gradle above.
# hadolint ignore=DL3008
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
        pkg-config libdbus-1-dev \
        gcc-mingw-w64-x86-64 clang lld llvm \
        nsis python3 minisign \
        wine wine64 xvfb xauth xdotool mesa-vulkan-drivers libvulkan1 \
        fonts-dejavu-core \
        librsvg2-bin icoutils \
        openssh-client \
        openjdk-21-jdk-headless \
 && rm -rf /var/lib/apt/lists/*

RUN rustup component add rustfmt clippy \
 && rustup target add x86_64-pc-windows-gnu x86_64-pc-windows-msvc aarch64-linux-android \
 && cargo install --locked cargo-xwin --version "$CARGO_XWIN_VERSION" \
 && cargo install --locked cargo-ndk --version "$CARGO_NDK_VERSION" \
 && cargo install --locked cargo-about --version "$CARGO_ABOUT_VERSION" --features cli \
 && rm -rf /usr/local/cargo/registry /usr/local/cargo/git

COPY --from=godot /opt/godot /opt/godot
RUN ln -s /opt/godot/godot /usr/local/bin/godot
COPY --from=gradle /opt/gradle /opt/gradle
RUN ln -s /opt/gradle/bin/gradle /usr/local/bin/gradle

ENV PATH=/usr/lib/llvm-19/bin:$PATH
ENV JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64
