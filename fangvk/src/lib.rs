// FangVK - a Vulkan 1.0 rendering backend for Fang: offscreen, no window and no swapchain. The scene is drawn into an image
// and read back into a fang::frame::Framebuffer, so the FANG protocol (fang::host) and the 2D drawing on top (the HUD font)
// work as with the software renderer. All `unsafe` of the engine lives in this crate.
pub mod gpu;
pub mod mesh;
pub mod spv;
pub mod sys;
