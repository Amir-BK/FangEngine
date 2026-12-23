// fangvk::window - a window on an X server (through xcb) that a Vulkan swapchain can present to, and the keyboard and mouse as the
// FANG input. Events are polled, not waited for: the frame loop calls `poll` once a frame.
//
// The key mask is the bridge's (bridge/index.html, the table in fang::host and bridge/README.md): bits 0..7 are left, right, up,
// down, thrust, fire, restart, brake, bits 8..12 are C, Q, E, view distance down, view distance up, bit 13 is O (onslaught), bit 14
// is T (organic towns), bits 16..29 are the keys of protocol v2 (F G R V B 1 2 3 4 Tab PageUp PageDown comma period), bit 30 is Ctrl (either one). Bit 15 is
// Escape, which the bridge does not have; it only asks the program to end.
//
// Mouse: pointer motion is reported as relative look while the RIGHT button is held (deltas between successive motion events; no
// warp or grab is needed, and X keeps sending motion to the window while the button is down even when the pointer leaves it). The
// buttons (left, right, middle) are always reported, and the wheel (X buttons 4 and 5) counts notches. `take_mouse` returns what
// has accumulated since the last call.
//
// A window can be closed by the window manager (WM_DELETE_WINDOW arrives as a client message) or by Escape; either sets `closed`.
// Auto-repeat: the X server sends a release and a press with the same time stamp for every repeat, so a release is held back
// until the next poll and dropped if the matching press follows.

use crate::typing;
use crate::xcb::*;
use fang::host::*;

// (KEY_ESCAPE, bit 15, comes from fang::host with the rest of the table.)

// X keycodes are Linux evdev codes plus 8. The mask bit a key sets (0 for a key that is not used).
fn key_bit(code: u8) -> u64 {
    match code {
        9 => KEY_ESCAPE,
        // left / right / up / down: arrows and A D W S
        113 => KEY_LEFT,
        114 => KEY_RIGHT,
        38 => KEY_LEFT | KEY_A,
        40 => KEY_RIGHT | KEY_D,
        111 | 25 => KEY_UP,
        116 | 39 => KEY_DOWN,
        // thrust: either shift
        50 | 62 => KEY_THRUST,
        // fire: space
        65 => KEY_FIRE,
        // restart: enter, keypad enter
        36 | 104 => KEY_RESTART,
        // Ctrl (either one): throttle down aboard an aircraft
        37 | 105 => KEY_CTRL,
        // brake: X
        53 => KEY_BRAKE,
        // C, Q, E
        54 => KEY_C,
        24 => KEY_Q,
        26 => KEY_E,
        // view distance down: minus, [   up: equals, ]
        20 | 34 => KEY_LESS,
        21 | 35 => KEY_MORE,
        // O: the onslaught mode
        32 => KEY_O,
        // T: organic towns on / off
        28 => KEY_T,
        // protocol v2: F, G, R, V, B; the number keys 1 to 4; Tab, PageUp, PageDown; comma, period
        41 => KEY_F,
        42 => KEY_G,
        27 => KEY_R,
        55 => KEY_V,
        56 => KEY_B,
        10 => KEY_1,
        11 => KEY_2,
        12 => KEY_3,
        13 => KEY_4,
        // I, 5 to 9, M
        31 => KEY_I,
        14 => KEY_5,
        15 => KEY_6,
        16 => KEY_7,
        17 => KEY_8,
        18 => KEY_9,
        58 => KEY_M,
        68 => KEY_F2,
        64 | 108 => KEY_ALT, // either Alt
        52 => KEY_Z,
        23 => KEY_TAB,
        112 => KEY_PAGE_UP,
        117 => KEY_PAGE_DOWN,
        59 => KEY_COMMA,
        60 => KEY_PERIOD,
        _ => 0,
    }
}

pub struct Window {
    conn: xcb_connection_t,
    id: u32,
    root: u32,
    mapped: bool,
    fullscreen: bool,
    protocols: u32,
    delete: u32,
    width: i32,
    height: i32,
    down: [bool; 256],
    typed: String, // what the keys typed since take_typed
    pending: Option<(u8, u32)>, // a release (keycode, time) that may be half of an auto-repeat
    pending_age: u32,
    closed: bool,
    resized: bool,
    buttons: u8,             // mouse buttons held: 1 left, 2 right, 4 middle
    look: bool,              // the right button is down: motion is look
    last_x: i32,             // where the last motion event of a look was
    last_y: i32,
    cursor_x: i32,           // latest pointer position inside the window
    cursor_y: i32,
    mouse_dx: i32,           // look motion since take_mouse, in window pixels
    mouse_dy: i32,
    mouse_wheel: i32,        // wheel notches since take_mouse
}

