// survive_build - the player builds: T takes the hands to it, and then the left button puts a block where the frame before the player
// shows it, the right one takes a block back, and the wheel or R goes on to the next kind. Rules: survival::building; the blocks
// themselves: blocks.rs. A block goes against the side of the one looked at, or else on the ground, in line with what stands near.
// Zombies that are kept from somebody beat on what is in their way. Ours, not ZombieGame's.

use fang::batch::{Batch, MAT_LIT, MAT_PLAIN};
use fang::color::Color;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_R, KEY_T};
use fang::math::{cos, sin};
use survival::bag::Stack;
use survival::building::{self, REACH, SIDE};
use survival::door;
use survival::item;

use crate::blocks::{self, Blocks, Built};
use crate::character::{Character, BODY_RADIUS};
use crate::obstacle::{KIND_BLOCK, KIND_BOAT, KIND_BOX, KIND_CAR, KIND_FENCE, KIND_POLE};
use crate::survive::{Aim, EventKind, Survival};
use crate::world::World;

const TALL: f64 = 58.0; // the player,
const LIFT: f64 = SIDE + 2.0; // who may be raised this much by a block put under the feet
const LINE: f64 = 140.0; // a block on the ground is in line with one this near,
const HOUSE_LINE: f64 = 60.0; // or else with a house whose walls are this near
const STRIDE: f64 = 4.0; // the ray to the ground is followed in steps of this
const BURIED: f64 = 26.0; // no more of a block than this is in the ground
const GAP: f64 = 24.0; // and no more than this between it and the ground is filled up
const FALL_FREE: f64 = 90.0; // a drop that does no harm
const FALL_COSTS: f64 = 0.16; // health a unit beyond it
const TOLD_FROM: f64 = 400.0; // the screen tells of blows on a block this near

// Where the next block would be, and what is against it ("" if nothing is).
#[derive(Clone, Copy)]
pub struct Spot {
    pub block: Built,
    pub why: &'static str,
    pub lift: bool, // the player is raised by it
}

pub struct Building {
    pub on: bool,
    pub kind: u8,
    pub spot: Option<Spot>,
    pub back: Option<usize>, // the block the right button would take
    pub placed: u32,         // in this life
    wait: f64,
    fell: f64, // how far the player has just come down
    pub door: Option<([f64; 3], bool)>, // the built door E would work, and whether it is open
    pub thumps: Vec<([f64; 3], f64)>, // the blows of zombies on blocks in this step, and their damage
}

impl Building {
    pub fn new() -> Building {
        Building { on: false, kind: building::WOOD, spot: None, back: None, placed: 0, wait: 0.0, fell: 0.0, door: None, thumps: Vec::new() }
    }
}

impl Survival {
    // How many blocks of the kind in hand there is material for.
    pub fn can_build(&self) -> u32 {
        let d = building::def(self.building.kind);
        self.bag.count(d.item) / (d.cost as u32)
    }

    // The keys of it, before the step's others. `able`: on foot, on land and not in hiding.
    pub fn build_keys(&mut self, pressed: u64, wheel: i32, able: bool) {
        self.land();
        if !able || self.dead {
            self.building.on = false;
        } else if !self.ui_open() && pressed & KEY_T != 0 {
            self.building.on = !self.building.on;
            self.building.wait = 0.0;
        }
        if !self.building.on || self.ui_open() {
            self.building.spot = None;
            self.building.back = None;
            return;
        }
        if pressed & KEY_R != 0 {
            self.building.kind = building::next(self.building.kind, 1);
        } else if wheel != 0 {
            self.building.kind = building::next(self.building.kind, if wheel > 0 { 1 } else { -1 });
        }
    }

