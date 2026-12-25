//! Places near a chunk in 16 bits each, for what is told so often that it has to be small. The chunk is one of its two numbers plus 32768, and what
//! can be said are the seven chunks from the third before it to the third after it.

// Made from world/wire/src/near.rt by tools/strip.sh: change that file, not this one.

/// The corner of the seven is so much more than it is in 256ths of a game unit from -2^31, so that nothing here is below 0.
const MORE: u64 = 6241892352;
const CHUNK: u64 = 256000;
/// The lowest height that can be said (2048 game units below 0), in the same measure.
const LOWEST: u32 = 2146959360;

/// Where a place is in the seven chunks, in eighths of a game unit. One outside of them is said to be at their edge.
pub fn part(at: u32, area: u16) -> u16 {
    let (at, from) = (at as u64 + MORE, area as u64 * CHUNK);
    if at < from {
        return 0;
    }
    let p = (at - from) / 32;
    if p < 65536 { p as u16 } else { 65535 }
}

/// The place again: the middle of what `part` says, so not farther than a sixteenth of a game unit from where it was.
pub fn whole(part: u16, area: u16) -> u32 {
    let at = area as u64 * CHUNK + part as u64 * 32 + 16;
    if at < MORE {
        return 0;
    }
    let at = at - MORE;
    if at < 4294967296 { at as u32 } else { 4294967295 }
}

/// A height in halves of a game unit from the lowest.
pub fn part_up(z: u32) -> u16 {
    if z < LOWEST {
        return 0;
    }
    let p = (z - LOWEST) / 128;
    if p < 65536 { p as u16 } else { 65535 }
}

/// The height again, in the middle of its half.
pub fn whole_up(part: u16) -> u32 {
    LOWEST + part as u32 * 128 + 64
}
