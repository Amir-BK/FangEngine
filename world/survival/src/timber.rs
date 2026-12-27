// timber - the rules of felling (docs/design/destruction.md, "Trees"): how long a tree takes to fall, whom it kills, into how many lengths its log is
// chopped, by how many blows, and what they are worth. How many blows fell it is breaking.rs. Pure: where it falls, and on whom, is worldlib's logs.rs and
// survive_timber.rs. Heights and radii are game units (3 cm).

use crate::breaking;
use fang::math::cos;

pub const MOST: usize = 120; // felled trees in a world; the farthest from the player goes for one more
pub const PARTS: usize = 4; // a tree breaks into no more
pub const GRAVITY: f64 = 327.0; // game units a second, a second
pub const STUMP: (f64, f64) = (14.0, 26.0); // a tree is cut through no lower and no higher than this
pub const CREAKS: f64 = 0.25; // with less than this left of its strength it creaks at every blow

pub const UNDER_TRUNK: f64 = 60.0; // health a person loses under the trunk of a falling tree
pub const UNDER_CROWN: f64 = 15.0; // and under its crown
pub const SHUT_IN: f64 = 20.0; // under the trunk in a car, a boat or an aircraft; the crown does nothing there
pub const BRUSHED: f64 = 0.1; // of a walker's full strength goes from a zombie under the crown,
pub const REELS: f64 = 1.0; // and so many seconds it reels
pub const BESIDE: f64 = 12.0; // half a body: so near the trunk's side one is under it
pub const BOUGHS: f64 = 0.8; // of the crown's radius, to the sides and up and down, that hits
pub const TALL: f64 = 60.0; // a figure; a zombie this by its scale,
pub const PRONE: f64 = 20.0; // and one that lies

pub const THINGS: usize = 6; // at most so many of the street's things go under one trunk, those nearest the stump
pub const CUBE_LOSES: f64 = 0.5; // of its full strength, a cube that holds it up

// A trunk that comes down on a house strikes with so many rounds, as walls bear them (breaking::bullets): by the square of its radius and of its
// length, and by how far it turned on its way.
const BLOW: f64 = 100.0; // rounds for a trunk of
const BLOW_RADIUS: f64 = 10.0; // this radius
const BLOW_LONG: f64 = 700.0; // and this length,
const BLOW_TURN: f64 = 1.5; // times this, times 1 - cos of the angle it turned through
pub const WALL_SHARE: f64 = 2.0 / 3.0; // of it, at most, the wall under the trunk takes; the rest is the roof's
pub const WINDOW_COSTS: f64 = 4.0; // of the blow, a window in the way
pub const CORNER_HOLDS: f64 = 2.0; // a piece of the outermost column of a side bears so much more

// Then the roof is broken open along the trunk, from the eaves, as far as what is left of the blow goes: so many rounds for each 100 units of it.
pub const ROOF_TILED: f64 = 14.0; // a pitched one, of tiles or shingles,
pub const ROOF_FLAT: f64 = 24.0; // and a flat one (of concrete, it holds: roofs.rs)
pub const HOLE_LEAST: f64 = 40.0; // no hole is shorter
pub const HOLE_EAVES: f64 = 14.0; // it starts so far out from the wall, over its eaves
pub const HOLE_WIDE: (f64, f64) = (12.0, 26.0); // as wide as the trunk and so much to each side, least and most,
pub const HOLE_STRONG: f64 = 260.0; // the most with a blow of this many rounds
pub const PART_THROUGH: f64 = 40.0; // a part that lies on a roof by itself goes in under its middle if its blow is more than this,
pub const PART_HOLE: f64 = 0.7; // through a hole so much of its length

pub const FALLS_IN: f64 = 25.0; // health a person in the top storey loses to what falls with it,
pub const NEAR_HOLE: f64 = 40.0; // no farther than this from the hole; a zombie BRUSHED
pub const WRECKS: f64 = 0.5; // of its full strength, what is under the hole: a door, furniture, what the player built

// The blow of a trunk of this radius and length that has turned through `turned` radians.
pub fn blow(radius: f64, long: f64, turned: f64) -> f64 {
    let (r, l) = (radius / BLOW_RADIUS, long / BLOW_LONG);
    BLOW * r * r * l * l * BLOW_TURN * (1.0 - cos(turned as f32) as f64)
}

