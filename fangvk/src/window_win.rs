// fangvk::window (Windows) - a Win32 window that a Vulkan swapchain can present to (VK_KHR_win32_surface), and the keyboard and mouse
// as the FANG input: the same public API as the xcb window of window.rs (lib.rs picks this file as `window` when it is built for
// Windows). Events are polled, not waited for: the frame loop calls `poll` once a frame, which dispatches the thread's messages to
// the window procedure below; that writes into a State that the Window owns (a Box, so its address is stable) and finds it again
// through the window's GWLP_USERDATA.
//
// Frames during a move or resize: while the title bar or an edge is dragged (or a system menu is open) Windows runs its own message
// loop inside the dispatch of one message and does not return until the drag ends. So the messages are dispatched on a second
// fiber (same thread): `poll` switches to it, it empties the queue and switches back. Inside such a loop a window timer runs, and its
// WM_TIMER switches back from inside the loop, so `poll` returns and a frame is drawn; the next `poll` resumes the loop where it was.
// Windows timers have a floor of 10 ms and by default tick every 15.6 ms, so during a drag about 65 frames a second are drawn. Where
// there is no fiber to be had (the thread is one already, as for a second window) `poll` dispatches directly and the picture holds
// during a drag.
// FANG_VK_WINTEST=1 with a window that is not shown runs a self-test of this (tools/check-win-window.sh).
//
// The key mask is the bridge's (see window.rs for its layout). The letters, digits and punctuation keys are positional, as with the X
// keycodes of window.rs: they are told by the scan code, so the layout does not move them (on AZERTY the keys where a US keyboard has
// W A S D still move). The others come from virtual-key codes, which no layout moves; the left and right Shift and Ctrl are told apart
// by the scan code and the extended-key bit. Escape is reported in the
// mask like any key and does not close the window: the program decides (a captured mouse is released by it, otherwise it ends the
// run). Closing the window (WM_CLOSE) sets `closed`. Alt and F10 do not open the system menu (it would take the keys); Alt+F4 works.
//
// Mouse: not captured, as on X, pointer motion is relative look while the RIGHT button is held (deltas between successive
// WM_MOUSEMOVE; the window holds the mouse capture while any button is down, so motion outside it still arrives). Captured
// (`set_capture(true)`, which the program calls when the user clicks in the window): the cursor is hidden and clipped to the
// client rectangle, and relative motion comes from raw input (WM_INPUT, with no acceleration), always, without a button held; if
// raw input cannot be registered, the cursor is put back at the middle of the window after every motion and the distance it moved
// is the delta. Losing the focus (or WM_ACTIVATE inactive) releases the keys, the buttons and the capture. A window that is not
// shown (open_unmapped) never captures. The buttons (left, right, middle) are always reported; the wheel counts notches.
// Closing or destroying the window releases the capture at once (dropping the Window does too, so a panic releases it).
//
// The process is made per-monitor DPI aware before the window is made, so sizes are real pixels.

use crate::pad_win::Pads;
use crate::typing;
use crate::win32::*;
use fang::host::*;
use fang::pad::Pad;

// The mask bit a virtual-key code sets (0 for a key that is not used).
fn key_bit(vk: usize) -> u64 {
    match vk {
        VK_ESCAPE => KEY_ESCAPE,
        // left / right / up / down: arrows and A D W S
        VK_LEFT => KEY_LEFT,
        VK_RIGHT => KEY_RIGHT,
        0x41 => KEY_LEFT | KEY_A,
        0x44 => KEY_RIGHT | KEY_D,
        VK_UP | 0x57 => KEY_UP,
        VK_DOWN | 0x53 => KEY_DOWN,
        // thrust: either shift
        VK_LSHIFT | VK_RSHIFT => KEY_THRUST,
        // fire: space
        VK_SPACE => KEY_FIRE,
        // restart: enter, keypad enter
        VK_RETURN => KEY_RESTART,
        // Ctrl (either one): throttle down aboard an aircraft
        VK_LCONTROL | VK_RCONTROL => KEY_CTRL,
        // brake: X
        0x58 => KEY_BRAKE,
        // C, Q, E
        0x43 => KEY_C,
        0x51 => KEY_Q,
        0x45 => KEY_E,
        // view distance down: minus, [   up: equals, ]
        VK_OEM_MINUS | VK_OEM_4 => KEY_LESS,
        VK_OEM_PLUS | VK_OEM_6 => KEY_MORE,
        // O: the onslaught mode
        0x4F => KEY_O,
        // T: organic towns on / off
        0x54 => KEY_T,
        // protocol v2: F, G, R, V, B; the number keys 1 to 4; Tab, PageUp, PageDown; comma, period
        0x46 => KEY_F,
        0x47 => KEY_G,
        0x52 => KEY_R,
        0x56 => KEY_V,
        0x42 => KEY_B,
        0x31 => KEY_1,
        0x32 => KEY_2,
        0x33 => KEY_3,
        0x34 => KEY_4,
        // I, 5 to 9, M
        0x49 => KEY_I,
        0x35 => KEY_5,
        0x36 => KEY_6,
        0x37 => KEY_7,
        0x38 => KEY_8,
        0x39 => KEY_9,
        0x4D => KEY_M,
        0x71 => KEY_F2,
        VK_MENU => KEY_ALT, // either Alt
        0x5A => KEY_Z,
        VK_TAB => KEY_TAB,
        VK_PRIOR => KEY_PAGE_UP,
        VK_NEXT => KEY_PAGE_DOWN,
        VK_OEM_COMMA => KEY_COMMA,
        VK_OEM_PERIOD => KEY_PERIOD,
        _ => 0,
    }
}

