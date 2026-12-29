// worldgen::hash - the integer hashes of the game, on u32 with wrapping maths (JS: Math.imul and >>> 0).

// FNV-1a over the bytes of an ASCII string (hashString in terrain-height.js, macro-biome.js, zone-loot.js ...).
pub fn fnv_str(s: &str) -> u32 {
    let b = s.as_bytes();
    let mut h: u32 = 2166136261;
    for i in 0..b.len() {
        h = (h ^ (b[i] as u32)).wrapping_mul(16777619);
    }
    h
}

// mix(a, b) of terrain-height.js / macro-biome.js / biomes.js / town-roads.js (hashInt). Arguments are bit patterns:
// pass a negative lattice coordinate as `v as u32`.
pub fn mix(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.wrapping_mul(0x9e3779b1);
    h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
    h ^ (h >> 16)
}

// JS Math.round: halves go up.
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

// ToInt32 of a double that holds an integer (|v| < 2^63): the low 32 bits.
pub fn to_u32_bits(v: f64) -> u32 {
    (v as i64) as u32
}

// hash2(x, y, salt) of ground-colour.js, in [0, 1).
pub fn hash2(x: i32, y: i32, salt: i32) -> f64 {
    let mut h = (x as u32).wrapping_mul(0x27d4eb2d) ^ (y as u32).wrapping_mul(0x165667b1) ^ (salt as u32).wrapping_mul(0x9e3779b1);
    h = h ^ (h >> 15);
    h = h.wrapping_mul(0x85ebca6b);
    h = h ^ (h >> 13);
    h = h.wrapping_mul(0xc2b2ae35);
    h = h ^ (h >> 16);
    (h as f64) / 4294967296.0
}

// mixed(x, y, salt) of tree-style.js, in [0, 1): hash2 on the rounded position.
pub fn mixed(x: f64, y: f64, salt: i32) -> f64 {
    hash2(js_round(x) as i32, js_round(y) as i32, salt)
}

// hash(x, y, salt) of tree-style.js (the plain, weaker one that unit() uses), as u32.
pub fn tree_hash(x: f64, y: f64, salt: i32) -> u32 {
    let m: f64 = 2654435769.0; // 0x9e3779b9
    let mut h1 = to_u32_bits(js_round(x) * m).wrapping_mul(0x9e3779b9);
    let h2 = to_u32_bits(js_round(y) * m).wrapping_mul(0x9e3779b9);
    h1 = h1 ^ h2;
    h1 = h1 ^ (salt as u32);
    h1.wrapping_mul(0x9e3779b9)
}

// unit(x, y, salt) of tree-style.js, in [0, 1).
pub fn unit(x: f64, y: f64, salt: i32) -> f64 {
    (tree_hash(x, y, salt) as f64) / 4294967296.0
}

// A scratch byte string for the "a|b|c" keys the game hashes (rngFor, makeRng): no heap, ASCII only.
#[derive(Clone, Copy)]
pub struct Key {
    pub b: [u8; 112],
    pub n: usize,
}

impl Key {
    pub fn new() -> Key {
        Key { b: [0u8; 112], n: 0 }
    }
    pub fn byte(&mut self, c: u8) {
        if self.n < 112 {
            self.b[self.n] = c;
            self.n += 1;
        }
    }
    pub fn text(&mut self, s: &str) {
        let t = s.as_bytes();
        for i in 0..t.len() {
            self.byte(t[i]);
        }
    }
    // '|' then the decimal digits of v (with a minus sign), like [..parts].join('|') of integers.
    pub fn int(&mut self, v: i64) {
        self.byte(124);
        let mut u: u64 = if v < 0 { (0 - (v + 1)) as u64 + 1 } else { v as u64 };
        if v < 0 {
            self.byte(45);
        }
        let mut d = [0u8; 20];
        let mut n = 0usize;
        loop {
            d[n] = (u % 10) as u8;
            n += 1;
            u = u / 10;
            if u == 0 {
                break;
            }
        }
        while n > 0 {
            n -= 1;
            self.byte(48 + d[n]);
        }
    }
    // '|' then a word.
    pub fn word(&mut self, s: &str) {
        self.byte(124);
        self.text(s);
    }
    pub fn hash(&self) -> u32 {
        let mut h: u32 = 2166136261;
        for i in 0..self.n {
            h = (h ^ (self.b[i] as u32)).wrapping_mul(16777619);
        }
        h
    }
}

