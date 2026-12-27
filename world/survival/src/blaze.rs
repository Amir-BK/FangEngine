// blaze - the pure rules of fire that goes from thing to thing (docs/design/destruction.md, "Fire"): what burns and for how long, how much warmth one part gives
// another, across a gap, up or down and with the wind, what rain takes of it, and when a piece of wall has burnt through. Which parts there are and what
// becomes of them is worldlib's (survive_blaze.rs). Ours, not ZombieGame's.

use crate::breaking;

pub const ROOM: f64 = 130.0; // game units: a house burns in parts about so wide and so long, each a storey high,
pub const HOUSE: f64 = 170.0; // and each for so many seconds
pub const LOG: f64 = 60.0; // a length of a felled tree
pub const TREE: f64 = 40.0; // a tree of common size

pub const CATCH: f64 = 14.0; // seconds after which what is beside a part in full flames burns too
pub const POOL: f64 = 5.0; // and what stands in burning petrol
const ABOVE: f64 = 3.0; // so many times as much warmth goes straight up,
const BELOW: f64 = 0.35; // down,
const ABOVE_BESIDE: f64 = 0.8; // up and to the side,
const BELOW_BESIDE: f64 = 0.1; // and down and to the side
const LOWER: f64 = 0.6; // across a gap to what is a storey lower
const COOLS: f64 = 1.0 / 50.0; // of the warmth that sets it alight a part loses this much a second
const SOFT: f64 = 55.0; // across a gap this wide comes half of it
const LEAST: f64 = 0.1; // what is less than this part of what cools away is nothing
const WIND: f64 = 1.5; // so much more of it, and across gaps so much wider, with a wind of full strength
const DRAUGHT: f64 = 0.6; // the same within a house
const RISES: f64 = 8.0; // seconds until a part is in full flames
const FADES: f64 = 0.3; // the last share of its time, in which it burns lower,
const EMBERS: f64 = 0.15; // down to this
pub const SHELL: f64 = 0.12; // of the warmth outside this gets in through the windows of a house of brick, plaster or concrete, and out of it
pub const SOOT: f64 = 40.0; // seconds after which a part of a house is black, and does not burn a second time
const BURNT: f64 = 0.5; // of its part's time, after which the first pieces of a wooden wall have burnt through

pub const CAMP_REACH: f64 = 33.0; // a campfire warms what is within a metre of it,
pub const CAMP_GIVES: f64 = 1.0 / 27.0; // each second with so much of what sets that alight: after about a minute, as it has to beat the cooling
pub const ZOMBIE_GIVES: f64 = 1.0 / 4.0; // what a zombie that burns stands at or beats on catches in about four seconds,
pub const CAR_REACH: f64 = 80.0; // and what is so near the middle of a car that burns (about a metre from its sides)
pub const CAR_GIVES: f64 = 1.0 / POOL; // as what stands in petrol does
pub const BLAST_GIVES: f64 = 1.2; // what an explosion of petrol or gas reaches gets so much at once
pub const CAR_LOSES: f64 = 1.0 / 25.0; // of a common car's condition a second, by a part that burns beside it

pub const SEARS_BY: f64 = 10.0; // who stands this near a fence, a hedge or a length of a tree that burns is in it,
pub const SEARS_BY_TREE: f64 = 40.0; // and this near the trunk of a tree

pub const FURNITURE: (f64, f64) = (20.0, 50.0); // seconds after its part caught at which a piece of furniture goes, each at its own,
pub const DOOR: f64 = 35.0; // a door,
pub const ROOF: f64 = 60.0; // and the roof over a part of the top storey opens
pub const ROOFS: u8 = 4; // at most so often in one house
pub const LEFT_OF_IT: f64 = 1.0 / 3.0; // of what lay in what burns falls to the floor

// What is left. A house that comes down while it burns goes on burning, in so many heaps: one for each square of this side of its footprint.
pub const HEAP: f64 = 220.0;
pub const HEAPS: (usize, usize) = (4, 8);
pub const SMOULDERS: (f64, f64) = (60.0, 90.0); // seconds a heap lasts
pub const HEAP_OVER: f64 = 40.0; // it burns this high over the rubble
pub const BLACK_LIE: usize = 24; // of the trees that have burnt out this many nearest the player lie; of the others a stump stays
pub const TOGETHER: f64 = 1.0; // seconds in which the trees that end go in one change of the world
pub const TREES_AT_ONCE: usize = 60; // so many burn at once at most,
pub const TREES_AN_HOUR: usize = 300; // and so many in an hour of the game: then no tree catches

// Rain from this strength puts out what burns under the open sky, after so many seconds of it, and nothing there catches while it lasts.
pub const DOUSES: f64 = 0.5;
pub const DOUSED: (f64, f64) = (8.0, 28.0);

// Water on a part that burns: from so near, and for so many seconds it does not catch again.
pub const WATER_REACH: f64 = 70.0;
pub const WET: f64 = 60.0;

// A burning house is seen and heard: every so many seconds, from so far at most, when a third of it or more burns.
pub const ROARS: f64 = 4.0;
pub const ROAR: f64 = 900.0;

