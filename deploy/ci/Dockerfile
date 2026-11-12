# syntax=docker/dockerfile:1
# What Rustine's checks and its releases are built with (.gitlab-ci.yml):
# Rust and its Windows targets, the two cross toolchains, what makes and
# tests the installer. Free software only. A game with NVIDIA DLSS also
# takes Microsoft's C runtime and Windows SDK (cargo-xwin fetches them,
# under Microsoft's terms) and NVIDIA's DLSS SDK: both are for whoever
# builds to bring (docs/release.md), and neither is ever in this image.
#
#   docker build -t rustine-ci deploy/ci
FROM rust:1.99.1-trixie

# cargo-xwin builds for Microsoft's toolchain from Linux; cargo-about lists
# the licences of what the game is made of (`make notices`).
# renovate: datasource=crate depName=cargo-xwin
ARG CARGO_XWIN_VERSION=0.23.1
# renovate: datasource=crate depName=cargo-about
ARG CARGO_ABOUT_VERSION=0.9.3

# In the order of what they are for: the Linux game and the tests; the
# Windows game, plainly (mingw-w64) and for Microsoft's toolchain (clang-cl,
# lld-link and llvm-rc, which cargo-xwin drives); the installer, its
# notices, the manifest and its signature; the installer and the game
# under Wine, without a screen nor a graphics card; the icons; a release
# on its way to a server.
# hadolint ignore=DL3008
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
        pkg-config libdbus-1-dev libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev \
        gcc-mingw-w64-x86-64 clang libclang-dev lld llvm cmake ninja-build \
        nsis poppler-utils python3 minisign \
        wine wine64 xvfb xauth xdotool mesa-vulkan-drivers libvulkan1 libxkbcommon-x11-0 \
        fonts-dejavu-core \
        librsvg2-bin icoutils \
        openssh-client \
 && rm -rf /var/lib/apt/lists/*

RUN rustup component add rustfmt clippy \
 && rustup target add x86_64-pc-windows-gnu x86_64-pc-windows-msvc \
 && cargo install --locked cargo-xwin --version "$CARGO_XWIN_VERSION" \
 && cargo install --locked cargo-about --version "$CARGO_ABOUT_VERSION" --features cli \
 && rm -rf /usr/local/cargo/registry /usr/local/cargo/git

ENV PATH=/usr/lib/llvm-19/bin:$PATH