    pub fn build_step(&mut self, world: &mut World, aim: &Aim, ch: &mut Character, input: &Input, clicked: u8, dt: f64) {
        self.building.wait -= dt;
        if !self.building.on || self.ui_open() {
            return;
        }
        self.seek_spot(world, aim);
        if self.building.wait > 0.0 && clicked & (BUTTON_LEFT | BUTTON_RIGHT) == 0 {
            return;
        }
        if input.buttons & BUTTON_LEFT != 0 {
            if let Some(s) = self.building.spot {
                if s.why.len() == 0 {
                    self.put_block(world, &s, ch);
                    self.building.wait = building::EVERY;
                    self.seek_spot(world, aim);
                }
            }
        } else if input.buttons & BUTTON_RIGHT != 0 {
            if let Some(i) = self.building.back {
                self.take_block(world, i);
                self.building.wait = building::EVERY;
                self.seek_spot(world, aim);
            }
        }
    }

    // Finds the place for the next block, and the block that would be taken back.
    fn seek_spot(&mut self, world: &World, aim: &Aim) {
        self.building.spot = None;
        self.building.back = None;
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let away = |p: [f64; 3]| -> f64 { ((p[0] - aim.chest[0]) * (p[0] - aim.chest[0]) + (p[1] - aim.chest[1]) * (p[1] - aim.chest[1]) + (p[2] - aim.chest[2]) * (p[2] - aim.chest[2])).sqrt() };
        // from abreast of the figure, as shots are aimed
        let along = ((aim.chest[0] - aim.eye[0]) * aim.look[0] + (aim.chest[1] - aim.eye[1]) * aim.look[1] + (aim.chest[2] - aim.eye[2]) * aim.look[2]).max(0.0);
        let at = |far: f64| -> [f64; 3] { [aim.eye[0] + aim.look[0] * far, aim.eye[1] + aim.look[1] * far, aim.eye[2] + aim.look[2] * far] };
        let from = at(along);
        let long = REACH * 2.0;
        let to = at(along + long);
        let mut stop = world.sight_blocked(from, to, &mut self.scratch).unwrap_or(2.0);
        let mut met = world.blocks.met(from, to);
        if let Some((_i, t, _side)) = met {
            if t > stop + 0.01 || away(at(along + long * t)) > REACH {
                met = None;
            }
        }
        // a window looked at is closed from this side, not from beyond it
        let at_hand = |m: &(f64, f64, f64, f64)| (m.0 - aim.chest[0]) * (m.0 - aim.chest[0]) + (m.1 - aim.chest[1]) * (m.1 - aim.chest[1]) < REACH * REACH;
        let mut pane = None;
        if let Some((t, m)) = world.window_before(from, to, pz) {
            let near = t <= stop + 0.01 && met.map(|k| t < k.1).unwrap_or(true);
            if near {
                if at_hand(&m) {
                    pane = Some(m);
                }
                met = None;
                stop = t;
            }
        }
        // which way a flight goes up: away from the player
        let (lx, ly) = (aim.look[0], aim.look[1]);
        let kind = self.building.kind;
        let turned = |ux: f64, uy: f64| -> u8 {
            let (u, v) = (lx * ux + ly * uy, -lx * uy + ly * ux);
            if u.abs() >= v.abs() {
                if u >= 0.0 { blocks::EAST } else { blocks::WEST }
            } else if v >= 0.0 {
                blocks::NORTH
            } else {
                blocks::SOUTH
            }
        };
        let mut b = Built { kind: kind, x: 0.0, y: 0.0, ux: 1.0, uy: 0.0, z: 0.0, foot: 0.0, turn: 0, over: false, left: 1.0, hid: 0, open: false };
        if let Some((i, t, side)) = met {
            self.building.back = Some(i);
            let on = world.blocks.list[i];
            b.ux = on.ux;
            b.uy = on.uy;
            b.turn = turned(on.ux, on.uy);
            let p = on.beside(side);
            b.x = p.0;
            b.y = p.1;
            b.z = p.2;
            if side == blocks::UNDER {
                b.z = on.z - building::tall(kind);
            } else if side < blocks::TOP && at(along + long * t)[2] > on.z + SIDE {
                b.z += SIDE; // beside the upper half of a door
            }
            if side < blocks::TOP && b.has(px, py) && b.z < pz + TALL && b.top() > pz {
                // the player stands there, right before it: on top of it, then
                let p = on.beside(blocks::TOP);
                b.x = p.0;
                b.y = p.1;
                b.z = p.2;
                while world.blocks.taken(&b) && b.z < pz + REACH {
                    b.z += SIDE;
                }
            }
        } else {
            // the ground looked at, or below the farthest point in reach
            let mut p = from;
            let mut far = 0.0;
            while far < long {
                let q = at(along + far);
                if far > stop * long - 3.0 || away(q) > REACH || q[2] < world.footing(q[0], q[1]) {
                    break;
                }
                p = q;
                far += STRIDE;
            }
            let ground = world.stand(p[0], p[1], pz);
            // a doorway or a hole in a wall is filled as it is; else in line with a block, or with a house
            let hole = if pane.is_some() { None } else { world.opening_near((p[0], p[1]), (px, py), ground) };
            let near = if hole.is_some() { None } else { world.blocks.nearest(p[0], p[1], ground, LINE) };
            // the first at a window stands before its middle, the first at a wall flat against it
            let hole = if near.is_some() || hole.is_some() { hole } else { pane.or_else(|| world.wall_before(from, to, stop).filter(|m| at_hand(m))) };
            let (mut ox, mut oy) = (SIDE * 0.5, SIDE * 0.5);
            if let Some(i) = near {
                let on = world.blocks.list[i];
                ox = on.x;
                oy = on.y;
                b.ux = on.ux;
                b.uy = on.uy;
            } else if let Some(h) = hole.or_else(|| world.house_beside(p[0], p[1], HOUSE_LINE)) {
                ox = h.0;
                oy = h.1;
                b.ux = h.2;
                b.uy = h.3;
            }
            b.turn = turned(b.ux, b.uy);
            // the square of that lattice the point is in
            let (dx, dy) = (p[0] - ox, p[1] - oy);
            let (mut u, mut v) = (((dx * b.ux + dy * b.uy) / SIDE).round() * SIDE, ((-dx * b.uy + dy * b.ux) / SIDE).round() * SIDE);
            if hole.is_some() {
                u = 0.0;
                v = 0.0;
            }
            b.x = ox + b.ux * u - b.uy * v;
            b.y = oy + b.uy * u + b.ux * v;
            let ground = world.stand(b.x, b.y, pz);
            b.z = match near {
                // level with the others, or a whole block higher or lower
                Some(i) => {
                    let z = world.blocks.list[i].z;
                    z + ((ground - z) / SIDE).round() * SIDE
                }
                None => ground,
            };
            while world.blocks.taken(&b) && b.z < pz + REACH {
                b.z += SIDE;
            }
        }
        // down to the ground, if that is near
        let mut low = 1.0e9f64;
        let mut high = -1.0e9f64;
        for k in 0..5 {
            let e = SIDE * 0.5 - 1.0;
            let q = if k == 4 { (b.x, b.y) } else { b.world(if k & 1 == 0 { -e } else { e }, if k & 2 == 0 { -e } else { e }) };
            let h = world.stand(q.0, q.1, b.z);
            low = low.min(h);
            high = high.max(world.footing(q.0, q.1));
        }
        b.foot = if low < b.z - 0.5 && low > b.z - GAP - SIDE * 0.5 { low - 2.0 } else { b.z };
        b.over = Blocks::is_over(b.foot, world.footing(b.x, b.y));
        let (why, lift) = self.against(world, &b, high);
        self.building.spot = Some(Spot { block: b, why: why, lift: lift });
    }