// The virtual-key code that a US keyboard gives the key at this scan code (0: not one of the letter, digit or punctuation keys
// the mask uses). For these keys the scan code is the X keycode of window.rs minus 8.
fn us_key(scan: usize) -> usize {
    match scan {
        // 1 2 3 4
        0x02 => 0x31,
        0x03 => 0x32,
        0x04 => 0x33,
        0x05 => 0x34,
        // 5 to 9, I, M
        0x06 => 0x35,
        0x07 => 0x36,
        0x08 => 0x37,
        0x09 => 0x38,
        0x0A => 0x39,
        0x17 => 0x49,
        0x32 => 0x4D,
        0x0C => VK_OEM_MINUS,
        0x0D => VK_OEM_PLUS,
        // Q W E R T O [ ]
        0x10 => 0x51,
        0x11 => 0x57,
        0x12 => 0x45,
        0x13 => 0x52,
        0x14 => 0x54,
        0x18 => 0x4F,
        0x1A => VK_OEM_4,
        0x1B => VK_OEM_6,
        // A S D F G
        0x1E => 0x41,
        0x1F => 0x53,
        0x20 => 0x44,
        0x21 => 0x46,
        0x22 => 0x47,
        // Z X C V B comma period
        0x2C => 0x5A,
        0x2D => 0x58,
        0x2E => 0x43,
        0x2F => 0x56,
        0x30 => 0x42,
        0x33 => VK_OEM_COMMA,
        0x34 => VK_OEM_PERIOD,
        _ => 0,
    }
}

const VK_F4: usize = 0x73;
const VK_F11: usize = 0x7A;
const VK_MENU: usize = 0x12;
const CLASS_NAME: &str = "FangEngineWindow";
const MODAL_TIMER: usize = 1; // the id of the window timer that runs during Windows' modal loops
const MODAL_SIZE: u8 = 1; // in the move / size loop
const MODAL_MENU: u8 = 2; // in a menu loop
const PUMP_STACK: usize = 1 << 20; // reserved for the fiber the window procedure runs on

// Everything the window procedure changes.
struct State {
    hwnd: HWND,
    cursor: usize, // the arrow cursor, put back when the capture ends
    visible: bool,
    width: i32,
    height: i32,
    down: [bool; 256], // by virtual-key code, the shift and control keys as their left and right codes
    typed: String,     // what the keys typed since take_typed
    closed: bool,
    resized: bool,
    buttons: u8, // mouse buttons held: 1 left, 2 right, 4 middle
    look: bool,  // the right button is down (not captured): motion is look
    last_x: i32, // where the last motion message of a look was
    last_y: i32,
    cursor_x: i32, // latest pointer position in client coordinates
    cursor_y: i32,
    fullscreen: bool,
    full_asked: bool, // Alt+Enter or F11 was pressed since take_fullscreen_toggle
    saved_rect: RECT,
    mouse_dx: i32, // look motion since take_mouse, in window pixels
    mouse_dy: i32,
    mouse_wheel: i32, // wheel notches since take_mouse
    wheel_rem: i32,   // the part of a notch (120 units) a smooth wheel has turned so far
    captured: bool,
    raw: bool,      // raw input is registered (the captured motion comes from WM_INPUT)
    centre_x: i32,  // the middle of the client area, in client coordinates (for the re-centring fallback)
    centre_y: i32,
    centre_sx: i32, // and in screen coordinates
    centre_sy: i32,
    main_fiber: usize, // the fiber the program runs on (0: the messages are dispatched directly, without fibers)
    pump_fiber: usize, // the fiber that dispatches the messages
    on_pump: bool,     // `poll` has switched to the pump fiber: only then may the window procedure switch back
    modal: u8,         // the modal loops Windows is in (MODAL_SIZE, MODAL_MENU); the timer runs while this is not 0
}

// Dispatches every message of the thread that has arrived (inside a modal loop one of them keeps the call for the whole drag).
fn dispatch_messages() {
    let mut msg = MSG { hwnd: 0, message: 0, wParam: 0, lParam: 0, time: 0, pt: POINT { x: 0, y: 0 }, lPrivate: 0 };
    // SAFETY: a valid out pointer; a null window takes the messages of every window of this thread
    while unsafe { PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) } != 0 {
        // SAFETY: the message PeekMessageW filled in
        unsafe { DispatchMessageW(&msg) };
    }
}

// The pump fiber: empties the queue, goes back to the program, and again. It never returns (that would end the thread).
unsafe extern "system" fn pump(param: *mut u8) {
    let state = param as *const State;
    loop {
        dispatch_messages();
        // SAFETY: the State outlives the fiber (Drop deletes the fiber first), and `main_fiber` is the fiber that switched here
        unsafe { SwitchToFiber((*state).main_fiber) };
    }
}

// Makes the two fibers. Leaves them 0 (direct dispatch) where the thread is a fiber already or Windows refuses.
fn start_fibers(state: *mut State) {
    // SAFETY: plain call
    if unsafe { IsThreadAFiber() } != 0 {
        return;
    }
    // SAFETY: the thread is not a fiber
    let main = unsafe { ConvertThreadToFiberEx(std::ptr::null_mut(), FIBER_FLAG_FLOAT_SWITCH) };
    if main == 0 {
        return;
    }
    // SAFETY: `pump` never returns; its argument is the State, which outlives the fiber
    let fiber = unsafe { CreateFiberEx(0, PUMP_STACK, FIBER_FLAG_FLOAT_SWITCH, pump, state as *mut u8) };
    if fiber == 0 {
        // SAFETY: this thread was converted above
        unsafe { ConvertFiberToThread() };
        return;
    }
    // SAFETY: nothing else refers to the State during these writes
    unsafe {
        (*state).main_fiber = main;
        (*state).pump_fiber = fiber;
    }
}

// Goes to the pump fiber until it switches back. No reference to the State is held across the switch: the window procedure writes it.
fn run_pump(state: *mut State) {
    // SAFETY: the pointer is the Window's State; the caller is on the main fiber and `pump_fiber` is a live fiber
    unsafe {
        (*state).on_pump = true;
        SwitchToFiber((*state).pump_fiber);
        (*state).on_pump = false;
    }
}

