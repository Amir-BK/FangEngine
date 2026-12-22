// foe - the zombie kinds and their attack. Ported from ZombieGame's public/enemy-types.js and sim/zombie-attack.js, the numbers
// per chunk from public/population.js. Owner: the foes slice.
// Health is in "hits": a fist does 0.7 of a walker's 2.1. Lengths are game units, times seconds.

pub type FoeKind = u8;

pub const WALKER: FoeKind = 0;
pub const FERAL: FoeKind = 1; // small and fast
pub const POLICE: FoeKind = 2; // a vest: half the damage of bullets
pub const SOLDIER: FoeKind = 3;
pub const BRUTE: FoeKind = 4; // switched off (enemy-types.js BRUTES_ON): live_kind puts a walker in its place
pub const COUNT: usize = 5;

// How the drawer shows a kind (worldlib's onslaught::WALKER, RUNNER, BRUTE).
pub const FIGURE_WALKER: u8 = 0;
pub const FIGURE_RUNNER: u8 = 1;
pub const FIGURE_BRUTE: u8 = 2;

#[derive(Clone, Copy)]
pub struct Attack {
    pub start_range: f64, // an attack begins this near (centre to centre)
    pub windup: f64,      // standing still, arms up
    pub lunge_distance: f64,
    pub lunge_time: f64,
    pub hit_delay: f64, // into the lunge, when the blow lands
    pub recover_hit: f64,
    pub recover_miss: f64,
    pub interruptible: bool, // a blow during the wind-up stops it
}

#[derive(Clone, Copy)]
pub struct FoeDef {
    pub name: &'static str,
    pub hp: f64,
    pub bullet_factor: f64,
    pub radius: f64,
    pub scale: f64,
    pub damage: f64,
    pub speed: f64,
    pub speed_spread: f64, // the speed is speed + (roll - 0.5) * speed_spread
    pub bleed: f64,        // the chance that a bite leaves a bleeding stack
    pub figure: u8,        // FIGURE_*
    pub attack: Attack,
}

pub const BITE_GAP: f64 = 0.4; // between two bites on one player, seconds
pub const INTERRUPT_DELAY: f64 = 0.4;

const GRUNT: Attack = Attack { start_range: 85.0, windup: 0.45, lunge_distance: 75.0, lunge_time: 0.28, hit_delay: 0.09, recover_hit: 0.7, recover_miss: 1.0, interruptible: true };
const QUICK: Attack = Attack { start_range: 105.0, windup: 0.32, lunge_distance: 135.0, lunge_time: 0.24, hit_delay: 0.07, recover_hit: 0.5, recover_miss: 0.9, interruptible: true };
const HEAVY: Attack = Attack { start_range: 95.0, windup: 0.65, lunge_distance: 75.0, lunge_time: 0.34, hit_delay: 0.10, recover_hit: 0.9, recover_miss: 1.3, interruptible: false };

const FOES: [FoeDef; COUNT] = [
    FoeDef { name: "walker", hp: 2.1, bullet_factor: 1.0, radius: 19.0, scale: 1.0, damage: 20.0, speed: 75.0, speed_spread: 20.0, bleed: 0.12, figure: FIGURE_WALKER, attack: GRUNT },
    FoeDef { name: "feral", hp: 1.05, bullet_factor: 1.0, radius: 13.0, scale: 0.68, damage: 12.0, speed: 145.0, speed_spread: 0.0, bleed: 0.12, figure: FIGURE_RUNNER, attack: QUICK },
    FoeDef { name: "police", hp: 3.36, bullet_factor: 0.5, radius: 19.0, scale: 1.0, damage: 20.0, speed: 75.0, speed_spread: 20.0, bleed: 0.12, figure: FIGURE_WALKER, attack: GRUNT },
    FoeDef { name: "soldier", hp: 2.9, bullet_factor: 0.5, radius: 19.0, scale: 1.0, damage: 22.0, speed: 75.0, speed_spread: 20.0, bleed: 0.12, figure: FIGURE_WALKER, attack: GRUNT },
    FoeDef { name: "brute", hp: 6.3, bullet_factor: 1.0, radius: 30.0, scale: 1.58, damage: 30.0, speed: 50.0, speed_spread: 0.0, bleed: 0.33, figure: FIGURE_BRUTE, attack: HEAVY },
];

pub fn def(kind: FoeKind) -> FoeDef {
    FOES[kind as usize]
}

// The kind that is actually put into the world in place of a rolled one.
pub fn live_kind(kind: FoeKind) -> FoeKind {
    if kind == BRUTE {
        WALKER
    } else {
        kind
    }
}

// population.js rollZombieKind, `roll` in [0, 1).
pub fn roll_kind(roll: f64) -> FoeKind {
    if roll < 0.08 {
        FERAL
    } else if roll < 0.12 {
        BRUTE
    } else if roll < 0.135 {
        POLICE
    } else {
        WALKER
    }
}

// How built-up a chunk is, and how many zombies it gets (population.js HABITAT_BASE).
pub const WILD: u8 = 0;
pub const ISOLATED: u8 = 1;
pub const FRINGE: u8 = 2;
pub const DENSE: u8 = 3;

pub fn per_chunk(habitat: u8) -> f64 {
    match habitat {
        WILD => 0.15,
        ISOLATED => 1.0,
        FRINGE => 1.0,
        _ => 3.0,
    }
}

pub const AWAKE_CAP: usize = 120; // at most this many awake at once
