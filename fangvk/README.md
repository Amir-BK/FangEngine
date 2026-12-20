# fangvk

A Vulkan 1.0 back end for Fang, in the same Rust dialect as the rest of the repository: the sources compile unchanged under
rustc and under the Rattle compiler. It has two modes. Offscreen (the default) draws into an image and reads each frame back
into `fang::frame::Framebuffer`, so `Host::present`, the HUD font and the FANG stdin/stdout protocol keep working and the
bridge needs no changes. Window mode (`worldvk --window`) opens an X window through xcb, presents through a swapchain, takes
the keyboard and mouse from the window, renders at the window's own size and draws the HUD on the GPU: no readback and no pipe. The software renderer in `fang` is
untouched and stays the reference.

- `src/sys.rs`: hand-written bindings for the part of Vulkan 1.0 that is used (constants, `#[repr(C)]` structs, one `extern "C"` block).
- `src/gpu.rs`: `Gpu`: instance and device, 4x MSAA colour and D32 depth (reverse-Z), one render pass, a world pipeline and a
  fullscreen sky pipeline, static meshes (`upload_mesh`, `draw_mesh`, `release_mesh`), a dynamic mesh for skinned characters
  (`draw_dynamic`), instanced draws of shared posed meshes for crowds (`horde_reserve`, `horde_set_pose`, `horde_draw`: a
  third pipeline and one persistent buffer, see "Instancing"), per-frame camera and environment (`begin_frame`, then `end_frame` or `end_frame_present`), an overlay
  (`hud_rect`, `hud_text`: flat rectangles in pixel coordinates drawn last, no depth, no textures), and for a window
  (`Gpu::new_windowed`) the surface, swapchain and presentation. Every `VkResult` is checked and comes back as `Err(String)`.
- `src/xcb.rs`: hand-written bindings for the part of libxcb that the window uses (checked against the headers like `sys.rs`).
- `src/window.rs`: `Window`: an xcb window (title, close button, resize request), the keyboard as the FANG key mask (protocol v2, see bridge/README.md) and the mouse (buttons, wheel, look motion).
- `src/mesh.rs`: the 20-byte `Vertex` (position, normal as snorm8, colour as unorm8) and conversions from `fang::mesh::Batch` and skinned meshes;
  the 52-byte `HordeInstance` (three rows of the model matrix and a tint) for the instanced pipeline; `push_ribbon` (a camera-facing quad for a tracer line).
- `src/spv.rs`: GENERATED SPIR-V words. Do not edit; edit `shaders/*.{vert,frag}` and run `bash tools/shaders.sh` (needs `glslangValidator`).
- `src/spv.rs`'s sources are `shaders/{world,sky,hud}.{vert,frag}` and `shaders/horde.vert` (the instanced vertex stage; it pairs with the world fragment shader).
- `fang` itself has no `extern` blocks; only this crate links to `libvulkan.so.1` and `libxcb.so.1`. `unsafe` is confined to this crate, each block with a one-line reason.

## Binding self-check

The bindings were written from the specification, so they are checked against the system header:

    bash tools/check-vk-layout.sh      # needs libvulkan-dev, a C compiler and rustc

It parses `src/sys.rs` and `src/xcb.rs`, compares every constant with its `VK_*` (`XCB_*`) value, and compares `size_of`, `align_of` and the
offset of every field of all 79 structs (69 Vulkan, 10 xcb) with what the C compiler says (650 checks; it needs `libvulkan-dev` and
`libxcb1-dev`). The same check is built with the Rattle compiler by
`TARGET=vkcheck bash tools/build-vk.sh` (binary `build/vkcheck`), so layouts are known to agree in both.

## Build and run (in the WSL distro, as for the other examples)

    bash tools/build-vk.sh [-O3]       # Rattle compiler; writes build/worldvk (or build/worldvk-o3)
    bash tools/build-vk-rustc.sh       # rustc stand-in; writes build/worldvk-rustc

`worldvk` is the world example (`examples/worldvk`, sharing `examples/worldlib` with the software `world`). Run it through the bridge
like any other example (`worldvk` entry in `.claude/launch.json`), or in a window (below). Needs a Vulkan driver (Mesa llvmpipe is
enough), `libvulkan.so.1` and `libxcb.so.1` (the latter only has to be loadable; offscreen never connects to X).

