// ladders - ladders that are climbed on foot, and the roofs and the hay loft they lead to (docs/design/ladders.md). Where a building has
// its ladder follows from its HouseSpec alone (`mount`), so that the closed house, the open one, the server and the checks agree.
//
// The way up is a line: in front of the rungs up to `crest`, the height of the parapet, then inwards over it by `over`, down to the deck. How far along it a
// climber is follows from where he is, so a step needs nothing but the place and two flags (Character::climbing, heads_down), and the
// server and its clients take the same one (walker.rs).
//
// Decks (what is stood on up there) and edges (what holds a walker there: nobody walks off an edge by mistake) are lists of HouseWalk's own
// beside `floors` and `solid`: the world's stamp reads those, and a save is only good for its stamp. `mix` is for the handshake's other half.

use fang::anim::Pose;
use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_INDOOR, MAT_WOOD};
use fang::color::Color;
use fang::math::{atan2, Vec3};
use worldgen::civic::{BUNKER_SHED, DINER, FIRE, FLATS, POLICE, SCHOOL, SHOP};
use worldgen::hash::mix as mix_word;
use worldgen::houseplan::OPEN_WINDOW;
use worldgen::terrain::Ctx;

use crate::angles::wrap_angle;
use crate::character::{Character, BODY_RADIUS};
use crate::gfx::Pal;
use crate::housewalk::{to_local, to_world, Block, HouseWalk, GROUND_UP, HEAD};
use crate::obstacle::Obstacle;
use crate::reach::Reach;
use crate::rigdata;
use crate::town::{Frame, HouseSpec};
use crate::world::World;
use crate::{barn, church, civic, flats};

pub const RISE: f32 = 40.0; // game units a second (1.2 m), up or down
pub const HASTE: f32 = 1.6; // times that with the sprint key
const CROSS: f32 = 75.0; // over the edge
const DRAW_IN: f64 = 70.0; // units a second onto the line, from where he took hold
const AWAY: f64 = 13.0; // a climber's middle from the rungs
pub const HALF: f64 = 9.0; // from the middle of a ladder to a rail's
pub const RUNG: f64 = 10.0; // from one rung to the next; the top one is level with the deck
const REACH_SIDE: f64 = 13.0; // this far beside the line one still takes hold,
const REACH_OUT: f64 = 9.0; // and this far before it
const FACING: f32 = 0.7; // of the way he wants to go has to be towards it
const WINDOW_CLEAR: f64 = 19.0; // from its middle to a window's glass,
const DOOR_CLEAR: f64 = 52.0; // to a doorway, whose steps are wider,
const END_CLEAR: f64 = 28.0; // and to the building's corner
const HOLDS: f64 = 60.0; // how high above its deck an edge holds a walker
const RAIL_UP: f64 = 30.0; // a rail where there is no parapet
const HANDS_UP: f64 = 34.0; // the ladder's own rails over the crest

// A building's ladder in the house's frame (housewalk.rs).
#[derive(Clone, Copy)]
pub struct Mount {
    pub a: f64, // where a climber's middle is
    pub f: f64,
    pub oa: f64, // the unit vector away from the wall
    pub of: f64,
    pub back: f64,  // from the rungs to the wall (or the loft's edge) behind them
    pub deep: f64,  // the parapet's inside from there
    pub foot: f64,  // the ground before it (0 until `fit` has asked)
    pub deck: f64,  // what it leads to
    pub crest: f64, // the height of what one goes over
    pub over: f64,  // from the climber's line to where one stands on the deck
}

// The same in the world.
#[derive(Clone, Copy)]
pub struct Hold {
    pub x: f64,
    pub y: f64,
    pub ox: f64,
    pub oy: f64,
    pub foot: f64,
    pub deck: f64,
    pub crest: f64,
    pub over: f64,
    pub well: f64,  // half the width of the hole in the floor that it comes up through (a trap door's), 0 without one: hold is taken from all round it
    pub shut: bool, // and is its leaf shut?
}

const WELL_MID: f64 = 7.0; // the middle of that hole is so far out from the line (bunker.rs)
const HEADROOM: f64 = 64.0; // under a leaf that is shut

impl Hold {
    // Is a place over the hole, clear of its rim?
    fn over_well(&self, side: f64, out: f64) -> bool {
        self.well <= 0.0 || side.abs().max((out - WELL_MID).abs()) < self.well - 11.0
    }

