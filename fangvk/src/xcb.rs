// fangvk::xcb - hand-written bindings for the part of libxcb (libxcb.so.1) that the window uses: connecting, creating and mapping
// a window, one property, atoms, events, and a resize request. Written from the headers (xcb/xcb.h, xcb/xproto.h) and checked
// against them by tools/check-vk-layout.sh, like sys.rs. Rules for that check:
//   - a struct is `pub struct xcb_name_t` (the C name); its fields carry the C member names (a trailing `_` stands for a C
//     keyword: `type_` is `type`);
//   - a constant is `pub const XCB_NAME: ... = value;` with exactly the C macro or enumerator's name (`// no-c` exempts one).
// Connections are pointers in C and usize here, as the dispatchable Vulkan handles are.
#![allow(non_snake_case, non_camel_case_types, dead_code)]

pub type xcb_connection_t = usize;
pub type xcb_window_t = u32;
pub type xcb_atom_t = u32;

// ---- constants -----------------------------------------------------------------------------------------------------
pub const XCB_COPY_FROM_PARENT: u32 = 0;
pub const XCB_WINDOW_CLASS_INPUT_OUTPUT: u32 = 1;
pub const XCB_CW_EVENT_MASK: u32 = 2048;
pub const XCB_CONFIG_WINDOW_WIDTH: u32 = 4;
pub const XCB_CONFIG_WINDOW_HEIGHT: u32 = 8;
pub const XCB_PROP_MODE_REPLACE: u32 = 0;
pub const XCB_ATOM_ATOM: u32 = 4;
pub const XCB_ATOM_STRING: u32 = 31;
pub const XCB_ATOM_WM_NAME: u32 = 39;

pub const XCB_EVENT_MASK_KEY_PRESS: u32 = 1;
pub const XCB_EVENT_MASK_KEY_RELEASE: u32 = 2;
pub const XCB_EVENT_MASK_BUTTON_PRESS: u32 = 4;
pub const XCB_EVENT_MASK_BUTTON_RELEASE: u32 = 8;
pub const XCB_EVENT_MASK_POINTER_MOTION: u32 = 64;
pub const XCB_EVENT_MASK_BUTTON_MOTION: u32 = 8192;
pub const XCB_EVENT_MASK_EXPOSURE: u32 = 32768;
pub const XCB_EVENT_MASK_STRUCTURE_NOTIFY: u32 = 131072;
pub const XCB_EVENT_MASK_SUBSTRUCTURE_NOTIFY: u32 = 524288;
pub const XCB_EVENT_MASK_SUBSTRUCTURE_REDIRECT: u32 = 1048576;
pub const XCB_EVENT_MASK_FOCUS_CHANGE: u32 = 2097152;

// event codes (the low seven bits of a generic event's response_type)
pub const XCB_KEY_PRESS: u32 = 2;
pub const XCB_KEY_RELEASE: u32 = 3;
pub const XCB_BUTTON_PRESS: u32 = 4;
pub const XCB_BUTTON_RELEASE: u32 = 5;
pub const XCB_MOTION_NOTIFY: u32 = 6;
pub const XCB_FOCUS_OUT: u32 = 10;
pub const XCB_EXPOSE: u32 = 12;
pub const XCB_DESTROY_NOTIFY: u32 = 17;
pub const XCB_CONFIGURE_NOTIFY: u32 = 22;
pub const XCB_CLIENT_MESSAGE: u32 = 33;