// What went wrong with a request, from the error xcb returns (null when it went well).
fn check(what: &str, e: *mut xcb_generic_error_t) -> Result<(), String> {
    if e.is_null() {
        return Ok(());
    }
    // SAFETY: a non-null error is a malloc'd xcb_generic_error_t that we own
    let code = unsafe { (*e).error_code };
    // SAFETY: freeing what xcb malloc'd, once
    unsafe { free(e as *mut std::ffi::c_void) };
    Err(format!("{} failed (X error code {})", what, code))
}

impl Window {
    // Opens a window of `width` x `height` pixels and maps it. Needs DISPLAY (or the X server's address in it).
    pub fn open(title: &str, width: i32, height: i32) -> Result<Window, String> {
        Window::open_mapped(title, width, height, true)
    }

    // The same, for test runs that must not put anything on the user's desktop: the window is created (so the surface, the
    // swapchain, the presents and the events work as they do for a visible one) but never mapped.
    pub fn open_unmapped(title: &str, width: i32, height: i32) -> Result<Window, String> {
        Window::open_mapped(title, width, height, false)
    }

    fn open_mapped(title: &str, width: i32, height: i32, map: bool) -> Result<Window, String> {
        if width < 1 || height < 1 || width > 32767 || height > 32767 {
            return Err(format!("unsupported window size {}x{}", width, height));
        }
        match std::env::var("DISPLAY") {
            Ok(v) => {
                if v.is_empty() {
                    return Err("DISPLAY is empty: there is no X server to open a window on".to_string());
                }
            }
            Err(_) => return Err("DISPLAY is not set: there is no X server to open a window on".to_string()),
        }
        let mut screen_num: i32 = 0;
        // SAFETY: a null name means DISPLAY; screen_num is a valid out pointer
        let conn = unsafe { xcb_connect(std::ptr::null(), &mut screen_num) };
        // SAFETY: xcb_connect always returns a connection object (an error one on failure)
        let bad = conn == 0 || unsafe { xcb_connection_has_error(conn) } != 0;
        if bad {
            if conn != 0 {
                // SAFETY: the connection exists and is not used again
                unsafe { xcb_disconnect(conn) };
            }
            return Err("cannot connect to the X server named by DISPLAY".to_string());
        }
        // from here on a Window owns the connection, and dropping it (on an error return too) closes it
        let mut w = Window { conn: conn, id: 0, root: 0, mapped: map, fullscreen: false, protocols: 0, delete: 0, width: width, height: height, down: [false; 256], typed: String::new(), pending: None, pending_age: 0, closed: false, resized: false, buttons: 0, look: false, last_x: 0, last_y: 0, cursor_x: 0, cursor_y: 0, mouse_dx: 0, mouse_dy: 0, mouse_wheel: 0 };
        // SAFETY: the connection is valid; the setup it returns lives as long as it does
        let setup = unsafe { xcb_get_setup(conn) };
        // SAFETY: `setup` is that setup
        let mut it = unsafe { xcb_setup_roots_iterator(setup) };
        let mut i = 0;
        while i < screen_num && it.rem > 1 {
            // SAFETY: `it` is a valid iterator with a screen after the current one
            unsafe { xcb_screen_next(&mut it) };
            i += 1;
        }
        if it.rem < 1 || it.data.is_null() {
            return Err("the X server has no screen".to_string());
        }
        // SAFETY: `data` points at a screen of the setup
        let screen = unsafe { *it.data };
        // SAFETY: valid connection
        let id = unsafe { xcb_generate_id(conn) };
        let events: [u32; 1] = [XCB_EVENT_MASK_KEY_PRESS | XCB_EVENT_MASK_KEY_RELEASE | XCB_EVENT_MASK_BUTTON_PRESS | XCB_EVENT_MASK_BUTTON_RELEASE | XCB_EVENT_MASK_POINTER_MOTION | XCB_EVENT_MASK_BUTTON_MOTION | XCB_EVENT_MASK_EXPOSURE | XCB_EVENT_MASK_STRUCTURE_NOTIFY | XCB_EVENT_MASK_FOCUS_CHANGE];
        // SAFETY: valid connection, a fresh id, the root window and visual of the screen; `events` has the one value the mask names
        let cookie = unsafe {
            xcb_create_window_checked(
                conn,
                XCB_COPY_FROM_PARENT as u8,
                id,
                screen.root,
                0,
                0,
                width as u16,
                height as u16,
                0,
                XCB_WINDOW_CLASS_INPUT_OUTPUT as u16,
                screen.root_visual,
                XCB_CW_EVENT_MASK,
                events.as_ptr(),
            )
        };
        // SAFETY: the cookie is from this connection
        let e = unsafe { xcb_request_check(conn, cookie) };
        check("creating the window", e)?;
        w.id = id;
        w.root = screen.root;
        w.set_title(title)?;
        w.protocols = w.atom("WM_PROTOCOLS")?;
        w.delete = w.atom("WM_DELETE_WINDOW")?;
        let del: [u32; 1] = [w.delete];
        // SAFETY: valid connection and window; one 32-bit atom of data
        let cookie = unsafe { xcb_change_property_checked(conn, XCB_PROP_MODE_REPLACE as u8, id, w.protocols, XCB_ATOM_ATOM, 32, 1, del.as_ptr() as *const u8) };
        // SAFETY: the cookie is from this connection
        let e = unsafe { xcb_request_check(conn, cookie) };
        check("setting WM_PROTOCOLS", e)?;
        if map {
            // SAFETY: valid connection and window
            let cookie = unsafe { xcb_map_window_checked(conn, id) };
            // SAFETY: the cookie is from this connection
            let e = unsafe { xcb_request_check(conn, cookie) };
            check("mapping the window", e)?;
        }
        // SAFETY: valid connection
        unsafe { xcb_flush(conn) };
        Ok(w)
    }