// A world seed: the name (ASCII, at most 32 bytes) and its hash.
#[derive(Clone, Copy, PartialEq)]
pub struct Seed {
    pub sh: u32,
    pub name: [u8; 32],
    pub len: usize,
    pub relief: bool, // the mountain layer is on (relief.rs); the seed's own hash is the same either way
    pub civic: bool, // public buildings on selected town lots
    pub rolled: bool, // lakes lie where the original game rolls them, on roads too (zones.rs): only for comparing with it (worldcheck)
    pub island: u32,  // island mode radius in game units (island.rs); 0 means off (endless continent)
    pub rivers: bool, // the island has rivers (islerivers.rs); counts only with `island` and `relief`
    pub flow: bool, // its rivers run in steps, with rapids and falls (islerivers.rs, `steps`; docs/design/flow.md); counts only with `rivers`
    pub sea: bool, // the sea round the island is deep (terrain.rs, `bed`; docs/design/water.md)
    pub roads: bool,  // the island has one network of roads (isleroads.rs) in place of the lattice's: see `laid`
    pub grown: bool,  // organic towns are as large as the lattice's (roads::town_at); set with `roads`, and kept while its rivers are made without them
    pub large: [(i16, i16); 2], // the regions of the island's large towns (roads::with_large), and
    pub larges: u8,   // how many it has
}

impl Seed {
    pub fn new(s: &str) -> Seed {
        let t = s.as_bytes();
        let mut name = [0u8; 32];
        let mut n = 0usize;
        for i in 0..t.len() {
            if n < 32 {
                name[n] = t[i];
                n += 1;
            }
        }
        let mut h: u32 = 2166136261;
        for i in 0..n {
            h = (h ^ (name[i] as u32)).wrapping_mul(16777619);
        }
        Seed { sh: h, name: name, len: n, relief: false, civic: false, rolled: false, island: 0, rivers: false, roads: false, grown: false, flow: false, sea: false, large: [(0, 0); 2], larges: 0 }
    }

    // Are the roads those of isleroads.rs? They are laid round the rivers and sites of an island and into organic towns, so whoever sets
    // `roads` has those too (World::set_roads).
    pub fn laid(&self) -> bool {
        self.roads && self.rivers && self.relief && self.island > 0
    }
    // A key that starts with the seed name: seed|...
    pub fn key(&self) -> Key {
        let mut k = Key::new();
        for i in 0..self.len {
            k.byte(self.name[i]);
        }
        k
    }
}


// hashInt(x, y) of world-chunk.js (the scatter's tile hash), as the unsigned bit pattern of the JS int32.
pub fn hash_int(x: i32, y: i32) -> u32 {
    let mut a = (x as u32).wrapping_mul(3432918353);
    a = (a << 15) | (a >> 17);
    a = a.wrapping_mul(461845907);
    let mut b = (y as u32).wrapping_mul(3266489917);
    b = (b << 13) | (b >> 19);
    b = b.wrapping_mul(2246822507);
    let mut h = a ^ b;
    h = h ^ (h >> 16);
    h = h.wrapping_mul(2246822507);
    h = h ^ (h >> 13);
    h = h.wrapping_mul(3266489917);
    h ^ (h >> 16)
}

// A reproducible roll in [0, 1) for scatter decisions (the game's own roll uses Math.sin, which is not portable):
// hash2 on the tile with a salt.
pub fn roll(x: i32, y: i32, salt: i32) -> f64 {
    hash2(x, y, salt)
}
