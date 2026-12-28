#!/bin/bash
# Stand-in build of the Vulkan example with real rustc (no Rattle compiler needed), on Linux. Writes build/worldvk-rustc and
# build/libfangvk.rlib (and the rlibs that tools/build-rustc.sh makes). Needs libvulkan.so.1 at run time, nothing else.
set -e
cd "$(dirname "$0")/.."
bash tools/shaders.sh --check > /dev/null  # (says what to run if spv.rs is not made from the shaders)
mkdir -p build
. tools/crates.sh
EXAMPLES=" " bash tools/build-rustc.sh   # the rlibs only (a blank, since an empty value would mean the default list)
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fangvk -L dependency=build --extern fang=build/libfang.rlib -o build/libfangvk.rlib fangvk/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fangsound -o build/libfangsound.rlib fangsound/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fangnet -o build/libfangnet.rlib fangnet/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fangsynth -L dependency=build --extern fang=build/libfang.rlib -o build/libfangsynth.rlib fangsynth/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fangecho -L dependency=build --extern fang=build/libfang.rlib -o build/libfangecho.rlib fangecho/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name wire_rs -o build/libwire_rs.rlib $(crate_dir wire_rs)/src/lib.rs
rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name netplay -L dependency=build --extern worldlib=build/libworldlib.rlib --extern survival=build/libsurvival.rlib --extern wire_rs=build/libwire_rs.rlib --extern fangnet=build/libfangnet.rlib -o build/libnetplay.rlib $(crate_dir netplay)/src/lib.rs
# the program is linked to the loader by hand: nothing in the sources names the library, as Rattle's link step needs it too
rustc --edition 2021 -O -D warnings -L dependency=build --extern fang=build/libfang.rlib --extern worldgen=build/libworldgen.rlib --extern worldlib=build/libworldlib.rlib --extern flightlib=build/libflightlib.rlib --extern survival=build/libsurvival.rlib --extern fangvk=build/libfangvk.rlib --extern fangsound=build/libfangsound.rlib --extern netplay=build/libnetplay.rlib --extern fangsynth=build/libfangsynth.rlib --extern fangecho=build/libfangecho.rlib -C link-arg=-l:libvulkan.so.1 -C link-arg=-l:libxcb.so.1 -o build/worldvk-rustc.new $(crate_dir worldvk)/src/main.rs
mv -f build/worldvk-rustc.new build/worldvk-rustc  # the old file may be running ("Text file busy")
bash tools/build-stamp.sh > build/worldvk-rustc.build  # what a tape says it was recorded with (worldvk's tape.rs)
ls -l build/worldvk-rustc