    // What is against a block there, and whether it raises the player. `ground`: the highest ground under it.
    fn against(&mut self, world: &World, b: &Built, ground: f64) -> (&'static str, bool) {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let (cx, cy) = ((b.x / 1000.0).floor() as i32, (b.y / 1000.0).floor() as i32);
        if world.blocks.taken(b) || !world.has(cx, cy) || b.z + BURIED < ground {
            return ("no room there", false);
        }
        if world.water(b.x, b.y) > world.footing(b.x, b.y) + 20.0 && b.z < world.water(b.x, b.y) {
            return ("the water is too deep", false);
        }
        if b.z > pz + REACH {
            return ("too high from here", false);
        }
        if b.z > world.ceiling_over(b.x, b.y, pz + 20.0) - 2.0 {
            return ("that is up to the ceiling", false); // (what is over it is built from there)
        }
        if world.blocks.list.len() >= building::MOST {
            return ("no more blocks in this world", false);
        }
        world.obstacles_near(b.x, b.y, SIDE, &mut self.scratch);
        for k in 0..self.scratch.len() {
            let o = self.scratch[k];
            // (a fence or a post may stand in a wall, and the walls of a house that is open join on)
            if o.kind == KIND_BLOCK || o.kind == KIND_FENCE || o.kind == KIND_POLE || (o.kind == KIND_BOX && world.opened(&o)) || o.top + o.rise < b.z + 2.0 {
                continue;
            }
            let low = if o.rooftop || o.kind == KIND_CAR || o.kind == KIND_BOAT { o.z0 } else { -1.0e9 };
            let (mut x, mut y) = (b.x, b.y);
            if low < b.top() && o.push_out(&mut x, &mut y, SIDE * 0.5 - 2.0) {
                return ("something stands there", false);
            }
        }
        for z in self.foes.list.iter() {
            let (u, v) = b.local(z.x, z.y);
            let room = SIDE * 0.5 + 8.0;
            if z.alive() && u.abs() < room && v.abs() < room && z.z < b.top() && z.z + TALL > b.z {
                return ("somebody is in the way", false);
            }
        }
        // the player: beside it one is moved out of its way, in it raised onto it
        if b.has(px, py) && b.z < pz + TALL && b.top() > pz + 0.5 {
            let (u, v) = b.local(px, py);
            let top = b.height(u, v);
            let clear = world.sight_blocked([px, py, pz + 20.0], [px, py, top + TALL], &mut self.scratch).is_none();
            if b.z < pz - 1.0 - BURIED || top > pz + LIFT || !clear {
                return ("you stand there", false);
            }
            return (if self.can_build() == 0 { "not enough" } else { "" }, true);
        }
        (if self.can_build() == 0 { "not enough" } else { "" }, false)
    }

