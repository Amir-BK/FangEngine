// What a second renderer has to do to play a program's draw lists (rattlib-vk is the one there is). Scripts, state, `see` and the
// warnings stay in rattlib, so they are the same whatever draws the picture.

use fang::frame::Framebuffer;
use fang::host::Input;

use crate::list::{Assets, DrawList};

// What happened in the window since the last look at it, while the program stands still.
pub struct Waiting {
    pub typed: String,              // '\n' is Enter, '\u{8}' Backspace
    pub cursor: Option<(i32, i32)>, // in the program's pixels, if it moved
    pub escape: bool,               // it is down
    pub closed: bool,
}

pub trait Backend {
    // Draws the list into `fb` (offscreen).
    fn render(&mut self, list: &DrawList, assets: &Assets, fb: &mut Framebuffer) -> Result<(), String>;
    // Opens the window of `--window`.
    fn open_window(&mut self, title: &str, width: i32, height: i32) -> Result<(), String>;
    // The input since the last call; None when the window was closed.
    fn poll(&mut self) -> Result<Option<Input>, String>;
    // Draws the list into the window.
    fn present(&mut self, list: &DrawList, assets: &Assets) -> Result<(), String>;

    // As present, and the picture that is shown then.
    fn present_kept(&mut self, list: &DrawList, assets: &Assets, fb: &mut Framebuffer) -> Result<(), String> {
        self.present(list, assets)?;
        self.render(list, assets, fb)
    }

    // ---- reports (session.rs); a backend without a keyboard to type on keeps these ----

    // F8 was pressed since the last poll.
    fn report_key(&mut self) -> bool {
        false
    }
    // None: there is nobody to ask.
    fn wait(&mut self) -> Result<Option<Waiting>, String> {
        Ok(None)
    }

    // ---- sound, in a window; a backend without it keeps these ----

    // How many samples (mono, synth::RATE a second) the device takes now; None when there is none, and then the mix follows the
    // time of the frames.
    fn sound_wanted(&mut self) -> Option<usize> {
        None
    }
    // As many samples as sound_wanted asked for.
    fn sound_push(&mut self, _samples: &[i16]) {}
    // True where a program started with no argument is to open its window (a Windows game that was double-clicked).
    fn window_by_default(&self) -> bool {
        false
    }
}
