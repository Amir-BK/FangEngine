// fangvk::window (wasm32) - the page's canvas as the window, and its keyboard and mouse as the FANG input: the same public API as the
// xcb window of window.rs (lib.rs picks this file as `window` when it is built for a browser). The page is web/ (tools/build-web.sh).
//
// The frame loop: a page cannot block, so the program hands `run` a step that draws one frame and returns; `run` keeps it and returns,
// and the page then calls the exported fang_frame once a frame until it says the run is over.
//
// Input: `poll` calls the one import "fang" "input"(record), and the page (web/input.mjs) fills the whole record with the state at that
// moment. The record is 184 bytes, little-endian, aligned to 8:
//     offset  0  u64       keys: the FANG key mask (fang::host's KEY_*) of the keys that are down, Escape included
//             8  u32       buttons held (1 left, 2 right, 4 middle)
//            12  i32       dx: look motion since the last call, + right
//            16  i32       dy: the same, + down
//            20  i32       wheel notches since the last call, + away from the user
//            24  i32       width of the canvas in device pixels
//            28  i32       height
//            32  u32       captured: 1 while the pointer is locked, or the lock is asked for and not yet given
//            36  u32       count of the characters typed since the last call, 32 at most (the rest come with the next call)
//            40  u32 x 32  those characters, UTF-32, with the codes of typing.rs for Enter, Backspace, the arrows and the console
//           168  i32       cursor: x from the left of the canvas, device pixels
//           172  i32       y from its top
//           176  u32       fullscreen: 1 while the page fills the screen
//           180  u32       0
//
// Capture is pointer lock: set_capture passes the program's wish on ("fang" "capture"(on)). A browser grants it only shortly after a click
// or a key of the user's, which is when the program asks. `captured` is true from set_capture(true), as in the Windows window, so
// that the click that captured is not passed to the game; it ends when the page reports the lock gone. The browser takes the lock
// back on Escape without giving anybody the key, so the page then reports an Escape pressed (web/input.mjs). Full screen
// ("fang" "fullscreen"(on)) is granted in the same way.
//
// A page is never closed from inside: `closed` is always false.

use std::cell::RefCell;

// What the page fills (the layout is in the header above).
#[repr(C)]
pub struct Record {
    pub keys: u64,
    pub buttons: u32,
    pub dx: i32,
    pub dy: i32,
    pub wheel: i32,
    pub width: i32,
    pub height: i32,
    pub captured: u32,
    pub typed_count: u32,
    pub typed: [u32; 32],
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub fullscreen: u32,
    pub zero: u32,
}

#[link(wasm_import_module = "fang")]
unsafe extern "C" {
    #[link_name = "input"]
    fn fang_input(record: *mut Record);
    #[link_name = "capture"]
    fn fang_capture(on: u32);
    #[link_name = "fullscreen"]
    fn fang_fullscreen(on: u32);
}

thread_local! {
    static STEP: RefCell<Option<Box<dyn FnMut() -> bool>>> = RefCell::new(None);
}

// Keeps `step` (one frame; false: the run is over) for fang_frame to call. Returns at once.
pub fn run(step: Box<dyn FnMut() -> bool>) {
    STEP.with(|s| *s.borrow_mut() = Some(step));
}

// One frame, called by the page: 1 while there is more to come, 0 when the run is over (and from then on).
#[no_mangle]
pub extern "C" fn fang_frame() -> u32 {
    STEP.with(|s| {
        let mut s = s.borrow_mut();
        let more = match s.as_mut() {
            Some(step) => step(),
            None => false,
        };
        if !more {
            *s = None;
        }
        more as u32
    })
}

pub struct Window {
    width: i32,
    height: i32,
    resized: bool,
    keys: u64,
    buttons: u8,
    typed: String,
    mouse_dx: i32,
    mouse_dy: i32,
    mouse_wheel: i32,
    captured: bool,
    cursor: (i32, i32),
    fullscreen: bool,
}

