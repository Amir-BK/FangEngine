#!/bin/bash
# The programs that trace rays (fangray), for Windows: cross-compiled from Linux as tools/build-vk-win.sh does. Writes build/NAME.exe.
# Run it with: bash tools/wsl.sh tools/build-ray-win.sh
#   TARGET   an examples/NAME that uses fangray (warehouse, the default); "none" builds the library only
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
bash tools/shaders-ray.sh --check > /dev/null  # (says what to run if spv.rs is not made from the shaders)
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
TARGET=${TARGET:-warehouse}
O=build/win-ray
mkdir -p $O
{ echo "LIBRARY vulkan-1.dll"; echo "EXPORTS"; grep -ohE 'pub fn vk[A-Za-z0-9]+' fangvk/src/sys.rs fangvk/src/win32.rs | awk '{print "  " $3}' | sort -u; } > $O/vulkan-1.def
x86_64-w64-mingw32-dlltool -d $O/vulkan-1.def -l $O/libvulkan-1.a
F="--edition 2021 -O --target x86_64-pc-windows-gnu -C target-feature=+crt-static -D warnings -L dependency=$O"
L="rustc $F -A dead_code --crate-type rlib"
$L --crate-name fang -o $O/libfang.rlib fang/src/lib.rs
$L --crate-name fangvk --extern fang=$O/libfang.rlib -o $O/libfangvk.rlib fangvk/src/lib.rs
$L --crate-name fangray --extern fang=$O/libfang.rlib --extern fangvk=$O/libfangvk.rlib -o $O/libfangray.rlib fangray/src/lib.rs
[ "$TARGET" = none ] && { echo "fangray: built"; exit 0; }
rustc $F --extern fang=$O/libfang.rlib --extern fangvk=$O/libfangvk.rlib --extern fangray=$O/libfangray.rlib -C link-arg=-L$O -C link-arg=-lvulkan-1 -o $O/$TARGET.exe.new examples/$TARGET/src/main.rs
mv -f $O/$TARGET.exe.new build/$TARGET.exe  # the old file may be running
ls -l build/$TARGET.exe