    fn put_block(&mut self, world: &mut World, s: &Spot, ch: &mut Character) {
        let d = building::def(s.block.kind);
        if !world.blocks.add(s.block) {
            return;
        }
        self.bag.spend(d.item, d.cost as u32);
        self.building.placed += 1;
        if s.lift {
            let (u, v) = s.block.local(ch.x, ch.y);
            ch.z = s.block.height(u, v);
            self.player.z = ch.z;
        } else if s.block.z < ch.z + TALL {
            world.blocks.push(&mut ch.x, &mut ch.y, BODY_RADIUS, ch.z);
            self.player.x = ch.x;
            self.player.y = ch.y;
        }
        self.event(EventKind::Placed, s.block.x, s.block.y, s.block.z + SIDE * 0.5, s.block.kind as f64);
        self.loud(building::HEARD);
        self.foes.forget_ways();
    }

    // The built door before the player, for E.
    pub fn find_built_door(&mut self, world: &World) {
        let (fx, fy) = (-(sin(self.gaze) as f64), -(cos(self.gaze) as f64));
        let found = world.blocks.door_near(self.player.x, self.player.y, self.player.z, fx, fy);
        self.building.door = found.map(|i| ([world.blocks.list[i].x, world.blocks.list[i].y, world.blocks.list[i].z], world.blocks.list[i].open));
    }

    // Opens or shuts it. Who stands where its leaf comes to be is pushed aside, as by any wall.
    pub fn use_built_door(&mut self, world: &mut World) {
        let (at, open) = match self.building.door {
            Some(d) => d,
            None => return,
        };
        if let Some(i) = world.blocks.at(at[0], at[1], at[2]) {
            world.blocks.list[i].open = !open;
            self.building.door = Some((at, !open));
            self.event(EventKind::Door, at[0], at[1], at[2] + SIDE, if open { 0.0 } else { 1.0 });
            self.foes.forget_ways();
        }
    }

