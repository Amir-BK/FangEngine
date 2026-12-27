// foe - the zombie kinds and their attack. Ported from ZombieGame's public/enemy-types.js and sim/zombie-attack.js, the numbers
// per chunk from public/population.js. Owner: the foes slice.
// Health is in "hits": a fist does 0.7 of a walker's 2.1. Lengths are game units, times seconds.
// Ours, not the original's (75 +- 10, ferals 145 and 8 in a hundred): they are a little faster, no two walkers alike, and more of them
// are ferals. The player walks at 48, runs at 185 and sprints at 290. The brute is faster than the original's 50, and less tall than its
// 1.58, so that it fits under our ceilings; only the director puts one into the world (survive_director.rs).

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

pub const BITE_GAP: f64 = 0.7; // between two bites on one player, seconds
pub const INTERRUPT_DELAY: f64 = 0.4;

const GRUNT: Attack = Attack { start_range: 85.0, windup: 0.45, lunge_distance: 75.0, lunge_time: 0.28, hit_delay: 0.09, recover_hit: 0.7, recover_miss: 1.0, interruptible: true };
const QUICK: Attack = Attack { start_range: 105.0, windup: 0.32, lunge_distance: 135.0, lunge_time: 0.24, hit_delay: 0.07, recover_hit: 0.5, recover_miss: 0.9, interruptible: true };
const HEAVY: Attack = Attack { start_range: 95.0, windup: 0.65, lunge_distance: 75.0, lunge_time: 0.34, hit_delay: 0.10, recover_hit: 0.9, recover_miss: 1.3, interruptible: false };

const FOES: [FoeDef; COUNT] = [
    FoeDef { name: "walker", hp: 2.1, bullet_factor: 1.0, radius: 19.0, scale: 1.0, damage: 20.0, speed: 98.0, speed_spread: 44.0, bleed: 0.12, figure: FIGURE_WALKER, attack: GRUNT },
    FoeDef { name: "feral", hp: 1.05, bullet_factor: 1.0, radius: 13.0, scale: 0.68, damage: 12.0, speed: 172.0, speed_spread: 0.0, bleed: 0.12, figure: FIGURE_RUNNER, attack: QUICK },
    FoeDef { name: "police", hp: 3.36, bullet_factor: 0.5, radius: 19.0, scale: 1.0, damage: 20.0, speed: 92.0, speed_spread: 20.0, bleed: 0.12, figure: FIGURE_WALKER, attack: GRUNT },
    FoeDef { name: "soldier", hp: 2.9, bullet_factor: 0.5, radius: 19.0, scale: 1.0, damage: 22.0, speed: 92.0, speed_spread: 20.0, bleed: 0.12, figure: FIGURE_WALKER, attack: GRUNT },
    FoeDef { name: "brute", hp: 6.3, bullet_factor: 1.0, radius: 30.0, scale: 1.36, damage: 26.0, speed: 80.0, speed_spread: 0.0, bleed: 0.33, figure: FIGURE_BRUTE, attack: HEAVY },
];

pub fn def(kind: FoeKind) -> FoeDef {
    FOES[kind as usize]
}

// The speed of a kind and how much it differs from one to the next: the table's, or the original's in the slow mode (mode.rs).
pub fn pace(kind: FoeKind, fast: bool) -> (f64, f64) {
    let d = def(kind);
    if fast || kind == BRUTE {
        (d.speed, d.speed_spread)
    } else if kind == FERAL {
        (145.0, 0.0)
    } else {
        (75.0, 20.0)
    }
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
    if roll < 0.14 {
        FERAL
    } else if roll < 0.18 {
        BRUTE
    } else if roll < 0.195 {
        POLICE
    } else {
        WALKER
    }
}

