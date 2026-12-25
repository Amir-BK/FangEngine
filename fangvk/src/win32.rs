// fangvk::win32 - hand-written bindings for the part of the Windows API (kernel32 and user32) that the Windows window uses
// (window_win.rs): a window class and a window, the message queue, the cursor, the clip rectangle, raw mouse input and DPI
// awareness; fibers, a window timer and a second desktop (for the frames during a move or resize, and their self-test); and the Vulkan Win32 surface (VK_KHR_win32_surface, exported by the loader, vulkan-1.dll). Written from the headers
// (winuser.h, vulkan_win32.h). Only the Windows build compiles this file (lib.rs); the layout check (tools/check-vk-layout.sh) reads
// sys.rs and xcb.rs only and does not cover these declarations.
// Handles are pointers in C and usize here, as the Vulkan dispatchable handles are; a LRESULT or LPARAM is isize, a WPARAM usize.
#![allow(non_snake_case, non_camel_case_types, dead_code)]

pub type HWND = usize;
pub type HINSTANCE = usize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;

pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

// ---- Vulkan -------------------------------------------------------------------------------------------------------------
pub const STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR: u32 = 1000009000;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkWin32SurfaceCreateInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub hinstance: HINSTANCE,
    pub hwnd: HWND,
}

// ---- window styles, messages and other constants ------------------------------------------------------------------------
pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF0000;
pub const WS_POPUP: u32 = 0x80000000;
pub const WS_VISIBLE: u32 = 0x10000000;
pub const CW_USEDEFAULT: i32 = i32::MIN;
pub const SW_SHOWNORMAL: i32 = 1;
pub const PM_REMOVE: u32 = 1;
pub const GWL_STYLE: i32 = -16;
pub const GWLP_USERDATA: i32 = -21;
pub const IDC_ARROW: usize = 32512;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const HTCLIENT: u32 = 1;
pub const SIZE_MINIMIZED: usize = 1;
pub const WA_INACTIVE: usize = 0;
pub const RIDEV_REMOVE: u32 = 0x00000001;
pub const RID_INPUT: u32 = 0x10000003;
pub const RIM_TYPEMOUSE: u32 = 0;
pub const MOUSE_MOVE_ABSOLUTE: u16 = 1;
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_NCCREATE: u32 = 0x0081;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_INPUT: u32 = 0x00FF;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_CANCELMODE: u32 = 0x001F;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_ENTERMENULOOP: u32 = 0x0211;
pub const WM_EXITMENULOOP: u32 = 0x0212;
pub const WM_ENTERSIZEMOVE: u32 = 0x0231;
pub const WM_EXITSIZEMOVE: u32 = 0x0232;
// the low four bits say the mouse form, which drags from where the cursor is (the plain SC_MOVE and SC_SIZE are the keyboard's)
pub const SC_SIZE_BOTTOMRIGHT: usize = 0xF000 + 8;
pub const SC_MOVE_MOUSE: usize = 0xF010 + 2;
pub const SC_KEYMENU: usize = 0xF100;

pub const FIBER_FLAG_FLOAT_SWITCH: u32 = 1;
pub const GENERIC_ALL: u32 = 0x10000000;

pub type FIBER_ROUTINE = unsafe extern "system" fn(*mut u8);

// virtual-key codes the window maps to the FANG key mask
pub const VK_BACK: usize = 0x08;
pub const VK_TAB: usize = 0x09;
pub const VK_RETURN: usize = 0x0D;
pub const VK_SHIFT: usize = 0x10;
pub const VK_CONTROL: usize = 0x11;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_SPACE: usize = 0x20;
pub const VK_PRIOR: usize = 0x21;
pub const VK_NEXT: usize = 0x22;
pub const VK_LEFT: usize = 0x25;
pub const VK_UP: usize = 0x26;
pub const VK_RIGHT: usize = 0x27;
pub const VK_DOWN: usize = 0x28;
pub const VK_LSHIFT: usize = 0xA0;
pub const VK_RSHIFT: usize = 0xA1;
pub const VK_LCONTROL: usize = 0xA2;
pub const VK_RCONTROL: usize = 0xA3;
pub const VK_OEM_PLUS: usize = 0xBB; // the = key
pub const VK_OEM_COMMA: usize = 0xBC;
pub const VK_OEM_MINUS: usize = 0xBD;
pub const VK_OEM_PERIOD: usize = 0xBE;
pub const VK_OEM_4: usize = 0xDB; // [
pub const VK_OEM_6: usize = 0xDD; // ]