Environment variables read by `fangvk`: `FANG_VK_VALIDATE=1` (turn on `VK_LAYER_KHRONOS_validation` and print its messages to stderr; a
count is printed at exit; needs `vulkan-validationlayers`), `FANG_VK_MSAA=n` (1, 2, 4, 8; falls back to what the device supports),
`FANG_VK_DEVICE=n` (physical device index), `FANG_VK_STAGING=1` (force staged uploads even when memory is host visible).
`worldvk` also reads `FANG_VK_SIZE=WxH` (offscreen: the frame size, default 1280x720; in a window: an explicit fixed render size, see "Render size"), `FANG_VK_VIEW=n` (starting view distance in chunks, default 8) and
`FANG_VK_TIMING=1` (per-frame cost breakdown on stderr every 120 frames). The onslaught mode (key `O`; see "Instancing") reads
`FANG_HORDE=n` (a run starts with n zombies alive and keeps the count; the player cannot die), `FANG_HORDE_LOD=n` (distance in game
units within which the detailed body is used; default 500) and `FANG_HORDE_NAIVE=1` (skin and draw every zombie on its own, for
comparison).

On any Vulkan failure the program prints one line to stderr and exits with status 1.

## Window mode

    bash tools/run-worldvk.sh [--gpu] [--window] [NAME=value ...]     # runs build/worldvk-o3 (BIN=path for another)

`--window` (or `FANG_VK_WINDOW=1`) opens a 1280x720 (`FANG_VK_SIZE`, if given) X window titled "FangEngine worldvk", presents through a Vulkan
swapchain and takes keys from the window; `--gpu` sets `VK_ICD_FILENAMES` and `LD_LIBRARY_PATH` for the Mesa dzn driver (the RTX
through D3D12; experimental) instead of the default llvmpipe. A window opened from WSL appears on the Windows desktop (WSLg).