    fn set_title(&mut self, title: &str) -> Result<(), String> {
        let bytes = title.as_bytes();
        // SAFETY: valid connection and window; `bytes` holds `len` bytes of 8-bit data
        let cookie = unsafe { xcb_change_property_checked(self.conn, XCB_PROP_MODE_REPLACE as u8, self.id, XCB_ATOM_WM_NAME, XCB_ATOM_STRING, 8, bytes.len() as u32, bytes.as_ptr()) };
        // SAFETY: the cookie is from this connection
        let e = unsafe { xcb_request_check(self.conn, cookie) };
        check("setting the window title", e)
    }

    // The atom of a name (created if the server does not have it yet).
    fn atom(&mut self, name: &str) -> Result<u32, String> {
        let bytes = name.as_bytes();
        // SAFETY: valid connection; `bytes` holds `len` bytes
        let cookie = unsafe { xcb_intern_atom(self.conn, 0, bytes.len() as u16, bytes.as_ptr()) };
        let mut err: *mut xcb_generic_error_t = std::ptr::null_mut();
        // SAFETY: the cookie is from this connection; `err` is a valid out pointer
        let reply = unsafe { xcb_intern_atom_reply(self.conn, cookie, &mut err) };
        if reply.is_null() {
            check(&format!("interning {}", name), err)?;
            return Err(format!("interning {} failed", name));
        }
        // SAFETY: a non-null reply is a malloc'd xcb_intern_atom_reply_t that we own
        let atom = unsafe { (*reply).atom };
        // SAFETY: freeing what xcb malloc'd, once
        unsafe { free(reply as *mut std::ffi::c_void) };
        Ok(atom)
    }

    // The connection and window ids that a Vulkan xcb surface is made from.
    pub fn connection(&self) -> usize {
        self.conn
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    // The window's size as the last ConfigureNotify (or the creation) said.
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
        self.closed
    }

    // No gamepad here yet: only the Windows window reads one (pad_win.rs).
    pub fn pad(&mut self) -> Option<fang::pad::Pad> {
        None
    }

    // Mouse capture (cursor hidden, relative motion without a button) exists in the Windows window only; here the mouse is look-while-
    // right-button-held as ever (see "Pointer findings" in README.md), so these do nothing.
    pub fn can_capture(&self) -> bool {
        false
    }

    pub fn captured(&self) -> bool {
        false
    }

    pub fn set_capture(&mut self, _on: bool) {}

    // The keys that are down, as the FANG key mask.
    pub fn keys(&self) -> u64 {
        let mut m: u64 = 0;
        for c in 0..256 {
            if self.down[c] {
                m |= key_bit(c as u8);
            }
        }
        m
    }

    // What was typed since the last call (typing.rs), key repeats too.
    pub fn take_typed(&mut self) -> String {
        std::mem::take(&mut self.typed)
    }

    // The mouse buttons held (1 left, 2 right, 4 middle).
    pub fn buttons(&self) -> u8 {
        self.buttons
    }

    // The latest pointer position inside the window, in pixels.
    pub fn cursor(&self) -> (i32, i32) {
        (self.cursor_x, self.cursor_y)
    }