// ---- structs ------------------------------------------------------------------------------------------------------------
#[repr(C)]
#[derive(Clone, Copy)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub lPrivate: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: usize,
    pub hCursor: usize,
    pub hbrBackground: usize,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RAWINPUTDEVICE {
    pub usUsagePage: u16,
    pub usUsage: u16,
    pub dwFlags: u32,
    pub hwndTarget: HWND,
}

// The byte offsets in a RAWINPUT of a mouse event (x64): the header is 24 bytes (dwType, dwSize, hDevice, wParam), then the RAWMOUSE
// (usFlags at 24, lLastX at 36, lLastY at 40).
pub const RAWINPUT_HEADER_SIZE: u32 = 24;
pub const RAWINPUT_FLAGS_OFFSET: usize = 24;
pub const RAWINPUT_LASTX_OFFSET: usize = 36;
pub const RAWINPUT_LASTY_OFFSET: usize = 40;

// ---- functions ----------------------------------------------------------------------------------------------------------
#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub fn LoadLibraryW(name: *const u16) -> HINSTANCE;
    // how busy the machine is (load.rs); a FILETIME is a u64 here
    pub fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    pub fn GetCurrentProcess() -> usize;
    pub fn GetProcessTimes(process: usize, made: *mut u64, gone: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    pub fn GetProcAddress(module: HINSTANCE, name: *const u8) -> usize;
    // fibers (a fiber is a usize here, as the handles are)
    pub fn IsThreadAFiber() -> i32;
    pub fn ConvertThreadToFiberEx(param: *mut u8, flags: u32) -> usize;
    pub fn ConvertFiberToThread() -> i32;
    pub fn CreateFiberEx(stack_commit: usize, stack_reserve: usize, flags: u32, start: FIBER_ROUTINE, param: *mut u8) -> usize;
    pub fn SwitchToFiber(fiber: usize);
    pub fn DeleteFiber(fiber: usize);
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassExW(class: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex_style: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, width: i32, height: i32, parent: HWND, menu: usize, instance: HINSTANCE, param: usize) -> HWND;
    pub fn DestroyWindow(hwnd: HWND) -> i32;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn PeekMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32, remove: u32) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub fn GetForegroundWindow() -> HWND;
    pub fn SetWindowTextW(hwnd: HWND, title: *const u16) -> i32;
    pub fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, ex_style: u32) -> i32;
    pub fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub fn MonitorFromWindow(hwnd: HWND, flags: u32) -> usize;
    pub fn GetMonitorInfoW(monitor: usize, info: *mut MONITORINFO) -> i32;
    pub fn ClientToScreen(hwnd: HWND, point: *mut POINT) -> i32;
    pub fn ClipCursor(rect: *const RECT) -> i32;
    pub fn SetCursorPos(x: i32, y: i32) -> i32;
    pub fn SetCursor(cursor: usize) -> usize;
    pub fn LoadCursorW(instance: HINSTANCE, name: usize) -> usize;
    pub fn SetCapture(hwnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> i32;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    pub fn RegisterRawInputDevices(devices: *const RAWINPUTDEVICE, count: u32, size: u32) -> i32;
    pub fn GetRawInputData(raw: usize, command: u32, data: *mut u8, size: *mut u32, header_size: u32) -> u32;
    pub fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    pub fn SetTimer(hwnd: HWND, id: usize, elapse_ms: u32, proc_: usize) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> i32;
    pub fn PostMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> i32;
    pub fn SendMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn CreateDesktopW(name: *const u16, device: *const u16, devmode: *const u8, flags: u32, access: u32, security: *const u8) -> usize;
    pub fn SetThreadDesktop(desktop: usize) -> i32;
    pub fn SetKeyboardState(state: *const u8) -> i32; // the calling thread's idea of the keys, nothing outside it
}

// ---- the Vulkan loader (vulkan-1.dll; the build script links an import library made from the names in sys.rs and here) -----
unsafe extern "C" {
    pub fn vkCreateWin32SurfaceKHR(instance: usize, info: *const VkWin32SurfaceCreateInfoKHR, alloc: *const u8, out: *mut u64) -> i32;
}
