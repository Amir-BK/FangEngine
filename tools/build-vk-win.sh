#!/bin/bash
# Native Windows build with real rustc, cross-compiled from Linux (the WSL distro). Writes build/worldvk.exe (the default): a
# console program with its own Win32 window (fangvk/src/window_win.rs) that needs only Windows' own DLLs (kernel32, user32, winmm for sound, the C
# runtime, and vulkan-1.dll, the loader the GPU driver installs). The Rattle compiler has no Windows target, so this is the rustc
# path (as tools/build-vk-rustc.sh) with --target x86_64-pc-windows-gnu; the sources are the same, and lib.rs picks the Windows window
# with #[cfg(windows)]. Needs, inside the distro: rustup target add x86_64-pc-windows-gnu, and apt-get install mingw-w64 (the linker
# and dlltool). Everything generated goes under build/win/ (rlibs, the import library for vulkan-1.dll made from the names in the
# bindings); nothing of Windows is copied into the repository. Run it from anywhere:
#   wsl -d rattle -u root -- bash -lc "bash /mnt/d/Rattlesnake/tools/build-vk-win.sh"
#   TARGET   worldvk (default), or a rattlib game on Vulkan: any examples/NAME whose main.rs says rattlib_vk (rollervk). It writes
#            build/NAME.exe, a windowed program (no console): a double click opens the game, with sound (also winmm.dll).
#   CONSOLE  1: build the game as a console program instead, so that what it prints is seen in a terminal
[ "$1" = "--help" ] && { sed -n '2,12p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
bash tools/shaders.sh --check > /dev/null  # (says what to run if spv.rs is not made from the shaders)
. tools/crates.sh
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
T=x86_64-pc-windows-gnu
O=build/win
mkdir -p $O
# the Vulkan loader's import library: a .def of every function the bindings declare, turned into libvulkan-1.a by dlltool
{ echo "LIBRARY vulkan-1.dll"; echo "EXPORTS"; grep -ohE 'pub fn vk[A-Za-z0-9]+' fangvk/src/sys.rs fangvk/src/win32.rs | awk '{print "  " $3}' | sort -u; } > $O/vulkan-1.def
x86_64-w64-mingw32-dlltool -d $O/vulkan-1.def -l $O/libvulkan-1.a
# the same crates as tools/build-rustc.sh; -C target-feature=+crt-static keeps the C runtime in the program (no libgcc or winpthread DLL)
F="--edition 2021 -O --target $T -C target-feature=+crt-static -L dependency=$O"
TARGET=${TARGET:-worldvk}
if [ "$TARGET" != worldvk ]; then
  # a rattlib game
  main=examples/$TARGET/src/main.rs
  [ -f "$main" ] && grep -q rattlib_vk "$main" || { echo "error: TARGET=$TARGET: $main must exist and use rattlib_vk (see examples/rollervk)" >&2; exit 2; }
  L="rustc $F -A dead_code -D warnings --crate-type rlib"
  $L --crate-name fang -o $O/libfang.rlib fang/src/lib.rs
  $L --crate-name fangvk --extern fang=$O/libfang.rlib -o $O/libfangvk.rlib fangvk/src/lib.rs
  $L --crate-name fangsound -o $O/libfangsound.rlib fangsound/src/lib.rs
  $L --crate-name rattlib --extern fang=$O/libfang.rlib -o $O/librattlib.rlib rattlib/src/lib.rs
  $L --crate-name rattlib_vk --extern fang=$O/libfang.rlib --extern fangvk=$O/libfangvk.rlib --extern fangsound=$O/libfangsound.rlib --extern rattlib=$O/librattlib.rlib -o $O/librattlib_vk.rlib rattlib-vk/src/lib.rs
  E="--extern fang=$O/libfang.rlib --extern rattlib=$O/librattlib.rlib --extern rattlib_vk=$O/librattlib_vk.rlib"
  lib=${TARGET%vk}lib   # a program NAMEvk shares examples/NAMElib with NAME
  if [ -f "examples/$lib/src/lib.rs" ]; then
    $L --crate-name $lib --extern fang=$O/libfang.rlib --extern rattlib=$O/librattlib.rlib -o $O/lib$lib.rlib examples/$lib/src/lib.rs
    E="$E --extern $lib=$O/lib$lib.rlib"
  fi
  sub="-C link-arg=-mwindows"
  [ "${CONSOLE:-0}" = 1 ] && sub=""
  rustc $F -D warnings $E $sub -C link-arg=-L$O -C link-arg=-lvulkan-1 -o $O/$TARGET.exe.new $main
  mv -f $O/$TARGET.exe.new build/$TARGET.exe  # the old file may be running
  bash tools/build-stamp.sh > build/$TARGET.build  # what a session says it was recorded with (fang::reports)
  ls -l build/$TARGET.exe
  echo "needs: $(x86_64-w64-mingw32-objdump -p build/$TARGET.exe | grep 'DLL Name' | awk '{print $3}' | tr '\n' ' ')"
  exit 0
fi
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fang -o $O/libfang.rlib fang/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name worldgen -o $O/libworldgen.rlib $(crate_dir worldgen)/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name flightlib --extern fang=$O/libfang.rlib -o $O/libflightlib.rlib $(crate_dir flightlib)/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name gamerules_rs -o $O/libgamerules_rs.rlib $(crate_dir gamerules_rs)/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name survival --extern fang=$O/libfang.rlib --extern gamerules_rs=$O/libgamerules_rs.rlib -o $O/libsurvival.rlib $(crate_dir survival)/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name worldlib --extern fang=$O/libfang.rlib --extern worldgen=$O/libworldgen.rlib --extern flightlib=$O/libflightlib.rlib --extern survival=$O/libsurvival.rlib -o $O/libworldlib.rlib $(crate_dir worldlib)/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fangvk --extern fang=$O/libfang.rlib -o $O/libfangvk.rlib fangvk/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fangsound -o $O/libfangsound.rlib fangsound/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fangnet -o $O/libfangnet.rlib fangnet/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fangsynth --extern fang=$O/libfang.rlib -o $O/libfangsynth.rlib fangsynth/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name fangecho --extern fang=$O/libfang.rlib -o $O/libfangecho.rlib fangecho/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name wire_rs -o $O/libwire_rs.rlib $(crate_dir wire_rs)/src/lib.rs
rustc $F -A dead_code -D warnings --crate-type rlib --crate-name netplay --extern worldlib=$O/libworldlib.rlib --extern survival=$O/libsurvival.rlib --extern wire_rs=$O/libwire_rs.rlib --extern fangnet=$O/libfangnet.rlib -o $O/libnetplay.rlib $(crate_dir netplay)/src/lib.rs
# the program is linked to the loader by hand, as on Linux: nothing in the sources names the library
rustc $F -D warnings --extern fang=$O/libfang.rlib --extern worldgen=$O/libworldgen.rlib --extern worldlib=$O/libworldlib.rlib --extern flightlib=$O/libflightlib.rlib --extern survival=$O/libsurvival.rlib --extern fangvk=$O/libfangvk.rlib --extern fangsound=$O/libfangsound.rlib --extern netplay=$O/libnetplay.rlib --extern fangsynth=$O/libfangsynth.rlib --extern fangecho=$O/libfangecho.rlib -C link-arg=-L$O -C link-arg=-lvulkan-1 -o $O/worldvk.exe.new $(crate_dir worldvk)/src/main.rs
mv -f $O/worldvk.exe.new build/worldvk.exe  # the old file may be running
bash tools/build-stamp.sh > build/worldvk.build  # what a tape says it was recorded with (worldvk's tape.rs)
ls -l build/worldvk.exe
echo "needs: $(x86_64-w64-mingw32-objdump -p build/worldvk.exe | grep 'DLL Name' | awk '{print $3}' | tr '\n' ' ')"