pub const MOST: usize = 160; // parts that burn at once,
pub const HOUSES: usize = 3; // and houses; what is over that waits
pub const SPARE: usize = 1000; // with no more changes than these left in a world nothing more catches outdoors

pub const SPARKS_FROM: f64 = 0.4; // the wind that carries sparks,
pub const SPARKS_FAR: (f64, f64) = (330.0, 830.0); // so far (10 to 25 m),
pub const SPARKS_EVERY: f64 = 12.0; // about one in so many seconds from a part in full flames, in a wind of full strength,
pub const SPARKS_ASIDE: f64 = 0.35; // up to this many radians off the wind's way

pub const SMOKE_FROM: usize = 3; // parts alight in a house after which there is smoke in it,
pub const SMOKE: f64 = 2.0; // which takes this much health a second from who stands upright,
pub const THICK: f64 = 0.5; // once it is so thick
const FILLS: f64 = 6.0; // seconds until a house is full of it,
const CLEARS: f64 = 15.0; // and until it is gone again

// Seconds a thing burns, 0 of what does not. `size`: a tree's (breaking::tree_size).
pub fn lasts(stuff: u8, size: f64) -> f64 {
    match stuff {
        breaking::LEAVES | breaking::PLANKS | breaking::JOINERY | breaking::CLOTH | breaking::TRINKET => 20.0,
        breaking::DOOR | breaking::SHED | breaking::WINDOW => 35.0,
        breaking::SIDING | breaking::PARTITION => HOUSE,
        breaking::TREE => TREE * size,
        _ => 0.0,
    }
}

// How much of the warmth that reaches it a thing takes up: what is green is slow to catch, so a wood does not go up for one tree in calm weather.
pub fn takes(stuff: u8) -> f64 {
    match stuff {
        breaking::TREE => 0.6,
        breaking::LEAVES => 0.7,
        _ => 1.0,
    }
}

// How high it burns, 0 to 1, so many seconds after it caught.
pub fn vigour(age: f64, lasts: f64) -> f64 {
    if age < 0.0 || age >= lasts {
        return 0.0;
    }
    (age / RISES).min(1.0) * ((lasts - age) / (FADES * lasts)).max(EMBERS).min(1.0)
}

fn blown(along: f64, most: f64) -> f64 {
    if along > 0.0 { 1.0 + most * along } else { 1.0 / (1.0 - along) }
}

// The warmth a part in full flames gives another each second, in shares of what sets that alight, across a gap in the open. `along`: the wind's strength on
// the way from the one to the other, below 0 against it. `lower`: the other is a storey or more below it.
pub fn across(gap: f64, along: f64, lower: bool) -> f64 {
    let w = blown(along, WIND);
    let far = gap / (SOFT * w);
    let gives = w / (1.0 + far * far) / CATCH * if lower { LOWER } else { 1.0 };
    if gives < COOLS * LEAST { 0.0 } else { gives }
}

// How far from a part something can get warmth from it, along that wind.
pub fn reach(along: f64) -> f64 {
    let w = blown(along, WIND);
    SOFT * w * (w / CATCH / (COOLS * LEAST) - 1.0).max(0.0).sqrt()
}

// The same between two parts that touch. `up`: the other is above it (1), below it (-1) or level with it (0); `beside`: not straight above or below.
pub fn within(up: i32, beside: bool, along: f64) -> f64 {
    let k = if up == 0 { 1.0 } else if up > 0 { if beside { ABOVE_BESIDE } else { ABOVE } } else if beside { BELOW_BESIDE } else { BELOW };
    let w = if along > 0.0 { 1.0 + DRAUGHT * along } else { 1.0 / (1.0 - 0.4 * along) };
    k * w / CATCH
}

// Does a part give off a spark in this second? `wind`: its strength; `draw`: 0 to 1.
pub fn sparks(vigour: f64, wind: f64, rain: f64, draw: f64) -> bool {
    wind >= SPARKS_FROM && draw * SPARKS_EVERY < vigour * wind * dry(rain)
}

// How thick the smoke in a house is (0 to 1) after dt more seconds with so many of its parts alight.
pub fn smokes(thick: f64, alight: usize, dt: f64) -> f64 {
    if alight >= SMOKE_FROM { (thick + dt / FILLS).min(1.0) } else { (thick - dt / CLEARS).max(0.0) }
}

// What rain leaves of it in the open: nothing from half strength on.
pub fn dry(rain: f64) -> f64 {
    (1.0 - 2.0 * rain).max(0.0).min(1.0)
}

// The warmth of a part after dt seconds in which it got `gets` a second. At 1 it burns.
pub fn warms(heat: f64, gets: f64, dt: f64) -> f64 {
    (heat + (gets - COOLS) * dt).max(0.0)
}

// When a piece of a wooden wall has burnt through, as a share of its part's time. `draw`: the piece's own, 0 to 1.
pub fn through(draw: f64) -> f64 {
    BURNT + (1.0 - BURNT) * draw
}
