// survive_blast - what goes up (docs/design/destruction.md, "Explosives"). G held swings the arm back and shows where the thing will go, the wheel takes the next
// kind, the right button puts it back; let go, it flies, bounces and rolls, or is laid down, and goes up when its time has come. A tap throws at once.
// Whatever goes up, a grenade or a petrol pump, does it by one rule: Survival::blast. The numbers are survival::blast's, fire bottles survive_fire.rs's.
// Ours, not ZombieGame's.

use fang::batch::Batch;
use survival::bag::Stack;
use survival::plough;
use survival::blast::{self, Blast, Throw};
use survival::building::{self, SIDE};
use survival::craft::PROP_CAMPFIRE;
use survival::item::{self, ItemId};
use survival::{breaking, camp, foe, structure, timber, weapon};
use worldgen::furnish::REMOVED;

use crate::breakwall::{self, WallHit};
use crate::doors::{self, DoorAt};
use crate::digest::Mix;
use crate::housechange;
use crate::housewalk::{self, enter_box, piece_block, to_local, to_world, Block, Cut, HouseWalk, STEP_UP};
use crate::obstacle::{Obstacle, KIND_CAR, KIND_FENCE, KIND_ROCK, KIND_STAND, KIND_TRUNK};
use crate::roofs::{self, RoofHole};
use crate::survive::{Aim, Blow, EventKind, Step, Survival, CAR_SHELTER};
use crate::survive_debris::Debris;
use crate::survive_harm::By;
use crate::survive_loot::mix;
use crate::survive_npcs::PLAYER;
use crate::survive_timber::hangs_beyond;
use crate::town::{self, HouseSpec};
use crate::world::World;
use crate::wreck::{made_of, PieceHit};

const FROM_HAND: f64 = 14.0; // over the chest, where it leaves the hand
const SOFT: f64 = 30.0; // slower than this towards what it meets it does not bounce: it rolls
const RESTS: f64 = 12.0; // and slower than this on level ground it lies still
const ARC_STEP: f64 = 1.0 / 30.0;
const ARC_MOST: usize = 90; // points of the way that is shown, to what it first meets
const SMOKES: f64 = 14.0; // seconds that what went up is kept for the picture
const MOST: usize = 24; // things that are lit at once: for one more the oldest goes
const RAISED: f64 = 12.0; // over where it went off: from there it is seen what is between
const SHOVED: f64 = 6.0; // a zombie that lives through it is moved so far,
const REELS: f64 = 0.8; // and reels for so many seconds
const FLUNG: f32 = 175.0; // units a second the dead fly who stood where it kills,
const UPWARDS: f32 = 75.0; // and as many up
const BITS: usize = 24; // flying pieces of what one blast breaks, or about
const BOTTLE: f64 = 17.0; // a gas bottle on the ground stands so high,
const PIERCES: f64 = 5.0; // and a round that passes this near to its middle line goes into it
const SKIN: f64 = 1.5; // a round that comes so near a pump's box has struck it,
const PUMP_HOLDS: f64 = 2.5; // and so many pistol rounds' damage it takes: two do not do it, three do, also from a little off
const TORN: f64 = 2.5; // seconds until a pump that a car has run into goes up: long enough to back away from it,
const LEAKS: f64 = 42.0; // and how wide the petrol burns at its foot until then
const SLOW: [f64; 2] = [2.0, 4.0]; // seconds until what burning petrol reaches goes up, least and most
const WARMS: f64 = 40.0; // what stands so near a lit campfire
const SEATED: f64 = 55.0; // a car reaches so far round who sits in it
const WARM: f64 = 20.0; // goes up after so many seconds

// Something that will go up: it flies, rolls, lies, or sticks to a wall.
#[derive(Clone, Copy)]
pub struct Lit {
    pub id: u32,
    pub kind: u8,     // survival::blast's
    pub what: ItemId, // how it looks
    pub at: [f64; 3], // its middle
    pub v: [f64; 3],  // units a second; all 0: it lies still
    pub off: [f64; 3], // away from what it lies on or sticks to, a unit vector
    pub yaw: f64,     // how it lies,
    pub roll: f64,    // and how far it has tumbled, radians
    pub age: f64,     // seconds since it left the hand
    pub left: f64,    // seconds until it goes up
    pub by: u32,      // whose it is: PLAYER, an NPC's number, 0: nobody's
    pub lies: f64,    // seconds it has lain still
}

// What a blast sets off.
#[derive(Clone, Copy, PartialEq)]
enum SetOff {
    Lit(u32, [f64; 3]),       // one that is lit already, by its number
    Ground(u32),              // a thing that lies on the ground, by its number
    Shelf(i64, i64, u64),     // one of a house's things
    Pump([f64; 3]),           // a petrol pump, by its middle
}

// A pump that has gone up stands on, burnt out: its middle on the ground, half widths along the unit axis (ux, uy) and across it, its height.
#[derive(Clone, Copy)]
pub struct Hull {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub ux: f64,
    pub uy: f64,
    pub hu: f64,
    pub hv: f64,
    pub high: f64,
}

// A petrol pump, by its box: the two of a station (premises.rs) and the one of an airbase's fuel depot (airbase.rs).
fn is_pump(o: &Obstacle) -> bool {
    let tall = o.top - o.z0;
    (o.kind == KIND_STAND && o.hu == 13.0 && o.hv == 10.0 && (tall - 78.0).abs() < 0.5) || (o.kind == KIND_FENCE && o.hu == 24.0 && o.hv == 16.0 && (tall - 70.0).abs() < 0.5)
}

fn pump_hull(o: &Obstacle) -> Hull {
    let z = o.z0 + if o.kind == KIND_STAND { 10.0 } else { 8.0 }; // (its box begins a little under the ground)
    Hull { x: o.x, y: o.y, z: z, ux: o.ux, uy: o.uy, hu: o.hu, hv: o.hv, high: o.top - z }
}

fn pump_middle(o: &Obstacle) -> [f64; 3] {
    let h = pump_hull(o);
    [h.x, h.y, h.z + h.high * 0.5]
}

// Is the point in the pump's box, `grow` wider all round?
fn in_box(o: &Obstacle, p: [f64; 3], grow: f64) -> bool {
    let (dx, dy) = (p[0] - o.x, p[1] - o.y);
    (dx * o.ux + dy * o.uy).abs() <= o.hu + grow && (dy * o.ux - dx * o.uy).abs() <= o.hv + grow && p[2] >= o.z0 - grow && p[2] <= o.top + grow
}

// How near the way from a to b passes the upright line over `foot`, `high` long.
fn passes(a: [f64; 3], b: [f64; 3], foot: [f64; 3], high: f64) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    // the nearest is where the way comes nearest to the line in plan, or to one of its ends
    let flat = d[0] * d[0] + d[1] * d[1];
    let mut tries = [0.0; 3];
    tries[0] = if flat > 0.0 { ((foot[0] - a[0]) * d[0] + (foot[1] - a[1]) * d[1]) / flat } else { 0.0 };
    for (k, z) in [foot[2], foot[2] + high].iter().enumerate() {
        let long = flat + d[2] * d[2];
        tries[k + 1] = if long > 0.0 { ((foot[0] - a[0]) * d[0] + (foot[1] - a[1]) * d[1] + (*z - a[2]) * d[2]) / long } else { 0.0 };
    }
    let mut best = 1.0e18;
    for t in tries {
        let t = t.max(0.0).min(1.0);
        let p = [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t];
        best = f64::min(best, upright(p, foot[0], foot[1], foot[2], high));
    }
    best
}

// Seconds until another goes up that stands at `at`: its place's, not the dice's.
fn chain_after(at: [f64; 3]) -> f64 {
    let n = mix(mix(at[0] as i64 as u32, at[1] as i64 as u32), at[2] as i64 as u32) % 1000;
    blast::CHAIN[0] + (blast::CHAIN[1] - blast::CHAIN[0]) * (n as f64) / 1000.0
}

// What has gone up, for the picture: it is kept as long as its smoke.
#[derive(Clone, Copy)]
pub struct Boom {
    pub id: u32,
    pub kind: u8,
    pub at: [f64; 3],
    pub ground: f64, // under it
    pub age: f64,
}

// Where a thing would be laid down: its middle, the way off what holds it, how it lies.
#[derive(Clone, Copy)]
pub struct Place {
    pub at: [f64; 3],
    pub off: [f64; 3],
    pub yaw: f64,
}

pub struct Blasts {
    pub lit: Vec<Lit>,
    pub booms: Vec<Boom>,
    pub chosen: ItemId,  // what G throws or lays
    pub held: f64,       // seconds G has been held with something to throw, 0: it is not
    pub arc: Vec<[f64; 3]>, // where it would go, while the picture shows it: from the hand to what it first meets,
    pub on: Vec<[f64; 3]>,  // and on from there, to where it comes to lie or goes up
    pub lays: Option<Place>, // where it would be laid
    pub dazed: f64,      // how dazed the player still is, 0 to 1 (survival::blast::dazes)
    put_back: bool,      // the right button has put it back, and G is still down
    wait: f64,
    next: u32,
    spare: Option<Debris>, // takes what flies of the walls while a blast breaks them: it makes its own few
    pub hulls: Vec<Hull>, // the pumps that have gone up
    pub cars: Vec<(f64, f64, f64, u32)>, // the cars that what went up in this step has met: where, the part of a common one's condition, and whose doing
    pub seat: (f64, u32),        // the same for the one the player sits in, which is no thing of the world (game.rs hands both to Cars)
    worn: Vec<(f64, f64, f64)>,  // pumps that rounds have gone into: where, and the damage so far
    heats: Vec<(SetOff, f64)>,   // what stands by a campfire, and for how many seconds
}

