// FangVK - a Vulkan 1.0 rendering backend for Fang. Offscreen: the scene is drawn into an image and read back into a
// fang::frame::Framebuffer, so the FANG protocol (fang::host) and the 2D drawing on top (the HUD font) work as with the software
// renderer. Windowed: a window (xcb on Linux, Win32 on Windows) and a swapchain (gpu::Gpu::new_windowed, window::Window), with the HUD
// drawn by the GPU. All `unsafe` of the engine lives in this crate.
// The window system is chosen at compile time with #[cfg(windows)]: window.rs and xcb.rs are the Linux build, window_win.rs (as the
// module `window`) and win32.rs the Windows one (see "Native Windows build" in README.md; tools/build-vk-win.sh). On wasm32 (a page
// in a browser) window_web.rs is the module `window`, vkweb.rs is Vulkan and spv_web.rs the shaders (tools/build-web.sh).
pub mod clouds;
pub mod compute;
pub mod faces;
pub mod gpu;
pub mod letters;
pub mod load;
pub mod marks;
pub mod mesh;
#[cfg(not(target_arch = "wasm32"))]
pub mod spv;
#[cfg(target_arch = "wasm32")]
#[path = "spv_web.rs"]
pub mod spv;
pub mod sys;
pub mod typing;
#[cfg(target_arch = "wasm32")]
mod vkweb;
#[cfg(not(any(windows, target_arch = "wasm32")))]
pub mod window;
#[cfg(not(any(windows, target_arch = "wasm32")))]
pub mod xcb;
#[cfg(target_arch = "wasm32")]
#[path = "window_web.rs"]
pub mod window;
#[cfg(windows)]
#[path = "window_win.rs"]
pub mod window;
#[cfg(windows)]
mod pad_win;
#[cfg(windows)]
pub mod win32;
