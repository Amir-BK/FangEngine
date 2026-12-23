// A stand-in for xinput1_4.dll (tools/check-win-pad.sh): one pad, in the second slot, that walks ahead, turns right and taps A. It
// goes by the calls it gets for that slot, one a frame, not by a clock.
use std::sync::atomic::{AtomicU32, Ordering};

static CALLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub unsafe extern "system" fn XInputGetState(slot: u32, state: *mut u8) -> u32 {
    if slot != 1 {
        return 1167; // ERROR_DEVICE_NOT_CONNECTED
    }
    let n = CALLS.fetch_add(1, Ordering::Relaxed);
    let mut s = [0u8; 16];
    s[0..4].copy_from_slice(&n.to_le_bytes());
    if n % 20 >= 15 {
        s[5] = 0x10; // A
    }
    s[10..12].copy_from_slice(&i16::MAX.to_le_bytes()); // the left stick ahead
    s[12..14].copy_from_slice(&i16::MAX.to_le_bytes()); // the right stick to the right
    std::ptr::copy_nonoverlapping(s.as_ptr(), state, 16);
    0
}