    // Could one who stands at `z` round the hole take hold?
    fn round_well(&self, side: f64, out: f64, z: f64) -> bool {
        self.well > 0.0 && (z - self.deck).abs() < 8.0 && side.abs().max((out - WELL_MID).abs()) < self.well + BODY_RADIUS + 5.0
    }

    // How far beside the line a place is, and how far out from it (inwards negative).
    pub fn from(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.x, y - self.y);
        (-self.oy * dx + self.ox * dy, self.ox * dx + self.oy * dy)
    }

    // On the way over the edge, `out` (below 0) from the line: the height there, level over the parapet and then down to the deck.
    fn height(&self, out: f64) -> f64 {
        let lip = self.over - BODY_RADIUS - 1.0;
        let t = ((-out - lip) / (self.over - lip)).max(0.0).min(1.0);
        self.crest + (self.deck - self.crest) * t
    }

    // Is one at (x, y, z) on the way over the edge, and no longer on the rungs?
    pub fn crossing(&self, p: [f64; 3]) -> bool {
        p[2] >= self.crest - 0.001 || (p[2] >= self.deck - 0.001 && self.from(p[0], p[1]).1 < -4.0)
    }

    // How far along the whole way he is, from the foot.
    pub fn along(&self, p: [f64; 3]) -> f64 {
        if self.crossing(p) { self.crest - self.foot + (-self.from(p[0], p[1]).1).max(0.0) } else { p[2] - self.foot }
    }

    // A step of `go` along it from `p`: `way` above 0 up, below 0 down, 0 none; `pull` is how far he is drawn onto the line meanwhile. Where that
    // leads, and whether he has got onto the deck with it.
    pub fn step(&self, p: [f64; 3], way: f32, go: f64, pull: f64) -> ([f64; 3], bool) {
        let (mut side, mut out) = self.from(p[0], p[1]);
        let mut z = p[2];
        let mut up = false;
        side -= side.max(-pull).min(pull);
        let crossing = self.crossing(p);
        if crossing && (way > 0.0 || (way < 0.0 && out < 0.0)) {
            out = if way > 0.0 { out - go } else { (out + go).min(0.0) };
            up = way > 0.0 && out <= -self.over;
            z = self.height(out);
        } else if way != 0.0 || !crossing {
            out -= out.max(-pull).min(pull);
            if way > 0.0 {
                let most = if self.shut { (self.crest - HEADROOM).max(z) } else { self.crest };
                z = (z + go).min(most);
            } else if way < 0.0 && self.over_well(side, out) {
                z -= go;
            }
        }
        let (x, y) = self.at(side, out);
        ([x, y, z], up)
    }

    pub fn is(&self, o: &Hold) -> bool {
        self.x == o.x && self.y == o.y
    }

    pub fn at(&self, side: f64, out: f64) -> (f64, f64) {
        (self.x - self.oy * side + self.ox * out, self.y + self.ox * side + self.oy * out)
    }

    // The heading of who faces it.
    pub fn facing(&self) -> f32 {
        atan2(self.ox as f32, self.oy as f32)
    }
}

// Of a flat roof's rim: how far it stands out of the wall, how far in its inside is, and the crest and the deck over the walls' top.
fn rim(kind: u8) -> Option<(f64, f64, f64, f64)> {
    if kind == FLATS {
        Some((3.0, 8.0, 12.0, 4.0)) // flats.rs, exterior
    } else if kind == SHOP || kind == DINER {
        Some((7.0, 10.0, 21.0, 4.0)) // premises.rs, exterior
    } else if kind == POLICE || kind == SCHOOL || kind == FIRE {
        Some((7.0, 6.0, 6.0, 6.0)) // civic.rs, exterior: a bare slab, on which `guard` puts a rail
    } else {
        None
    }
}

pub fn has(kind: u8) -> bool {
    rim(kind).is_some() || barn::is(kind) || church::is(kind) || kind == BUNKER_SHED
}

