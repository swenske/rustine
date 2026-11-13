#!/bin/sh
# The game a release is made of: the Rust of crates/godot built as the
# library Godot loads, then the Godot project (godot/) exported around it.
#
#   game.sh windows [CARGO OPTIONS]   dist/godot/windows: rustine.exe and
#                                     rustine_godot.dll
#   game.sh linux [CARGO OPTIONS]     dist/godot/linux: rustine and
#                                     librustine_godot.so
#   game.sh dir windows|linux         says where it is
#
# Needs Godot (GODOT, `godot` by default), the version godot/project.godot
# is made for, with its export templates for both. The Windows library is
# built for Microsoft's toolchain (x86_64-pc-windows-msvc), still from
# Linux, with cargo-xwin, clang-cl and lld-link on the PATH. cargo-xwin
# fetches Microsoft's C runtime and Windows SDK, under Microsoft's terms,
# which are the builder's to accept. The game carries its C runtime:
# nothing to install before it.
#
# The executable says the workspace's version (Cargo.toml), which is
# written into godot/export_presets.cfg, where scripts/set-version.sh
# keeps it.
set -eu
cd "$(dirname "$0")/.."
godot=${GODOT:-godot}
where() { echo "dist/godot/$1"; }

case "${1:-}" in
dir)
    where "${2:?windows or linux}"
    exit
    ;;
windows)
    shift
    # Microsoft's static C runtime comes without the debugging files its
    # objects name: the linker would say so for each (LNK4099).
    CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=/IGNORE:4099" \
        cargo xwin build --release -p rustine-godot --target x86_64-pc-windows-msvc "$@"
    preset=Windows
    file=rustine.exe
    library=rustine_godot.dll
    out=$(where windows)
    ;;
linux)
    shift
    cargo build --release -p rustine-godot "$@"
    preset=Linux
    file=rustine
    library=librustine_godot.so
    out=$(where linux)
    ;;
*)
    echo "usage: game.sh windows|linux [CARGO OPTIONS] | dir windows|linux" >&2
    exit 2
    ;;
esac

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
sed -i -E "s/^(application\/(file|product)_version=)\".*\"\$/\1\"$version\"/" godot/export_presets.cfg
rm -rf "$out"
mkdir -p "$out"
# A checkout Godot never opened is imported first: it only knows of the
# library from then on.
"$godot" --headless --path godot --import < /dev/null
"$godot" --headless --path godot --export-release "$preset" "../$out/$file" < /dev/null
for made in "$file" "$library"; do
    [ -s "$out/$made" ] || { echo "the export did not make $out/$made" >&2; exit 1; }
done
ls -l "$out"