    // No full screen key here (window_win.rs has Alt+Enter and F11).
    pub fn take_fullscreen_toggle(&mut self) -> bool {
        false
    }

    pub fn fullscreen(&self) -> bool {
        self.fullscreen
    }

    // Requests borderless fullscreen via EWMH (_NET_WM_STATE_FULLSCREEN). No-op for headless windows.
    pub fn set_fullscreen(&mut self, on: bool) -> Result<(), String> {
        if self.fullscreen == on {
            return Ok(());
        }
        self.fullscreen = on;
        if !self.mapped {
            return Ok(());
        }
        let state_atom = self.atom("_NET_WM_STATE")?;
        let fs_atom = self.atom("_NET_WM_STATE_FULLSCREEN")?;
        let ev = xcb_client_message_event_t {
            response_type: XCB_CLIENT_MESSAGE as u8,
            format: 32,
            sequence: 0,
            window: self.id,
            type_: state_atom,
            data: [if on { 1 } else { 0 }, fs_atom, 0, 1, 0],
        };
        // SAFETY: valid connection and root window; `ev` is a 32-byte xcb_client_message_event_t
        unsafe {
            xcb_send_event(self.conn, 0, self.root, XCB_EVENT_MASK_SUBSTRUCTURE_REDIRECT | XCB_EVENT_MASK_SUBSTRUCTURE_NOTIFY, &ev as *const xcb_client_message_event_t as *const u8);
            xcb_flush(self.conn);
        }
        Ok(())
    }

    // The look motion (right button held, in window pixels, + right and + down) and the wheel notches (+ away from the user) since
    // the last call; the counts start again from zero.
    pub fn take_mouse(&mut self) -> (i32, i32, i32) {
        let r = (self.mouse_dx, self.mouse_dy, self.mouse_wheel);
        self.mouse_dx = 0;
        self.mouse_dy = 0;
        self.mouse_wheel = 0;
        r
    }

    // Asks the window manager for a new size; the new size is known when the ConfigureNotify arrives.
    pub fn resize(&mut self, width: i32, height: i32) -> Result<(), String> {
        if width < 1 || height < 1 || width > 32767 || height > 32767 {
            return Err(format!("unsupported window size {}x{}", width, height));
        }
        let vals: [u32; 2] = [width as u32, height as u32];
        // SAFETY: valid connection and window; two values for the width and height bits of the mask
        let cookie = unsafe { xcb_configure_window_checked(self.conn, self.id, (XCB_CONFIG_WINDOW_WIDTH | XCB_CONFIG_WINDOW_HEIGHT) as u16, vals.as_ptr()) };
        // SAFETY: the cookie is from this connection
        let e = unsafe { xcb_request_check(self.conn, cookie) };
        check("resizing the window", e)?;
        // SAFETY: valid connection
        unsafe { xcb_flush(self.conn) };
        Ok(())
    }

    fn apply_release(&mut self) {
        if let Some((code, _t)) = self.pending {
            self.down[code as usize] = false;
        }
        self.pending = None;
    }