pub const ARMS: f64 = 62.0; // a blow reaches a trunk whose lower side is no higher above the feet
pub const HANGS: f64 = 40.0; // a length with its lower side so high above the ground hangs
pub const BRUTE_LOSES: f64 = 0.5; // of a brute's full strength; every other zombie under the trunk is dead

pub const OVER_LOG: f64 = 0.4; // of one's speed while one clambers over a log
pub const IN_CROWN: f64 = 0.6; // and among its boughs

pub const CLIMBED: f64 = 46.0; // the top of a log this high above the ground is clambered over; one that is higher stops a body
pub const DUCKED: f64 = 52.0; // and one whose lower side is this high up is walked under

// Where a trunk breaks as it comes down (docs/design/destruction.md, "Trees that break"). A break is between two of its lengths.
pub const SHORTEST: f64 = 90.0; // no part is shorter
pub const RESTS: f64 = 8.0; // a trunk whose lower side is this near what is under it rests there
pub const BEYOND: f64 = 100.0; // an edge holds it if so much of it, and this share of its length, is in the air beyond that,
pub const BEYOND_SHARE: f64 = 0.2;
pub const TIP_UP: f64 = 30.0; // with its top so high above what is under it;
const AT_EDGE: f64 = 0.9; // then it breaks there this often,
const AT_EDGE_SHORT: f64 = 0.5; // and one shorter than this
const SHORT: f64 = 200.0; // so often
pub const PAST: f64 = 30.0; // about so far beyond where it rests on the edge,
pub const PAST_LEAST: f64 = 12.0; // and no nearer
pub const OFF_PLACE: f64 = 75.0; // of where it would break: a boundary farther off will not do,
pub const ANOTHER: f64 = 6.0; // and as it is cut, each length more or fewer than usual is as bad as so far off
pub const DROP: f64 = 40.0; // with what is under it this far down it is in the air there
pub const TURNED: f64 = 0.3; // radians: what falls on, or a part, breaks only if it turned so far on its way,
pub const FELL: f64 = 60.0; // or its middle came down so far
pub const HOLDS: f64 = 24.0; // a part's lower end lies on what is no farther below it
pub const TURNS_OVER: f64 = 1.9; // beyond an edge a part turns over to what stops it at this lean, radians from upright,
pub const HANGS_ON: f64 = 2.5; // or stays leaning, no steeper than this,
pub const STAYS: f64 = 0.5; // this often, if its top is on the ground; else it comes off,
pub const FALLS_ON_BY: (f64, f64) = (20.0, 40.0); // to what is so far beyond,
pub const ASKEW: f64 = 20.0; // turned by up to so many degrees
pub const SLIDES: (f64, f64) = (6.0, 22.0); // one that cracks on the ground: the farther part slides on so far,
pub const YAWS: (f64, f64) = (4.0, 16.0); // turns so many degrees to a side,
pub const HOPS: (f64, f64) = (14.0, 20.0); // and hops so high on the way
pub const UNEVEN: f64 = 10.0; // but where the ground there is this much higher or lower, it only hops

// Struck by a car (worldlib's logfly.rs). Speeds are game units a second.
pub const THROWS_FROM: f64 = 300.0; // a car slower than this (32 km/h) only pushes a tree or a lamp over
pub const BUMPER: f64 = 10.0; // so far above the break it is struck
pub const THROWS: f64 = 1.15; // what is struck goes off at the car's speed times this,
pub const LIFTS: f64 = 0.32; // and so much upwards for each part ahead
pub const LONG: f64 = 330.0; // but for one longer than this: less, and it turns over faster
pub const GLANCES: f64 = 0.7; // radians off the car's way, if a corner of the car met it
pub const SHOVED: f64 = 14.0; // a loose trunk thinner than this a car sends off (as thick as the trees it fells),
pub const SCOOPS: f64 = 0.22; // so much upwards
pub const BOUNCES: f64 = 0.28; // of its speed, off what it strikes
pub const BOUNCES_FROM: f64 = 70.0; // at this speed or more
pub const DRAGS: f64 = 0.55; // along the ground
pub const CRASHES: f64 = 110.0; // from this speed on it is a crash that hurts whom it meets
pub const CALM: f64 = 16.0; // slower than this it comes to rest,
pub const RESTS_FOR: f64 = 0.2; // after so many seconds;
pub const FLIES_MOST: f64 = 9.0; // and after so many in any case
pub const KICKS: f64 = 0.9; // radians a second its halves turn when it breaks in two
pub const UNDER_POST: f64 = 25.0; // health lost under a lamp's post

