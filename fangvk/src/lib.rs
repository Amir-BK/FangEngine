// FangVK - a Vulkan 1.0 rendering backend for Fang. Offscreen: the scene is drawn into an image and read back into a
// fang::frame::Framebuffer, so the FANG protocol (fang::host) and the 2D drawing on top (the HUD font) work as with the software
// renderer. Windowed: an xcb window and a swapchain (gpu::Gpu::new_windowed, window::Window), with the HUD drawn by the GPU.
// All `unsafe` of the engine lives in this crate.
pub mod gpu;
pub mod mesh;
pub mod spv;
pub mod sys;
pub mod window;
pub mod xcb;
