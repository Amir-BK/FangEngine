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
  (`draw_dynamic`; `draw_dynamic_blend` draws the same blended over the picture by a constant alpha, depth tested but not written, in a
  pipeline of its own, for the see-through propeller disc: draw it after everything opaque), instanced draws of shared posed meshes for crowds (`horde_reserve`, `horde_set_pose`, `horde_draw`: a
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
`worldvk` also reads `FANG_VK_SIZE=WxH` (offscreen: the frame size, default 1280x720; in a window: an explicit fixed render size, see "Render size"), `FANG_VK_VIEW=n` (starting view distance in chunks, default 8), `FANG_VK_MAXVIEW=n` (the farthest `-` and `+` go, default 48, at most 64: it sizes the chunk store), `FANG_VK_DETAIL=n` (chunks farther than n from the camera are built as the far variant, default 16; see "Far view and the mesh pool"), `FANG_AIRFIELD=0` (no airfields; key `G`, which puts the figure and the camera on the apron of the nearest one, does nothing), `FANG_COLLIDE=0` (buildings, trees and rocks do not stop the figure and the zombies), `FANG_RELIEF=1` (mountain ranges in the ground, off by default; with it off every frame is as before; without `FANG_VK_FAR=1` the mountains appear at the edge of the view distance) and `FANG_AUTOPILOT=takeoff|circuit` and `FANG_FLIGHT_CAM=chase|cockpit|flyby` (the An-2 biplane that stands on each airfield's apron, flown from the keyboard after `F`, see `bridge/README.md`, "Flying": the autopilot boards it, taxis onto the runway and takes off, `circuit` then flies a left-hand circuit and lands on the same strip; the camera is the one the flight starts with, `V` cycles them),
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
- **Far-view and measurement variables.** `FANG_VK_STREAM_MS` (chunk-building budget per frame, default 2), `FANG_VK_SECONDS`, `FANG_VK_STILL_SECONDS`, `FANG_VK_SCRIPT_MS=1` and `FANG_VK_SLOW_MS` (see "Far view and the mesh pool").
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

## Far view and the mesh pool

`worldvk` can show up to 64 chunks (64,000 game units, about 1.9 km) in each direction; `-` and `+` go up to `FANG_VK_MAXVIEW` (default 48) and the start is still `FANG_VK_VIEW` (default 8). The software `world` keeps its limit of 14.

- **Store.** `worldlib::world::World` holds `(2 * rmax + 1)^2` chunk slots, `rmax` chosen by the host (`Game::with_options(rmax, ...)`): 29 x 29 for the software build, 97 x 97 at the default maximum of 48. A chunk lives in slot (cx mod w, cy mod w); a chunk is dropped when another one takes its slot.
- **Detail rings (LOD).** Chunks within `FANG_VK_DETAIL` chunks of the camera (default 16) are built with everything. Farther ones are the far variant: the full terrain mesh and the water, but no trees or rocks, no kerbs, dashes, shoulders, doors, windows or plinths (a house is its walls and its roof), roads as asphalt only, airfields as their surfaces and the hangar without markings. A far chunk comes within the radius and is built again with everything (nearest first, ahead of any downgrade); a detailed one is built again as far only when it is more than 2 chunks outside the radius (hysteresis, so nothing flaps). A software run, or a view of at most the radius, has no far chunks at all, and its pictures are the old ones.
- **Streaming.** The window loop builds chunks for about 2 ms each frame (`FANG_VK_STREAM_MS`; at least one a frame), the nearest missing one first, then the nearest wrong-variant one; the airfield nearest to the camera that has none yet is placed in the same budget (one a frame, 7 to 16 ms in the -O3 build, which is the one thing that exceeds the budget; lake shapes and organic town plans are made one a frame in `Game::update`). The offscreen path builds a fixed number of chunks a frame (no clock: a run is a function of its input). The CPU copy of a chunk's geometry is dropped once it is on the GPU, so a full 97 x 97 view costs about 100 MB of mesh memory on the GPU and little on the CPU.
- **Mesh pool** (`gpu.rs`: `Block`, `pool_alloc`, `pool_free`, `stage`, `flush_uploads`). Meshes are carved out of a few 16 MB blocks (one `vkAllocateMemory` and one buffer each; a bigger mesh gets a block of its own), best fit within a block, freed ranges merged with their neighbours and reused, so uploading and evicting a chunk allocates nothing from the driver and a world of ten thousand chunks needs about ten allocations (the old path used one per chunk, which hit the driver's limit of a few thousand). A range released while a frame that may draw it is in flight waits for that frame's fence. In host-visible memory (llvmpipe, and the RTX through dzn) a mesh is written straight into the mapped block; in device-local memory (`FANG_VK_STAGING=1` forces it) the mesh goes into a persistent 16 MB staging buffer and all the copies of a frame are one queue submission with one wait, at `begin_frame` (before: one allocation, one staging buffer, one submit and one wait per mesh).
- **Culling.** `Gpu::draw_mesh` already tests every mesh's bounding sphere against the frustum before it records a draw (`stats.culled`); at view 48 about 27% of the loaded triangles are drawn from a standing start.

Measured on the RTX 5080 (Mesa dzn, headless window, `FANG_VK_VSYNC=0`, `FANG_VK_DETAIL=16`), standing at the spawn of seed dead-signal (a town), triangles of all loaded chunks in the view before culling, and after:

| view | chunks | triangles loaded | drawn | pool (16 MB blocks) |
|---|---|---|---|---|
| 14 | 841 | 347,673 | 97,171 | 2 (19 MB used) |
| 24 | 2,401 | 695,011 | 190,165 | 3 (39 MB) |
| 32 | 4,225 | 1,085,697 | 296,359 | 4 (62 MB) |
| 48 | 9,409 | 2,224,270 | 596,275 | 8 (127 MB) |

With the LOD off (`FANG_VK_DETAIL=4000`, every chunk built with everything) the same views hold 1,882,590 triangles at 32 (501,675 drawn, 107 MB in the pool) and 3,940,909 at 48 (997,287 drawn, 15 blocks, 225 MB): the far variant saves 42% of the triangles and of the pool memory.

`FANG_VK_SECONDS=n` ends a window run after n seconds, `FANG_VK_STILL_SECONDS=m` holds the script back for the first m seconds while the chunks are built at 20 ms a frame (so a measured flight starts with the view filled; the statistics start with the script), `FANG_VK_SCRIPT_MS=1` makes the first number of each script segment milliseconds instead of frames (a segment's wheel notches then count once), and `FANG_VK_SLOW_MS=n` prints where the time went for every frame slower than n ms. The summary line has the far-view figures: chunks built and per second, the longest single chunk build and airfield placement, how far inside the view the nearest unbuilt chunk is (the lag; 0 when the view is full, 1 for the row that has just come into range), how many chunks are still in the far variant inside the detail radius, the triangles in the view and drawn, and the pool.

Upload stage, before and after (the same offscreen run, `bridge/snapshot.mjs` on `build/shots/final.json`, view 14, RTX 5080 through dzn, `FANG_VK_TIMING=1`, mean of 120 frames in three consecutive windows while the view fills): the old one-allocation-per-mesh path spent 1,647, 4,935 and 7,051 us a frame in `upload` (987, 3,364 and 5,185 us with `FANG_VK_STAGING=1`); the pool spends 7, 17 and 21 us (9, 21 and 28 us staged). The record and gpu-wait stages of the direct path were higher in the second and third windows (record 526 and 581 us against 235 and 225, gpu-wait about 990 against 620 us); that run is noisy and I did not find out whether it is the memory the pool blocks land in, the staged path does not show it (gpu-wait 255 to 481 us).

Flights, free-fly straight ahead at `space` speed with the wheel set to about 2,080 and 4,060 units/s (62 and 122 m/s), 30 s measured after the view was full, same machine and run mode; a frame time is the whole loop including the present call:

| view | speed (units/s) | frame mean / fps | worst frame | chunks built (per s) | longest chunk build | longest airfield placement | lag mean / max (chunks) |
|---|---|---|---|---|---|---|---|
| 32 | 2,080 | 3.13 ms / 320 | 187.6 ms | 8,028 (268) | 4.3 ms | 13.0 ms | 0.03 / 1.0 |
| 32 | 4,060 | 2.77 ms / 361 | 271.4 ms | 15,556 (520) | 9.5 ms | 15.8 ms | 0.05 / 1.0 |
| 48 | 2,080 | 3.65 ms / 274 | 12.2 ms | 10,151 (340) | 4.2 ms | 7.3 ms | 0.03 / 1.0 |
| 48 | 4,060 | 4.11 ms / 244 | 65.2 ms | 19,677 (659) | 8.7 ms | 16.1 ms | 0.07 / 1.0 |

Validation: a 61 s scripted flight (toggle free-fly, climb, forward at about 2,000 units/s, 2.2 s of fire for speed, `FANG_VK_VIEW=20 FANG_VK_MAXVIEW=24 FANG_VK_DETAIL=10`, so that chunks are evicted, rebuilt and re-uploaded, 10,800 to 11,150 chunks built) with `FANG_VK_VALIDATE=1` reported 0 errors and 0 warnings on llvmpipe (direct and staged) and on the RTX 5080 (direct and staged).

The worst frames are all inside `vkQueuePresentKHR` on the dzn driver (150 to 270 ms stalls with 0 chunks built that frame and every stage of ours under 1 ms; `FANG_VK_SLOW_MS` shows it), not streaming. The frontier never lags by more than the row that has just come into range: at these speeds the builder keeps ahead (a chunk costs about 0.3 ms on average in the -O3 build, the longest ones 4 to 10 ms when they carry a cache fill, so 2 ms a frame is about 6 chunks a frame, about 2,000 a second at 350 frames a second). With vsync on (60 frames a second) the budget is a sixth of that, about 400 chunks a second by that estimate: enough for the 2,080 units/s flights (270 and 340 a second built) and not for 4,060 units/s at view 48 (660 a second), which would lag there (an estimate, not measured).

## Textures and the far pass

A full-screen "far terrain" pass that ray-marches a height map and a colour map in the fragment shader (the plumbing is here; the terrain it draws is under "Distant terrain" below). Everything else in `gpu.rs` stays as it was: the five scenery pipelines still share one layout with push constants only, and a frame that never calls the new functions is the same frame as before.

- **Textures.** `Gpu::texture_create(width, height, format) -> Result<TextureId, String>` makes a 2D image with one mip level; `format` is `FORMAT_R8G8B8A8_UNORM`, `FORMAT_R16_UNORM` or `FORMAT_R32_SFLOAT` (anything else, or a format the device does not sample with linear filtering, is an error). A new texture is all zeros. `texture_upload(id, &[u8])` replaces the whole image (rows from the top, no padding, little endian; `fangvk::gpu::texel_bytes(format)` is the size of a texel). It copies through the shared staging buffer, changes the image layout and waits, so it can be called any number of times, between frames or inside one. `texture_release(id)` frees one (not while the far pass uses it); the rest are freed with the `Gpu`. Textures do not depend on the frame size, so a window resize leaves them alone.
- **Sampler.** One for all textures: linear filtering, clamp to edge, no mipmaps, no anisotropy.
- **Height format.** At start-up `fangvk` asks `vkGetPhysicalDeviceFormatProperties` whether R16_UNORM and R32_SFLOAT can be sampled with linear filtering (and filled by a copy) and prints one line, for instance `height textures: R16_UNORM sampled true linear true, R32_SFLOAT sampled true linear true; using R16_UNORM; maxPushConstantsSize 256, maxUniformBufferRange 65536`. `Gpu::height_format()` returns the best of R16_UNORM, R32_SFLOAT and, if neither filters, RGBA8 with the height in two channels (red the high byte, green the low byte). `FANG_VK_HEIGHTFMT=r32` or `rgba8` takes one of the lesser formats, to try those paths on a device that filters R16_UNORM. `Gpu::limits()` returns the push-constant and uniform-buffer limits.
- **The far pipeline.** A second pipeline layout (the same 128 bytes of push constants as the scenery layout, so those stay valid when the pipelines change, and one descriptor set: bindings 0 and 1 are combined image samplers, binding 2 is a 256-byte uniform buffer, all for the fragment stage) and one pipeline, `sky.vert`'s screen-covering triangle with `far.frag`. Depth test and write off, no blending, the sky's multisample state (sample shading off; the pass is smooth, so it needs none). `far_set(color, height)` writes the two textures into the set (between frames; may be repeated with other textures). `draw_far(params: &[u8]) -> bool` copies up to 256 bytes into the uniform buffer (the rest is zero) and draws the triangle. Call it right after `begin_frame` (which draws the sky) and before the scenery; the next scenery draw binds its own pipeline again (`bound_pipe` is `BOUND_FAR` until then). It returns false, and draws nothing, outside a frame, before `far_set`, for more than 256 bytes or when called twice in a frame (there is one uniform block per frame).
- **Use.** `worldvk` is the only user: `FANG_VK_FAR=1` makes it bake a height map and a colour map of the world round the camera and draw them with `far.frag`; see "Distant terrain" below. (The throwaway `FANG_VK_FARTEST` checkerboard is gone.)
- **Layout check.** Every new struct and constant is in `tools/check-vk-layout.sh`'s list (it reads `sys.rs`), so the check compares them with the header.

## Distant terrain

`FANG_VK_FAR=1` in `worldvk` (off by default; with it off every frame is byte for byte what it was, checked with the `final` and `board` scripts) draws terrain out to 15.84 km with no geometry beyond the chunks. It is meant for the GPU path; on llvmpipe it works and is correct but costs CPU time in proportion to the pixels. It is most useful with `FANG_RELIEF=1`, where mountain ranges up to about 1,000 m (1,300 m at the most) stand on the horizon; without relief it draws the gentle hills. With the pass on and no `FANG_VK_SUN` the light is a low sun, 27 degrees above the horizon in the west-south-west (azimuth 245), so that ranges have a lit and a shaded side and cast shadows; with the pass off the light is unchanged.

- **Maps** (`worldlib/src/farmap.rs`, no Vulkan, no clock). A square height map and a colour map, 768 x 768 texels of 2,000 game units (60 m), 46.08 km wide, centred on the camera and snapped to whole texels of the world, so a texel is the same wherever the map is centred. Heights are `gpu.height_format()` (R16_UNORM, `(h + 32) / 65535` in game units, so one-unit steps (3 cm) and a top of 1,960 m; it was 16384, 0.25 unit steps and a top of 490 m, which clips a range of the present height; R32_SFLOAT with the same values; or RGBA8 with the two bytes), colours RGBA8: sRGB ground colour (the chunks' colour formula at the texel centre, without the small patches of litter and soil, of which 12% soil is mixed in as their average) and in alpha the share of forest. The height is the chunk height function (`altitude`, hills, the spawn mask, relief) evaluated at the texel centre; lakes come from the chunks' lake table (`lake_for_region`, three rows of regions at a time) but only as discs of 75% of the lake's radius, not the real shapes: a soft disc lowers the texel to just under zero, so far lakes are round and a little smaller than the chunk ones. No `terrain::Ctx` and no cache are used, so the bake is a pure function of the seed and the position. Cost with rustc -O: 0.70 us a texel, 411 to 421 ms for a whole map with relief on (the mountain layer's noise adds about 25% to the 325 to 358 ms the gentle hills cost); the Rattle builds were 368 ms and 250 ms (-O3) before the layer was reshaped (the `first map ... ms` line at start-up). Places outside every footprint of the layer cost about 3 us a chunk.
- **Rebake.** `worldvk`'s `FarView::update` runs every frame. If the camera is within 12.5% of the width of the map's centre nothing happens. Beyond that the next map, centred on the camera, is baked into a back buffer, 4 rows a frame (a fixed row count, not a time budget, so a run is still a function of its input; 192 frames for a map; heights run one row ahead of colours because the slope is taken from neighbours), and swapped in when complete: both textures are uploaded in the same gap (`texture_upload` waits for the frame in flight first) and the origin the shader uses changes with them. Texels are pure functions of world position, so a map and the one that replaces it agree exactly over their overlap (`reliefcheck far` compares them: 0 differences in height and colour over 510,352 texels), and nothing in the distance moves at the swap except where the map's own edge fade was. If the camera is more than 15.6% of the width away (a seed switch, the `G` key, or flying farther than 192 frames of bake allow), the whole map is baked at once in that frame (about 250 to 360 ms, one long frame, 285 to 295 ms measured). Measured per frame during a background bake (llvmpipe, headless window, 320x180): 1.3 ms (-O3), 1.7 ms (rustc), 1.9 ms (Rattle dev) on average, the worst step 1.6, 2.4 and 2.2 ms (the first is the call that refreshes the lake table, 2.4 to 4.6 ms in `reliefcheck far`; with the reshaped layer `reliefcheck far` gives 2.1 ms on average and 2.9 to 3.0 ms for the slowest 4-row call); the swap frame adds the two uploads, 1.1 to 1.5 ms on llvmpipe and 1.9 to 2.9 ms on dzn. On dzn at 1280x720 (-O3 build, headless window, no vsync, view 24, 100 s forward flight over relief, `FANG_VK_SLOW_MS=4`) there were 8 background bakes, each 192 frames from start to swap, none late; the frame that swaps costs 6.8 to 8.4 ms (the last step plus the two uploads, which show up as `record` 3.2 to 4.7 ms) against a mean frame of 2.0 ms, and the frame after it 4.2 to 5.8 ms. The worst frame inside any bake window was 25.7 ms, an airfield placement (13.8 ms) in the chunk streamer, and the worst of the whole flight 29.9 ms, also chunk streaming (frame 143); the far pass was not the cause of either. Most frames over 4 ms in that run are chunk building at the 2 ms budget, bake or no bake. `worldvk` prints the bake and swap frame numbers at exit.
- **The shader** (`shaders/far.frag`, one full-screen triangle after the sky, before the scenery, no depth). It rebuilds the view ray as `sky.frag` does and marches it through the height field: step `max(0.6 * clearance, 0.016 * t + 0.05)` renderer units, at most 480 steps (a ray that grazes flat ground from an eye 4 m up needs most of them to reach 16 km; with 320 steps and 1.2% it gave up after about 600 m and showed sky between the end of the chunk view and the first range), the start skipped while the ray is above the highest ground of the map, a crossing accepted only from above to below, then 7 bisection steps. Heights are read with `textureLod` (linear filtering; the RGBA8 path decodes four texels by hand). Shading is `world.frag`'s: ambient plus diffuse from the normal (central differences 0.6 of a texel apart, which keeps the ridges from being smoothed away, roughened by a few octaves of value noise (faded out between 1.8 and 8.4 km), which is what keeps a 60 m texel from looking like a smooth lump), times a soft sun shadow (a second march of up to 64 steps towards the sun, as far as 1,800 renderer units, 5.4 km (the low sun's shadows of a 1,000 m range are long) or the highest ground of the map, `min(res, 12 * clearance / distance)`; `res` is mixed down to 55% at full shadow, and faded in with distance beyond the chunk view because chunks themselves cast and receive no shadows). Forest share tints the colour towards the tree colour, ramped in from the chunk view distance to 1.6 times that (chunks beyond the detail radius have no trees; the ramp uses the length of the ray, as the far plane does), thinned out with height and slope the way `scatter.rs` thins the trees (none above 190 m or steeper than 40%), and water is drawn where the height is below zero (a lake texel is 1.5 game units below it, so the test is 0.6 of a game unit). The fog is `world.frag`'s linear fog with the same colour; with the far pass on, `worldvk` sets the Environment's fog start and end to 15% and 90% of the usable radius (0.34375 of the width, 15.84 km) for every draw (chunks, horde, blend) and the shader uses the same numbers, so the join at the edge of the chunk view has the same haze on both sides; the last 10% of the radius fades into the sky colour. All camera quantities are computed on the CPU in f64 relative to the map's corner and passed in renderer units in a 16 x vec4 uniform block (layout in `FarView::draw` and at the top of `far.frag`).
- **The join.** Heights: `reliefcheck far SEED X Y [R [ROWS]]` compares the map with the chunk surface at 25 points per chunk along a ring R chunks out (default 48), skipping points within 250 units of a lake. At six camera positions (relief on) the far map was above the chunk surface by at most 1.1 to 6.5 m (always near lakes or on steep flanks), below by at most 1.4 to 2.8 m, and the mean difference between -0.1 and +0.4 m. `FAR_BIAS` (a bias downwards, in the uniform block) is 0; nothing pokes through the chunks that a bias would have fixed. Colours: the mean of the chunk's ground colour over the same 25 points against the map's: signed mean within 2.7 of 255 in every channel, mean absolute 2.0 to 4.7, largest single chunk 15 to 46 (those are snow lines and lake shores; the sampled chunk colour is a mean of 25 points, the map one point per 60 m).
- **Test aids.** `FANG_VK_SUN=azimuth,elevation` (degrees; azimuth 0 north, 90 east) replaces the sun direction for every draw; the default light, (0.45, 0.85, 0.35), is 56 degrees up, which casts essentially no mountain shadows (the slopes are at most about 0.3), so shadow pictures need a low sun (75,14 gives long shadows). `FANG_VK_START=x,y,altitude,heading[,pitch]` (game units and degrees) puts the free-fly camera there (it raises the free-fly ceiling to the altitude asked for).
- **Cost.** One run of 12 s per figure, so treat the digits as noise-limited: the RTX 5080 through dzn, headless window, no vsync, the -O3 build, view 48, still camera over a range, mean frame time over the measured frames (6,000 to 7,000 of them): 1280x720 1.72 ms without and 1.77 ms with the far pass, 1920x1080 1.84 ms and 1.96 ms. The CPU side of a frame is 1.7 ms so most of the pass hides behind it; the extra shows up in `present` (385 to 452 us and 502 to 626 us). With the reshaped mountains, the 480-step march and the 64-step shadow march (-O3 build, 40 s of fill, 12 s measured, view 48, camera at 100000, 680000 over 5,000 to 6,000 frames): 1280x720 1.95 ms without and 2.02 ms with the far pass, 1920x1080 2.20 ms and 2.38 ms. This is one position; looking at the sky costs less, a long ray across a flat map costs more. Height formats: R16_UNORM, R32_SFLOAT (identical picture) and the RGBA8 path (249 of 230,400 pixels differ, by one level at most).
- **Validation.** 0 errors and 0 warnings on llvmpipe and dzn, 1x and 4x MSAA, with two resizes (the summary line says the swapchain was rebuilt 2 times), a seed switch (Enter; the whole map is baked at once, 243 to 248 ms in the -O3 build) and a scripted flight with a background bake (all of rustc, Rattle and Rattle -O3 on llvmpipe, 320x180; on dzn a 130 s flight with 13 bakes and two resizes, run before the last shader edit, which changed only the shading).

## Pointer findings (WSLg, checked headless)

The X server here is XWayland through WSLg (a scratch program, `build/vkscratch/xspike.c`, which is not part of the repository; run with no window mapped): XTEST, XInput, XFIXES and RANDR are present. `xcb_grab_pointer` on an unmapped window returns `GrabNotViewable` (3), so a grab or confine cannot be checked without mapping a window, which the test rules forbid. `xcb_warp_pointer` is honoured by the X server (a relative warp moved the X pointer by exactly the amount and back; a warp into a window placed it at the window's coordinates even though the window was unmapped), but whether it moves the Windows cursor, or whether XWayland keeps delivering relative motion at a window edge without a pointer lock (zwp_pointer_constraints), cannot be seen without a visible window. Therefore only the mode that needs neither is built: right button held, relative motion from successive events. Synthetic ButtonPress, ButtonRelease and MotionNotify events (xcb_send_event, the scratch helper `build/vkscratch/xsend2.c scenario`) reach an unmapped window and are parsed as expected on llvmpipe and the GPU driver. What is not tested: real pointer events (and motion outside the window with the button held) from a person at a mapped window, and a captured mode (Tab; cursor hidden, recentred each frame), which needs a warp that is verified to work there.

## Known limits

- One frame in flight (offscreen: the frame is waited for and copied out before the next begins; window: the fence is waited for
  at the next `begin_frame`). The window path uses one queue for drawing and presenting, one acquire semaphore and one render-finished
  semaphore per swapchain image. A minimized window skips presenting (it does not sleep, so with vsync off it spins).
- X only (xcb), no Wayland; the mouse is look-while-right-button-held only (no captured mode), no fullscreen, no window icon or minimum size; the key map is the Linux evdev one (X keycode = evdev + 8).
- With an explicit `FANG_VK_SIZE` the overlay is drawn in the fixed frame's pixels, so in a bigger window the text is scaled by the blit, not re-rasterized (the default window-sized frame has no such scaling).
- Meshes come from a pool of 16 MB blocks (see "Far view and the mesh pool"); a block is allocated when the pool is full (one `vkAllocateMemory`, 10 to 60 ms on dzn depending on its size), blocks are never given back, and a mesh bigger than a block gets a block of its own. The instanced buffer is one more allocation, made once.
- The scenery pipelines use push constants only (no descriptor sets, no textures) and flat-shaded vertices; the far pass is the only user of textures, a descriptor set and a uniform buffer. Shadows exist only on the far terrain (mountains shading each other); nothing casts a shadow on the chunk meshes.
- Lighting and fog use the software renderer's formulas, evaluated per fragment in 8-bit sRGB space, so frames match in look but not bit for bit.
- Vulkan 1.0 core plus VK_KHR_surface, VK_KHR_xcb_surface and VK_KHR_swapchain. Tested on Mesa llvmpipe (CPU) and, in WSL, on an RTX 5080
  through Mesa's experimental dzn driver (not conformant; its only host-visible memory type is uncached, so mapped readbacks are slow:
  see the timings in the repository README). A GPU where host memory is not coherent has not been tried (the `FANG_VK_STAGING=1`
  path is tested on llvmpipe).
- The proved build (`tools/prove.sh`) does not cover this crate: Bazel builds it fine without a verdict (`proved = False`, `cc_deps` on libvulkan and libxcb, `const_eval = True` on the crate), but a verdict would need a `.rt` declaration with a `requires` for each of the 90 foreign functions (73 Vulkan, 17 xcb).
