# fangvk

A Vulkan 1.0 back end for Fang, in the same Rust dialect as the rest of the repository: the sources compile unchanged under
rustc and under the Rattle compiler. It draws offscreen (no window, no swapchain) and reads each frame back into
`fang::frame::Framebuffer`, so `Host::present`, the HUD font and the FANG stdin/stdout protocol keep working and the bridge
needs no changes. The software renderer in `fang` is untouched and stays the reference.

- `src/sys.rs`: hand-written bindings for the part of Vulkan 1.0 that is used (constants, `#[repr(C)]` structs, one `extern "C"` block).
- `src/gpu.rs`: `Gpu`: instance and device, 4x MSAA colour and D32 depth (reverse-Z), one render pass, a world pipeline and a
  fullscreen sky pipeline, static meshes (`upload_mesh`, `draw_mesh`, `release_mesh`), a dynamic mesh for skinned characters
  (`draw_dynamic`), per-frame camera and environment (`begin_frame`, `end_frame`). Every `VkResult` is checked and comes back as `Err(String)`.
- `src/mesh.rs`: the 20-byte `Vertex` (position, normal as snorm8, colour as unorm8) and conversions from `fang::mesh::Batch` and skinned meshes.
- `src/spv.rs`: GENERATED SPIR-V words. Do not edit; edit `shaders/*.{vert,frag}` and run `bash tools/shaders.sh` (needs `glslangValidator`).
- `fang` itself has no `extern` blocks; only this crate links to `libvulkan.so.1`. `unsafe` is confined to this crate, each block with a one-line reason.

## Binding self-check

The bindings were written from the specification, so they are checked against the system header:

    bash tools/check-vk-layout.sh      # needs libvulkan-dev, a C compiler and rustc

It parses `src/sys.rs`, compares every constant with its `VK_*` value, and compares `size_of`, `align_of` and the offset of every field of
all 61 structs with what the C compiler says (481 checks). The same check is built with the Rattle compiler by
`TARGET=vkcheck bash tools/build-vk.sh` (binary `build/vkcheck`), so layouts are known to agree in both.

## Build and run (in the WSL distro, as for the other examples)

    bash tools/build-vk.sh [-O3]       # Rattle compiler; writes build/worldvk (or build/worldvk-o3)
    bash tools/build-vk-rustc.sh       # rustc stand-in; writes build/worldvk-rustc

`worldvk` is the world example (`examples/worldvk`, sharing `examples/worldlib` with the software `world`). Run it through the bridge
like any other example (`worldvk` entry in `.claude/launch.json`). Needs a Vulkan driver (Mesa llvmpipe is enough) and `libvulkan.so.1`.

Environment variables read by `fangvk`: `FANG_VK_VALIDATE=1` (turn on `VK_LAYER_KHRONOS_validation` and print its messages to stderr; a
count is printed at exit; needs `vulkan-validationlayers`), `FANG_VK_MSAA=n` (1, 2, 4, 8; falls back to what the device supports),
`FANG_VK_DEVICE=n` (physical device index), `FANG_VK_STAGING=1` (force staged uploads even when memory is host visible).
`worldvk` also reads `FANG_VK_SIZE=WxH` (default 1280x720), `FANG_VK_VIEW=n` (starting view distance in chunks, default 8) and
`FANG_VK_TIMING=1` (per-frame cost breakdown on stderr every 120 frames).

On any Vulkan failure the program prints one line to stderr and exits with status 1.

## Known limits

- Offscreen only; one frame in flight (the frame is waited for and copied out before the next begins).
- One `vkAllocateMemory` per mesh (no sub-allocator); fine for hundreds of chunks, not for tens of thousands.
- Push constants only (no descriptor sets, no textures); flat-shaded vertices; no shadows.
- Lighting and fog use the software renderer's formulas, evaluated per fragment in 8-bit sRGB space, so frames match in look but not bit for bit.
- Vulkan 1.0 core only. Tested only on Mesa llvmpipe (CPU): timings say nothing about a real GPU, and a GPU where host memory is not
  coherent (the `FANG_VK_STAGING=1` path is tested, but only on llvmpipe) has not been tried.
- The proved build (`tools/prove.sh`) does not cover this crate: Bazel builds it fine without a verdict (`proved = False`, `cc_deps` on libvulkan, `const_eval = True` on the crate), but a verdict would need a `.rt` declaration with a `requires` for each of the 56 foreign functions.
