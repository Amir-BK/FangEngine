// What a second renderer has to do to play a program's draw lists (rattlib-vk is the one there is). Scripts, state, `see` and the
// warnings stay in rattlib, so they are the same whatever draws the picture.

use fang::frame::Framebuffer;
use fang::host::Input;

use crate::list::{Assets, DrawList};

pub trait Backend {
    // Draws the list into `fb` (offscreen).
    fn render(&mut self, list: &DrawList, assets: &Assets, fb: &mut Framebuffer) -> Result<(), String>;
    // Opens the window of `--window`.
    fn open_window(&mut self, title: &str, width: i32, height: i32) -> Result<(), String>;
    // The input since the last call; None when the window was closed.
    fn poll(&mut self) -> Result<Option<Input>, String>;
    // Draws the list into the window.
    fn present(&mut self, list: &DrawList, assets: &Assets) -> Result<(), String>;
}