    // Handles every event that has arrived. Errors: the connection broke, or the server reported an error for a request.
    pub fn poll(&mut self) -> Result<(), String> {
        loop {
            // SAFETY: valid connection
            let ev = unsafe { xcb_poll_for_event(self.conn) };
            if ev.is_null() {
                break;
            }
            // SAFETY: a non-null event is a malloc'd 32-byte event whose first byte is the type
            let kind = (unsafe { (*ev).response_type } & 0x7f) as u32;
            let mut error_code: i32 = -1;
            if unsafe { (*ev).response_type } == 0 {
                // SAFETY: an event of type 0 is an error, and that is a xcb_generic_error_t
                error_code = unsafe { (*(ev as *const xcb_generic_error_t)).error_code } as i32;
            } else if kind == XCB_KEY_PRESS || kind == XCB_KEY_RELEASE {
                // SAFETY: of these types the event is a xcb_key_press_event_t (a key release has the same layout)
                let k = unsafe { *(ev as *const xcb_key_press_event_t) };
                let code = k.detail;
                if kind == XCB_KEY_RELEASE {
                    self.apply_release();
                    self.pending = Some((code, k.time));
                    self.pending_age = 0;
                } else {
                    let repeat = match self.pending {
                        Some((c, t)) => c == code && t == k.time,
                        None => false,
                    };
                    if repeat {
                        self.pending = None;
                    } else {
                        self.apply_release();
                    }
                    self.down[code as usize] = true;
                    let shift = self.down[50] || self.down[62];
                    let c = match code {
                        111 => Some(typing::UP),
                        116 => Some(typing::DOWN),
                        104 => Some(typing::ENTER),
                        _ => typing::typed((code as usize).saturating_sub(8), shift),
                    };
                    if let Some(c) = c {
                        let again = repeat && (c == typing::CONSOLE || c == typing::REPORT); // held, it would open and close the console
                        if self.typed.len() < typing::MAX_TYPED && !self.down[37] && !self.down[105] && !again {
                            self.typed.push(c);
                        }
                    }
                }
            } else if kind == XCB_BUTTON_PRESS || kind == XCB_BUTTON_RELEASE {
                // SAFETY: of these types the event is a xcb_button_press_event_t (a release has the same layout)
                let b = unsafe { *(ev as *const xcb_button_press_event_t) };
                self.cursor_x = b.event_x as i32;
                self.cursor_y = b.event_y as i32;
                let down = kind == XCB_BUTTON_PRESS;
                // X buttons: 1 left, 2 middle, 3 right, 4 and 5 the wheel (up, down)
                if b.detail == 1 || b.detail == 2 || b.detail == 3 {
                    let bit: u8 = if b.detail == 1 {
                        BUTTON_LEFT
                    } else if b.detail == 3 {
                        BUTTON_RIGHT
                    } else {
                        BUTTON_MIDDLE
                    };
                    if down {
                        self.buttons |= bit;
                    } else {
                        self.buttons &= !bit;
                    }
                    if b.detail == 3 {
                        self.look = down;
                        self.last_x = b.event_x as i32;
                        self.last_y = b.event_y as i32;
                    }
                } else if down && b.detail == 4 {
                    self.mouse_wheel += 1;
                } else if down && b.detail == 5 {
                    self.mouse_wheel -= 1;
                }
            } else if kind == XCB_MOTION_NOTIFY {
                // SAFETY: of this type the event is a xcb_motion_notify_event_t (the layout of a key press event)
                let m = unsafe { *(ev as *const xcb_motion_notify_event_t) };
                self.cursor_x = m.event_x as i32;
                self.cursor_y = m.event_y as i32;
                if self.look {
                    self.mouse_dx += (m.event_x as i32) - self.last_x;
                    self.mouse_dy += (m.event_y as i32) - self.last_y;
                    self.last_x = m.event_x as i32;
                    self.last_y = m.event_y as i32;
                }
            } else {
                self.apply_release();
                if kind == XCB_CONFIGURE_NOTIFY {
                    // SAFETY: of this type the event is a xcb_configure_notify_event_t
                    let c = unsafe { *(ev as *const xcb_configure_notify_event_t) };
                    if (c.width as i32) != self.width || (c.height as i32) != self.height {
                        self.width = c.width as i32;
                        self.height = c.height as i32;
                        self.resized = true;
                    }
                } else if kind == XCB_CLIENT_MESSAGE {
                    // SAFETY: of this type the event is a xcb_client_message_event_t
                    let m = unsafe { *(ev as *const xcb_client_message_event_t) };
                    if m.type_ == self.protocols && m.format == 32 && m.data[0] == self.delete {
                        self.closed = true;
                    }
                } else if kind == XCB_DESTROY_NOTIFY {
                    self.closed = true;
                } else if kind == XCB_FOCUS_OUT {
                    // keys released while another window had the focus never report their release
                    for c in 0..256 {
                        self.down[c] = false;
                    }
                    self.buttons = 0;
                    self.look = false;
                }
            }
            // SAFETY: freeing what xcb malloc'd, once
            unsafe { free(ev as *mut std::ffi::c_void) };
            if error_code >= 0 {
                return Err(format!("the X server reported an error (code {})", error_code));
            }
        }
        // a release that no press followed in this poll is real after one more poll
        if self.pending.is_some() {
            if self.pending_age >= 1 {
                self.apply_release();
            } else {
                self.pending_age += 1;
            }
        }
        // SAFETY: valid connection
        if unsafe { xcb_connection_has_error(self.conn) } != 0 {
            return Err("the connection to the X server broke".to_string());
        }
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if self.conn != 0 {
            if self.id != 0 {
                // SAFETY: valid connection and window, not used again
                unsafe { xcb_destroy_window(self.conn, self.id) };
                // SAFETY: valid connection
                unsafe { xcb_flush(self.conn) };
            }
            // SAFETY: the connection is not used again
            unsafe { xcb_disconnect(self.conn) };
            self.conn = 0;
        }
    }
}
