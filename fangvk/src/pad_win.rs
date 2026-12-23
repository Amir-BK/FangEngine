// fangvk::pad_win - the gamepads of Windows, through XInput: Xbox pads and those that pass for one. The DLL is looked up when the
// window opens, so a machine without it has no pad and still runs. The first pad found is the player's; when it goes, the next.
//
// Asking for a pad that is not there is slow (0.12 ms, at times 2 ms and more), so one empty slot is tried every 250 ms, all four in a
// second. That rhythm is adapted from gilrs, modified: https://github.com/Arvamer/gilrs at 78581b7 (spawn_thread in
// gilrs-core/src/platform/windows_xinput/gamepad.rs), copyright (c) 2016-2018 Mateusz Sieczko and other GilRs Developers, taken
// under its MIT licence (THIRD-PARTY-NOTICES.md).
#![allow(non_snake_case)]

use crate::win32::{GetProcAddress, LoadLibraryW};
use fang::pad::Pad;
use std::time::{Duration, Instant};

// XInput.h: XINPUT_STATE with its XINPUT_GAMEPAD, 16 bytes
#[repr(C)]
#[derive(Clone, Copy)]
struct XINPUT_STATE {
    dwPacketNumber: u32,
    wButtons: u16,
    bTrigger: [u8; 2], // left, right
    sThumbL: [i16; 2], // x, y
    sThumbR: [i16; 2],
}
const _: () = assert!(std::mem::size_of::<XINPUT_STATE>() == 16);

type GetStateFn = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

const SLOTS: u32 = 4;
const RESCAN: Duration = Duration::from_millis(250);
const DLLS: [&str; 3] = ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"];

pub struct Pads {
    get: Option<GetStateFn>,
    anywhere: bool, // FANG_PAD=1: also where the window is not the one in front
    slot: Option<u32>,
    next: u32, // the slot to try next, and when
    at: Instant,
}

fn find() -> Option<GetStateFn> {
    for i in 0..DLLS.len() {
        let mut name: Vec<u16> = DLLS[i].encode_utf16().collect();
        name.push(0);
        // SAFETY: a string that ends in 0. The DLL stays loaded for as long as the program runs
        let dll = unsafe { LoadLibraryW(name.as_ptr()) };
        if dll == 0 {
            continue;
        }
        // SAFETY: a loaded module and a name that ends in 0
        let f = unsafe { GetProcAddress(dll, b"XInputGetState\0".as_ptr()) };
        if f != 0 {
            // SAFETY: the function of that name has this signature in every version of the DLL
            return Some(unsafe { std::mem::transmute::<usize, GetStateFn>(f) });
        }
    }
    None
}

impl Pads {
    pub fn new() -> Pads {
        let set = match std::env::var("FANG_PAD") {
            Ok(v) => v,
            Err(_) => String::new(),
        };
        Pads { get: if set == "0" { None } else { find() }, anywhere: set == "1", slot: None, next: 0, at: Instant::now() }
    }

    // The player's pad now. `front`: the window has the keyboard.
    pub fn read(&mut self, front: bool) -> Option<Pad> {
        let get = self.get?;
        if !front && !self.anywhere {
            return None;
        }
        if let Some(slot) = self.slot {
            if let Some(p) = ask(get, slot) {
                return Some(p);
            }
            self.slot = None;
        }
        let now = Instant::now();
        if now < self.at {
            return None;
        }
        self.at = now + RESCAN;
        let slot = self.next;
        self.next = (slot + 1) % SLOTS;
        let p = ask(get, slot)?;
        self.slot = Some(slot);
        self.next = 0;
        Some(p)
    }
}

fn ask(get: GetStateFn, slot: u32) -> Option<Pad> {
    let mut s = XINPUT_STATE { dwPacketNumber: 0, wButtons: 0, bTrigger: [0; 2], sThumbL: [0; 2], sThumbR: [0; 2] };
    // SAFETY: a slot below 4 and a valid out pointer; 0 is success
    if unsafe { get(slot, &mut s) } != 0 {
        return None;
    }
    Some(Pad::from_xinput(s.wButtons, s.bTrigger, s.sThumbL, s.sThumbR))
}
