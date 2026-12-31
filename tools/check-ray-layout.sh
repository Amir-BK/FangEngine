#!/bin/bash
# Checks the hand-written ray tracing bindings (fangray/src/sys.rs) against the system's Vulkan headers, as check-vk-layout.sh does for fangvk:
# every constant's value, every structure's size, and every field's offset. bash tools/wsl.sh tools/check-ray-layout.sh  (5 s)
[ "$1" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
python3 - fangray/src/sys.rs "$T" <<'P'
import re, sys
src = open(sys.argv[1]).read()
# fields named otherwise than in C, and those C cannot give an offset of (bit fields; opaque lists of switches)
names = {("VkAccelerationStructureBuildGeometryInfoKHR", "src"): "srcAccelerationStructure", ("VkAccelerationStructureBuildGeometryInfoKHR", "dst"): "dstAccelerationStructure",
         ("VkAccelerationStructureBuildGeometryInfoKHR", "scratch_data"): "scratchData", ("VkAccelerationStructureInstanceKHR", "index_and_mask"): None,
         ("VkAccelerationStructureInstanceKHR", "offset_and_flags"): None, ("VkPhysicalDeviceVulkan12Features", "features"): "samplerMirrorClampToEdge",
         ("VkPhysicalDeviceAccelerationStructureFeaturesKHR", "features"): "accelerationStructure"}
c = ['#include <stdio.h>', '#include <stddef.h>', '#include <vulkan/vulkan.h>', 'int main(void) {']
r = ['#![allow(dead_code)]', '#[path = "sys.rs"] mod sys;', 'use std::mem::{offset_of, size_of};', 'fn main() {']
# (the handles come from fangvk, which this check need not build)
open(sys.argv[2] + "/sys.rs", "w").write(src.replace("use fangvk::sys::*;", "pub type VkDevice = usize; pub type VkPhysicalDevice = usize; pub type VkInstance = usize; pub type VkCommandBuffer = usize;"))
n = 0
for m in re.finditer(r"^pub const ([A-Z0-9_]+): (u32|i32|u64) = ([^;]+);(.*)$", src, re.M):
    if "no-c" in m[4]: continue
    n += 1
    c.append('  printf("%s %%llu\\n", (unsigned long long)VK_%s);' % (m[1], m[1]))
    r.append('    println!("%s {}", sys::%s as u64);' % (m[1], m[1]))
for m in re.finditer(r"^pub (?:struct|union) (Vk\w+) \{(.*?)^\}", src, re.M | re.S):
    s = m[1]; n += 1
    c.append('  printf("%s %%zu\\n", sizeof(%s));' % (s, s)); r.append('    println!("%s {}", size_of::<sys::%s>());' % (s, s))
    for f in re.findall(r"pub (\w+):", m[2]):
        w = f.rstrip("_").split("_")
        k = names.get((s, f), w[0] + "".join(x[:1].upper() + x[1:] for x in w[1:]))
        if k is None: continue
        n += 1
        c.append('  printf("%s.%s %%zu\\n", offsetof(%s, %s));' % (s, f, s, k)); r.append('    println!("%s.%s {}", offset_of!(sys::%s, %s));' % (s, f, s, f))
c.append('  return 0; }'); r.append('}')
open(sys.argv[2] + "/c.c", "w").write("\n".join(c)); open(sys.argv[2] + "/r.rs", "w").write("\n".join(r))
open(sys.argv[2] + "/n", "w").write(str(n))
P
cc -o "$T/c" "$T/c.c" & a=$!
rustc --edition 2021 -A warnings -o "$T/r" "$T/r.rs" & b=$!
wait $a; wait $b
"$T/c" > "$T/c.txt"; "$T/r" > "$T/r.txt"
diff "$T/c.txt" "$T/r.txt" || { echo "FAIL: header (<) and fangray/src/sys.rs (>) differ" >&2; exit 1; }
echo "ok: $(cat "$T/n") values, sizes and offsets as in the Vulkan headers"