// ---- structs -------------------------------------------------------------------------------------------------------
#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_void_cookie_t {
    pub sequence: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_intern_atom_cookie_t {
    pub sequence: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_generic_event_t {
    pub response_type: u8,
    pub pad0: u8,
    pub sequence: u16,
    pub pad: [u32; 7],
    pub full_sequence: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_generic_error_t {
    pub response_type: u8,
    pub error_code: u8,
    pub sequence: u16,
    pub resource_id: u32,
    pub minor_code: u16,
    pub major_code: u8,
    pub pad0: u8,
    pub pad: [u32; 5],
    pub full_sequence: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_key_press_event_t {
    pub response_type: u8,
    pub detail: u8,
    pub sequence: u16,
    pub time: u32,
    pub root: u32,
    pub event: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub event_x: i16,
    pub event_y: i16,
    pub state: u16,
    pub same_screen: u8,
    pub pad0: u8,
}

// xcb_button_release_event_t is the same struct in C (a typedef); the button is in `detail`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_button_press_event_t {
    pub response_type: u8,
    pub detail: u8,
    pub sequence: u16,
    pub time: u32,
    pub root: u32,
    pub event: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub event_x: i16,
    pub event_y: i16,
    pub state: u16,
    pub same_screen: u8,
    pub pad0: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_motion_notify_event_t {
    pub response_type: u8,
    pub detail: u8,
    pub sequence: u16,
    pub time: u32,
    pub root: u32,
    pub event: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub event_x: i16,
    pub event_y: i16,
    pub state: u16,
    pub same_screen: u8,
    pub pad0: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_configure_notify_event_t {
    pub response_type: u8,
    pub pad0: u8,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
    pub above_sibling: u32,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub override_redirect: u8,
    pub pad1: u8,
}

// `data` is a union in C (20 bytes as bytes, shorts or longs); the five 32-bit words are what is read
#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_client_message_event_t {
    pub response_type: u8,
    pub format: u8,
    pub sequence: u16,
    pub window: u32,
    pub type_: u32,
    pub data: [u32; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_intern_atom_reply_t {
    pub response_type: u8,
    pub pad0: u8,
    pub sequence: u16,
    pub length: u32,
    pub atom: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_screen_t {
    pub root: u32,
    pub default_colormap: u32,
    pub white_pixel: u32,
    pub black_pixel: u32,
    pub current_input_masks: u32,
    pub width_in_pixels: u16,
    pub height_in_pixels: u16,
    pub width_in_millimeters: u16,
    pub height_in_millimeters: u16,
    pub min_installed_maps: u16,
    pub max_installed_maps: u16,
    pub root_visual: u32,
    pub backing_stores: u8,
    pub save_unders: u8,
    pub root_depth: u8,
    pub allowed_depths_len: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xcb_screen_iterator_t {
    pub data: *mut xcb_screen_t,
    pub rem: i32,
    pub index: i32,
}

// ---- functions -----------------------------------------------------------------------------------------------------
unsafe extern "C" {
    // libc's, for the malloc'd replies and events that xcb hands over
    pub fn free(p: *mut std::ffi::c_void);

    pub fn xcb_connect(display: *const u8, screen: *mut i32) -> xcb_connection_t;
    pub fn xcb_connection_has_error(c: xcb_connection_t) -> i32;
    pub fn xcb_disconnect(c: xcb_connection_t);
    pub fn xcb_get_setup(c: xcb_connection_t) -> *const u8; // a const xcb_setup_t *, only passed on
    pub fn xcb_setup_roots_iterator(setup: *const u8) -> xcb_screen_iterator_t;
    pub fn xcb_screen_next(it: *mut xcb_screen_iterator_t);
    pub fn xcb_generate_id(c: xcb_connection_t) -> u32;
    pub fn xcb_flush(c: xcb_connection_t) -> i32;

    pub fn xcb_create_window_checked(
        c: xcb_connection_t,
        depth: u8,
        wid: u32,
        parent: u32,
        x: i16,
        y: i16,
        width: u16,
        height: u16,
        border_width: u16,
        class: u16,
        visual: u32,
        value_mask: u32,
        value_list: *const u32,
    ) -> xcb_void_cookie_t;
    pub fn xcb_map_window_checked(c: xcb_connection_t, window: u32) -> xcb_void_cookie_t;
    pub fn xcb_destroy_window(c: xcb_connection_t, window: u32) -> xcb_void_cookie_t;
    pub fn xcb_configure_window_checked(c: xcb_connection_t, window: u32, value_mask: u16, value_list: *const u32) -> xcb_void_cookie_t;
    pub fn xcb_change_property_checked(c: xcb_connection_t, mode: u8, window: u32, property: u32, type_: u32, format: u8, data_len: u32, data: *const u8) -> xcb_void_cookie_t;
    pub fn xcb_request_check(c: xcb_connection_t, cookie: xcb_void_cookie_t) -> *mut xcb_generic_error_t;

    pub fn xcb_intern_atom(c: xcb_connection_t, only_if_exists: u8, name_len: u16, name: *const u8) -> xcb_intern_atom_cookie_t;
    pub fn xcb_intern_atom_reply(c: xcb_connection_t, cookie: xcb_intern_atom_cookie_t, e: *mut *mut xcb_generic_error_t) -> *mut xcb_intern_atom_reply_t;

    pub fn xcb_poll_for_event(c: xcb_connection_t) -> *mut xcb_generic_event_t;
    pub fn xcb_send_event(c: xcb_connection_t, propagate: u8, destination: xcb_window_t, event_mask: u32, event: *const u8) -> xcb_void_cookie_t;
}