// Where the ladder of a building is; None: it has none. A church has two (church::mounts): this is its first, from the floor.
pub fn mount(s: &HouseSpec) -> Option<Mount> {
    if church::is(s.civic) {
        return Some(church::mounts(s)[0]);
    }
    if barn::is(s.civic) {
        return Some(loft_mount(s));
    }
    if s.civic == BUNKER_SHED {
        return Some(crate::bunker::mount(s));
    }
    let (out, deep, crest, deck) = rim(s.civic)?;
    let mut things: Vec<Obstacle> = Vec::new();
    civic::rooftop_collision(s, &mut things);
    flats::collision(s, &mut things);
    let plan = civic::plan(s);
    let back = out + 4.0;
    let line = back + AWAY;
    let mut m = Mount { a: 0.0, f: 0.0, oa: 0.0, of: 0.0, back: back, deep: deep, foot: 0.0, deck: s.top() + deck, crest: s.top() + crest, over: line + deep + BODY_RADIUS + 1.0 };
    let (a0, a1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5);
    let (f0, f1) = (s.front_b - s.d, s.front_b);
    // the back wall if there is room on it, else the end of the building at the low `a`, else the other
    for side in 0..3 {
        let along = side == 0;
        let (lo, hi) = if along { (a0, a1) } else { (f0, f1) };
        let scale = if along { s.w / plan.cw as f64 } else { s.d / plan.ch as f64 };
        let at = if side == 2 { plan.cw as f64 } else { 0.0 };
        if side == 0 {
            m.oa = 0.0;
            m.of = -1.0;
        } else {
            m.oa = if side == 1 { -1.0 } else { 1.0 };
            m.of = 0.0;
        }
        // from the middle of the wall outwards, for it to be near the back door
        let mid = (lo + hi) * 0.5;
        let steps = ((hi - lo) * 0.5 / 4.0) as i32;
        for k in 0..(2 * steps) {
            let off = ((k / 2) as f64) * 4.0 * (if k % 2 == 0 { 1.0 } else { -1.0 });
            let u = mid + off;
            if u < lo + END_CLEAR || u > hi - END_CLEAR {
                continue;
            }
            let mut free = true;
            for floor in plan.floors.iter() {
                for o in floor.openings.iter() {
                    if o.along_i != along || o.at != at {
                        continue;
                    }
                    let clear = if o.kind == OPEN_WINDOW { WINDOW_CLEAR } else { DOOR_CLEAR };
                    if u > lo + o.from * scale - clear && u < lo + o.to * scale + clear {
                        free = false;
                    }
                }
            }
            if !free {
                continue;
            }
            if along {
                m.a = u;
                m.f = f0 - line;
            } else {
                m.a = if side == 1 { a0 - line } else { a1 + line };
                m.f = u;
            }
            if !lands_free(s, &m, &things) {
                continue;
            }
            return Some(m);
        }
    }
    None
}

// Is there room to stand, and to step aside, where one gets onto the roof?
fn lands_free(s: &HouseSpec, m: &Mount, things: &Vec<Obstacle>) -> bool {
    let (x, y) = to_world(s, m.a - m.oa * m.over, m.f - m.of * m.over);
    for o in things.iter() {
        let (mut px, mut py) = (x, y);
        if o.blocks_at(m.deck + 1.0) && o.push_out(&mut px, &mut py, BODY_RADIUS + 14.0) {
            return false;
        }
    }
    true
}

fn loft_mount(s: &HouseSpec) -> Mount {
    let edge = s.front_b - s.d + barn::loft_deep(s);
    let deck = s.base + GROUND_UP + barn::LOFT_UP + barn::LOFT_T;
    let (back, deep) = (6.0, 5.0);
    Mount { a: s.shift + barn::LADDER_A, f: edge + back + AWAY, oa: 0.0, of: 1.0, back: back, deep: deep, foot: s.base + GROUND_UP, deck: deck, crest: deck, over: back + AWAY + deep + BODY_RADIUS + 1.0 }
}

// A ladder up to the edge of a floor at f = `edge` that goes on towards higher f, at `a`, from `foot` to `deck` (a church's two).
pub fn against(a: f64, edge: f64, foot: f64, deck: f64) -> Mount {
    let (back, deep) = (6.0, 5.0);
    Mount { a: a, f: edge - back - AWAY, oa: 0.0, of: -1.0, back: back, deep: deep, foot: foot, deck: deck, crest: deck, over: back + AWAY + deep + BODY_RADIUS + 1.0 }
}

