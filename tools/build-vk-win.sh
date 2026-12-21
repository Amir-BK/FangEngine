#!/bin/bash
# Native Windows build of the Vulkan example with real rustc, cross-compiled from Linux (the WSL distro). Writes build/worldvk.exe: a
# console program with its own Win32 window (fangvk/src/window_win.rs) that needs only Windows' own DLLs (kernel32, user32, the C
# runtime, and vulkan-1.dll, the loader the GPU driver installs). The Rattle compiler has no Windows target, so this is the rustc
# path (as tools/build-vk-rustc.sh) with --target x86_64-pc-windows-gnu; the sources are the same, and lib.rs picks the Windows window
# with #[cfg(windows)]. Needs, inside the distro: rustup target add x86_64-pc-windows-gnu, and apt-get install mingw-w64 (the linker
# and dlltool). Everything generated goes under build/win/ (rlibs, the import library for vulkan-1.dll made from the names in the
# bindings); nothing of Windows is copied into the repository. Run it from anywhere:
#   wsl -d rattle -u root -- bash -lc "bash /mnt/d/Rattlesnake/tools/build-vk-win.sh"
set -e
cd "$(dirname "$0")/.."
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
T=x86_64-pc-windows-gnu
O=build/win
mkdir -p $O
# the Vulkan loader's import library: a .def of every function the bindings declare, turned into libvulkan-1.a by dlltool
{ echo "LIBRARY vulkan-1.dll"; echo "EXPORTS"; grep -ohE 'pub fn vk[A-Za-z0-9]+' fangvk/src/sys.rs fangvk/src/win32.rs | awk '{print "  " $3}' | sort -u; } > $O/vulkan-1.def
x86_64-w64-mingw32-dlltool -d $O/vulkan-1.def -l $O/libvulkan-1.a
# the same crates as tools/build-rustc.sh; -C target-feature=+crt-static keeps the C runtime in the program (no libgcc or winpthread DLL)
F="--edition 2021 -O --target $T -C target-feature=+crt-static -L dependency=$O"
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fang -o $O/libfang.rlib fang/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o $O/libworldgen.rlib examples/worldgen/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name flightlib --extern fang=$O/libfang.rlib -o $O/libflightlib.rlib examples/flightlib/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name worldlib --extern fang=$O/libfang.rlib --extern worldgen=$O/libworldgen.rlib --extern flightlib=$O/libflightlib.rlib -o $O/libworldlib.rlib examples/worldlib/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fangvk --extern fang=$O/libfang.rlib -o $O/libfangvk.rlib fangvk/src/lib.rs
# the program is linked to the loader by hand, as on Linux: nothing in the sources names the library
rustc $F -D warnings --extern fang=$O/libfang.rlib --extern worldgen=$O/libworldgen.rlib --extern worldlib=$O/libworldlib.rlib --extern flightlib=$O/libflightlib.rlib --extern fangvk=$O/libfangvk.rlib -C link-arg=-L$O -C link-arg=-lvulkan-1 -o $O/worldvk.exe.new examples/worldvk/src/main.rs
mv -f $O/worldvk.exe.new build/worldvk.exe  # the old file may be running
ls -l build/worldvk.exe
echo "needs: $(x86_64-w64-mingw32-objdump -p build/worldvk.exe | grep 'DLL Name' | awk '{print $3}' | tr '\n' ' ')"