impl Window {
    // The page's canvas, whatever size the page gave it; a size that is not the one asked for counts as a resize.
    pub fn open(_title: &str, width: i32, height: i32) -> Result<Window, String> {
        if width < 1 || height < 1 || width > 32767 || height > 32767 {
            return Err(format!("unsupported window size {}x{}", width, height));
        }
        let mut w = Window { width: width, height: height, resized: false, keys: 0, buttons: 0, typed: String::new(), mouse_dx: 0, mouse_dy: 0, mouse_wheel: 0, captured: false, cursor: (0, 0), fullscreen: false };
        w.poll()?;
        Ok(w)
    }

    // A page has no hidden window: the canvas is used as it is.
    pub fn open_unmapped(title: &str, width: i32, height: i32) -> Result<Window, String> {
        Window::open(title, width, height)
    }

    // A browser has no connection or window id to make a surface from: the graphics side has the canvas already.
    pub fn connection(&self) -> usize {
        0
    }

    pub fn id(&self) -> u32 {
        0
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    // True once if the size changed since the last call.
    pub fn take_resized(&mut self) -> bool {
        let r = self.resized;
        self.resized = false;
        r
    }

    pub fn closed(&self) -> bool {
        false
    }

    pub fn can_capture(&self) -> bool {
        true
    }

    pub fn captured(&self) -> bool {
        self.captured
    }

    pub fn set_capture(&mut self, on: bool) {
        self.captured = on;
        // SAFETY: an import of the page that takes a number
        unsafe { fang_capture(on as u32) };
    }

    pub fn keys(&self) -> u64 {
        self.keys
    }

    pub fn take_typed(&mut self) -> String {
        std::mem::take(&mut self.typed)
    }

    pub fn buttons(&self) -> u8 {
        self.buttons
    }

    pub fn take_mouse(&mut self) -> (i32, i32, i32) {
        let r = (self.mouse_dx, self.mouse_dy, self.mouse_wheel);
        self.mouse_dx = 0;
        self.mouse_dy = 0;
        self.mouse_wheel = 0;
        r
    }

    // The latest pointer position on the canvas, in its pixels.
    pub fn cursor(&self) -> (i32, i32) {
        self.cursor
    }

    // No gamepad here yet: only the Windows window reads one (pad_win.rs).
    pub fn pad(&mut self) -> Option<fang::pad::Pad> {
        None
    }

    // No full screen key here: F11 is the browser's own.
    pub fn take_fullscreen_toggle(&mut self) -> bool {
        false
    }

    pub fn fullscreen(&self) -> bool {
        self.fullscreen
    }

    // Asks; whether it was granted shows in `fullscreen` some frames later.
    pub fn set_fullscreen(&mut self, on: bool) -> Result<(), String> {
        // SAFETY: an import of the page that takes a number
        unsafe { fang_fullscreen(on as u32) };
        Ok(())
    }

    // The size is the page's: nothing to ask for.
    pub fn resize(&mut self, _width: i32, _height: i32) -> Result<(), String> {
        Ok(())
    }

    pub fn poll(&mut self) -> Result<(), String> {
        let mut r = Record { keys: 0, buttons: 0, dx: 0, dy: 0, wheel: 0, width: 0, height: 0, captured: 0, typed_count: 0, typed: [0; 32], cursor_x: 0, cursor_y: 0, fullscreen: 0, zero: 0 };
        // SAFETY: the page writes one Record at this address, during the call
        unsafe { fang_input(&mut r) };
        self.keys = r.keys;
        self.buttons = r.buttons as u8;
        self.mouse_dx += r.dx;
        self.mouse_dy += r.dy;
        self.mouse_wheel += r.wheel;
        self.cursor = (r.cursor_x, r.cursor_y);
        self.fullscreen = r.fullscreen != 0;
        if r.width > 0 && r.height > 0 && (r.width != self.width || r.height != self.height) {
            self.width = r.width;
            self.height = r.height;
            self.resized = true;
        }
        if r.captured == 0 {
            self.captured = false;
        }
        for i in 0..(r.typed_count as usize).min(r.typed.len()) {
            if let Some(c) = char::from_u32(r.typed[i]) {
                if self.typed.len() < crate::typing::MAX_TYPED {
                    self.typed.push(c);
                }
            }
        }
        Ok(())
    }
}