// Puts the ladder of an open building into it, with the deck it leads to and the edge round that.
pub fn fit(h: &mut HouseWalk, ctx: &Ctx) {
    let s = h.spec;
    if church::is(s.civic) {
        // (church.rs has put in the loft and the belfry that its two lead to)
        for m in church::mounts(&s) {
            stand(h, m);
        }
        return;
    }
    let mut m = match mount(&s) {
        Some(m) => m,
        None => return,
    };
    let edge = |a0: f64, a1: f64, f0: f64, f1: f64| Block::new(a0, a1, f0, f1, m.deck, m.deck + HOLDS);
    if barn::is(s.civic) {
        let front = h.f0 + barn::loft_deep(&s);
        h.decks.push(Block::new(h.a0, h.a1, h.f0, front, m.deck - barn::LOFT_T, m.deck));
        h.edges.push(edge(h.a0, h.a1, front - m.deep, front + 20.0));
        for b in barn::loft_bales(&s) {
            h.pieces.push(b);
        }
    } else if s.civic != BUNKER_SHED {
        let (a0, a1, f0, f1, t) = (h.a0, h.a1, h.f0, h.f1, m.deep);
        h.decks.push(Block::new(a0, a1, f0, f1, s.top(), m.deck));
        h.edges.push(edge(a0 - 20.0, a1 + 20.0, f0 - 20.0, f0 + t));
        h.edges.push(edge(a0 - 20.0, a1 + 20.0, f1 - t, f1 + 20.0));
        h.edges.push(edge(a0 - 20.0, a0 + t, f0, f1));
        h.edges.push(edge(a1 - t, a1 + 20.0, f0, f1));
        let (x, y) = to_world(&s, m.a, m.f);
        m.foot = ctx.ground(x, y);
    }
    stand(h, m);
}

// Stands a ladder in the house: it is in a walker's way itself.
fn stand(h: &mut HouseWalk, m: Mount) {
    let (ra, rf) = (m.a - m.oa * AWAY, m.f - m.of * AWAY);
    let (ha, hf) = (HALF * m.of.abs() + 1.0, HALF * m.oa.abs() + 1.0);
    h.pieces.push(Block::new(ra - ha, ra + ha, rf - hf, rf + hf, m.foot - 20.0, m.crest));
    h.ladders.push(m);
}

// ---- the world's -----------------------------------------------------------------------------------------------------------

const SPAN: f64 = 1000.0; // as world.rs: nothing of a house is farther than this from the chunk that draws it

impl World {
    // The ladder that somebody at (x, y), feet at z, is on or could take hold of.
    pub fn ladder_by(&self, x: f64, y: f64, z: f64) -> Option<Hold> {
        self.a_ladder(x, y, z, false).map(|l| l.0)
    }