// Windows enters a modal loop: the timer that gets `poll` to return from inside it. Without a timer the loop is not noted (the
// picture holds, as without fibers).
fn enter_modal(s: &mut State, which: u8) {
    // SAFETY: a valid window; no callback, so the timer sends WM_TIMER
    if s.pump_fiber != 0 && unsafe { SetTimer(s.hwnd, MODAL_TIMER, 1, 0) } != 0 {
        s.modal |= which;
    }
}

fn leave_modal(s: &mut State, which: u8) {
    if s.modal == 0 {
        return;
    }
    s.modal &= !which;
    if s.modal == 0 {
        // SAFETY: a valid window and the timer set on it
        unsafe { KillTimer(s.hwnd, MODAL_TIMER) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn lo(v: isize) -> i32 {
    ((v as usize) & 0xFFFF) as u16 as i16 as i32
}

fn hi(v: isize) -> i32 {
    (((v as usize) >> 16) & 0xFFFF) as u16 as i16 as i32
}

fn le_i32(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

// Clips the cursor to the client area and notes where its middle is.
fn update_clip(s: &mut State) {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a valid window and a valid out pointer
    unsafe { GetClientRect(s.hwnd, &mut r) };
    let mut tl = POINT { x: r.left, y: r.top };
    let mut br = POINT { x: r.right, y: r.bottom };
    // SAFETY: valid window, valid out pointers
    unsafe {
        ClientToScreen(s.hwnd, &mut tl);
        ClientToScreen(s.hwnd, &mut br);
    }
    let clip = RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y };
    // SAFETY: `clip` is a valid rectangle
    unsafe { ClipCursor(&clip) };
    s.centre_x = (r.right - r.left) / 2;
    s.centre_y = (r.bottom - r.top) / 2;
    s.centre_sx = (tl.x + br.x) / 2;
    s.centre_sy = (tl.y + br.y) / 2;
}

fn begin_capture(s: &mut State) {
    if s.captured || !s.visible || s.closed {
        return;
    }
    let dev = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: 0, hwndTarget: s.hwnd };
    // SAFETY: one valid device description of the size given
    s.raw = unsafe { RegisterRawInputDevices(&dev, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) } != 0;
    update_clip(s);
    // SAFETY: a null cursor hides it
    unsafe { SetCursor(0) };
    s.captured = true;
    if !s.raw {
        // SAFETY: plain call
        unsafe { SetCursorPos(s.centre_sx, s.centre_sy) };
    }
}

fn end_capture(s: &mut State) {
    if !s.captured {
        return;
    }
    s.captured = false;
    // SAFETY: a null rectangle lifts the clip
    unsafe { ClipCursor(std::ptr::null()) };
    if s.raw {
        // removing a device takes no window
        let dev = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_REMOVE, hwndTarget: 0 };
        // SAFETY: one valid device description of the size given
        unsafe { RegisterRawInputDevices(&dev, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
        s.raw = false;
    }
    // SAFETY: the handle is the system's arrow cursor
    unsafe { SetCursor(s.cursor) };
}

// The keys and the buttons are let go, and the game's capture of the cursor ends.
fn release_inputs(s: &mut State) {
    for c in 0..256 {
        s.down[c] = false;
    }
    s.buttons = 0;
    s.look = false;
    end_capture(s);
}

// The keys, the buttons and the capture are let go (the window lost the focus, so their releases would never be seen).
fn release_all(s: &mut State) {
    release_inputs(s);
    // SAFETY: plain call
    unsafe { ReleaseCapture() };
}

// What a key press (or its repeat, but for the keys that open something: the console's, F8) types; the arrows are the extended keys,
// not those of the number pad.
fn type_key(s: &mut State, lparam: LPARAM) {
    let scan = ((lparam >> 16) & 0xFF) as usize;
    let extended = (lparam >> 24) & 1 != 0;
    let repeat = (lparam >> 30) & 1 != 0; // the key was down already
    if s.typed.len() >= typing::MAX_TYPED || s.down[VK_LCONTROL] || s.down[VK_RCONTROL] {
        return;
    }
    let c = if extended && scan == 0x48 {
        Some(typing::UP)
    } else if extended && scan == 0x50 {
        Some(typing::DOWN)
    } else if extended && scan != 0x1C {
        None
    } else {
        typing::typed(scan, s.down[VK_LSHIFT] || s.down[VK_RSHIFT])
    };
    if let Some(c) = c {
        if !(repeat && (c == typing::CONSOLE || c == typing::REPORT)) {
            s.typed.push(c);
        }
    }
}

fn key_event(s: &mut State, wparam: WPARAM, lparam: LPARAM, down: bool) {
    let mut vk = wparam & 0xFF;
    if vk == VK_SHIFT {
        // the scan code of the right shift key is 0x36
        vk = if (lparam >> 16) & 0xFF == 0x36 { VK_RSHIFT } else { VK_LSHIFT };
    } else if vk == VK_CONTROL {
        // the right control key is the extended one
        vk = if (lparam >> 24) & 1 != 0 { VK_RCONTROL } else { VK_LCONTROL };
    } else {
        // positional keys are stored under their US code. A scan code of 0 is injected input: its virtual-key code is all there
        // is. The extended keys (media keys among them, which repeat these scan codes) are not positions of the main block.
        let scan = ((lparam >> 16) & 0xFF) as usize;
        if scan != 0 && (lparam >> 24) & 1 == 0 {
            let us = us_key(scan);
            if us != 0 {
                vk = us;
            } else if (vk >= 0x30 && vk <= 0x5A) || (vk >= 0xBA && vk <= 0xE2) {
                // a layout put a letter, digit or punctuation code on a key that is none of ours
                vk = 0;
            }
        }
    }
    if !down && (vk == VK_LSHIFT || vk == VK_RSHIFT) {
        // with both Shift keys held Windows sends no release for the first one let go, so any Shift release lets go of both (the
        // key that is still held repeats its press and sets itself again)
        s.down[VK_LSHIFT] = false;
        s.down[VK_RSHIFT] = false;
    } else {
        s.down[vk] = down;
    }
}

// One press asks once: a held key's repeats (bit 30: it was down already) do not.
fn ask_fullscreen(s: &mut State, lparam: LPARAM) {
    if (lparam >> 30) & 1 == 0 {
        s.full_asked = !s.full_asked;
    }
}

fn button_event(s: &mut State, bit: u8, down: bool, lparam: LPARAM) {
    s.cursor_x = lo(lparam);
    s.cursor_y = hi(lparam);
    if down {
        if s.buttons == 0 {
            // the window keeps the mouse while a button is down, so the release is seen outside the window too
            // SAFETY: a valid window
            unsafe { SetCapture(s.hwnd) };
        }
        s.buttons |= bit;
    } else {
        s.buttons &= !bit;
        if s.buttons == 0 {
            // SAFETY: plain call
            unsafe { ReleaseCapture() };
        }
    }
    if bit == BUTTON_RIGHT {
        s.look = down;
        s.last_x = lo(lparam);
        s.last_y = hi(lparam);
    }
}

fn raw_motion(s: &mut State, lparam: LPARAM) {
    let mut buf = [0u8; 64];
    let mut size: u32 = 64;
    // SAFETY: `buf` holds `size` bytes; the handle is the one this WM_INPUT carries
    let n = unsafe { GetRawInputData(lparam as usize, RID_INPUT, buf.as_mut_ptr(), &mut size, RAWINPUT_HEADER_SIZE) };
    if n == u32::MAX || (n as usize) < RAWINPUT_LASTY_OFFSET + 4 {
        return;
    }
    let kind = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let flags = u16::from_le_bytes([buf[RAWINPUT_FLAGS_OFFSET], buf[RAWINPUT_FLAGS_OFFSET + 1]]);
    if kind != RIM_TYPEMOUSE || flags & MOUSE_MOVE_ABSOLUTE != 0 {
        return;
    }
    s.mouse_dx += le_i32(&buf, RAWINPUT_LASTX_OFFSET);
    s.mouse_dy += le_i32(&buf, RAWINPUT_LASTY_OFFSET);
}

// One message. None: the default window procedure should see it too.
fn handle(s: &mut State, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_CLOSE => {
            // at once: the program may take a while to tear down before it drops the Window
            s.closed = true;
            end_capture(s);
            Some(0)
        }
        WM_DESTROY => {
            s.closed = true;
            end_capture(s);
            None
        }
        WM_ERASEBKGND => Some(1),
        WM_ENTERSIZEMOVE => {
            // Windows swallows the releases of keys and buttons held when its loop starts: nothing stays down (the mouse capture is
            // the loop's own now, so it is left alone)
            release_inputs(s);
            enter_modal(s, MODAL_SIZE);
            None
        }
        WM_EXITSIZEMOVE => {
            leave_modal(s, MODAL_SIZE);
            None
        }
        WM_ENTERMENULOOP => {
            release_inputs(s);
            enter_modal(s, MODAL_MENU);
            None
        }
        WM_EXITMENULOOP => {
            leave_modal(s, MODAL_MENU);
            None
        }
        WM_SIZE => {
            if wparam != SIZE_MINIMIZED {
                let w = lo(lparam) as u16 as i32;
                let h = hi(lparam) as u16 as i32;
                if w > 0 && h > 0 && (w != s.width || h != s.height) {
                    s.width = w;
                    s.height = h;
                    s.resized = true;
                }
                if s.captured {
                    update_clip(s);
                }
            }
            None
        }
        WM_MOVE => {
            if s.captured {
                update_clip(s);
            }
            None
        }
        WM_ACTIVATE => {
            if wparam & 0xFFFF == WA_INACTIVE {
                release_all(s);
            }
            None
        }
        WM_KILLFOCUS => {
            release_all(s);
            None
        }
        WM_CAPTURECHANGED => {
            // another window took the mouse from us: the buttons' releases will not come
            if lparam as usize != s.hwnd {
                s.buttons = 0;
                s.look = false;
            }
            None
        }
        WM_KEYDOWN => {
            if wparam & 0xFF == VK_F11 {
                ask_fullscreen(s, lparam);
            }
            type_key(s, lparam);
            key_event(s, wparam, lparam, true);
            Some(0)
        }
        WM_KEYUP => {
            key_event(s, wparam, lparam, false);
            Some(0)
        }
        WM_SYSKEYDOWN | WM_SYSKEYUP => {
            // Alt+Enter (bit 29: Alt is down) is the window's: the game and the menus see no Enter
            if msg == WM_SYSKEYDOWN && wparam & 0xFF == VK_RETURN && (lparam >> 29) & 1 != 0 {
                ask_fullscreen(s, lparam);
                return Some(0);
            }
            key_event(s, wparam, lparam, msg == WM_SYSKEYDOWN);
            // Alt+F4 closes the window; every other Alt key would start the system menu, which takes the keys
            if wparam & 0xFF == VK_F4 {
                None
            } else {
                Some(0)
            }
        }
        WM_LBUTTONDOWN => {
            button_event(s, BUTTON_LEFT, true, lparam);
            Some(0)
        }
        WM_LBUTTONUP => {
            button_event(s, BUTTON_LEFT, false, lparam);
            Some(0)
        }
        WM_RBUTTONDOWN => {
            button_event(s, BUTTON_RIGHT, true, lparam);
            Some(0)
        }
        WM_RBUTTONUP => {
            button_event(s, BUTTON_RIGHT, false, lparam);
            Some(0)
        }
        WM_MBUTTONDOWN => {
            button_event(s, BUTTON_MIDDLE, true, lparam);
            Some(0)
        }
        WM_MBUTTONUP => {
            button_event(s, BUTTON_MIDDLE, false, lparam);
            Some(0)
        }
        WM_MOUSEWHEEL => {
            // + away from the user, 120 units a notch (a smooth wheel sends fractions of it)
            s.wheel_rem += hi(wparam as isize);
            let notches = s.wheel_rem / 120;
            s.mouse_wheel += notches;
            s.wheel_rem -= notches * 120;
            Some(0)
        }
        WM_MOUSEMOVE => {
            let x = lo(lparam);
            let y = hi(lparam);
            s.cursor_x = x;
            s.cursor_y = y;
            if s.captured {
                if !s.raw {
                    let dx = x - s.centre_x;
                    let dy = y - s.centre_y;
                    if dx != 0 || dy != 0 {
                        s.mouse_dx += dx;
                        s.mouse_dy += dy;
                        // SAFETY: plain call
                        unsafe { SetCursorPos(s.centre_sx, s.centre_sy) };
                    }
                }
            } else if s.look {
                s.mouse_dx += x - s.last_x;
                s.mouse_dy += y - s.last_y;
                s.last_x = x;
                s.last_y = y;
            }
            Some(0)
        }
        WM_INPUT => {
            if s.captured && s.raw {
                raw_motion(s, lparam);
            }
            // the default procedure frees the input data
            None
        }
        WM_SETCURSOR => {
            if s.captured && (lparam as usize & 0xFFFF) as u32 == HTCLIENT {
                // SAFETY: a null cursor hides it
                unsafe { SetCursor(0) };
                Some(1)
            } else {
                None
            }
        }
        _ => None,
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        // SAFETY: for this message lparam points at a CREATESTRUCTW, whose first member is the lpCreateParams that `open` passed:
        // the address of the window's State
        let state = unsafe { *(lparam as *const usize) };
        // SAFETY: a valid window
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
    } else {
        // SAFETY: a valid window
        let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut State;
        if !p.is_null() {
            if msg == WM_TIMER && wparam == MODAL_TIMER {
                // inside a modal loop, dispatched by `poll`: back to the program for a frame; the next `poll` returns here. Read
                // through the raw pointer: the program changes the State before the switch returns.
                // SAFETY: as below; `main_fiber` is the fiber that switched to this one
                unsafe {
                    if (*p).on_pump && (*p).modal != 0 {
                        SwitchToFiber((*p).main_fiber);
                    }
                }
                return 0;
            }
            // SAFETY: the pointer is the Box<State> of the Window, which outlives the window (Drop destroys it first); the
            // procedure runs on the thread that polls, never inside a borrow of the State
            let s = unsafe { &mut *p };
            if let Some(r) = handle(s, msg, wparam, lparam) {
                return r;
            }
        }
    }
    // SAFETY: the arguments are the ones this procedure got
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// The FANG_VK_WINTEST=1 self-test, run from `poll` on a window that is not shown: a move, a resize and a menu loop of Windows' own,
// each entered and left with posted messages, and a WM_CLOSE inside one. Move and size are asked for in their mouse forms: the
// keyboard forms (the plain SC_MOVE, SC_SIZE and the arrow keys) move the real cursor, from any desktop. The thread is put on a
// desktop of its own first, so that nothing of the loops (a menu, a drag outline) is on the screen. Every `poll` that returns inside
// a loop is one frame.
struct WinTest {
    case: usize,   // 0 move, 1 size, 2 menu, 3 close
    polls: u32,    // polls since the case started
    inside: u32,   // of them, those that returned inside the modal loop
    leaving: bool, // the message that ends the loop is posted
    failed: bool,
    closing: bool, // WM_CLOSE is posted inside the last loop
    since: std::time::Instant,
    sizes: Vec<(i32, i32)>, // the client sizes seen inside the size loop
}

const WINTEST_FRAMES: u32 = 40;
const WINTEST_CASES: [&str; 4] = ["move", "size", "menu", "close"];

// Puts the thread on a new desktop (which is never the one on the screen). It must have no window yet.
fn private_desktop() -> bool {
    let name = wide("FangEngineWinTest");
    // SAFETY: a valid name, the other arguments are the documented nulls
    let desktop = unsafe { CreateDesktopW(name.as_ptr(), std::ptr::null(), std::ptr::null(), 0, GENERIC_ALL, std::ptr::null()) };
    // SAFETY: the handle is the one just made (kept open until the process ends)
    desktop != 0 && unsafe { SetThreadDesktop(desktop) } != 0
}

// Alt+Enter and F11 ask for full screen once a press, and the game sees no Enter.
fn wintest_full_keys(s: &mut State) -> bool {
    let enter: LPARAM = (0x1C << 16) | (1 << 29);
    let f11: LPARAM = 0x57 << 16;
    let held: LPARAM = 1 << 30;
    let mut ok = true;
    for (msg, up, vk, lparam) in [(WM_SYSKEYDOWN, WM_SYSKEYUP, VK_RETURN, enter), (WM_KEYDOWN, WM_KEYUP, VK_F11, f11)] {
        s.full_asked = false;
        handle(s, msg, vk, lparam);
        ok = ok && s.full_asked;
        handle(s, msg, vk, lparam | held);
        ok = ok && s.full_asked && !s.down[VK_RETURN] && s.typed.is_empty();
        handle(s, up, vk, lparam);
    }
    s.full_asked = false;
    ok
}

// The mouse forms of move and size only start with the left button down: this says so to this thread alone.
fn wintest_button(down: bool) {
    let mut keys = [0u8; 256];
    keys[1] = if down { 0x80 } else { 0 }; // VK_LBUTTON
    // SAFETY: the 256 bytes the call reads
    unsafe { SetKeyboardState(keys.as_ptr()) };
}

// The self-test's resize from outside the size loop; a height of 0 leaves no client area.
fn wintest_resize(hwnd: HWND, w: i32, h: i32) {
    let mut rect = RECT { left: 0, top: 0, right: w, bottom: h };
    // SAFETY: a valid rectangle
    unsafe { AdjustWindowRectEx(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0) };
    let outer = if h == 0 { 0 } else { rect.bottom - rect.top };
    // SAFETY: a valid window
    unsafe { SetWindowPos(hwnd, 0, 0, 0, rect.right - rect.left, outer, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a valid window and out pointer
    unsafe { GetClientRect(hwnd, &mut client) };
    eprintln!("wintest: inside the size loop: asked for a client of {}x{}, it is {}x{}", w, h, client.right, client.bottom);
}

impl WinTest {
    fn new() -> WinTest {
        WinTest { case: 0, polls: 0, inside: 0, leaving: false, failed: false, closing: false, since: std::time::Instant::now(), sizes: Vec::new() }
    }

    fn fail(&mut self, s: &mut State, why: &str) {
        eprintln!("wintest: FAIL {}: {}", WINTEST_CASES[self.case], why);
        self.failed = true;
        s.closed = true; // ends the run
    }

    // Before a `poll` dispatches: posts what the case needs next. The result is a client size the caller is to set now (setting it
    // runs the window procedure, so it cannot be done here, where the State is borrowed).
    fn step(&mut self, s: &mut State) -> Option<(i32, i32)> {
        let mut resize = None;
        if self.failed || self.closing {
            return None;
        }
        let hwnd = s.hwnd;
        let post = |msg: u32, wparam: usize, lparam: isize| {
            // SAFETY: a valid window of this thread
            unsafe { PostMessageW(hwnd, msg, wparam, lparam) };
        };
        self.polls += 1;
        if self.case == 0 && self.polls == 1 {
            if wintest_full_keys(s) {
                eprintln!("wintest: PASS full screen keys: Alt+Enter and F11 ask once a press");
            } else {
                self.fail(s, "Alt+Enter or F11 did not ask for full screen");
                return None;
            }
        }
        // the first polls of the run are left alone; then the loop is asked for
        if self.case == 0 && self.polls < 20 {
            return None;
        }
        let start = if self.case == 0 { 20 } else { 2 };
        if self.polls == start {
            wintest_button(self.case != 2);
            match self.case {
                1 => post(WM_SYSCOMMAND, SC_SIZE_BOTTOMRIGHT, 0),
                2 => post(WM_SYSCOMMAND, SC_KEYMENU, 32),
                _ => post(WM_SYSCOMMAND, SC_MOVE_MOUSE, 0),
            }
            return None;
        }
        if s.modal != 0 {
            if self.inside == 0 {
                self.since = std::time::Instant::now();
            }
            self.inside += 1;
            if self.case == 1 {
                let size = (s.width, s.height);
                if self.sizes.last() != Some(&size) {
                    self.sizes.push(size);
                }
                // sizes set from outside the loop, one of them with no client area (there is no mouse to drag the edge with)
                let other = if self.inside == 15 { Some((800, 450)) } else if self.inside == 22 { Some((400, 0)) } else if self.inside == 30 { Some((960, 540)) } else { None };
                resize = other;
            }
            if self.inside >= WINTEST_FRAMES && !self.leaving {
                self.leaving = true;
                if self.case == 3 {
                    self.closing = true;
                    post(WM_CLOSE, 0, 0);
                } else if self.case == 2 {
                    post(WM_CANCELMODE, 0, 0);
                } else {
                    wintest_button(false);
                    post(WM_LBUTTONUP, 0, 0); // the button that the drag is of is let go
                }
            }
            if self.inside > 10 * WINTEST_FRAMES {
                self.fail(s, "the modal loop does not end");
            }
        } else if self.inside > 0 {
            // out of the loop again
            if self.inside < WINTEST_FRAMES {
                self.fail(s, "the modal loop ended by itself");
                return None;
            }
            let ms = (self.since.elapsed().as_micros() as f64) / 1000.0 / (self.inside as f64);
            eprintln!("wintest: PASS {}: {} frames inside the modal loop ({:.1} ms each), then out of it", WINTEST_CASES[self.case], self.inside, ms);
            if self.case == 1 {
                eprintln!("wintest: client sizes seen inside the size loop: {:?}", self.sizes);
                if self.sizes.len() < 3 {
                    self.fail(s, "the size did not change inside the loop");
                    return None;
                }
            }
            self.case += 1;
            self.polls = 0;
            self.inside = 0;
            self.leaving = false;
        } else if self.polls > start + 20 {
            self.fail(s, "no modal loop was entered");
        }
        resize
    }

    // When the window goes: `unwound` says that no modal loop was left suspended.
    fn verdict(&self, unwound: bool) {
        let ok = !self.failed && self.closing && self.inside >= WINTEST_FRAMES && unwound;
        if self.closing {
            eprintln!("wintest: {} close: {} frames inside the modal loop, WM_CLOSE inside it, loop left: {}", if ok { "PASS" } else { "FAIL" }, self.inside, unwound);
        }
        eprintln!("wintest: {}", if ok { "PASS" } else { "FAIL" });
    }
}

pub struct Window {
    state: *mut State,
    hwnd: HWND,
    instance: HINSTANCE,
    test: Option<WinTest>,
    pads: Pads,
}

impl Window {
    // Opens a window with a client area of `width` x `height` pixels and shows it.
    pub fn open(title: &str, width: i32, height: i32) -> Result<Window, String> {
        Window::open_shown(title, width, height, true)
    }

    // The same, for test runs that must not put anything on the user's desktop: the window is created (so the surface, the
    // swapchain, the presents and the events work as they do for a visible one) but never shown, and it never captures the mouse.
    pub fn open_unmapped(title: &str, width: i32, height: i32) -> Result<Window, String> {
        Window::open_shown(title, width, height, false)
    }

    fn open_shown(title: &str, width: i32, height: i32, show: bool) -> Result<Window, String> {
        if width < 1 || height < 1 || width > 32767 || height > 32767 {
            return Err(format!("unsupported window size {}x{}", width, height));
        }
        // SAFETY: plain call; it fails harmlessly where the process has a DPI mode already
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // SAFETY: a null name is this process's module
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        // SAFETY: the system's arrow cursor
        let cursor = unsafe { LoadCursorW(0, IDC_ARROW) };
        let class = wide(CLASS_NAME);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: 0,
            hCursor: cursor,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: 0,
        };
        // SAFETY: `wc` and the name it points to are valid for the call; a second window of the process finds the class there
        // already, which is no harm
        unsafe { RegisterClassExW(&wc) };
        let mut rect = RECT { left: 0, top: 0, right: width, bottom: height };
        // SAFETY: a valid rectangle
        unsafe { AdjustWindowRectEx(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0) };
        let state = Box::into_raw(Box::new(State {
            hwnd: 0,
            cursor: cursor,
            visible: show,
            width: width,
            height: height,
            down: [false; 256],
            typed: String::new(),
            closed: false,
            resized: false,
            buttons: 0,
            look: false,
            last_x: 0,
            last_y: 0,
            cursor_x: 0,
            cursor_y: 0,
            fullscreen: false,
            full_asked: false,
            saved_rect: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            mouse_dx: 0,
            mouse_dy: 0,
            mouse_wheel: 0,
            wheel_rem: 0,
            captured: false,
            raw: false,
            centre_x: 0,
            centre_y: 0,
            centre_sx: 0,
            centre_sy: 0,
            main_fiber: 0,
            pump_fiber: 0,
            on_pump: false,
            modal: 0,
        }));
        // the self-test only ever runs on a window that is not shown, and on a desktop of its own
        let testing = !show && match std::env::var("FANG_VK_WINTEST") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        if testing && !private_desktop() {
            // SAFETY: the State was made above and no window has it
            drop(unsafe { Box::from_raw(state) });
            return Err("FANG_VK_WINTEST: cannot make a desktop for the test".to_string());
        }
        let full_title = wide(&format!("{} - click to capture the mouse, Esc releases it", title));
        // SAFETY: valid strings; the last argument is the State's address, which WM_NCCREATE hands to the window procedure
        let hwnd = unsafe { CreateWindowExW(0, class.as_ptr(), full_title.as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, rect.right - rect.left, rect.bottom - rect.top, 0, 0, instance, state as usize) };
        if hwnd == 0 {
            // SAFETY: the State was made above and no window has it
            drop(unsafe { Box::from_raw(state) });
            return Err("cannot create a window".to_string());
        }
        start_fibers(state);
        let mut w = Window { state: state, hwnd: hwnd, instance: instance, test: if testing { Some(WinTest::new()) } else { None }, pads: Pads::new() };
        let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a valid window and out pointer
        unsafe { GetClientRect(hwnd, &mut client) };
        {
            let s = w.sm();
            s.hwnd = hwnd;
            // the system may have made the window smaller than asked (a screen that is too small): the real size is the one
            if client.right > 0 && client.bottom > 0 {
                s.width = client.right;
                s.height = client.bottom;
            }
            s.resized = false;
        }
        if show {
            // SAFETY: a valid window
            unsafe { ShowWindow(hwnd, SW_SHOWNORMAL) };
        }
        Ok(w)
    }

    fn s(&self) -> &State {
        // SAFETY: the State lives as long as the Window
        unsafe { &*self.state }
    }

    fn sm(&mut self) -> &mut State {
        // SAFETY: the State lives as long as the Window; the window procedure only runs inside `poll`, `resize` and `drop` (and
        // whatever else on this thread makes Windows send a message), which hold no borrow of it across the call that dispatches.
        // A pump fiber suspended in the window procedure holds no borrow of it either
        unsafe { &mut *self.state }
    }

    // The module handle (HINSTANCE) and window handle (HWND) that a Vulkan Win32 surface is made from.
    pub fn connection(&self) -> usize {
        self.instance
    }

    pub fn id(&self) -> usize {
        self.hwnd
    }

    // The client area's size in pixels as the last WM_SIZE (or the creation) said.
    pub fn size(&self) -> (i32, i32) {
        (self.s().width, self.s().height)
    }

    // True once if the size changed since the last call.
    pub fn take_resized(&mut self) -> bool {
        let s = self.sm();
        let r = s.resized;
        s.resized = false;
        r
    }

    pub fn closed(&self) -> bool {
        self.s().closed
    }

    // The keys that are down, as the FANG key mask.
    pub fn keys(&self) -> u64 {
        let mut m: u64 = 0;
        let s = self.s();
        for c in 0..256 {
            if s.down[c] {
                m |= key_bit(c);
            }
        }
        m
    }

    // What was typed since the last call (typing.rs), key repeats too.
    pub fn take_typed(&mut self) -> String {
        std::mem::take(&mut self.sm().typed)
    }

    // The mouse buttons held (1 left, 2 right, 4 middle).
    pub fn buttons(&self) -> u8 {
        self.s().buttons
    }

    // The latest pointer position in client coordinates, in pixels.
    pub fn cursor(&self) -> (i32, i32) {
        let s = self.s();
        (s.cursor_x, s.cursor_y)
    }

    pub fn fullscreen(&self) -> bool {
        self.s().fullscreen
    }

    // True once if Alt+Enter or F11 asked for full screen to be switched (twice between two calls cancel out). The program does
    // the switch, so that its settings follow.
    pub fn take_fullscreen_toggle(&mut self) -> bool {
        std::mem::replace(&mut self.sm().full_asked, false)
    }

    // Toggles borderless fullscreen covering the nearest monitor. No-op visually on hidden windows.
    pub fn set_fullscreen(&mut self, on: bool) -> Result<(), String> {
        let (cur, visible, hwnd, saved, width, height) = {
            let s = self.s();
            (s.fullscreen, s.visible, s.hwnd, s.saved_rect, s.width, s.height)
        };
        if cur == on {
            return Ok(());
        }
        if !visible {
            self.sm().fullscreen = on;
            return Ok(());
        }
        if on {
            let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // SAFETY: valid window and out pointer
            unsafe { GetWindowRect(hwnd, &mut rect) };
            // SAFETY: valid window
            let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                dwFlags: 0,
            };
            // SAFETY: valid monitor handle and out pointer with cbSize set
            let ok = mon != 0 && unsafe { GetMonitorInfoW(mon, &mut mi) } != 0;
            if !ok {
                return Err("cannot query monitor info for fullscreen".to_string());
            }
            {
                let s = self.sm();
                s.saved_rect = rect;
                s.fullscreen = true;
            }
            // SAFETY: valid window; no borrow of State is held across calls that invoke wndproc
            unsafe {
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE) as isize);
                SetWindowPos(
                    hwnd,
                    0,
                    mi.rcMonitor.left,
                    mi.rcMonitor.top,
                    mi.rcMonitor.right - mi.rcMonitor.left,
                    mi.rcMonitor.bottom - mi.rcMonitor.top,
                    SWP_NOZORDER | SWP_FRAMECHANGED,
                );
            }
        } else {
            self.sm().fullscreen = false;
            // SAFETY: valid window; no borrow of State is held across calls that invoke wndproc
            unsafe {
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE) as isize);
                if saved.right > saved.left && saved.bottom > saved.top {
                    SetWindowPos(hwnd, 0, saved.left, saved.top, saved.right - saved.left, saved.bottom - saved.top, SWP_NOZORDER | SWP_FRAMECHANGED);
                } else {
                    let mut r = RECT { left: 0, top: 0, right: width, bottom: height };
                    AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, 0, 0);
                    SetWindowPos(hwnd, 0, 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED);
                }
            }
        }
        Ok(())
    }

    // The look motion (right button held, or any motion while captured; in window pixels, + right and + down) and the wheel notches
    // (+ away from the user) since the last call; the counts start again from zero.
    pub fn take_mouse(&mut self) -> (i32, i32, i32) {
        let s = self.sm();
        let r = (s.mouse_dx, s.mouse_dy, s.mouse_wheel);
        s.mouse_dx = 0;
        s.mouse_dy = 0;
        s.mouse_wheel = 0;
        r
    }

    // The gamepad, if there is one and this window is the one in front: a pad reports to every program. A window that is not shown
    // (a test run) has none, so a pad on the desk changes no picture; FANG_PAD=1 reads it there too, FANG_PAD=0 nowhere.
    pub fn pad(&mut self) -> Option<Pad> {
        // SAFETY: plain call
        let front = self.s().visible && unsafe { GetForegroundWindow() } == self.hwnd;
        self.pads.read(front)
    }

    // Whether the mouse can be captured at all: not in a window that is never shown.
    pub fn can_capture(&self) -> bool {
        self.s().visible
    }

    pub fn captured(&self) -> bool {
        self.s().captured
    }

    // Captures the mouse (cursor hidden and clipped to the window, relative motion without a button held) or lets it go. Does
    // nothing in a window that is not shown.
    pub fn set_capture(&mut self, on: bool) {
        let s = self.sm();
        if on {
            begin_capture(s);
        } else {
            end_capture(s);
        }
    }

    // Asks for a new client size; the new size is known when WM_SIZE has been handled (inside this call).
    pub fn resize(&mut self, width: i32, height: i32) -> Result<(), String> {
        if width < 1 || height < 1 || width > 32767 || height > 32767 {
            return Err(format!("unsupported window size {}x{}", width, height));
        }
        let mut rect = RECT { left: 0, top: 0, right: width, bottom: height };
        // SAFETY: a valid rectangle
        unsafe { AdjustWindowRectEx(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0) };
        if self.s().fullscreen {
            let s = self.sm();
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            s.saved_rect.right = s.saved_rect.left + w;
            s.saved_rect.bottom = s.saved_rect.top + h;
            return Ok(());
        }
        // SAFETY: a valid window; the WM_SIZE this sends is handled before the call returns
        let ok = unsafe { SetWindowPos(self.hwnd, 0, 0, 0, rect.right - rect.left, rect.bottom - rect.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
        if ok == 0 {
            return Err("resizing the window failed".to_string());
        }
        Ok(())
    }

    // Handles every message that has arrived. While Windows is in its move, size or menu loop this returns at each tick of the
    // timer with the loop suspended, so that the caller can draw.
    pub fn poll(&mut self) -> Result<(), String> {
        let state = self.state;
        if let Some(t) = self.test.as_mut() {
            // SAFETY: the State lives as long as the Window; nothing else refers to it during `step`, which calls nothing that sends
            // a message
            let resize = t.step(unsafe { &mut *state });
            if let Some((w, h)) = resize {
                wintest_resize(self.hwnd, w, h);
            }
        }
        if self.s().pump_fiber == 0 {
            dispatch_messages();
        } else {
            run_pump(state);
        }
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        end_capture(self.sm());
        // closed (or done) in the middle of a drag or a menu: end Windows' loop and let the pump fiber run out of it. The timer is
        // still on, so every switch comes back.
        if self.s().modal != 0 && !std::thread::panicking() {
            // SAFETY: a valid window
            unsafe { SendMessageW(self.hwnd, WM_CANCELMODE, 0, 0) };
            let mut tries = 0;
            while self.s().modal != 0 && tries < 100 {
                run_pump(self.state);
                tries += 1;
            }
        }
        if let Some(t) = self.test.as_ref() {
            t.verdict(self.s().modal == 0);
        }
        if self.s().modal != 0 {
            // SAFETY: a valid window and the timer set on it
            unsafe { KillTimer(self.hwnd, MODAL_TIMER) };
        }
        if self.hwnd != 0 {
            // SAFETY: a valid window, not used again
            unsafe { DestroyWindow(self.hwnd) };
            self.hwnd = 0;
        }
        if self.s().pump_fiber != 0 {
            // SAFETY: the pump fiber is not the running one and is not switched to again; then the thread is a plain thread again
            unsafe {
                DeleteFiber(self.s().pump_fiber);
                ConvertFiberToThread();
            }
        }
        // SAFETY: the State was made by Box::into_raw in `open_shown` and the window that pointed at it is gone
        drop(unsafe { Box::from_raw(self.state) });
    }
}
