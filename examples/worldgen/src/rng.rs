// worldgen::rng - the game's seeded generators.

use crate::hash::{mix, Key, Seed};

// mulberry32 on an FNV-1a hashed key: seededRandom(seed) of seeded-random.js and makeRng(seed, ...parts) of zone-loot.js.
// (The JS keeps its state as a double that never wraps; the two agree for the first 4.7 million draws.)
#[derive(Clone, Copy)]
pub struct Mulberry {
    pub h: u32,
}

impl Mulberry {
    pub fn from_hash(h: u32) -> Mulberry {
        Mulberry { h: h }
    }
    pub fn from_key(k: &Key) -> Mulberry {
        Mulberry { h: k.hash() }
    }
    pub fn from_name(s: &str) -> Mulberry {
        Mulberry { h: crate::hash::fnv_str(s) }
    }
    pub fn next(&mut self) -> f64 {
        self.h = self.h.wrapping_add(0x6D2B79F5);
        let h = self.h;
        let mut t = (h ^ (h >> 15)).wrapping_mul(1 | h);
        t = t ^ t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

// The mix-based stream of biomes.js rngFor and town-roads.js rngFor: s = mix(s, 0x6d2b79f5); s / 2^32.
#[derive(Clone, Copy)]
pub struct MixRng {
    pub s: u32,
}

impl MixRng {
    pub fn new(s: u32) -> MixRng {
        MixRng { s: s }
    }
    // town-roads.js: rngFor(seed, 'word', a, b, ...) hashes the joined string.
    pub fn from_key(k: &Key) -> MixRng {
        MixRng { s: k.hash() }
    }
    // biomes.js: rngFor(seed, rx, ry, salt) = mix(mix(hashString(seed), salt), mix(rx, ry)).
    pub fn region(seed: &Seed, rx: i32, ry: i32, salt: u32) -> MixRng {
        MixRng { s: mix(mix(seed.sh, salt), mix(rx as u32, ry as u32)) }
    }
    pub fn next(&mut self) -> f64 {
        self.s = mix(self.s, 0x6d2b79f5);
        (self.s as f64) / 4294967296.0
    }
}
