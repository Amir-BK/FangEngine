// royale - the circle of a round of last one standing (docs/design/modes.md, "Battle Royale, alone against bots"): the stages, and where the
// circle is and will be at a given time. Pure: integers only, no state, no world. A seed and a time say everything. Written so that it can
// later be plain Rattle: small total functions, every value bounded by the table. Lengths are game units (3 cm), times milliseconds; a
// circle's middle is told from the middle of the first one.

pub const SEATS: u32 = 20;      // who begins: the player and nineteen bots
pub const START_R: i32 = 40000; // the first circle: 1200 m, all of a round's island (worldlib's royale.rs)
pub const STAGES: usize = 5;

#[derive(Clone, Copy, PartialEq)]
pub struct Stage {
    pub wait: u32,   // the circle stands, and the next one is told,
    pub shrink: u32, // then this long it closes to it
    pub radius: i32, // the next one's
    pub harm: u32,   // health a second from who is outside, while this stage lasts
}

// 9 minutes 50 from the end of the drop to the last circle, which is nothing: whoever is left then has at most 13 seconds. The first closing
// is slower than a run (5.6 m a second), and the next circle is on the map from the start.
pub const TABLE: [Stage; STAGES] = [
    Stage { wait: 90_000, shrink: 120_000, radius: 16667, harm: 1 }, // 500 m
    Stage { wait: 70_000, shrink: 60_000, radius: 6667, harm: 2 },   // 200 m
    Stage { wait: 60_000, shrink: 45_000, radius: 3333, harm: 3 },   // 100 m
    Stage { wait: 45_000, shrink: 40_000, radius: 1167, harm: 5 },   // 35 m
    Stage { wait: 30_000, shrink: 30_000, radius: 0, harm: 8 },
];

#[derive(Clone, Copy, PartialEq)]
pub struct Ring {
    pub x: i32,
    pub y: i32,
    pub r: i32,
}

pub const FIRST: Ring = Ring { x: 0, y: 0, r: START_R };

#[derive(Clone, Copy, PartialEq)]
pub struct Now {
    pub stage: usize, // STAGES: all have passed
    pub closing: bool,
    pub left: u32,     // milliseconds until it begins to close, or stops; 0: it stays
    pub current: Ring, // the circle of this moment
    pub next: Ring,    // and the one it goes to
    pub harm: u32,
    pub shrinks: i32,  // units a second the radius loses now
}

// From -most to most, by the seed, the stage and which of the two it is for.
fn draw(seed: u32, stage: u32, which: u32, most: i32) -> i32 {
    let mut h = seed.wrapping_mul(0x9e37_79b1) ^ stage.wrapping_mul(0x85eb_ca77).wrapping_add(which.wrapping_mul(0xc2b2_ae3d));
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h % (2 * (most as u32) + 1)) as i32 - most
}

// The circle after `last`, at stage `stage`: wholly inside it. Each side of its middle is at most 7/10 of the room there is, so that
// the two together are less than all of it (0.7 times the root of 2 is 0.99).
pub fn inner(seed: u32, stage: usize, last: Ring) -> Ring {
    let s = TABLE[stage];
    let most = (last.r - s.radius) * 7 / 10;
    Ring { x: last.x + draw(seed, stage as u32, 0, most), y: last.y + draw(seed, stage as u32, 1, most), r: s.radius }
}

// Between `a` and `b`, `done` of `all`.
fn between(a: i32, b: i32, done: u32, all: u32) -> i32 {
    a + ((b - a) as i64 * done as i64 / all as i64) as i32
}

// The circle `ms` after its clock began (once everybody is down).
pub fn at(seed: u32, ms: u32) -> Now {
    let mut last = FIRST;
    let mut begun = 0u32;
    for k in 0..STAGES {
        let s = TABLE[k];
        let next = inner(seed, k, last);
        if ms < begun + s.wait {
            return Now { stage: k, closing: false, left: begun + s.wait - ms, current: last, next: next, harm: s.harm, shrinks: 0 };
        }
        if ms < begun + s.wait + s.shrink {
            let done = ms - begun - s.wait;
            let current = Ring { x: between(last.x, next.x, done, s.shrink), y: between(last.y, next.y, done, s.shrink), r: between(last.r, next.r, done, s.shrink) };
            return Now { stage: k, closing: true, left: s.shrink - done, current: current, next: next, harm: s.harm, shrinks: (last.r - next.r) * 1000 / (s.shrink as i32) };
        }
        begun += s.wait + s.shrink;
        last = next;
    }
    Now { stage: STAGES, closing: false, left: 0, current: last, next: last, harm: TABLE[STAGES - 1].harm, shrinks: 0 }
}