- **Mouse.** Hold the RIGHT button and move: relative look (the motion between successive pointer events, in window pixels; the world example's camera turns and tilts around the figure, or looks around in free-fly). The left, right and middle buttons are always reported, and the wheel (X buttons 4 and 5) counts notches (free-fly: speed). No pointer warp or grab is used, so nothing depends on the window manager: X delivers motion to the window for as long as a button is held, even outside it. A captured mode (cursor hidden, Tab toggles) is not implemented: see "Pointer findings".
- **Keys.** The bridge's: arrows or WASD, Shift, Space, Enter, X, C, Q, E, O (X keycode 32; the onslaught mode, `0x2000` in the mask), T (X keycode 28; organic towns, `0x4000`), `-`/`[` and `=`/`]`, and the protocol v2 keys F, G, R, V, B, 1 to 4, Tab, PageUp, PageDown, comma, period (bits 16 to 29, table in bridge/README.md). Escape or closing the window
  (WM_DELETE_WINDOW) ends the program with status 0.
- **Organic towns.** Key `T` (or `FANG_ORGANIC=1` in the environment of `worldvk`, or of the software `world`) switches the world between the lattice's grid towns and organic towns (free-angle streets, lots on them, gate stubs where the roads between towns meet a town); the world is regenerated in place, same seed and position, and the HUD says ORGANIC while on.
- **Headless.** `FANG_VK_HEADLESS=1` (`--headless` in `tools/run-worldvk.sh`, which implies `--window`) creates the X window but never maps it: nothing appears on the desktop, nothing waits for an expose or focus event, and the surface, swapchain, acquire, present, `FANG_VK_SCRIPT`, `FANG_VK_CAPTURE`, `FANG_VK_RESIZE` and the validation layer work as with a visible window (the startup line says "headless"; `xwininfo` shows `IsUnMapped`). Checked on both drivers: Mesa llvmpipe and, with `--gpu`, Mesa dzn (RTX 5080 through D3D12) both acquire and present on the unmapped window, so no Xvfb fallback is needed; it still needs an X server to connect to (under WSLg the one on `DISPLAY`). Use it for every unattended or test run.
- **Frame time.** There is no host driving it, so `dt` is the real time between frames (1 to 100 ms, as in the protocol). The
  offscreen mode stays clockless and deterministic.
- **Render size.** By default the frame is the size of the window (the swapchain): a window maximised on a 4K screen is drawn at
  3828x2055, not scaled up from 1280x720. When the window changes size the swapchain is rebuilt and, at the next frame boundary
  (`Gpu::sync_window`, called before the frame is recorded), the colour, multisampled colour and depth images, the framebuffer and the
  readback buffer are made again at the new size (at most 8192 a side; viewport and scissor are dynamic state, so the pipelines are
  not rebuilt). The blit then copies 1:1. The HUD scale follows the size (about one font pixel per 180 pixels of height, never more
  than the width allows at 640 a unit: 2 at 1280x720, 6 at 3828x2055), so text keeps about the same physical size. `FANG_VK_SIZE=WxH`
  is an explicit override: the frame stays that size, the window opens at it, and the picture is scaled to the window by the blit.
  Offscreen (bridge) mode is unchanged.
- **How a frame goes.** The scene is drawn at the frame's size (4x MSAA, then resolved) as in the offscreen mode; the HUD is drawn over
  it by the GPU (the 5x7 font as rectangles, horizontal runs of lit pixels merged); then one command buffer blits the picture
  to the acquired swapchain image (1:1, or with a fixed size scaled to fit, aspect kept, black bars) and one submit and one present follow. The previous
  frame's fence is waited for at the next `begin_frame`, so CPU work on a frame overlaps the GPU's work on the last. A window
  resize (or an out-of-date / suboptimal swapchain) rebuilds the swapchain.
- **Present mode.** FIFO (vsync) by default. `FANG_VK_VSYNC=0` asks for IMMEDIATE, else MAILBOX, else falls back to FIFO. The mode
  actually used is printed at start and in the summary; a figure measured in FIFO is the display's rate, not the renderer's. (Under
  WSLg the compositor, not the driver, decides what is shown; dzn in FIFO did not hold frames to 60 Hz in our runs.)
- **Switches** (besides the offscreen ones): `FANG_VK_VSYNC=0|1`; `FANG_VK_FRAMES=n` (leave after n frames); `FANG_VK_KEYS=mask` (keys
  held throughout, the bridge's key mask, decimal or `0x..`, up to 2^53); `FANG_VK_SCRIPT=[[frames,mask],...]` or
  `[[frames,mask,dx,dy,buttons,wheel],...]` (the snapshot tool's script format with the mouse, parsed as nested JSON with signed numbers;
  played from the first frame, then no keys; the mask bit `0x8000` is Escape; scripted mouse motion is added to what the window reports); `FANG_VK_RESIZE=frame:WxH,...` (ask the
  window manager for a size at a frame, to exercise the swapchain rebuild); `FANG_VK_CAPTURE=path` (on the last frame, also read
  the finished picture back once, HUD included, and write it as a PPM); with `FANG_VK_VALIDATE=1` all of this runs under the
  validation layer.
- **Summary.** At exit one line goes to stderr: device, present mode, frames (the first 30 are left out of the statistics),
  mean and worst frame time, the frame size and how often it was made again, the input the run saw (OR of the keys, buttons, summed mouse motion and wheel: how a script or synthetic events are checked), the mean per-frame time of each stage (window poll, game, chunk upload, recording, HUD, waiting for the
  previous frame's fence, acquire, submit, present), the horde stages (simulation, prepare, pose, fill; the last three are part of recording),
  triangles, and how often the swapchain was rebuilt.
- **Errors.** No `DISPLAY`, no X server, a driver without `VK_KHR_xcb_surface` / `VK_KHR_swapchain`, no format or present mode: one
  line on stderr and status 1.

## Instancing (onslaught mode, "skeletal mesh instancing test")

Key `O` starts and ends a run of the onslaught mode (zombie hordes, an auto-firing weapon; see `examples/worldlib/src/onslaught.rs`).
Every zombie is an instance of one of a few shared posed meshes, so the cost of skinning depends on the number of poses in use, not on
the number of zombies: the walk, jog, attack and death clips are sampled at a few phases each (31 poses), each pose in two levels of
detail (62 buckets); every bucket that has an instance is skinned once per frame on the CPU, and each zombie picks its bucket from its
phase and distance.

- **Draw.** `Gpu::horde_reserve(poses, verts_per_pose, instances)` makes one host-visible, persistently mapped buffer (pose regions, then the
  instance records), once; no memory is allocated per frame. `horde_set_pose(slot, &[Vertex])` writes a skinned pose in model space;
  `horde_draw(slot, &[HordeInstance])` appends the instances and records one `vkCmdDraw` with `instanceCount` for the slot. Frames that
  draw nothing of this cost nothing.
- **Pipeline.** `horde.vert` takes binding 0 (per vertex, the 20-byte `Vertex`) and binding 1 (per instance,
  `VERTEX_INPUT_RATE_INSTANCE`: three `vec4` rows of an affine model matrix and an unorm8 tint, locations 3 to 6), and writes what
  `world.vert` writes, so the existing `world.frag` is used unchanged. The existing shader words did not change.
- **Culling** is on the CPU, by bounding sphere against the view frustum and the fog end, before an instance is written.
- **Layout check.** `tools/check-vk-layout.sh` also checks the size and offsets of `Vertex` and `HordeInstance`, which the pipeline
  description in `gpu.rs` writes by hand.

## Pointer findings (WSLg, checked headless)

The X server here is XWayland through WSLg (a scratch program, `build/vkscratch/xspike.c`, which is not part of the repository; run with no window mapped): XTEST, XInput, XFIXES and RANDR are present. `xcb_grab_pointer` on an unmapped window returns `GrabNotViewable` (3), so a grab or confine cannot be checked without mapping a window, which the test rules forbid. `xcb_warp_pointer` is honoured by the X server (a relative warp moved the X pointer by exactly the amount and back; a warp into a window placed it at the window's coordinates even though the window was unmapped), but whether it moves the Windows cursor, or whether XWayland keeps delivering relative motion at a window edge without a pointer lock (zwp_pointer_constraints), cannot be seen without a visible window. Therefore only the mode that needs neither is built: right button held, relative motion from successive events. Synthetic ButtonPress, ButtonRelease and MotionNotify events (xcb_send_event, the scratch helper `build/vkscratch/xsend2.c scenario`) reach an unmapped window and are parsed as expected on llvmpipe and the GPU driver. What is not tested: real pointer events (and motion outside the window with the button held) from a person at a mapped window, and a captured mode (Tab; cursor hidden, recentred each frame), which needs a warp that is verified to work there.

## Known limits

- One frame in flight (offscreen: the frame is waited for and copied out before the next begins; window: the fence is waited for
  at the next `begin_frame`). The window path uses one queue for drawing and presenting, one acquire semaphore and one render-finished
  semaphore per swapchain image. A minimized window skips presenting (it does not sleep, so with vsync off it spins).
- X only (xcb), no Wayland; the mouse is look-while-right-button-held only (no captured mode), no fullscreen, no window icon or minimum size; the key map is the Linux evdev one (X keycode = evdev + 8).
- With an explicit `FANG_VK_SIZE` the overlay is drawn in the fixed frame's pixels, so in a bigger window the text is scaled by the blit, not re-rasterized (the default window-sized frame has no such scaling).
- One `vkAllocateMemory` per mesh (no sub-allocator); fine for hundreds of chunks, not for tens of thousands. The instanced buffer is one more allocation, made once.
- Push constants only (no descriptor sets, no textures); flat-shaded vertices; no shadows.
- Lighting and fog use the software renderer's formulas, evaluated per fragment in 8-bit sRGB space, so frames match in look but not bit for bit.
- Vulkan 1.0 core plus VK_KHR_surface, VK_KHR_xcb_surface and VK_KHR_swapchain. Tested on Mesa llvmpipe (CPU) and, in WSL, on an RTX 5080
  through Mesa's experimental dzn driver (not conformant; its only host-visible memory type is uncached, so mapped readbacks are slow:
  see the timings in the repository README). A GPU where host memory is not coherent has not been tried (the `FANG_VK_STAGING=1`
  path is tested on llvmpipe).
- The proved build (`tools/prove.sh`) does not cover this crate: Bazel builds it fine without a verdict (`proved = False`, `cc_deps` on libvulkan and libxcb, `const_eval = True` on the crate), but a verdict would need a `.rt` declaration with a `requires` for each of the 90 foreign functions (73 Vulkan, 17 xcb).