impl Blasts {
    pub fn new() -> Blasts {
        Blasts { lit: Vec::new(), booms: Vec::new(), chosen: item::FIRE_BOTTLE, held: 0.0, arc: Vec::new(), on: Vec::new(), lays: None, dazed: 0.0, put_back: false, wait: 0.0, next: 1, spare: None, hulls: Vec::new(), cars: Vec::new(), seat: (0.0, 0), worn: Vec::new(), heats: Vec::new() }
    }

    // Are the hands at it (the buttons and the wheel are for this, then)?
    pub fn busy(&self) -> bool {
        self.held > 0.0 || self.put_back
    }

    // For Game::fingerprint. (Nothing while nothing is lit.)
    pub(crate) fn mix(&self, m: &mut Mix) {
        for l in self.lit.iter() {
            m.int(l.kind as i64);
            for k in 0..3 {
                m.long(l.at[k]);
                m.long(l.v[k]);
            }
            m.long(l.left);
        }
        for h in self.hulls.iter() {
            m.long(h.x);
            m.long(h.y);
        }
        for w in self.worn.iter() {
            m.long(w.0);
            m.long(w.2);
        }
        for h in self.heats.iter() {
            m.long(h.1);
        }
    }
}

// Off what it strikes, whose way out is `n` (a unit vector). How fast it came at it.
fn thrown_back(v: &mut [f64; 3], n: [f64; 3], t: &Throw) -> f64 {
    let into = -(v[0] * n[0] + v[1] * n[1] + v[2] * n[2]);
    if into <= 0.0 {
        return 0.0;
    }
    let (back, along) = if into < SOFT { (0.0, 1.0) } else { (t.bounce, t.slides) };
    for k in 0..3 {
        v[k] = (v[k] + n[k] * into) * along + n[k] * into * back;
    }
    into
}

// The way out of the wall, trunk or car that a small ball at `p`, which came the way `v`, is in or against. None: it is a floor or a ceiling, or nothing.
fn way_out(world: &World, p: [f64; 3], v: [f64; 3], r: f64, scratch: &mut Vec<Obstacle>) -> Option<[f64; 3]> {
    let long = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if long < 1.0e-6 {
        return None;
    }
    let (x0, y0) = (p[0] + v[0] / long, p[1] + v[1] / long);
    let (mut x, mut y) = (x0, y0);
    if !world.collide_solid(&mut x, &mut y, r + 3.0, p[2], scratch) {
        return None;
    }
    let (dx, dy) = (x - x0, y - y0);
    let d = (dx * dx + dy * dy).sqrt();
    if d < 1.0e-6 {
        None
    } else {
        Some([dx / d, dy / d, 0.0])
    }
}

// One step of a thing that flies or rolls. How fast it came at what it met (0: at nothing).
fn fly(world: &World, at: &mut [f64; 3], v: &mut [f64; 3], t: &Throw, dt: f64, scratch: &mut Vec<Obstacle>) -> f64 {
    v[2] -= blast::GRAVITY * dt;
    let from = *at;
    let mut to = [from[0] + v[0] * dt, from[1] + v[1] * dt, from[2] + v[2] * dt];
    let mut struck = 0.0f64;
    if let Some(k) = world.sight_blocked(from, to, scratch) {
        // this side of what it met
        let k = (k - 0.15).max(0.0);
        for i in 0..3 {
            to[i] = from[i] + (to[i] - from[i]) * k;
        }
        let long = (v[0] * v[0] + v[1] * v[1]).sqrt();
        let n = match way_out(world, to, *v, t.half, scratch) {
            Some(n) => n,
            None if v[2].abs() > long * 0.3 || long < 1.0 => [0.0, 0.0, if v[2] > 0.0 { -1.0 } else { 1.0 }],
            None => [-v[0] / long, -v[1] / long, 0.0],
        };
        struck = thrown_back(v, n, t);
    }
    // the ground, a floor, a roof: nothing that is higher than where it was
    let low = world.stand(to[0], to[1], from[2] - STEP_UP + 1.0) + t.half;
    if to[2] <= low {
        to[2] = low;
        let z = to[2] - STEP_UP + 1.0;
        let h = |x: f64, y: f64| world.stand(to[0] + x, to[1] + y, z).max(low - 8.0).min(low + 8.0);
        let (sx, sy) = ((h(4.0, 0.0) - h(-4.0, 0.0)) / 8.0, (h(0.0, 4.0) - h(0.0, -4.0)) / 8.0);
        let k = 1.0 / (1.0 + sx * sx + sy * sy).sqrt();
        struck = struck.max(thrown_back(v, [-sx * k, -sy * k, k], t));
        let fast = (v[0] * v[0] + v[1] * v[1]).sqrt();
        if v[2].abs() < SOFT {
            let keeps = if fast > 1.0e-6 { ((fast - t.rolls * dt) / fast).max(0.0) } else { 0.0 };
            v[0] *= keeps;
            v[1] *= keeps;
            if fast * keeps < RESTS && sx * sx + sy * sy < 0.04 {
                *v = [0.0, 0.0, 0.0];
            }
        }
    }
    *at = to;
    struck
}

// ---- what a blast meets

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

// The way from where it went off to (x, y), a unit vector in plan.
fn away(at: [f64; 3], x: f64, y: f64) -> (f64, f64) {
    let (dx, dy) = (x - at[0], y - at[1]);
    let d = (dx * dx + dy * dy).sqrt();
    if d > 1.0e-6 { (dx / d, dy / d) } else { (1.0, 0.0) }
}

// The point of a box of a house's frame that is nearest to p (of that frame), `inset` inside its edges where it is wide enough.
fn near_point(p: [f64; 3], b: &Block, inset: f64) -> [f64; 3] {
    let within = |v: f64, lo: f64, hi: f64| if hi - lo <= inset * 2.0 { (lo + hi) * 0.5 } else { v.max(lo + inset).min(hi - inset) };
    [within(p[0], b.a0, b.a1), within(p[1], b.f0, b.f1), within(p[2], b.z0, b.z1)]
}