    // The ladder there (`up`: the one to the deck that he stands on), and its house (chunk slot, number).
    pub fn a_ladder(&self, x: f64, y: f64, z: f64, up: bool) -> Option<(Hold, usize, usize)> {
        if !self.houses {
            return None;
        }
        let cx0 = ((x - SPAN) / 1000.0).floor() as i32;
        let cx1 = ((x + SPAN) / 1000.0).floor() as i32;
        let cy0 = ((y - SPAN) / 1000.0).floor() as i32;
        let cy1 = ((y + SPAN) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                let slot = match self.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                let open = &self.slots[slot].open;
                for k in 0..open.len() {
                    let h = &open[k];
                    for n in 0..h.ladders.len() {
                        let hold = h.hold(n);
                        let there = if up {
                            let (a, f) = to_local(&h.spec, x, y);
                            (z - hold.deck).abs() < HEAD && a > h.a0 && a < h.a1 && f > h.f0 && f < h.f1
                        } else {
                            let (side, out) = hold.from(x, y);
                            let top = if hold.shut { hold.crest - HEADROOM + 1.0 } else { hold.crest + 10.0 };
                            side.abs() < REACH_SIDE && out < REACH_OUT && out > -hold.over - AWAY && z > hold.foot - 30.0 && z < top || !hold.shut && hold.round_well(side, out, z)
                        };
                        if there {
                            return Some((hold, slot, k));
                        }
                    }
                }
            }
        }
        None
    }

    // Would something between the heights z0 and z1 be in the way of a climber, on a ladder near (x, y) or over the edge at its top? `gap` says how
    // far a place is from it.
    pub fn ladder_barred(&self, x: f64, y: f64, z0: f64, z1: f64, gap: &dyn Fn(f64, f64) -> f64) -> bool {
        let cx = (x / 1000.0).floor() as i32;
        let cy = (y / 1000.0).floor() as i32;
        for q in 0..9 {
            let slot = match self.get(cx + q % 3 - 1, cy + q / 3 - 1) {
                Some(i) => i,
                None => continue,
            };
            for h in self.slots[slot].open.iter() {
                for n in 0..h.ladders.len() {
                    let hold = h.hold(n);
                    if z0 >= hold.crest + 2.0 * HEAD || z1 <= hold.foot {
                        continue;
                    }
                    let steps = (hold.over / 10.0).ceil() as i32;
                    for k in 0..(steps + 1) {
                        let (px, py) = hold.at(0.0, -hold.over * (k as f64) / (steps as f64));
                        if (k == 0 || z1 > hold.deck) && gap(px, py) < BODY_RADIUS {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    // Is (x, y) by a building that has a ladder but no rooms yet? (An edit or a door has its chunk built again: a climber waits.)
    pub fn ladder_waits(&self, x: f64, y: f64) -> bool {
        let cx = (x / 1000.0).floor() as i32;
        let cy = (y / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match self.get(cx + dx, cy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                let c = &self.slots[slot];
                if c.inner {
                    continue;
                }
                for s in c.lots.iter() {
                    let (a, f) = to_local(s, x, y);
                    if has(s.civic) && (a - s.shift).abs() < s.w * 0.5 + 40.0 && f > s.front_b - s.d - 40.0 && f < s.front_b + 40.0 {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl HouseWalk {
    pub fn hold(&self, n: usize) -> Hold {
        let m = &self.ladders[n];
        let s = &self.spec;
        let (x, y) = to_world(s, m.a, m.f);
        Hold { x: x, y: y, ox: -s.fy * m.oa + s.fx * m.of, oy: s.fx * m.oa + s.fy * m.of, foot: m.foot, deck: m.deck, crest: m.crest, over: m.over, well: if self.well.is_some() { worldgen::bunker::WELL } else { 0.0 }, shut: self.lidded() }
    }
}

// Goes into the handshake (walker::rules): the ladders, decks and edges of the open houses round the chunk (cx, cy), and how one climbs.
pub fn mix(world: &World, cx: i32, cy: i32, sum: u32) -> u32 {
    let mut sum = mix_word(sum, 0x4c414444);
    let mut add = |v: f64| sum = mix_word(mix_word(sum, v.to_bits() as u32), (v.to_bits() >> 32) as u32);
    for v in [RISE as f64, HASTE as f64, CROSS as f64, DRAW_IN, AWAY, REACH_SIDE, REACH_OUT, FACING as f64] {
        add(v);
    }
    // (few towns have a building with one at the landing: a made-up one of every kind stands for the rest)
    for kind in 0..(worldgen::civic::CHURCH + 1) {
        let made = civic::spec(HouseSpec { civic: kind, lcx: 0.0, lcy: 0.0, fx: 0.0, fy: 1.0, w: 640.0, d: 460.0, front_b: 230.0, shift: 0.0, storeys: 2, wi: 0, ri: 0, pitched: false, ridge_lat: true, base: 0.0, door_side: 0 });
        if !has(kind) {
            continue;
        }
        let list: Vec<Mount> = if church::is(kind) {
            church::mounts(&made).to_vec()
        } else {
            match mount(&made) {
                Some(m) => vec![m],
                None => Vec::new(),
            }
        };
        for m in list {
            for v in [m.a, m.f, m.oa, m.of, m.deck, m.crest, m.over] {
                add(v);
            }
        }
    }
    for q in 0..9 {
        if let Some(i) = world.get(cx + q % 3 - 1, cy + q / 3 - 1) {
            for h in world.slots[i].open.iter() {
                for m in h.ladders.iter() {
                    for v in [m.a, m.f, m.foot, m.deck, m.crest, m.over] {
                        add(v);
                    }
                }
            }
        }
    }
    sum
}

// ---- climbing --------------------------------------------------------------------------------------------------------------

impl Character {
    // Before a step on foot, in its place: true if it was one on a ladder. `ahead` is what is pressed, more than 0 forward and less back, `dir` the
    // way that leads in the world (a unit vector), `fast` the sprint key.
    pub fn climb(&mut self, world: &World, dt: f32, ahead: f32, dir: Option<(f32, f32)>, fast: bool) -> bool {
        if ahead <= 0.0 || dir.is_none() {
            self.heads_down = false;
        }
        if !self.climbing && !self.take_hold(world, ahead, dir) {
            return false;
        }
        let hold = match world.ladder_by(self.x, self.y, self.z) {
            Some(h) => h,
            None => {
                self.speed = 0.0;
                self.climbing = world.ladder_waits(self.x, self.y);
                return self.climbing;
            }
        };
        let way = if dir.is_none() || ahead == 0.0 {
            0.0
        } else if ahead < 0.0 || self.heads_down {
            -1.0
        } else {
            1.0
        };
        let p = [self.x, self.y, self.z];
        self.speed = if way == 0.0 { 0.0 } else if hold.crossing(p) { CROSS } else if fast { RISE * HASTE } else { RISE };
        let (p, mut off) = hold.step(p, way, (self.speed * dt) as f64, (dt as f64) * DRAW_IN);
        self.x = p[0];
        self.y = p[1];
        self.z = p[2];
        self.turn_to(hold.facing(), dt);
        self.aside = 0.0;
        self.legs = 0.0;
        self.back = false;
        self.wading = false;
        self.sneaking = false;
        self.stand_up_now();
        self.depth = 0.0;
        if way < 0.0 && !hold.crossing(p) && self.z <= world.stand(self.x, self.y, self.z) {
            off = true;
        }
        if off {
            self.climbing = false;
            self.ground(world);
        }
        true
    }

    // Does he take hold of a ladder in this step: from its foot, or from the deck out at it?
    fn take_hold(&mut self, world: &World, ahead: f32, dir: Option<(f32, f32)>) -> bool {
        let (dx, dy) = match dir {
            Some(d) => d,
            None => return false,
        };
        // (who falls falls past it)
        if self.swimming || self.limp || self.seated() || self.drop > 0.0 {
            return false;
        }
        let hold = match world.ladder_by(self.x, self.y, self.z) {
            Some(h) => h,
            None => return false,
        };
        let (_, out) = hold.from(self.x, self.y);
        let into = -(dx * hold.ox as f32 + dy * hold.oy as f32);
        if self.z < hold.crest - HEAD {
            // (whoever has just come down with the key still held walks on, and not up again)
            self.climbing = into > FACING && ahead > 0.0 && !self.heads_down && out > -AWAY;
        } else if hold.well > 0.0 {
            // through a hole in the floor: from any side, towards its middle
            let (side, out) = hold.from(self.x, self.y);
            let (mx, my) = hold.at(0.0, WELL_MID);
            let (tx, ty) = (mx - self.x, my - self.y);
            let far = (tx * tx + ty * ty).sqrt().max(0.01);
            if hold.round_well(side, out, self.z) && (dx as f64 * tx + dy as f64 * ty) / far > FACING as f64 {
                self.climbing = true;
                self.heads_down = ahead > 0.0;
                self.z = hold.deck;
            }
        } else if into < -FACING && out < 4.0 - hold.over && (self.z - hold.deck).abs() < 6.0 {
            self.climbing = true;
            self.heads_down = ahead > 0.0;
            self.z = hold.height(out);
        }
        self.climbing
    }

    // Lets go, wherever he is.
    pub fn let_go(&mut self) {
        self.climbing = false;
        self.heads_down = false;
    }

    // Once a frame: how much of the figure is on a ladder, for the picture, and where its rungs are.
    pub(crate) fn hang_on(&mut self, world: &World, dt: f32) {
        let mut on = false;
        if self.climbing {
            if let Some(h) = world.ladder_by(self.x, self.y, self.z) {
                let (_, out) = h.from(self.x, self.y);
                on = out > -4.0;
                self.rungs = Some(h);
            }
        }
        let step = dt / 0.22;
        self.hang = if on { (self.hang + step).min(1.0) } else { (self.hang - step).max(0.0) };
        if self.hang <= 0.0 {
            self.rungs = None;
        }
    }

    // Hands and feet on the ladder, over the pose `p`. Each moves two rungs at a time, a hand with the other side's foot; where they are
    // follows from the height alone.
    pub(crate) fn hang_pose(&self, p: &mut Pose) {
        let hold = match self.rungs {
            Some(h) => h,
            None => return,
        };
        let mut q = Pose::new(rigdata::BONES);
        q.copy_from(p);
        let cycle = 2.0 * RUNG;
        let limb = |phase: f64| -> (f64, f64) {
            // the height over `deck` of what it holds, and how far off the ladder it is on its way to the next
            let h = (self.z - hold.deck) / cycle + phase;
            let n = h.floor();
            let u = h - n;
            let t = ((u - 0.6) / 0.4).max(0.0);
            let e = t * t * (3.0 - 2.0 * t);
            ((n - phase + e) * cycle, 4.0 * t * (1.0 - t))
        };
        let model = |side: f64, out: f64, z: f64| -> Vec3 {
            let (x, y) = hold.at(side, out);
            self.to_model(x, y, z)
        };
        // the way a vector of the ladder's goes in the model: from its middle
        let zero = model(0.0, 0.0, self.z);
        let inwards = (model(0.0, -1.0, self.z) - zero).normalized();
        let up = Vec3::new(0.0, 1.0, 0.0);
        let mut reach = [None; 2];
        for k in 0..2 {
            // k 0: the left. (Facing the wall the left is where `side` is positive: hold.at.)
            let sg = if k == 0 { 1.0 } else { -1.0 };
            let left = (model(sg, 0.0, self.z) - zero).normalized();
            let (hand_z, hand_off) = limb(if k == 0 { 0.0 } else { 0.5 });
            let grip = model(sg * HALF, -AWAY + 1.5 + 2.0 * hand_off, hold.deck + hand_z + 6.0 * RUNG);
            reach[k] = Some(Reach { grip: grip, hand: (inwards + up * 0.55).normalized(), pole: left * 0.9 - up - inwards * 0.2, palm: left * -1.0 });
            let (foot_z, foot_off) = limb(if k == 0 { 0.5 } else { 0.0 });
            let ankle = model(sg * 5.0, -AWAY + 6.5 + 3.0 * foot_off, hold.deck + foot_z + RUNG + 3.5);
            self.put_leg(&mut q, k, ankle, inwards - up * 0.12, inwards + left * 0.45 + up * 0.2);
        }
        self.put_arms(&mut q, reach[0], reach[1]);
        let e = self.hang * self.hang * (3.0 - 2.0 * self.hang);
        let mut r = Pose::new(rigdata::BONES);
        Pose::blend(p, &q, e, &mut r);
        p.copy_from(&r);
    }
}

// How far round a camera behind a climber may stand from square to the wall, radians: no farther, or the wall is between them.
const LOOK_ROUND: f32 = 1.45;

// Where a camera that looks along `yaw` turns to while its figure is on a ladder; it takes about a third of a second.
pub fn keep_off(yaw: f32, hold: &Hold, dt: f32) -> f32 {
    let off = wrap_angle(yaw - hold.facing());
    let most = off.max(-LOOK_ROUND).min(LOOK_ROUND);
    wrap_angle(yaw + (most - off) * (9.0 * dt).min(1.0))
}

// ---- the picture -----------------------------------------------------------------------------------------------------------

// A box by its place on the ladder: `u` along the wall from its middle, `v` out from the rungs, z the height.
fn part(b: &mut Batch, fr: &Frame, m: &Mount, u: [f64; 2], v: [f64; 2], z: [f64; 2], col: Color) {
    let (ra, rf) = (m.a - m.oa * AWAY, m.f - m.of * AWAY);
    let a = [ra + m.of * u[0] + m.oa * v[0], ra + m.of * u[1] + m.oa * v[1]];
    let f = [rf + m.oa * u[0] + m.of * v[0], rf + m.oa * u[1] + m.of * v[1]];
    fr.cuboid(b, a[0].min(a[1]), a[0].max(a[1]), f[0].min(f[1]), f[0].max(f[1]), z[0], z[1], col);
}

// The ladder with the rails to hold on to at its top. `foot`: the ground before it. `held`: fastened to the wall behind it.
fn rungs(b: &mut Batch, fr: &Frame, m: &Mount, foot: f64, held: bool, rail: Color, rung: Color) {
    let top = m.crest + HANDS_UP;
    let inside = -(m.back + m.deep + 3.0);
    for sg in [-1.0, 1.0] {
        let u = [sg * HALF - 1.1, sg * HALF + 1.1];
        part(b, fr, m, u, [-1.1, 1.1], [foot - 4.0, top], rail);
        // over the edge and down to the deck
        part(b, fr, m, u, [inside, -1.1], [top - 2.2, top], rail);
        part(b, fr, m, u, [inside, inside + 2.2], [m.deck, top - 2.2], rail);
        // what holds it to the wall
        let mut z = m.deck - 24.0;
        while held && z > foot + 30.0 {
            part(b, fr, m, [sg * HALF - 0.8, sg * HALF + 0.8], [-m.back - 0.5, -1.1], [z, z + 1.6], rail);
            z -= 96.0;
        }
    }
    let mut z = m.deck;
    while z > foot + 4.0 {
        part(b, fr, m, [1.1 - HALF, HALF - 1.1], [-0.8, 0.8], [z - 0.8, z + 0.8], rung);
        z -= RUNG;
    }
}

// The ladder on the outside of a building, and the rail round a roof that has no parapet; near chunks only. For the closed house and the open one.
pub(crate) fn exterior(b: &mut Batch, ctx: &Ctx, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    if rim(s.civic).is_none() {
        return;
    }
    let m = match mount(s) {
        Some(m) => m,
        None => return,
    };
    let (x, y) = to_world(s, m.a, m.f);
    let steel = pal.hex(0x59615f);
    b.mat = MAT_PLAIN;
    rungs(b, fr, &m, ctx.ground(x, y), true, steel, pal.hex(0x747b76));
    if m.crest <= m.deck {
        let (a0, a1) = (s.shift - s.w * 0.5 + 3.0, s.shift + s.w * 0.5 - 3.0);
        let (f0, f1) = (s.front_b - s.d + 3.0, s.front_b - 3.0);
        for (p, q) in [((a0, f0), (a1, f0)), ((a1, f0), (a1, f1)), ((a1, f1), (a0, f1)), ((a0, f1), (a0, f0))] {
            guard(b, fr, &m, p, q, steel);
        }
    }
    b.mat = MAT_PLAIN;
}

// The loft's rail and ladder, of timber.
pub(crate) fn inside_barn(b: &mut Batch, fr: &Frame, s: &HouseSpec, timber: Color) {
    let m = loft_mount(s);
    let edge = m.f - AWAY - m.back - 2.5;
    let half = s.w * 0.5 - 14.0;
    b.mat = MAT_WOOD | MAT_INDOOR;
    guard(b, fr, &m, (s.shift - half, edge), (s.shift + half, edge), timber);
    rungs(b, fr, &m, m.foot + 4.0, true, timber, timber.scaled(1.15));
}

// A church's two ladders, of timber, and the rails at the loft's edge and the belfry floor's.
pub(crate) fn inside_church(b: &mut Batch, fr: &Frame, s: &HouseSpec, timber: Color) {
    b.mat = MAT_WOOD | MAT_INDOOR;
    let (a0, a1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5);
    let sides = [(a0 + 14.0, a1 - 14.0), (a0 + church::TOWER_X0 + church::TOWER_T, a0 + church::TOWER_X1 - church::TOWER_T)];
    for (m, (p, q)) in church::mounts(s).iter().zip(sides) {
        // (2.5 past the deck's edge, on the deck)
        let edge = m.f + AWAY + m.back + 2.5;
        guard(b, fr, m, (p, edge), (q, edge), timber);
        rungs(b, fr, m, m.foot + 4.0, false, timber, timber.scaled(1.15));
    }
}

// A rail from p to q (a, f) on the deck, open where the ladder comes up.
fn guard(b: &mut Batch, fr: &Frame, m: &Mount, p: (f64, f64), q: (f64, f64), col: Color) {
    let len = (q.0 - p.0).abs() + (q.1 - p.1).abs();
    let (da, df) = ((q.0 - p.0) / len, (q.1 - p.1) / len);
    let mut parts = [[0.0, len], [0.0, 0.0]];
    if (da * m.oa + df * m.of).abs() < 0.5 {
        let across = (m.a - p.0) * m.oa + (m.f - p.1) * m.of;
        if across > 0.0 && across < 60.0 {
            let u = (m.a - p.0) * da + (m.f - p.1) * df;
            parts = [[0.0, u - HALF - 1.1], [u + HALF + 1.1, len]];
        }
    }
    let mut bar = |u0: f64, u1: f64, z0: f64, z1: f64, t: f64| {
        let (a0, a1) = (p.0 + da * u0, p.0 + da * u1);
        let (f0, f1) = (p.1 + df * u0, p.1 + df * u1);
        fr.cuboid(b, a0.min(a1) - t * df.abs(), a0.max(a1) + t * df.abs(), f0.min(f1) - t * da.abs(), f0.max(f1) + t * da.abs(), m.deck + z0, m.deck + z1, col);
    };
    for r in parts.iter() {
        let long = r[1] - r[0];
        if long < 4.0 {
            continue;
        }
        bar(r[0], r[1], RAIL_UP - 1.8, RAIL_UP, 0.9);
        bar(r[0], r[1], 14.0, 15.2, 0.6);
        let posts = (long / 70.0).ceil().max(1.0) as i32;
        for k in 0..(posts + 1) {
            let u = r[0] + 1.0 + (long - 2.0) * (k as f64) / (posts as f64);
            bar(u - 1.0, u + 1.0, 0.0, RAIL_UP - 1.8, 1.0);
        }
    }
}