// The original's: 8 in a hundred are ferals.
pub fn roll_kind_slow(roll: f64) -> FoeKind {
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

pub const PLAYER_RADIUS: f64 = 17.0; // sim/rules.js: a bite reaches this plus the zombie's radius, centre to centre
pub const PLAYER_OVERLAP: f64 = 4.0; // and a zombie never stands deeper than this inside that
pub const BODIES_CAP: usize = 60; // sim/bodies.js: at most this many lie dead,
pub const BODY_STAYS: f64 = 120.0; // each this long, seconds

// ---- population (population.js) -----------------------------------------------------------------------------------------------

pub const START_CLEAR: f64 = 600.0; // nobody this near the place a life begins
pub const INDOOR_SHARE: f64 = 0.5; // of a built chunk's residents, those that go indoors
pub const OCCUPIED_CHANCE: f64 = 0.7; // of a house having anyone at all
pub const ON_DUTY: [FoeKind; 2] = [POLICE, WALKER]; // ours: who is always in a police station,
pub const IN_BUNKER: [FoeKind; 5] = [SOLDIER, WALKER, SOLDIER, WALKER, SOLDIER]; // and in the bunker under the mountains (worldlib's bunker.rs),
pub const DUTY_CLEAR: f64 = 250.0; // if it is not this near the place a life begins
pub const PER_HOUSE: usize = 2; // residents in one house at most (the original: two a room)

// The habitat of a chunk from whether it lies in a town and the front doors in the 3x3 chunks round it (chunkHabitat). Lakes have
// nobody (the caller's water test does that).
pub fn habitat(in_town: bool, doors: u32) -> u8 {
    if !in_town {
        if doors > 0 {
            ISOLATED
        } else {
            WILD
        }
    } else if doors >= 3 {
        DENSE
    } else if doors > 0 {
        FRINGE
    } else {
        ISOLATED
    }
}

// macro-biome.js zombieScale: biome as worldgen::biome has it (0 temperate, 1 desert, 2 swamp).
pub fn zombie_scale(biome: i32, habitat: u8) -> f64 {
    if biome != 1 {
        1.0
    } else if habitat == WILD {
        0.5
    } else {
        0.7
    }
}

// chunkZombieTarget at normal density, nobody killed yet: `roll` in [0, 1) rounds a part of one up.
pub fn resident_count(habitat: u8, biome: i32, roll: f64) -> u32 {
    let wanted = per_chunk(habitat) * zombie_scale(biome, habitat);
    if wanted > 0.0 && wanted < 1.0 {
        return if roll < wanted { 1 } else { 0 };
    }
    wanted.round().max(0.0) as u32
}

// ---- who lives where (ours) -----------------------------------------------------------------------------------------------------
//
// The original's numbers above are now those of a round only (Zombie Royale, whose dead are everywhere). They have 150 zombies to a square kilometre
// of open country, and as many to a street in a hamlet as in a town. Here they live in the settlements, the more to a street the larger the
// place is, a few by a lone house, and next to none in the wild.

pub const TOWN_STEP: f64 = 0.08; // of per_chunk, for every size of a settlement over 1: hamlets are 2 and 3, villages 4 to 6, towns 7 to 9
pub const LONE_HOUSE: f64 = 0.15; // to each of the nine chunks round a house outside the settlements, or round an airfield's building
pub const LONE_POST: f64 = 0.6; // the same round a building of a base, a prison, a laboratory or a power station
pub const LONE_MOST: f64 = 3.0;
pub const STRAY: f64 = 0.003; // to a chunk of the wild: three to a square kilometre

// How many live in a chunk of a settlement of this size; `habitat` as above.
pub fn in_settlement(habitat: u8, size: i32, biome: i32) -> f64 {
    let share = (((size - 1) as f64) * TOWN_STEP).max(TOWN_STEP).min(1.0);
    per_chunk(habitat) * share * zombie_scale(biome, habitat)
}

// And in one outside them, with so many houses and posts in the nine chunks round it.
pub fn in_country(houses: u32, posts: u32, biome: i32) -> f64 {
    if houses + posts == 0 {
        return STRAY * zombie_scale(biome, WILD);
    }
    ((houses as f64) * LONE_HOUSE + (posts as f64) * LONE_POST).min(LONE_MOST) * zombie_scale(biome, ISOLATED)
}

// So many, the part of one by `roll` in [0, 1): over many chunks the mean is `wanted`.
pub fn whole(wanted: f64, roll: f64) -> u32 {
    (wanted + roll).floor().max(0.0) as u32
}

// ---- hit by a car (public/vehicles.js, sim/knockdown.js) ------------------------------------------------------------------------

pub const CAR_MIN_HIT: f64 = 100.0; // game units a second: slower, and a car only nudges
pub const CAR_DAMAGE_PER_SPEED: f64 = 1.0 / 150.0;
pub const CAR_SLOWING: f64 = 0.9; // of its speed a car keeps for each one it hits (the original only dents it)
pub const CAR_HIT_COOLDOWN: f64 = 0.5;
pub const DOWN_SECONDS: f64 = 1.6; // a zombie knocked down lies this long
pub const GET_UP_SECONDS: f64 = 1.0; // and takes this long to stand

// zombieImpactDamage: 2 at 300 (kills a walker), 4 at 600.
pub fn car_damage(speed: f64) -> f64 {
    let s = speed.abs();
    if s < CAR_MIN_HIT {
        0.0
    } else {
        s * CAR_DAMAGE_PER_SPEED
    }
}

// How far one that lives through it is shoved along the car's heading.
pub fn car_push(speed: f64) -> f64 {
    50.0 + speed.abs() * 0.2
}

// How far a killed one flies (carThrow).
pub fn car_throw(speed: f64) -> f64 {
    20.0 + 0.6 * (speed.abs() - 250.0).max(0.0)
}