// Is the floor of an upper storey of an open house between them? (The walls do not know of floors: sight_blocked looks through them.)
fn floor_between(world: &World, from: [f64; 3], to: [f64; 3]) -> bool {
    if (from[2] - to[2]).abs() < 1.0 {
        return false;
    }
    let (mx, my) = ((from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5);
    let half = apart(from, to) * 0.5;
    for i in 0..world.slots.len() {
        if !world.slots[i].live {
            continue;
        }
        for h in world.slots[i].open.iter() {
            if h.storeys < 2 || (h.cx - mx).abs() > h.reach + half || (h.cy - my).abs() > h.reach + half {
                continue;
            }
            let (pa, pf) = to_local(&h.spec, from[0], from[1]);
            let (qa, qf) = to_local(&h.spec, to[0], to[1]);
            let ground = h.floor_z(0);
            for b in h.floors.iter() {
                if b.z1 > ground + 1.0 && enter_box([pa, pf, from[2]], [qa, qf, to[2]], b, 0.0) < 1.0 {
                    return true;
                }
            }
        }
    }
    false
}

// Where the rays of a blast go out from, and the box it was in (a pump, a car), which is not in their way.
#[derive(Clone, Copy)]
struct Rays {
    p: [f64; 3],
    own: Option<Obstacle>,
}

// Is there nothing between them but what stands at `to` itself, within `own` of it?
fn open_to(world: &World, rays: Rays, to: [f64; 3], own: f64, scratch: &mut Vec<Obstacle>) -> bool {
    let mut from = rays.p;
    let mut len = apart(from, to);
    if len <= own {
        return true;
    }
    // (on from the last of the way that is in what it went up in: a car is up to 100 from its middle to its corner)
    if let Some(o) = rays.own {
        let mut leaves = 0.0;
        for n in 1..54 {
            let t = (2.0 * n as f64 / len).min(1.0);
            if in_box(&o, [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t, from[2] + (to[2] - from[2]) * t], 0.5) {
                leaves = (2.0 * (n + 1) as f64 / len).min(1.0);
            }
        }
        for k in 0..3 {
            from[k] += (to[k] - from[k]) * leaves;
        }
        len = apart(from, to);
        if len <= own {
            return true;
        }
    }
    if let Some(t) = world.sight_blocked(from, to, scratch) {
        if t * len < len - own {
            return false;
        }
    }
    !floor_between(world, from, to)
}

// The rays of a blast that goes off at `at`: from over it, and clear of what that was in.
fn rays_from(world: &World, at: [f64; 3], scratch: &mut Vec<Obstacle>) -> Rays {
    world.obstacles_near(at[0], at[1], 2.0, scratch);
    let own = scratch.iter().find(|o| (o.kind == KIND_CAR || is_pump(o)) && in_box(o, at, 1.0)).copied();
    let mut p = [at[0], at[1], at[2] + RAISED];
    for _i in 0..12 {
        if !world.sight_blocked(p, [p[0] + 0.5, p[1], p[2]], scratch).map_or(false, |t| t <= 0.0) {
            break;
        }
        p[2] += 8.0;
    }
    Rays { p: p, own: own }
}

// How far one whose feet are at (x, y, z), so tall, is from it: from the nearest point of the line up through them.
fn upright(at: [f64; 3], x: f64, y: f64, z: f64, tall: f64) -> f64 {
    apart(at, [x, y, at[2].max(z).min(z + tall)])
}

// How much of them something is between: the rays to the chest and to the knees that are stopped.
fn stopped(world: &World, from: Rays, x: f64, y: f64, z: f64, tall: f64, scratch: &mut Vec<Obstacle>) -> u8 {
    let mut n = 0;
    for part in [0.7, 0.27] {
        n += if open_to(world, from, [x, y, z + tall * part], 2.0, scratch) { 0 } else { 1 };
    }
    n
}

// What of the harm gets to them then.
fn share(stopped: u8) -> f64 {
    if stopped == 0 { 1.0 } else if stopped == 1 { 0.5 } else { blast::COVERED }
}

// What stands there and takes something, judged before any of it gives way. Each with the part of its strength it loses, or the damage, and
// the way it is pushed.
struct Struck {
    walls: Vec<(WallHit, f64, [f64; 3])>, // the piece, its part, its middle
    doors: Vec<(DoorAt, f64, (f64, f64))>,
    furniture: Vec<(PieceHit, u8, f64, f64, (f64, f64))>, // stuff, size, part
    forts: Vec<(u32, f64)>,                               // by number, the damage
    cubes: Vec<([f64; 3], f64)>,                          // by place
    props: Vec<(u32, f64)>,                               // by number, the damage
    things: Vec<(Obstacle, u8, f64, f64, (f64, f64))>,    // stuff, size, part
    logs: Vec<(usize, u8, f64, f64)>,                     // the log, the length, the part, how far
    cars: Vec<(f64, f64, f64)>,                           // where it stands, the part of a common one's condition
    roof: Option<(HouseSpec, f64, f64)>,                  // of which house, how wide the hole is each way, the roof's height there
}

// The piece of a wall whose cut is `c`: how far it is from the blast, and whether the blast sees it (then its middle too).
fn cut_met(world: &World, h: &HouseWalk, c: &Cut, at: [f64; 3], from: Rays, most: f64, scratch: &mut Vec<Obstacle>) -> Option<(f64, [f64; 3])> {
    let (a, f) = to_local(&h.spec, at[0], at[1]);
    let p = [a, f, at[2]];
    let b = doors::hole(c);
    let near = near_point(p, &b, 0.0);
    let d = apart(p, near);
    if d >= most {
        return None;
    }
    // on the face of the wall that is turned to the blast
    let across = if c.along_i { f } else { a };
    let face = if across < (c.t0 + c.t1) * 0.5 { c.t0 - 1.0 } else { c.t1 + 1.0 };
    let mid = [(b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5, (b.z0 + b.z1) * 0.5];
    for mut q in [near_point(p, &b, 3.0), mid] {
        q[if c.along_i { 1 } else { 0 }] = face;
        let (x, y) = to_world(&h.spec, q[0], q[1]);
        if open_to(world, from, [x, y, q[2]], 3.0, scratch) {
            let (x, y) = to_world(&h.spec, mid[0], mid[1]);
            return Some((d, [x, y, mid[2]]));
        }
    }
    None
}

// The windows and the pieces of the walls of one open house that the blast takes something from.
fn walls_met(world: &World, slot: usize, house: usize, b: &Blast, at: [f64; 3], from: Rays, out: &mut Vec<(WallHit, f64, [f64; 3])>, scratch: &mut Vec<Obstacle>) {
    let h = &world.slots[slot].open[house];
    let (a, f) = to_local(&h.spec, at[0], at[1]);
    // the panes go as far as the blast hurts
    for c in h.cuts.iter() {
        if c.door || h.window_gone(c) {
            continue;
        }
        if let Some((_d, mid)) = cut_met(world, h, c, at, from, b.hurts, scratch) {
            out.push((WallHit { t: 0.0, slot: slot, house: house, cut: *c, stuff: breaking::WINDOW }, 1.0, mid));
        }
    }
    let p = [a, f, at[2]];
    for i in 0..h.walls.len() {
        let w = h.walls[i];
        let stuff = match h.wall_stuff(i) {
            Some(s) => s,
            None => continue,
        };
        let full = blast::strength(stuff);
        if full <= 0.0 || apart(p, near_point(p, &w.b, 0.0)) >= b.reach {
            continue;
        }
        let u = if w.along_i { a } else { f };
        for column in h.wall_columns(i).iter() {
            if column.is_empty() {
                continue;
            }
            let (lo, hi) = (column[0].0.lo, column[0].0.hi);
            let du = (lo - u).max(u - hi).max(0.0);
            if du >= b.reach {
                continue;
            }
            for &(cut, window) in column.iter() {
                if window {
                    continue; // windows were checked above
                }
                let m = WallHit { t: 0.0, slot: slot, house: house, cut: cut, stuff: stuff };
                if world.wall_gone(&m) {
                    continue;
                }
                if let Some((d, mid)) = cut_met(world, h, &cut, at, from, b.reach, scratch) {
                    out.push((m, blast::rounds(b, d) / full, mid));
                }
            }
        }
    }
}

// The point of it that is nearest to `p`.
fn near_in(o: &Obstacle, p: [f64; 3]) -> [f64; 3] {
    let (dx, dy) = (p[0] - o.x, p[1] - o.y);
    let (x, y) = if o.is_box() {
        let u = (dx * o.ux + dy * o.uy).max(-o.hu).min(o.hu);
        let v = (dy * o.ux - dx * o.uy).max(-o.hv).min(o.hv);
        (o.x + u * o.ux - v * o.uy, o.y + u * o.uy + v * o.ux)
    } else {
        let k = (o.hu / (dx * dx + dy * dy).sqrt().max(o.hu).max(1.0e-6)).min(1.0);
        (o.x + dx * k, o.y + dy * k)
    };
    [x, y, p[2].max(o.z0).min(o.top)]
}

// The roof that it opens: of the house in whose top storey it goes up, in whose loft or on whose roof. How wide a hole it tears each way, and the
// roof's height there. (It has to get through the ceiling and the tiles: under a high ridge only what goes up near them does.)
fn roof_met(h: &HouseWalk, b: &Blast, at: [f64; 3]) -> Option<(HouseSpec, f64, f64)> {
    if !roofs::may_open(&h.spec) || !housechange::over(&h.spec, at[0], at[1], 0.0) || at[2] < h.floor_z(h.storeys - 1) - 1.0 {
        return None;
    }
    let roof = town::house_obstacle(&h.spec).roof_at(at[0], at[1]);
    let bears = if h.spec.pitched { timber::ROOF_TILED } else { timber::ROOF_FLAT };
    let wide = blast::opens(b, (roof - at[2]).abs(), bears);
    if wide * 2.0 < timber::HOLE_LEAST { None } else { Some((h.spec, wide, roof)) }
}

// Everything that stands there and takes something from it.
fn struck(world: &World, s: &Survival, b: &Blast, at: [f64; 3], from: Rays, scratch: &mut Vec<Obstacle>) -> Struck {
    let mut out = Struck { walls: Vec::new(), doors: Vec::new(), furniture: Vec::new(), forts: Vec::new(), cubes: Vec::new(), props: Vec::new(), things: Vec::new(), logs: Vec::new(), cars: Vec::new(), roof: None };
    let door = blast::strength(breaking::DOOR);
    for i in 0..world.slots.len() {
        if !world.houses || !world.slots[i].live {
            continue;
        }
        for k in 0..world.slots[i].open.len() {
            let h = &world.slots[i].open[k];
            if (h.cx - at[0]).abs() > h.reach + b.hurts || (h.cy - at[1]).abs() > h.reach + b.hurts {
                continue;
            }
            walls_met(world, i, k, b, at, from, &mut out.walls, scratch);
            out.roof = out.roof.or_else(|| roof_met(h, b, at));
            let (a, f) = to_local(&h.spec, at[0], at[1]);
            let p = [a, f, at[2]];
            for n in 0..h.doors.len() {
                let d = match h.door_block(n) {
                    Some(d) => d,
                    None => continue,
                };
                let near = near_point(p, &d, 0.0);
                let part = blast::rounds(b, apart(p, near)) / door;
                let who = DoorAt { slot: i, house: k, n: n };
                if part <= 0.0 || !world.door_breaks(who) {
                    continue;
                }
                // on its face that is turned to the blast
                let mut q = near_point(p, &d, 3.0);
                let thin = if d.a1 - d.a0 < d.f1 - d.f0 { 0 } else { 1 };
                let (lo, hi) = if thin == 0 { (d.a0, d.a1) } else { (d.f0, d.f1) };
                q[thin] = if p[thin] < (lo + hi) * 0.5 { lo - 1.0 } else { hi + 1.0 };
                let (x, y) = to_world(&h.spec, q[0], q[1]);
                if open_to(world, from, [x, y, q[2]], 3.0, scratch) {
                    out.doors.push((who, part, away(at, x, y)));
                }
            }
            let plan = match housewalk::find_plan(&world.plans, &h.spec) {
                Some(p) if world.plans[p].ready() => p,
                _ => continue,
            };
            for n in 0..world.plans[plan].pieces.len() {
                let piece = world.plans[plan].pieces[n];
                if piece.state == REMOVED {
                    continue;
                }
                let (stuff, size) = match made_of(piece.kind) {
                    Some((_name, stuff, size)) => (stuff, size),
                    None => continue,
                };
                let block = piece_block(&h.spec, &piece);
                let near = near_point(p, &block, 0.0);
                let full = blast::strength(stuff) * size;
                let part = if full > 0.0 { blast::rounds(b, apart(p, near)) / full } else { 0.0 };
                if part <= 0.0 {
                    continue;
                }
                let q = near_point(p, &block, 1.0);
                let (x, y) = to_world(&h.spec, q[0], q[1]);
                if open_to(world, from, [x, y, q[2]], 6.0, scratch) {
                    let m = PieceHit { t: 0.0, slot: i, house: k, plan: plan, n: n, piece: piece };
                    out.furniture.push((m, stuff, size, part, away(at, x, y)));
                }
            }
        }
    }
    // boards over windows and patches (a door's bar is met with its door)
    for f in world.doors.forts.iter() {
        if f.stage == 0 || f.kind == structure::BAR {
            continue;
        }
        let d = (apart(at, [f.x, f.y, f.z]) - (f.cut.hi - f.cut.lo) * 0.5).max(0.0);
        let (stuff, size) = structure::face(f.kind, f.stage);
        let full = blast::strength(stuff) * size;
        let part = if full > 0.0 { blast::rounds(b, d) / full } else { 0.0 };
        let way = away(at, f.x, f.y);
        if part > 0.0 && open_to(world, from, [f.x - way.0 * 2.0, f.y - way.1 * 2.0, f.z], 10.0, scratch) {
            out.forts.push((f.id, part * structure::strength(f.kind, f.stage)));
        }
    }
    for c in world.blocks.list.iter() {
        // (in its own frame: a wall of a house of one's own is thin and high, and stands any way round)
        let cube = c.box_of();
        let nearest = |p: [f64; 3], inset: f64| {
            if c.pitched() {
                return c.near_roof(p, -inset);
            }
            let (u, v) = c.local(p[0], p[1]);
            let q = near_point([u, v, p[2]], &cube, inset);
            let (x, y) = c.world(q[0], q[1]);
            [x, y, q[2]]
        };
        let near = nearest(at, 0.0);
        let def = building::def(c.kind);
        let full = blast::strength(def.stuff) * def.size;
        let part = if full > 0.0 { blast::rounds(b, apart(at, near)) / full } else { 0.0 };
        if part > 0.0 && open_to(world, from, nearest(from.p, if c.framed() { -1.0 } else { 2.0 }), 8.0, scratch) {
            out.cubes.push(([c.x, c.y, c.z], part));
        }
    }
    for p in s.craft.props.iter() {
        let (stuff, size) = camp::stuff(p.kind);
        let full = blast::strength(stuff) * size;
        let d = upright(at, p.x, p.y, p.z, 28.0);
        let part = if full > 0.0 { blast::rounds(b, d) / full } else { 0.0 };
        if part > 0.0 && open_to(world, from, [p.x, p.y, p.z + 14.0], 24.0, scratch) {
            out.props.push((p.id, part * camp::bears(p.kind)));
        }
    }
    // fences, hedges, benches, posts, sheds and trees
    let mut near: Vec<Obstacle> = Vec::new();
    world.obstacles_near(at[0], at[1], b.reach + 20.0 + from.own.map_or(0.0, |o| o.hu), &mut near);
    for o in near.iter() {
        if o.kind == KIND_ROCK || is_pump(o) {
            continue;
        }
        let car = o.kind == KIND_CAR;
        let (stuff, size) = match breakwall::stuff_of(o) {
            Some(q) => q,
            None => continue,
        };
        let q = near_in(o, at);
        let full = if car { blast::CAR } else { blast::strength(stuff) * size };
        // (from a car that goes up to the next one it is as far as from its side or its end)
        let d = match from.own {
            Some(own) if car => apart(near_in(&own, q), q),
            _ => apart(at, q),
        };
        let part = if full > 0.0 { blast::rounds(b, d) / full } else { 0.0 };
        let way = away(at, o.x, o.y);
        // (a trunk stops the sight itself; a fence does not)
        let own = if o.kind == KIND_TRUNK { o.hu + 6.0 } else { 6.0 };
        if part > 0.0 && open_to(world, from, [q[0], q[1], q[2].max(from.p[2] - RAISED + 4.0).min(o.top)], own, scratch) {
            if car {
                out.cars.push((o.x, o.y, part));
            } else {
                out.things.push((*o, stuff, size, part, way));
            }
        }
    }
    // what lies of felled trees
    for i in 0..world.logs.list.len() {
        let l = &world.logs.list[i];
        if !l.lies() {
            continue;
        }
        for k in 0..l.n {
            if !l.has(k) {
                continue;
            }
            let (h0, h1) = l.ends(k);
            let mut d = 1.0e9;
            let mut to = [0.0; 3];
            for h in [h0, (h0 + h1) * 0.5, h1] {
                let p = l.point(h);
                let e = (apart(at, p) - l.thick(h)).max(0.0);
                if e < d {
                    d = e;
                    to = p;
                }
            }
            let part = blast::rounds(b, d) / blast::strength(l.stuff());
            if part > 0.0 && open_to(world, from, to, l.thick(h0) + 8.0, scratch) {
                out.logs.push((i, k, part, d));
            }
        }
    }
    out
}

impl Survival {
    // How it would leave the hand now: from where, and how fast.
    fn leaves_hand(&self, aim: &Aim, t: &Throw) -> ([f64; 3], [f64; 3]) {
        let (c, d) = (aim.chest, aim.dir);
        ([c[0], c[1], c[2] + FROM_HAND], [d[0] * t.speed, d[1] * t.speed, (d[2] + t.lift) * t.speed])
    }

    // Where one who looks so would lay `what`: a charge on the wall before him, or on the ground; a gas bottle stands on the ground. None: there is no room.
    fn laid_at(&mut self, world: &World, aim: &Aim, what: ItemId) -> Option<Place> {
        let t = blast::throw(what);
        let (c, d) = (aim.chest, aim.dir);
        let to = [c[0] + d[0] * blast::LAYS, c[1] + d[1] * blast::LAYS, c[2] + d[2] * blast::LAYS];
        let yaw = fang::math::atan2(-d[0] as f32, -d[1] as f32) as f64;
        let k = world.sight_blocked(c, to, &mut self.scratch);
        let part = (k.unwrap_or(1.0) - 0.03).max(0.0);
        let p = [c[0] + (to[0] - c[0]) * part, c[1] + (to[1] - c[1]) * part, c[2] + (to[2] - c[2]) * part];
        if what == item::CHARGE && k.is_some() {
            if let Some(n) = way_out(world, p, d, 0.0, &mut self.scratch) {
                return Some(Place { at: [p[0] + n[0] * t.half * 0.5, p[1] + n[1] * t.half * 0.5, p[2]], off: n, yaw: fang::math::atan2(-n[0] as f32, -n[1] as f32) as f64 });
            }
        }
        // on what is under that place, or before the feet
        let (mut x, mut y) = (p[0], p[1]);
        let feet = self.player.z;
        world.collide_solid(&mut x, &mut y, t.half + 3.0, feet, &mut self.scratch);
        let z = world.stand(x, y, feet);
        if (z - feet).abs() > STEP_UP + 1.0 {
            return None;
        }
        Some(Place { at: [x, y, z + t.half], off: [0.0, 0.0, 1.0], yaw: yaw })
    }

    // The arm: G is `down`, `back` is the right button's click and `turns` the wheel's. What leaves the hand in this step.
    pub fn arm_step(&mut self, s: &Step, world: &World, may: bool, down: bool, back: bool, turns: i32) -> Option<ItemId> {
        self.blasts.wait -= s.dt;
        self.blasts.arc.clear();
        self.blasts.on.clear();
        self.blasts.lays = None;
        let mut has = [false; 5];
        for k in 0..has.len() {
            has[k] = self.bag.count(blast::ORDER[k]) > 0;
        }
        let was = self.blasts.held > 0.0;
        let what = blast::chosen(self.blasts.chosen, &has, if was { turns } else { 0 });
        let what = match what {
            Some(w) if may && !self.dead => w,
            _ => {
                self.blasts.held = 0.0;
                self.blasts.put_back = self.blasts.put_back && down;
                return None;
            }
        };
        self.blasts.chosen = what;
        if !down {
            self.blasts.held = 0.0;
            let goes = was && self.blasts.wait <= 0.0;
            self.blasts.put_back = false;
            if goes {
                self.blasts.wait = blast::WAIT;
                return Some(what);
            }
            return None;
        }
        if was && back {
            self.blasts.put_back = true;
            self.blasts.held = 0.0;
        }
        if self.blasts.put_back {
            return None;
        }
        self.blasts.held += s.dt;
        if self.blasts.held < blast::SHOWS {
            return None;
        }
        let t = blast::throw(what);
        if t.speed <= 0.0 {
            self.blasts.lays = self.laid_at(world, &s.aim, what);
        } else if self.mode.arc {
            let (mut at, mut v) = self.leaves_hand(&s.aim, &t);
            let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
            self.blasts.arc.push(at);
            while self.blasts.arc.len() < ARC_MOST {
                let met = fly(world, &mut at, &mut v, &t, ARC_STEP, &mut scratch) > 0.0;
                self.blasts.arc.push(at);
                if met {
                    break;
                }
            }
            // (a fire bottle breaks there, what has a fuse bounces and rolls)
            let fuse = blast::of_item(what).map_or(0.0, |k| blast::def(k).fuse);
            for _n in self.blasts.arc.len()..(fuse / ARC_STEP) as usize {
                if v == [0.0, 0.0, 0.0] {
                    break;
                }
                fly(world, &mut at, &mut v, &t, ARC_STEP, &mut scratch);
                self.blasts.on.push(at);
            }
            self.scratch = scratch;
        }
        None
    }

    // Once a step: what left the hand is on its way, what is lit burns down, and what has burnt down goes up.
    pub fn blast_step(&mut self, s: &Step, world: &mut World, out: Option<ItemId>) {
        self.blasts.dazed = (self.blasts.dazed - s.dt / blast::DAZED).max(0.0);
        for b in self.blasts.booms.iter_mut() {
            b.age += s.dt;
        }
        self.blasts.booms.retain(|b| b.age < SMOKES);
        if let Some(what) = out.filter(|w| *w != item::FIRE_BOTTLE) {
            self.let_go(s, world, what);
        }
        self.heat_step(s.dt, world);
        if self.blasts.lit.is_empty() {
            return;
        }
        let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
        for i in 0..self.blasts.lit.len() {
            let mut l = self.blasts.lit[i];
            let was = l.left;
            l.age += s.dt;
            l.left -= s.dt;
            l.lies = if l.v == [0.0, 0.0, 0.0] { l.lies + s.dt } else { 0.0 };
            if l.v != [0.0, 0.0, 0.0] {
                let struck = fly(world, &mut l.at, &mut l.v, &blast::throw(l.what), s.dt, &mut scratch);
                l.roll += (l.v[0] * l.v[0] + l.v[1] * l.v[1]).sqrt() * s.dt * 0.03;
                if struck > SOFT {
                    self.event(EventKind::Bounces, l.at[0], l.at[1], l.at[2], struck);
                }
            }
            // a pipe bomb and a charge are heard to burn down: once a second, and four times in each of the last two
            let beat = if l.left < 2.0 { 0.25 } else { 1.0 };
            if (l.kind == blast::PIPE_BOMB || l.kind == blast::CHARGE) && (was / beat).floor() != (l.left / beat).floor() && l.left > 0.0 {
                self.event(EventKind::Beeps, l.at[0], l.at[1], l.at[2], l.left);
            }
            self.blasts.lit[i] = l;
        }
        self.scratch = scratch;
        // one a step: what is due at the same time goes up in the steps after it
        if let Some(i) = self.blasts.lit.iter().position(|l| l.left <= 0.0) {
            let l = self.blasts.lit.remove(i);
            self.blast(world, l.kind, l.at, l.by);
        }
    }

    // `what` leaves the hand: it flies, or is laid down.
    fn let_go(&mut self, s: &Step, world: &World, what: ItemId) {
        let t = blast::throw(what);
        let place = if t.speed > 0.0 {
            None
        } else {
            match self.laid_at(world, &s.aim, what) {
                Some(p) => Some(p),
                None => return,
            }
        };
        if self.bag.spend(what, 1) != 1 {
            return;
        }
        let (at, v) = self.leaves_hand(&s.aim, &t);
        match (blast::of_item(what), place) {
            (Some(kind), None) => {
                self.light(kind, what, at, v, blast::def(kind).fuse, PLAYER);
                self.event(EventKind::Throws, at[0], at[1], at[2], what as f64);
            }
            (Some(kind), Some(p)) => {
                self.light(kind, what, p.at, [0.0, 0.0, 0.0], blast::def(kind).fuse, PLAYER);
                if let Some(l) = self.blasts.lit.last_mut() {
                    l.off = p.off;
                    l.yaw = p.yaw;
                }
                self.event(EventKind::Lays, p.at[0], p.at[1], p.at[2], what as f64);
            }
            (None, Some(p)) => {
                // a gas bottle is a thing that lies there, to be taken up again
                let _ = self.loot.lay(p.at[0], p.at[1], p.at[2] - t.half, Stack { item: what, count: 1 }, Vec::new());
                self.event(EventKind::Lays, p.at[0], p.at[1], p.at[2], what as f64);
            }
            (None, None) => {}
        }
    }

    // Something is lit, and goes up `left` seconds from now.
    pub fn light(&mut self, kind: u8, what: ItemId, at: [f64; 3], v: [f64; 3], left: f64, by: u32) {
        if self.blasts.lit.len() >= MOST {
            self.blasts.lit.remove(0);
        }
        let id = self.blasts.next;
        self.blasts.next = id.wrapping_add(1);
        let yaw = fang::math::atan2(-v[0] as f32, -v[1] as f32) as f64;
        self.blasts.lit.push(Lit { id: id, kind: kind, what: what, at: at, v: v, off: [0.0, 0.0, 1.0], yaw: yaw, roll: 0.0, age: 0.0, left: left, by: by, lies: 0.0 });
    }

    // Something of this kind goes up at `at`, lit by `by`. The one way for all of them, and all of it in this step: first the living are hurt, as the
    // walls stand before it, then the walls and things, then what else it sets off.
    pub fn blast(&mut self, world: &mut World, kind: u8, at: [f64; 3], by: u32) {
        let b = blast::def(kind);
        let id = self.blasts.next;
        self.blasts.next = id.wrapping_add(1);
        let ground = world.stand(at[0], at[1], at[2]);
        self.blasts.booms.push(Boom { id: id, kind: kind, at: at, ground: ground, age: 0.0 });
        self.event(EventKind::Explodes, at[0], at[1], at[2], kind as f64);
        self.foes.noise(at[0], at[1], at[2], b.heard);
        let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
        // the pump it is, if it is one that goes up: burnt out from now on
        let mut pump = false;
        if kind == blast::FUEL {
            world.obstacles_near(at[0], at[1], 30.0, &mut scratch);
            for o in scratch.iter() {
                if is_pump(o) && in_box(o, at, 1.0) && !self.gone_up(o) {
                    self.blasts.hulls.push(pump_hull(o));
                    self.blasts.worn.retain(|w| (w.0, w.1) != (o.x, o.y));
                    pump = true;
                }
            }
        }
        let from = rays_from(world, at, &mut scratch);
        let hit = struck(world, self, &b, at, from, &mut scratch);
        let sets_off = self.blast_sets_off(world, &b, at, from, &mut scratch);
        self.scratch = scratch;
        for (x, y, part) in hit.cars.iter() {
            self.blasts.cars.push((*x, *y, *part, by));
        }
        self.blast_living(world, &b, at, from, by);
        self.blast_breaks(world, at, hit);
        // the wild bushes round it (not those on the hill over a bunker, nor those under what goes up in the air)
        if !world.under(at[0], at[1], at[2]) && at[2] - world.footing(at[0], at[1]) < b.reach {
            let r = b.reach + 30.0;
            for bush in world.flatten([at[0] - r, at[1] - r, at[0] + r, at[1] + r], |x, y, near| (x - at[0]).hypot(y - at[1]) < b.reach + near).iter() {
                self.debris.rustles(world, bush, away(at, bush.x, bush.y), 260.0);
            }
        }
        self.blast_lights(sets_off, by);
        // (what is hot of it: petrol and gas set alight what they reach, a gas bottle half as far)
        let hot = match kind {
            blast::FUEL | blast::CRASH => b.kills,
            blast::GAS => b.kills * 0.5,
            _ => 0.0,
        };
        if hot > 0.0 {
            self.warm(world, at, hot, survival::blaze::BLAST_GIVES);
        }
        if b.burns > 0.0 {
            let ground = world.stand(at[0], at[1], at[2]);
            self.burn_at(at[0], at[1], ground, b.burns, if pump { 2.0 } else if kind == blast::CRASH { plough::POOL_LASTS } else { 1.0 });
        }
    }

    // Everybody who is there: the player, people who are not players, zombies.
    fn blast_living(&mut self, world: &World, b: &Blast, at: [f64; 3], from: Rays, by: u32) {
        let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
        let p = self.player;
        let tall = timber::TALL + (timber::PRONE - timber::TALL) * p.low;
        // the player: what it takes, and how dazed it leaves them
        let mut mine = (0.0, 0.0);
        let shut = !p.on_foot && self.ride.is_none();
        let d = upright(at, p.x, p.y, p.z, tall);
        if !self.dead && d < b.hurts * 1.5 {
            let n = stopped(world, from, p.x, p.y, p.z, tall, &mut scratch);
            let lies = self.lying || p.low > 0.5;
            mine = (blast::harm(b, d) * share(n) * if lies { blast::LYING } else { 1.0 }, blast::dazes(b, d) * if n >= 2 { 0.5 } else { 1.0 });
            if shut {
                self.blasts.seat = (self.blasts.seat.0 + blast::rounds(b, d - SEATED) / blast::CAR * share(n), by);
            }
        }
        let mut people: Vec<(u32, f64)> = Vec::new();
        for k in 0..self.npcs.list.len() {
            let n = &self.npcs.list[k];
            if n.dead {
                continue;
            }
            let q = n.place();
            let tall = timber::TALL * (1.0 - 0.25 * n.crouch);
            let d = upright(at, q[0], q[1], q[2], tall);
            if d < b.hurts {
                let harm = blast::harm(b, d) * share(stopped(world, from, q[0], q[1], q[2], tall, &mut scratch));
                if harm > 0.0 {
                    people.push((n.id, harm));
                }
            }
        }
        // by their places in the list: who, what it takes, and how near they are
        let mut dead: Vec<(usize, f64, f64)> = Vec::new();
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            if !z.alive() || (z.x - at[0]).abs() > b.hurts || (z.y - at[1]).abs() > b.hurts {
                continue;
            }
            let tall = if z.knock > 0.0 { timber::PRONE } else { timber::TALL * foe::def(z.kind).scale };
            let d = upright(at, z.x, z.y, z.z, tall);
            if d < b.hurts {
                let harm = blast::harm(b, d) * share(stopped(world, from, z.x, z.y, z.z, tall, &mut scratch));
                if harm > 0.0 {
                    dead.push((i, harm * blast::ZOMBIE, d));
                }
            }
        }
        self.scratch = scratch;
        if mine.0 > 0.0 {
            // (through hurt_player_by, which lets less through to who sits in something: here half gets to them)
            let harm = if shut { mine.0 * 0.5 / CAR_SHELTER } else { mine.0 };
            self.hurt_player_by(Blow::Blast, harm, at, false);
        }
        if !self.dead && !self.needs.dead() {
            self.blasts.dazed = self.blasts.dazed.max(mine.1);
        }
        for (id, harm) in people.iter() {
            self.npc_hurt(*id, *harm, by, at);
        }
        for (i, damage, d) in dead.iter() {
            let z = self.foes.list[*i];
            let dies = z.hp - damage <= 1.0e-6;
            let killed = self.hurt_zombie_by(world, *i, *damage, false, at[0], at[1], REELS, if dies { 0.0 } else { SHOVED }, by);
            if killed {
                if *d <= b.kills {
                    self.fling_far(FLUNG, UPWARDS);
                }
            } else if by == 0 {
                // nobody did it: they are not told where the player is (they come to the noise)
                let q = &mut self.foes.list[*i];
                q.mind = z.mind;
                q.hunt = z.hunt;
                q.after = z.after;
                q.rest = z.rest;
                q.face_x = z.face_x;
                q.face_y = z.face_y;
            }
        }
    }

    // What stands there gives way, or is worn. It is one crash: one sound of it, a few flying pieces, and nothing tells the player of it.
    fn blast_breaks(&mut self, world: &mut World, at: [f64; 3], hit: Struck) {
        if hit.walls.is_empty() && hit.doors.is_empty() && hit.furniture.is_empty() && hit.forts.is_empty() && hit.cubes.is_empty() && hit.props.is_empty() && hit.things.is_empty() && hit.logs.is_empty() && hit.roof.is_none() {
            return;
        }
        let events = self.events.len();
        let noises = self.foes.noises.len();
        let spare = self.blasts.spare.take().unwrap_or_else(|| Debris::new(1));
        let real = std::mem::replace(&mut self.debris, spare);
        self.breaking.by = Some(By::Blast);
        world.begin_edits();
        let mut broke: Vec<([f64; 3], (f64, f64), u8)> = Vec::new();
        for (m, part, mid) in hit.walls.iter() {
            if world.wall_gone(m) {
                continue;
            }
            let way = away(at, mid[0], mid[1]);
            self.hit_wall(world, m, *part, *mid, way, false);
            if world.wall_gone(m) {
                broke.push((*mid, way, m.stuff));
            }
        }
        for (who, part, way) in hit.doors.iter() {
            let (x, y, z) = world.door_place(*who);
            let mut part = *part;
            // a bar holds first, and what is more than it bears goes on into the door
            if let Some(n) = world.beam_at(*who) {
                let damage = world.doors.full * part;
                part = (damage - world.doors.forts[n].hp).max(0.0) / world.doors.full;
                world.shake_door(*who);
                let _ = self.wear_fort(world, n, damage, false);
            }
            if part > 0.0 && world.hack_door(*who, part) {
                self.breaking.broken += 1;
                self.event(EventKind::DoorBroken, x, y, z, 0.0);
                self.forts_fall(world);
                self.leave(world, breaking::DOOR, 1.0, x - way.0 * 24.0, y - way.1 * 24.0, z);
                self.foes.forget_ways();
                broke.push(([x, y, z + 32.0], *way, breaking::DOOR));
            }
        }
        for (id, damage) in hit.forts.iter() {
            if let Some(n) = world.doors.forts.iter().position(|f| f.id == *id) {
                let f = world.doors.forts[n];
                let _ = self.wear_fort(world, n, *damage, false);
                if world.doors.forts.iter().find(|g| g.id == *id).map_or(true, |g| g.stage < f.stage) {
                    broke.push(([f.x, f.y, f.z], away(at, f.x, f.y), structure::face(f.kind, f.stage).0));
                }
            }
        }
        for (place, part) in hit.cubes.iter() {
            if let Some(n) = world.blocks.list.iter().position(|c| c.x == place[0] && c.y == place[1] && c.z == place[2]) {
                let stuff = building::def(world.blocks.list[n].kind).stuff;
                if self.wear_block(world, n, *part, false) {
                    broke.push(([place[0], place[1], place[2] + SIDE * 0.5], away(at, place[0], place[1]), stuff));
                }
            }
        }
        for (m, stuff, size, part, way) in hit.furniture.iter() {
            if world.hurt_piece(m, *part) <= 0.0 {
                self.piece_falls(world, m, *stuff, *size, *way, false);
                let h = &world.slots[m.slot].open[m.house];
                let (x, y) = to_world(&h.spec, h.a0 + m.piece.x, h.f0 + m.piece.y);
                broke.push(([x, y, h.floor_z(m.piece.floor) + m.piece.base + m.piece.height * 0.5], *way, *stuff));
            }
        }
        for n in 0..hit.props.len() {
            self.camp.thumps.push(hit.props[n]);
        }
        if !hit.props.is_empty() {
            self.thump_camp(world);
        }
        // trees fall away from it, each its own way; the rest gives way in one change of the world
        let mut used: Vec<(Obstacle, u8, f64)> = Vec::new();
        let mut felled: Vec<(Obstacle, (f64, f64), f64)> = Vec::new();
        let mut gives = (0.0, 0.0);
        for (o, stuff, size, part, way) in hit.things.iter() {
            let (left, up) = self.wear_thing(world, o, *stuff, *part, [o.x, o.y, o.top.min(at[2] + 20.0)], *way);
            if left > 0.0 {
                continue;
            }
            if *stuff == breaking::TREE {
                felled.push((*o, *way, up));
            } else {
                used.push((*o, *stuff, *size));
                gives = (gives.0 + way.0, gives.1 + way.1);
            }
        }
        let spare = std::mem::replace(&mut self.debris, real);
        self.blasts.spare = Some(spare);
        for (o, way, up) in felled.iter() {
            let _ = self.fells(world, o, *way, *up);
        }
        if !used.is_empty() {
            let long = (gives.0 * gives.0 + gives.1 * gives.1).sqrt().max(1.0e-6);
            let _ = self.things_give(world, &used, (gives.0 / long, gives.1 / long));
        }
        self.blast_logs(world, at, &hit.logs);
        if let Some((spec, wide, z)) = hit.roof {
            let has = world.doors.roof_hole(&spec, at[0], at[1]).map_or(0.0, |r| r.wide);
            if has < wide * 0.8 && world.open_roof(&spec, RoofHole::new(&spec, at[0], at[1], 1.0, 0.0, wide, wide)) {
                self.event(EventKind::Breaks, at[0], at[1], z, breaking::JOINERY as f64);
                self.breaking.broken += 1;
                broke.push(([at[0], at[1], z], (0.0, 0.0), breaking::JOINERY));
                self.logs_come_down(world, &spec);
            }
        }
        world.flush_edits();
        self.breaking.by = None;
        // some of the pieces fly: about BITS in all, of all the places that broke
        let every = (broke.len() * 3 + BITS - 1) / BITS;
        for n in 0..broke.len() {
            if n % every.max(1) == 0 {
                let (mid, way, stuff) = broke[n];
                self.debris.burst(mid, way, 3, 16.0, stuff);
            }
        }
        // one sound of all of it: of a wall or a thing before a pane or a door
        let mut heard = None;
        for k in events..self.events.len() {
            let e = &self.events[k];
            let rank = match e.kind {
                EventKind::Breaks if e.amount != breaking::WINDOW as f64 => 3,
                EventKind::DoorBroken => 2,
                EventKind::Breaks => 1,
                _ => 0,
            };
            if rank > heard.map_or(0, |h: (i32, usize)| h.0) {
                heard = Some((rank, k));
            }
        }
        let mut k = events;
        let mut was = events;
        while k < self.events.len() {
            let crash = matches!(self.events[k].kind, EventKind::Breaks | EventKind::Chop | EventKind::DoorBroken);
            if crash && heard.map_or(true, |h| h.1 != was) {
                let _ = self.events.remove(k);
            } else {
                k += 1;
            }
            was += 1;
        }
        // (and zombies heard the blast, which is farther than any of it)
        self.foes.noises.truncate(noises);
    }

    // Lengths of felled trees: those that it wears through go, with what hung beyond them, and leave their wood on its far side; where it wears none of a
    // log through, the nearest is left worn.
    fn blast_logs(&mut self, world: &mut World, at: [f64; 3], hit: &Vec<(usize, u8, f64, f64)>) {
        // by the names of the logs: when one goes the others change their places in the list
        let mut names: Vec<(f64, f64, u8)> = Vec::new();
        for h in hit.iter() {
            let l = &world.logs.list[h.0];
            names.push((l.x, l.y, l.part));
        }
        for n in 0..hit.len() {
            if names[..n].contains(&names[n]) {
                continue;
            }
            let i = match world.logs.list.iter().position(|l| (l.x, l.y, l.part) == names[n]) {
                Some(i) => i,
                None => continue,
            };
            let l = world.logs.list[i].as_it_lies();
            let mut go: Vec<u8> = Vec::new();
            let mut worn: Option<(u8, f64, f64)> = None;
            for m in (n..hit.len()).filter(|&m| names[m] == names[n]) {
                let (_, k, part, d) = hit[m];
                let left = (if l.at == k { l.left } else { 1.0 }) - part;
                if left <= 1.0e-6 {
                    go.push(k);
                } else if worn.map_or(true, |w| d < w.2) {
                    worn = Some((k, left, d));
                }
            }
            if let Some(&k) = go.iter().find(|&&k| hangs_beyond(world, &l, k)) {
                go.extend((k + 1)..l.end);
            }
            go.sort();
            go.dedup();
            go.retain(|&k| l.has(k));
            if go.is_empty() {
                if let Some((k, left, _d)) = worn {
                    world.logs.list[i].at = k;
                    world.logs.list[i].left = left;
                }
                continue;
            }
            let (h0, h1) = l.ends(go[0]);
            let p = l.point((h0 + h1) * 0.5);
            self.event(EventKind::Breaks, p[0], p[1], p[2], l.stuff() as f64);
            self.lengths_go(world, i, &go, (2.0 * p[0] - at[0], 2.0 * p[1] - at[1]), 10.0);
        }
    }

    // What it sets off: what is lit and stands where it kills goes up too, and charges and gas bottles that lie there. Each after its own time, by
    // its place.
    fn blast_sets_off(&mut self, world: &World, b: &Blast, at: [f64; 3], from: Rays, scratch: &mut Vec<Obstacle>) -> Vec<SetOff> {
        let mut out = Vec::new();
        let mut pumps = Vec::new();
        world.obstacles_near(at[0], at[1], b.kills + 30.0, &mut pumps);
        for o in pumps.iter() {
            let mid = pump_middle(o);
            if is_pump(o) && !self.gone_up(o) && apart(at, mid) <= b.kills && open_to(world, from, mid, 30.0, scratch) {
                out.push(SetOff::Pump(mid));
            }
        }
        for l in self.blasts.lit.iter() {
            if apart(at, l.at) <= b.kills && open_to(world, from, [l.at[0], l.at[1], l.at[2] + 2.0], 4.0, scratch) {
                out.push(SetOff::Lit(l.id, l.at));
            }
        }
        let near = |x: f64, y: f64, z: f64, scratch: &mut Vec<Obstacle>| apart(at, [x, y, z]) <= b.kills && open_to(world, from, [x, y, z + 6.0], 8.0, scratch);
        for g in self.loot.ground.iter() {
            if (g.stack.item == item::CHARGE || g.stack.item == item::GAS_BOTTLE) && near(g.x, g.y, g.z, scratch) {
                out.push(SetOff::Ground(g.id));
            }
        }
        for h in self.loot.shelves.houses.iter() {
            for t in h.things.iter() {
                if (t.stack.item == item::CHARGE || t.stack.item == item::GAS_BOTTLE) && near(t.x, t.y, t.z, scratch) {
                    out.push(SetOff::Shelf(h.hx, h.hy, t.id));
                }
            }
        }
        out
    }

    fn blast_lights(&mut self, list: Vec<SetOff>, by: u32) {
        for one in list.iter() {
            // (one for which there is no room among the lit stays where it lies)
            if self.blasts.lit.len() >= MOST {
                break;
            }
            match *one {
                SetOff::Pump(mid) => self.light_pump(mid, chain_after(mid), by),
                SetOff::Lit(id, at) => {
                    let soon = chain_after(at);
                    for l in self.blasts.lit.iter_mut() {
                        if l.id == id {
                            l.left = l.left.min(soon);
                        }
                    }
                }
                SetOff::Ground(id) => {
                    if let Some(n) = self.loot.ground.iter().position(|g| g.id == id) {
                        let g = self.loot.ground.remove(n);
                        let soon = chain_after([g.x, g.y, g.z]);
                        self.lit_where_it_lies(g.stack, [g.x, g.y, g.z], soon, by);
                    }
                }
                SetOff::Shelf(hx, hy, id) => {
                    if let Some(t) = self.loot.shelves.thing(hx, hy, id) {
                        self.set_off(*one, chain_after([t.x, t.y, t.z]), by);
                    }
                }
            }
        }
    }

    // A charge or a gas bottle that lay at `at` (its bottom) is lit: one for each of a stack, one after another, the first in `soon` seconds.
    fn lit_where_it_lies(&mut self, stack: Stack, at: [f64; 3], soon: f64, by: u32) {
        let kind = if stack.item == item::CHARGE { blast::CHARGE } else { blast::GAS };
        for n in 0..stack.count.min(4) {
            let mid = [at[0], at[1], at[2] + blast::throw(stack.item).half];
            self.light(kind, stack.item, mid, [0.0, 0.0, 0.0], soon + (n as f64) * blast::CHAIN[0], by);
        }
    }

    fn gone_up(&self, o: &Obstacle) -> bool {
        self.blasts.hulls.iter().any(|h| h.x == o.x && h.y == o.y)
    }

    // The pump whose middle is `mid` is to go up in `left` seconds (or sooner, if it was to already).
    fn light_pump(&mut self, mid: [f64; 3], left: f64, by: u32) {
        for l in self.blasts.lit.iter_mut() {
            if l.kind == blast::FUEL && apart(l.at, mid) < 20.0 {
                if left < l.left {
                    l.left = left;
                    l.by = by;
                }
                return;
            }
        }
        self.light(blast::FUEL, item::GAS_BOTTLE, mid, [0.0, 0.0, 0.0], left, by);
    }

    // A car has run into `o`. A pump breaks open: what runs out burns at its foot, and soon it goes up.
    pub(crate) fn pump_struck(&mut self, world: &World, o: &Obstacle, by: u32) {
        let mid = pump_middle(o);
        if !is_pump(o) || self.gone_up(o) || self.blasts.lit.iter().any(|l| l.kind == blast::FUEL && apart(l.at, mid) < 20.0) {
            return;
        }
        let ground = world.stand(o.x, o.y, mid[2]);
        self.burn_at(o.x, o.y, ground, LEAKS, 1.0);
        self.debris.burst(mid, (o.ux, o.uy), 6, o.hu, breaking::POST);
        self.event(EventKind::Breaks, mid[0], mid[1], ground, breaking::POST as f64);
        self.foes.noise(mid[0], mid[1], ground, breaking::CRASH);
        self.light_pump(mid, TORN, by);
    }

    // One that stands or lies (a gas bottle, a pump) is to go up in `left` seconds.
    fn set_off(&mut self, one: SetOff, left: f64, by: u32) {
        match one {
            SetOff::Pump(mid) => self.light_pump(mid, left, by),
            SetOff::Ground(id) => {
                if let Some(n) = self.loot.ground.iter().position(|g| g.id == id) {
                    let g = self.loot.ground.remove(n);
                    self.lit_where_it_lies(g.stack, [g.x, g.y, g.z], left, by);
                }
            }
            SetOff::Shelf(hx, hy, id) => {
                if let Some(t) = self.loot.shelves.thing(hx, hy, id) {
                    let _ = self.loot.shelves.took(hx, hy, id, t.stack.count);
                    self.lit_where_it_lies(t.stack, [t.x, t.y, t.z], left, by);
                }
            }
            SetOff::Lit(..) => {}
        }
    }

    // The gas bottles that stand on the ground or a floor: each with its foot.
    fn bottles(&self, out: &mut Vec<(SetOff, [f64; 3])>) {
        for g in self.loot.ground.iter().filter(|g| g.stack.item == item::GAS_BOTTLE) {
            out.push((SetOff::Ground(g.id), [g.x, g.y, g.z]));
        }
        for h in self.loot.shelves.houses.iter() {
            for t in h.things.iter().filter(|t| t.stack.item == item::GAS_BOTTLE && t.stack.count > 0) {
                out.push((SetOff::Shelf(h.hx, h.hy, t.id), [t.x, t.y, t.z]));
            }
        }
    }

    // A round (or a pellet) has gone from a to b with so much damage in it: a gas bottle that it passed through goes up, and a pump takes it.
    pub(crate) fn round_past(&mut self, world: &World, a: [f64; 3], b: [f64; 3], damage: f64, by: u32) {
        let mut near = Vec::new();
        self.bottles(&mut near);
        for (one, foot) in near {
            if passes(a, b, foot, BOTTLE) <= PIERCES {
                self.set_off(one, 0.0, by);
            }
        }
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
        world.obstacles_near(mid[0], mid[1], apart(a, b) * 0.5 + 30.0, &mut scratch);
        let mut seen: Vec<(f64, f64)> = Vec::new(); // (a pump by the edge of a chunk may be kept by both)
        for o in scratch.iter() {
            if !is_pump(o) || self.gone_up(o) || in_box(o, a, SKIN) || seen.contains(&(o.x, o.y)) {
                continue; // (a way that begins in it was counted when it came in)
            }
            seen.push((o.x, o.y));
            let local = |p: [f64; 3]| [(p[0] - o.x) * o.ux + (p[1] - o.y) * o.uy, (p[1] - o.y) * o.ux - (p[0] - o.x) * o.uy, p[2]];
            let body = Block { a0: -o.hu, a1: o.hu, f0: -o.hv, f1: o.hv, z0: o.z0, z1: o.top };
            if !in_box(o, b, SKIN) && enter_box(local(a), local(b), &body, SKIN) >= 1.0 {
                continue;
            }
            let n = match self.blasts.worn.iter().position(|w| (w.0, w.1) == (o.x, o.y)) {
                Some(n) => n,
                None => {
                    self.blasts.worn.push((o.x, o.y, 0.0));
                    self.blasts.worn.len() - 1
                }
            };
            self.blasts.worn[n].2 += damage;
            if self.blasts.worn[n].2 >= PUMP_HOLDS * weapon::def(weapon::PISTOL).damage {
                self.light_pump(pump_middle(o), 0.0, by);
            }
        }
        self.scratch = scratch;
    }

    // What burning petrol has reached goes up after a while, and what stands by a lit campfire after a longer one.
    fn heat_step(&mut self, dt: f64, world: &World) {
        let campfires = self.craft.props.iter().any(|p| p.kind == PROP_CAMPFIRE && p.on);
        if self.fires.burning.is_empty() && !campfires {
            self.blasts.heats.clear();
            return;
        }
        let mut near = Vec::new();
        self.bottles(&mut near);
        let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
        // (and the pumps round each of the fires)
        let mut round: Vec<(f64, f64, f64)> = self.fires.burning.iter().map(|f| (f.x, f.y, f.wide)).collect();
        round.extend(self.craft.props.iter().filter(|p| p.kind == PROP_CAMPFIRE && p.on).map(|p| (p.x, p.y, WARMS)));
        for (x, y, r) in round {
            world.obstacles_near(x, y, r + 20.0, &mut scratch);
            for o in scratch.iter() {
                if is_pump(o) && !self.gone_up(o) {
                    let mid = pump_middle(o);
                    if !near.iter().any(|n| n.0 == SetOff::Pump(mid)) {
                        near.push((SetOff::Pump(mid), [o.x, o.y, pump_hull(o).z]));
                    }
                }
            }
        }
        self.scratch = scratch;
        let mut heats = Vec::new();
        for (one, foot) in near {
            // (how far it stands from a pump's side, not from its middle)
            let girth = if let SetOff::Pump(_) = one { 16.0 } else { 0.0 };
            let within = |x: f64, y: f64, z: f64, r: f64| (foot[0] - x) * (foot[0] - x) + (foot[1] - y) * (foot[1] - y) < (r + girth) * (r + girth) && (foot[2] - z).abs() < 60.0;
            if self.fires.burning.iter().any(|f| within(f.x, f.y, f.z, f.wide * f.strength())) {
                let n = mix(mix(foot[0] as i64 as u32, foot[1] as i64 as u32), foot[2] as i64 as u32) % 1000;
                self.set_off(one, SLOW[0] + (SLOW[1] - SLOW[0]) * (n as f64) / 1000.0, 0);
            } else if self.craft.props.iter().any(|p| p.kind == PROP_CAMPFIRE && p.on && within(p.x, p.y, p.z, WARMS)) {
                let so_far = self.blasts.heats.iter().find(|h| h.0 == one).map_or(0.0, |h| h.1) + dt;
                if so_far >= WARM {
                    self.set_off(one, 0.0, 0);
                } else {
                    heats.push((one, so_far));
                }
            }
        }
        self.blasts.heats = heats;
    }

    // What burns sets off a gas bottle or a pump that its flames reach, as burning petrol does.
    pub(crate) fn blaze_sets_off(&mut self, world: &World) {
        let mut near = Vec::new();
        self.bottles(&mut near);
        let mut scratch = std::mem::replace(&mut self.scratch, Vec::new());
        for p in self.blaze.parts.iter() {
            if !p.alight() {
                continue;
            }
            world.obstacles_near(p.at[0], p.at[1], p.half.0.max(p.half.1) + 40.0, &mut scratch);
            for o in scratch.iter() {
                if is_pump(o) && !self.gone_up(o) {
                    let mid = pump_middle(o);
                    if !near.iter().any(|n| n.0 == SetOff::Pump(mid)) {
                        near.push((SetOff::Pump(mid), [o.x, o.y, pump_hull(o).z]));
                    }
                }
            }
        }
        self.scratch = scratch;
        for (one, foot) in near {
            let girth = if let SetOff::Pump(_) = one { 26.0 } else { 10.0 };
            if self.blaze.parts.iter().any(|p| p.flames(foot[0], foot[1], girth) && foot[2] > p.at[2] - 30.0 && foot[2] < p.at[2] + p.high) {
                let n = mix(mix(foot[0] as i64 as u32, foot[1] as i64 as u32), foot[2] as i64 as u32) % 1000;
                self.set_off(one, SLOW[0] + (SLOW[1] - SLOW[0]) * (n as f64) / 1000.0, 0);
            }
        }
    }

    // A car that has burned long enough goes up (for the cars' side to call): where it is, and whose doing it was.
    pub fn tank_goes_up(&mut self, _world: &World, at: [f64; 3], by: u32) {
        if self.mode.tanks {
            self.light(blast::FUEL, item::GAS_BOTTLE, at, [0.0, 0.0, 0.0], 0.0, by);
        }
    }

    pub fn blast_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        // (a pump, a car or a wreck that is about to go up is there already)
        for l in self.blasts.lit.iter().filter(|l| l.kind != blast::FUEL && l.kind != blast::CRASH) {
            crate::survive_loot::lit_shape(out, ox, oy, l);
        }
    }

    // The console's word `boom`: KIND goes up where one looks (from `eye` the way `dir`), or at X Y; `up H`: so high over the ground; `in S`: it lies there
    // lit for so many seconds.
    pub fn boom_word(&mut self, world: &mut World, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let usage = "boom KIND X Y up H in S: grenade, pipe, charge, gas, fuel, crash";
        let mut words = arg.split_whitespace();
        let kind = match words.next().and_then(blast::named) {
            Some(k) => k,
            None => return usage.to_string(),
        };
        let mut at: Vec<f64> = Vec::new();
        let (mut up, mut left) = (4.0, 0.0);
        while let Some(w) = words.next() {
            let v = if w == "up" || w == "in" { words.next().and_then(|n| n.parse::<f64>().ok()) } else { w.parse::<f64>().ok() };
            match (w, v) {
                ("up", Some(v)) => up = v,
                ("in", Some(v)) => left = v,
                (_, Some(v)) => at.push(v),
                _ => return usage.to_string(),
            }
        }
        let p = if at.len() == 2 {
            [at[0], at[1], world.stand(at[0], at[1], 1.0e9) + up]
        } else {
            let to = [eye[0] + dir[0] * 3000.0, eye[1] + dir[1] * 3000.0, eye[2] + dir[2] * 3000.0];
            let k = world.sight_blocked(eye, to, &mut self.scratch).unwrap_or(1.0);
            let mut p = [0.0; 3];
            for i in 0..100 {
                let t = (k * (i as f64 + 1.0) / 100.0 - 0.002).max(0.0);
                p = [eye[0] + (to[0] - eye[0]) * t, eye[1] + (to[1] - eye[1]) * t, eye[2] + (to[2] - eye[2]) * t];
                let low = world.stand(p[0], p[1], p[2]);
                if p[2] <= low + up {
                    p[2] = low + up;
                    break;
                }
            }
            p
        };
        if left > 0.0 {
            let what = match kind {
                blast::PIPE_BOMB => item::PIPE_BOMB,
                blast::CHARGE => item::CHARGE,
                blast::GAS => item::GAS_BOTTLE,
                _ => item::GRENADE,
            };
            self.light(kind, what, p, [0.0, 0.0, 0.0], left, 0);
            return format!("{} lit", blast::def(kind).name);
        }
        self.blast(world, kind, p, 0);
        format!("{} at {} {}", blast::def(kind).name, p[0] as i64, p[1] as i64)
    }
}