    fn take_block(&mut self, world: &mut World, i: usize) {
        let b = world.blocks.remove(i);
        let d = building::def(b.kind);
        self.event(EventKind::TakenBack, b.x, b.y, b.z + SIDE * 0.5, b.kind as f64);
        if b.left > building::WHOLE {
            let got = self.bag.add(d.item, d.cost);
            if got < d.cost {
                let z = world.stand(b.x, b.y, b.z + SIDE * 0.5);
                self.drop_stack(Stack { item: d.item, count: d.cost - got }, b.x, b.y, z);
            }
        }
        self.settle(world, &b);
    }

    // What lay or stood on a block that is gone comes down.
    pub fn settle(&mut self, world: &World, b: &Built) {
        for k in 0..self.loot.ground.len() {
            let t = &mut self.loot.ground[k];
            if b.has(t.x, t.y) && t.z > b.z && t.z < b.top() + 4.0 {
                t.z = world.stand(t.x, t.y, b.z);
            }
        }
        for k in 0..self.foes.list.len() {
            let f = &mut self.foes.list[k];
            if b.has(f.x, f.y) && f.z > b.z && f.z < b.top() + 4.0 {
                f.z = world.stand(f.x, f.y, b.z);
            }
        }
        self.foes.forget_ways();
    }

    // The blows zombies landed on blocks in this step.
    pub fn thump_blocks(&mut self, world: &mut World) {
        for n in 0..self.building.thumps.len() {
            let (at, damage) = self.building.thumps[n];
            // (one blow may have broken it before the next lands)
            if let Some(i) = world.blocks.at(at[0], at[1], at[2]) {
                let b = world.blocks.list[i];
                let part = damage / building::def(b.kind).hp;
                let near = (b.x - self.player.x).abs().max((b.y - self.player.y).abs()) < TOLD_FROM;
                self.wear_block(world, i, part, near);
                self.foes.noise(b.x, b.y, b.z, door::THUD);
            }
        }
        self.building.thumps.clear();
    }

    // Takes a part of a block's strength. True if that was the end of it.
    pub fn wear_block(&mut self, world: &mut World, i: usize, part: f64, told: bool) -> bool {
        let stuff = building::def(world.blocks.list[i].kind).stuff;
        world.blocks.list[i].left -= part;
        let b = world.blocks.list[i];
        let mid = [b.x, b.y, b.z + SIDE * 0.5];
        self.event(EventKind::Chop, mid[0], mid[1], mid[2], stuff as f64);
        if told {
            self.tell(stuff, b.left.max(0.0), false);
        }
        if b.left > 1.0e-6 {
            return false;
        }
        world.blocks.remove(i);
        self.debris.burst(mid, (0.0, 0.0), 8, SIDE * 0.5, stuff);
        self.gone(stuff, 1.0, mid);
        self.settle(world, &b);
        self.leave(world, stuff, 1.0, b.x, b.y, b.z);
        true
    }

    // The player came down by `high` at once (told before the step it counts in).
    pub fn fell(&mut self, high: f64) {
        self.building.fell = self.building.fell.max(high);
    }

    fn land(&mut self) {
        let high = self.building.fell;
        self.building.fell = 0.0;
        let harm = (high - FALL_FREE).max(0.0) * FALL_COSTS;
        if harm > 0.0 && !self.dead {
            self.needs.hurt(harm);
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.event(EventKind::Hurt, x, y, z, harm);
        }
    }

    // The frame of the next block: white where it can be, red where not.
    pub fn build_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        if let Some(s) = &self.building.spot {
            let was = out.mat;
            out.mat = MAT_PLAIN | MAT_LIT;
            blocks::outline(&s.block, ox, oy, if s.why.len() == 0 { Color::rgb(236, 240, 232) } else { Color::rgb(214, 70, 56) }, out);
            out.mat = was;
        }
    }

    // Has the player something to build with, and never yet built?
    pub fn build_hint(&self) -> bool {
        !self.building.on && self.building.placed == 0 && self.bag.count(item::WOOD) >= 2
    }
}
