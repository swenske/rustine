#!/bin/sh
# The Windows game a release is made of, built in one of two ways.
#
# Plainly (the default): for x86_64-pc-windows-gnu, with mingw-w64. Nothing
# in it but free software.
#
# With NVIDIA DLSS (DLSS=1; LICENSE-DLSS.md and docs/ray-tracing.md say
# under which terms): for x86_64-pc-windows-msvc, which is what NVIDIA's
# library is made for, with cargo-xwin, clang-cl and lld-link. cargo-xwin
# fetches Microsoft's C runtime and Windows SDK, under Microsoft's terms,
# which are the builder's to accept. It takes:
#   DLSS_SDK    NVIDIA's DLSS SDK, at the version docs/ray-tracing.md names;
#   VULKAN_SDK  a directory whose include/ holds Vulkan's headers and no
#               others (not /usr: its other headers are Linux's);
#   pdftotext   for the notices NVIDIA asks to be passed on.
#
#   windows-game.sh build [CARGO OPTIONS]  builds it
#   windows-game.sh exe                    says where it is
#   windows-game.sh beside                 says where what is installed
#                                          beside it is (nothing, plainly)
set -eu
cd "$(dirname "$0")/.."
if [ -z "${DLSS:-}" ]; then
    target=x86_64-pc-windows-gnu
    dir=target
else
    target=x86_64-pc-windows-msvc
    dir=target-dlss
fi
beside=dist/dlss

case "${1:-}" in
exe)
    echo "$dir/$target/release/rustine.exe"
    ;;
beside)
    [ -z "${DLSS:-}" ] || echo "$beside"
    ;;
build)
    shift
    if [ -z "${DLSS:-}" ]; then
        exec cargo build --release -p rustine-client --target "$target" "$@"
    fi
    : "${DLSS_SDK:?DLSS_SDK is not set: where NVIDIA's DLSS SDK is}"
    : "${VULKAN_SDK:?VULKAN_SDK is not set: a directory with include/vulkan and nothing of Linux}"
    # The game carries its C runtime, so that nobody has a Visual C++
    # package to install before it starts. NVIDIA's library then has to be
    # the one built the same way, nvsdk_ngx_s. The engine's binding asks
    # for nvsdk_ngx_d whenever it is built on Linux (it looks at the
    # runtime of the machine that builds, not of the one built for): it is
    # given the right one under that name.
    stage=$PWD/$dir/dlss-sdk
    rm -rf "$stage"
    mkdir -p "$stage/lib/Windows_x86_64/x64"
    ln -s "$DLSS_SDK/include" "$stage/include"
    ln -s "$DLSS_SDK/lib/Windows_x86_64/x64/nvsdk_ngx_s.lib" \
        "$stage/lib/Windows_x86_64/x64/nvsdk_ngx_d.lib"
    DLSS_SDK=$stage \
        CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
        cargo xwin build --release -p rustine-client --target "$target" \
        --features dlss --target-dir "$dir" "$@"
    # What goes beside the game: NVIDIA's two libraries, as they are, with
    # NVIDIA's licence and the notices its guide asks to be passed on.
    rm -rf "$beside"
    mkdir -p "$beside"
    cp "$DLSS_SDK/lib/Windows_x86_64/rel/nvngx_dlss.dll" \
        "$DLSS_SDK/lib/Windows_x86_64/rel/nvngx_dlssd.dll" "$beside/"
    cp "$DLSS_SDK/LICENSE.txt" "$beside/NVIDIA-DLSS-LICENSE.txt"
    pdftotext -layout "$DLSS_SDK/doc/DLSS_Programming_Guide_Release.pdf" - |
        awk '/^9\.5 +Notices/ { on = 1 } /^10\.? / { on = 0 } on' \
            > "$beside/NVIDIA-DLSS-NOTICES.txt"
    grep -q "NVIDIA Corporation" "$beside/NVIDIA-DLSS-NOTICES.txt" ||
        { echo "the notices of NVIDIA's guide were not found" >&2; exit 1; }
    ;;
*)
    echo "usage: windows-game.sh build [CARGO OPTIONS] | exe | beside" >&2
    exit 2
    ;;
esac