// The chance that one so long breaks in two when it strikes something so hard.
pub fn snaps(long: f64, hard: f64) -> f64 {
    if long < 2.0 * SHORTEST { 0.0 } else { ((hard - 90.0) / 260.0).max(0.0).min(0.85) }
}

// What a trunk of this radius and height weighs, against a common car.
pub fn mass(radius: f64, high: f64) -> f64 {
    (radius * radius * high * 5.0e-6).max(0.05).min(0.8)
}

// The share of its speed that a car of this weight keeps which tears off its foot what weighs `mass`.
pub fn keeps(weight: f64, mass: f64) -> f64 {
    (weight / (weight + mass * 0.6)).min(0.94)
}

// The chance that a part `long`, of which `beyond` is past the last place it rests on, its top `tip` above what is under that, breaks at that edge.
// None: it is no edge.
pub fn at_edge(long: f64, beyond: f64, tip: f64) -> Option<f64> {
    if beyond < BEYOND || beyond < long * BEYOND_SHARE || tip < TIP_UP {
        return None;
    }
    Some(if long < SHORT { AT_EDGE_SHORT } else { AT_EDGE })
}

// The chance that a part so long, on the ground with no edge under it, cracks,
pub fn cracks(long: f64) -> f64 {
    ((long - 240.0) / 600.0).max(0.0).min(0.65)
}

// and how far along it, as a share of its length, by a draw from 0 to 1.
pub fn cracks_at(draw: f64) -> f64 {
    0.42 + (0.75 - 0.42) * draw
}

// The length before which a part of the lengths `first` to before `end`, of a log `high` long in `n`, breaks nearest to `place` and not before `least`:
// both lengths there (`gone` has the bits of those that are not), no part under SHORTEST. With how far off that is.
pub fn boundary(high: f64, n: u8, first: u8, end: u8, gone: u16, place: f64, least: f64) -> Option<(u8, f64)> {
    let one = high / n as f64;
    let mut best: Option<(u8, f64)> = None;
    for k in (first + 1)..end {
        let h = one * k as f64;
        let there = gone & (3 << (k - 1)) == 0;
        let long_enough = h - one * first as f64 >= SHORTEST && one * end as f64 - h >= SHORTEST;
        if there && long_enough && h >= least && best.map_or(true, |b| (h - place).abs() < b.1) {
            best = Some((k, (h - place).abs()));
        }
    }
    best
}

const LENGTH: f64 = 110.0; // about so long is one of a log's lengths
const CHOPS: f64 = 0.25; // of the blows that a common tree bears, for one of them

// Seconds from the last blow until a tree of this height lies on level ground.
pub fn falls_in(high: f64) -> f64 {
    0.9 + high / 260.0
}

// And for a part of one that broke off, this long, until it has turned so far (radians) on from where it broke: it was on its way already.
pub fn turns_in(more: f64, long: f64) -> f64 {
    0.7 * (more.abs() * long / 245.0).sqrt()
}

// How many lengths a log this long is chopped into.
pub fn lengths(high: f64) -> u8 {
    (high / LENGTH + 0.5).floor().max(2.0).min(8.0) as u8
}

// The part of one length's strength that a blow of weapon `w` takes; 0: it does it no harm.
pub fn chop(w: u8) -> f64 {
    breaking::blow(w, breaking::TREE, 1.0) / CHOPS
}

// So many of a log's lengths have boughs that are worth a piece of wood besides.
pub fn boughs(radius: f64) -> u8 {
    1 + breaking::tree_size(radius).floor() as u8
}

// The pieces of wood in length `k` of `n`, on a trunk of this radius whose crown begins at the share `crown` of the log.
pub fn wood(k: u8, n: u8, radius: f64, crown: f64) -> u16 {
    let first = ((crown.max(0.0).min(1.0) * n as f64).floor() as u8).min(n.saturating_sub(boughs(radius)));
    if k >= first && k < first + boughs(radius) { 2 } else { 1 }
}
