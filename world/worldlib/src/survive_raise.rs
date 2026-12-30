// survive_raise - building a house of one's own (docs/design/player-building.md, tier 1A): floor tiles on stilts, walls of studs, planks and
// metal, doorways with a door, window walls. As in making a house fast (survive_fortify.rs) a piece is planned first, which costs
// nothing; then materials are brought to it, and it is hammered together while E is held, which is heard. T takes the hands to
// planning: the left button then puts a plan where the see-through piece is, the right one takes a plan back or, held, a piece down,
// and the wheel or R goes on to the next kind. A floor goes against the floor there is, a wall onto the edge of a tile, and the first
// of them in line with a house near by; what goes on top of the walls, and the stairs up there, is in storeys.rs. Rules:
// survival::framing; the pieces themselves are among the blocks (blocks.rs). Ours, not ZombieGame's.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT};
use fang::math::{cos, sin};
use survival::bag::Stack;
use survival::building::{self, SIDE};
use survival::door;
use survival::framing::{self, BARRED, DECK, DOORWAY, FAR_SIDE, FLOOR, HIGH, HUNG, OPEN, PLATED, RAISED, WALL, WINDOW};
use survival::item::ItemId;
use survival::senses::Mind;
use survival::structure::{self, MAX_PARTS};

use crate::blocks::{Built, Plan, Swing};
use crate::character::{Character, BODY_RADIUS};
use crate::digest::Mix;
use crate::flight::Flight;
use crate::frames;
use crate::housewalk::{enter_box, to_local, to_world, Block};
use crate::storeys;
use crate::obstacle::{KIND_BIKE, KIND_BLOCK, KIND_BOAT, KIND_CAR, KIND_FENCE, KIND_LOG, KIND_POLE};
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::survive_build::Spot;
use crate::survive_foes::wall_radius;
use crate::survive_fortify;
use crate::survive_loot;
use crate::survive_warn::Warn;
use crate::world::World;

pub const ASK: u8 = 10; // Action::FortPlan and Fortify::ask: this and more plan pieces of framing.rs,
pub const PIECE: u8 = ASK + 20; // and this what comes next on the one that is looked at
const EVENT: u8 = survive_fortify::EVENT + ASK; // and in the events
const MOST_PLANS: usize = 200;
const HALF: f64 = SIDE * 0.5;
const OVER: f64 = HIGH + 8.0; // what begins no higher than this over the feet is in reach: the floor on the walls round one
const LINE: f64 = 140.0; // a piece is in line with others this near,
const HOUSE_LINE: f64 = 60.0; // or else with a house whose walls are this near,
const HOUSE_GAP: f64 = 3.0; // and so far from the wall
const LEVEL: f64 = 60.0; // those are looked at that are no more than this higher or lower
const STRIDE: f64 = 4.0;
const INNER: f64 = 12.0; // an edge at the rim of a floor is taken before one within it that is no more than this nearer
const STEP: f64 = 22.0; // a tile this much higher than the one beside it is still walked onto
const STEEP: f64 = 26.0; // a wall on the ground takes no more of a slope than this
const DEEP: f64 = 60.0; // and stilts stand in no deeper water
const LONGEST: f64 = 160.0; // nor are they longer than this
const RAY: f64 = 260.0;
const BESIDE: f64 = 10.0; // a plan that is looked past by no more than this is still meant
const DOOR_REACH: f64 = 46.0; // (one that is looked at from as far as any other door: door::REACH)
const AT_IT: f64 = 0.8;
const AHEAD: f64 = 0.35;
const TOLD_FROM: f64 = 400.0;
const BURST: f64 = 260.0; // as in survive_fortify.rs
const BURST_HUNT: f64 = 30.0;
const SEEN_FROM: f64 = 3000.0;
const UNHELD: &str = "What holds it up has to stand first";
const DOOR_TAKES: &str = "A door for it takes 2 wood, 4 nails, 1 scrap metal"; // as framing::stage has it
const PLANKS_TAKE: &str = "Planks on it take 2 wood, 4 nails";
const CYAN: Color = Color { r: 120, g: 215, b: 255 };
const AMBER: Color = Color { r: 255, g: 215, b: 110 };
const RED: Color = Color { r: 255, g: 96, b: 76 };

// What the player is doing at a piece.
#[derive(Clone, Copy)]
pub struct Work {
    pub b: Built,
    pub down: bool, // taking its last stage down (with the right button), not putting one up (with E)
    pub done: f64,
}

// Barring a door takes a while of standing still.
#[derive(Clone, Copy)]
pub struct Bolting {
    pub b: Built,
    pub x: f64,
    pub y: f64,
    pub done: f64,
}

pub struct Raise {
    pub work: Option<Work>,
    pub plan: Option<Plan>,   // the plan before the player, as it was at the end of the step,
    pub first: bool,          // which is under the crosshair, and no piece before it,
    pub piece: Option<Built>, // the piece that is,
    pub door: Option<Built>,  // and the door E would work
    pub wants: bool,          // the plan could be fed or put up right now
    pub bolting: Option<Bolting>,
    pub ended: bool, // the key has just ended the planning
    pub kind: u8,    // what is planned next
    flows: bool,     // E is still held after a piece was done
    away: bool,      // a plan is looked at from too far off
    out: bool,       // what is planned next is a roof beyond the walls
    pressed: bool,   // the button that chose the piece in the list is still down, and plans nothing yet
    falling: bool,   // what nothing holds up any more is coming down
    pub warn: Warn,  // and what of it is said before (survive_warn.rs)
    pub lost: Vec<Built>,    // pieces that were broken, as they were (survive_mend.rs),
    pub hole: Option<Built>, // what T would begin in the hole that is looked at,
    pub lacks: Option<Built>, // the piece it would go on with,
    pub drops: Option<Plan>, // and the plan it would drop: these also from farther off than one works at them
}

impl Raise {
    pub fn new() -> Raise {
        Raise { work: None, plan: None, piece: None, door: None, first: false, wants: false, bolting: None, ended: false, kind: FLOOR, flows: false, away: false, out: false, pressed: false, falling: false, warn: Warn::new(), lost: Vec::new(), hole: None, lacks: None, drops: None }
    }

    fn rest(&mut self) {
        self.work = None;
        self.plan = None;
        self.piece = None;
        self.door = None;
        self.hole = None;
        self.lacks = None;
        self.drops = None;
        self.first = false;
        self.wants = false;
        self.bolting = None;
        self.away = false;
        self.flows = false;
    }
}

pub fn mix(plans: &Vec<Plan>, m: &mut Mix) {
    for p in plans.iter() {
        m.int(p.b.kind as i64);
        m.long(p.b.x);
        m.long(p.b.y);
        m.long(p.b.z);
        for k in 0..MAX_PARTS {
            m.int(p.filled[k] as i64);
        }
        m.long(p.progress);
    }
}

fn kind_of(b: &Built) -> u8 {
    framing::kind_of(b.kind)
}

fn stage_of(b: &Built) -> u8 {
    framing::stage_of(b.kind)
}

pub(crate) fn blank(kind: u8) -> Built {
    Built { kind: framing::code(kind, 1), x: 0.0, y: 0.0, ux: 1.0, uy: 0.0, z: 0.0, foot: 0.0, turn: 0, over: false, left: 1.0, hid: 0 }
}

// How far (x, y) is from what a piece takes up on the ground.
pub(crate) fn gap(b: &Built, x: f64, y: f64) -> f64 {
    let (u, v) = b.local(x, y);
    let (u, v) = ((u.abs() - HALF).max(0.0), (v.abs() - b.half()).max(0.0));
    (u * u + v * v).sqrt()
}

// What of its strength a barred door has when its bars are taken off.
pub(crate) fn bars_off(b: &Built) -> f64 {
    framing::unbarred(b.left * building::def(b.kind).hp, b.turn) / framing::strength(DOORWAY, HUNG)
}

// The tiles and the edges between them, as the pieces near by lie: the middle of one tile, and the way of its axis.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
}

impl Grid {
    pub(crate) fn of(b: &Built) -> Grid {
        if !framing::upright(kind_of(b)) {
            return Grid { x: b.x, y: b.y, ux: b.ux, uy: b.uy };
        }
        let (x, y) = b.world(0.0, HALF);
        Grid { x: x, y: y, ux: b.ux, uy: b.uy }
    }

    // The way of its first axis.
    pub(crate) fn way(&self) -> (f64, f64) {
        (self.ux, self.uy)
    }

    pub(crate) fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.x, y - self.y);
        (dx * self.ux + dy * self.uy, -dx * self.uy + dy * self.ux)
    }

    pub(crate) fn world(&self, u: f64, v: f64) -> (f64, f64) {
        (self.x + self.ux * u - self.uy * v, self.y + self.uy * u + self.ux * v)
    }

    // Does a piece lie on these tiles?
    pub(crate) fn fits(&self, b: &Built) -> bool {
        let o = Grid::of(b);
        let (u, v) = self.local(o.x, o.y);
        let turn = (o.ux * self.ux + o.uy * self.uy).abs();
        (turn < 0.001 || turn > 0.999) && (u - (u / SIDE).round() * SIDE).abs() < 1.0 && (v - (v / SIDE).round() * SIDE).abs() < 1.0
    }
}

impl World {
    // The pieces of houses that stand and those that are planned, near (x, y).
    fn frames_near(&self, x: f64, y: f64, far: f64) -> Vec<Built> {
        let near = |b: &Built| b.framed() && (b.x - x).abs() < far && (b.y - y).abs() < far;
        let mut out: Vec<Built> = self.blocks.list.iter().filter(|b| near(b)).copied().collect();
        out.extend(self.blocks.plans.iter().map(|p| p.b).filter(|b| stage_of(b) == 1 && near(b)));
        out
    }

    // The corner of the nearest walk-in house no farther off than `far`, a little out from its walls, and the way along its front: the tiles
    // against it are flush with the face that (x, y) is before.
    fn house_grid(&self, x: f64, y: f64, far: f64) -> Option<Grid> {
        let mut best = far;
        let mut found = None;
        for idx in 0..self.open_slots.len() {
            let i = self.open_slots[idx];
            for h in self.slots[i].open.iter() {
                let (a, f) = to_local(&h.spec, x, y);
                let (ga, gf) = ((h.a0 - a).max(a - h.a1).max(0.0), (h.f0 - f).max(f - h.f1).max(0.0));
                let d = (ga * ga + gf * gf).sqrt();
                if d >= best {
                    continue;
                }
                best = d;
                let (ma, mf) = (if a > (h.a0 + h.a1) * 0.5 { h.a1 + HOUSE_GAP + HALF } else { h.a0 - HOUSE_GAP - HALF }, if f > (h.f0 + h.f1) * 0.5 { h.f1 + HOUSE_GAP + HALF } else { h.f0 - HOUSE_GAP - HALF });
                let p = to_world(&h.spec, ma, mf);
                found = Some(Grid { x: p.0, y: p.1, ux: -h.spec.fy, uy: h.spec.fx });
            }
        }
        found
    }

    // The piece that stands where `b` was.
    fn frame_at(&self, b: &Built) -> Option<usize> {
        self.blocks.at(b.x, b.y, b.z).filter(|i| self.blocks.list[*i].framed())
    }
}

impl Survival {
    // ---- the keys

    // Begins to plan pieces of this kind.
    pub fn raise_begin(&mut self, kind: u8) {
        self.raise.kind = kind.min(framing::KINDS - 1);
        self.building.on = true;
        self.building.kind = framing::code(self.raise.kind, 1);
        self.raise.pressed = true;
        self.bag_open = false;
    }

    // T: plans the next stage of the piece that is looked at, or takes that plan back. False: there is none here.
    pub fn raise_key(&mut self, world: &mut World) -> bool {
        if let Some(p) = self.raise.plan.filter(|_p| self.raise.first).or(self.raise.drops) {
            let window = kind_of(&p.b) == WINDOW && stage_of(&p.b) == 2 && !p.fed();
            let _ = self.raise_cancel(world, &p.b);
            if window {
                // boards, then a sheet of metal, then nothing
                let mut b = p.b;
                b.kind = framing::code(PLATED, 2);
                self.raise_plan(world, b);
            }
            return true;
        }
        if self.mode.voxel_build {
            // (what T is for the cubes has gone before: survive_build.rs)
            return self.raise_mend(world);
        }
        match self.raise.piece {
            Some(b) => self.raise_further(world, &b, kind_of(&b)),
            None => false,
        }
    }

    // The same where the mode has cubes: what was broken goes back as it was.
    fn raise_mend(&mut self, world: &mut World) -> bool {
        if let Some(b) = self.raise.hole {
            if world.storeys_against(&b).is_empty() {
                self.raise_plan(world, b);
            } else {
                self.fort_say(if world.borne(&b, true, None) { "It cannot stand there now" } else { UNHELD });
            }
            return true;
        }
        match self.mend_piece() {
            Some((b, kind)) => self.raise_further(world, &b, kind),
            None => false,
        }
    }

    // Would T be for a piece or a plan here?
    pub(crate) fn raise_offers(&self) -> bool {
        self.raise.first || self.raise.piece.map(|b| stage_of(&b) < framing::stages(kind_of(&b))).unwrap_or(false)
    }

    // Plans what goes on next there. `kind`: a window takes boards or a sheet.
    fn raise_further(&mut self, world: &mut World, b: &Built, kind: u8) -> bool {
        let i = match world.frame_at(b) {
            Some(i) => i,
            None => return false,
        };
        let mut b = world.blocks.list[i];
        let (was, count) = (kind_of(&b), stage_of(&b));
        let kind = if was == WINDOW && kind == PLATED && count == 1 { PLATED } else { was };
        if count >= framing::stages(kind) {
            return false;
        }
        b.kind = framing::code(kind, count + 1);
        b.left = 1.0;
        self.raise_plan(world, b);
        true
    }

    // The window wall that is looked at.
    pub(crate) fn raise_window(&self) -> Option<Built> {
        self.raise.piece.filter(|b| kind_of(b) == WINDOW || kind_of(b) == PLATED)
    }

    // Boards or a sheet for it, asked for by name (the list beside the bag). False: there is none.
    pub fn raise_cover(&mut self, world: &mut World, plate: bool) -> bool {
        let b = match self.raise_window() {
            Some(b) => b,
            None => return false,
        };
        let stands = world.frame_at(&b).map(|i| world.blocks.list[i]).unwrap_or(b);
        if stage_of(&stands) > 1 && (kind_of(&stands) == PLATED || plate) {
            self.fort_say("Take down what is there first");
            return true;
        }
        if let Some(p) = world.blocks.plan_at(&b).map(|i| world.blocks.plans[i]) {
            let _ = self.raise_cancel(world, &b);
            if (kind_of(&p.b) == PLATED) == plate {
                return true;
            }
        }
        if !self.raise_further(world, &b, if plate { PLATED } else { WINDOW }) {
            self.fort_say("Take down what is there first");
        }
        true
    }

    fn raise_plan(&mut self, world: &mut World, b: Built) {
        if world.blocks.plans.len() >= MOST_PLANS {
            self.fort_say("No more plans: build some of them first");
            return;
        }
        world.blocks.plans.push(Plan { b: b, filled: [0; MAX_PARTS], progress: 0.0 });
        if b.flight() {
            // (the other half with it)
            let mut o = storeys::other_half(&b);
            o.over = crate::blocks::Blocks::is_over(o.z, world.footing(o.x, o.y));
            world.blocks.plans.push(Plan { b: o, filled: [0; MAX_PARTS], progress: 0.0 });
        }
        self.event(EventKind::CraftPlaced, b.x, b.y, b.z, (EVENT + kind_of(&b)) as f64);
    }

    // With stairs goes the tile that one comes up on, if there is none and it would hold: one sees where they lead, and does not walk off
    // their end. It is a plan like any other.
    fn raise_landing(&mut self, world: &mut World, b: &Built, flight: Option<&Flight>) {
        let o = world.landing(b);
        if world.blocks.plans.len() < MOST_PLANS && self.raise_against(world, &o, flight).is_empty() {
            world.blocks.plans.push(Plan { b: o, filled: [0; MAX_PARTS], progress: 0.0 });
        }
    }

    // Takes the plan at this place back, with all that was brought for it.
    pub fn raise_cancel(&mut self, world: &mut World, b: &Built) -> bool {
        let i = match world.blocks.plan_at(b) {
            Some(i) => i,
            None => return false,
        };
        let p = world.blocks.plans.remove(i);
        let s = p.stage();
        for k in 0..MAX_PARTS {
            self.fort_give(s.parts[k].item, p.filled[k]);
        }
        if p.b.flight() {
            // (stairs are planned whole, and dropped whole)
            let _ = self.raise_cancel(world, &storeys::other_half(&p.b));
        }
        self.event(EventKind::CraftRefund, p.b.x, p.b.y, p.b.z, (EVENT + kind_of(&p.b)) as f64);
        true
    }

    // ---- where the next one goes

    // While pieces are being planned: survive_build.rs, build_step.
    pub fn raise_build(&mut self, world: &mut World, aim: &Aim, flight: Option<&Flight>, input: &Input, clicked: u8, ready: bool) -> bool {
        self.raise.kind = framing::kind_of(self.building.kind);
        self.raise_spot(world, aim, flight);
        self.raise.pressed = self.raise.pressed && input.buttons & BUTTON_LEFT != 0;
        if clicked & BUTTON_RIGHT != 0 {
            if let Some(p) = self.raise.plan.filter(|_p| self.raise.first) {
                return self.raise_cancel(world, &p.b);
            }
            if let Some(b) = self.raise.piece {
                // (of stairs the upper half goes first, wherever one looks at them)
                let above = if b.flight() && !storeys::upper(&b) { world.frame_at(&storeys::other_half(&b)).map(|i| world.blocks.list[i]) } else { None };
                let b = above.filter(|a| a.flight()).unwrap_or(b);
                self.raise.work = Some(Work { b: b, down: true, done: 0.0 });
            }
            return false;
        }
        if input.buttons & BUTTON_LEFT != 0 && !self.raise.pressed && (ready || clicked & BUTTON_LEFT != 0) {
            if let Some(s) = self.building.spot {
                if s.why.len() == 0 {
                    self.raise_plan(world, s.block);
                    if s.block.flight() {
                        self.raise_landing(world, &s.block, flight);
                    }
                    self.building.placed += 1;
                    self.raise_spot(world, aim, flight);
                    return true;
                }
            }
        }
        false
    }

    fn raise_spot(&mut self, world: &World, aim: &Aim, flight: Option<&Flight>) {
        self.building.back = None;
        self.raise.out = false;
        let kind = framing::kind_of(self.building.kind);
        let pz = self.player.z;
        // the ground or the floor that is looked at, or below the farthest point in reach; from abreast of the figure, as shots are aimed
        let along = ((aim.chest[0] - aim.eye[0]) * aim.look[0] + (aim.chest[1] - aim.eye[1]) * aim.look[1] + (aim.chest[2] - aim.eye[2]) * aim.look[2]).max(0.0);
        let at = |far: f64| -> [f64; 3] { [aim.eye[0] + aim.look[0] * far, aim.eye[1] + aim.look[1] * far, aim.eye[2] + aim.look[2] * far] };
        let away = |p: [f64; 3]| -> f64 { ((p[0] - aim.chest[0]) * (p[0] - aim.chest[0]) + (p[1] - aim.chest[1]) * (p[1] - aim.chest[1])).sqrt() };
        let from = at(along);
        let long = building::REACH * 2.0;
        let stop = world.sight_blocked(from, at(along + long), &mut self.scratch).unwrap_or(2.0);
        let mut p = from;
        let mut far = 0.0;
        while far < long {
            let q = at(along + far);
            if far > stop * long - 3.0 || away(q) > building::REACH || q[2] < world.stand(q[0], q[1], pz) {
                break;
            }
            p = q;
            far += STRIDE;
        }
        let all = world.frames_near(aim.chest[0], aim.chest[1], building::REACH + LINE + SIDE);
        let gaze = (-(sin(self.gaze) as f64), -(cos(self.gaze) as f64));
        if let Some(mut b) = world.storey_spot(&all, kind, from, aim.look, stop.min(1.0) * long, p, [self.player.x, self.player.y, pz], gaze) {
            b.over = crate::blocks::Blocks::is_over(b.z, world.footing(b.x, b.y));
            let mut why = self.raise_against(world, &b, flight);
            if why.is_empty() && b.flight() {
                why = self.raise_against(world, &storeys::other_half(&b), flight);
            }
            self.raise.out = world.stands_out(&b);
            self.building.spot = Some(Spot { block: b, why: why, lift: false });
            return;
        }
        let near: Vec<Built> = world.grounded(&all).into_iter().filter(|b| (b.x - p[0]).abs() < LINE + SIDE && (b.y - p[1]).abs() < LINE + SIDE).collect();
        if kind != FLOOR {
            let q = kept_in(&near, (self.player.x, self.player.y), (p[0], p[1]));
            p[0] = q.0;
            p[1] = q.1;
        }
        let level = world.stand(p[0], p[1], pz);
        let mut line: Option<(f64, Built)> = None;
        for b in near.iter() {
            let d = gap(b, p[0], p[1]);
            if d < LINE && (b.z - level).abs() < LEVEL + LONGEST && line.map(|l| d < l.0).unwrap_or(true) {
                line = Some((d, *b));
            }
        }
        let grid = match line {
            Some((_d, b)) => Grid::of(&b),
            None => match world.house_grid(p[0], p[1], HOUSE_LINE) {
                Some(g) => g,
                None => {
                    // its own line: across the way one looks
                    let g = Grid { x: p[0], y: p[1], ux: cos(self.gaze) as f64, uy: -(sin(self.gaze) as f64) };
                    if kind == FLOOR { g } else { Grid { x: p[0] + g.uy * HALF, y: p[1] - g.ux * HALF, ..g } }
                }
            },
        };
        let mut b = if kind == FLOOR { tile(world, &near, &grid, p) } else { edge(world, &near, &grid, p, kind) };
        b.over = crate::blocks::Blocks::is_over(b.z, world.footing(b.x, b.y));
        let why = self.raise_against(world, &b, flight);
        self.building.spot = Some(Spot { block: b, why: why, lift: false });
    }

    // What is against a piece there; "" if nothing is.
    fn raise_against(&mut self, world: &World, b: &Built, flight: Option<&Flight>) -> &'static str {
        let floor = !framing::upright(kind_of(b));
        if !world.has((b.x / 1000.0).floor() as i32, (b.y / 1000.0).floor() as i32) {
            return "no room there";
        }
        if world.blocks.plans.iter().any(|p| p.b.meets(b)) {
            return "that is planned already";
        }
        if world.blocks.taken(b) {
            return "something stands there";
        }
        if world.raft_near(b.x, b.y, SIDE * 0.71) {
            return "the ferry would sail away from it";
        }
        let why = world.storeys_against(b);
        if !why.is_empty() {
            return why;
        }
        // the ground under it, if that is what it stands on
        let free = world.over_ground(b);
        let foot = if b.flight() { b.foot } else { b.z };
        let (mut low, mut high, mut deep) = (1.0e9f64, -1.0e9f64, 0.0f64);
        for (u, v) in under(floor) {
            let (x, y) = b.world(u, v);
            let g = world.footing(x, y);
            low = low.min(g);
            high = high.max(g);
            deep = deep.max(world.water(x, y) - g);
        }
        if !free && deep > DEEP {
            return "the water is too deep";
        }
        if floor && !free && high > b.top() - 0.5 {
            return "the ground is too high there";
        }
        if !free && b.z - low > LONGEST {
            return "too high over the ground";
        }
        if !floor && !free && high > b.z + STEEP {
            return "the ground is too steep there";
        }
        if world.blocks.list.len() >= building::MOST {
            return "no more pieces in this world";
        }
        world.obstacles_near(b.x, b.y, SIDE, &mut self.scratch);
        for k in 0..self.scratch.len() {
            let o = self.scratch[k];
            // (a fence or a post may stand in a wall)
            if o.kind == KIND_BLOCK || (!floor && (o.kind == KIND_FENCE || o.kind == KIND_POLE)) || o.top + o.rise < foot + 2.0 {
                continue;
            }
            let from = if o.rooftop || o.kind == KIND_CAR || o.kind == KIND_BOAT || o.kind == KIND_BIKE || o.kind == KIND_LOG { o.z0 } else { -1.0e9 };
            if from >= b.top() {
                continue;
            }
            for (u, v) in under(floor) {
                let (mut x, mut y) = b.world(u * 0.86, v * 0.86);
                if o.push_out(&mut x, &mut y, 2.5) {
                    return "something stands there";
                }
            }
        }
        let beside = |x: f64, y: f64| -> f64 { gap(b, x, y) };
        if world.ladder_barred(b.x, b.y, b.foot.min(b.z), b.top(), &beside) {
            return "a ladder is there";
        }
        if let Some(f) = flight {
            if f.in_parked(b.foot.min(b.z), b.top(), &beside) {
                return "an aircraft stands there";
            }
        }
        ""
    }

    // ---- bringing and hammering

    fn raise_feeds(&self, p: &Plan) -> bool {
        let s = p.stage();
        (0..MAX_PARTS).any(|k| structure::missing(&s, &p.filled, k) > 0 && (self.bag.count(s.parts[k].item) > 0 || self.fort_lying(p.b.x, p.b.y, s.parts[k].item).is_some()))
    }

    // Is there enough in the bag for one of these stages?
    pub fn raise_affords(&self, code: u8) -> bool {
        let s = framing::stage(framing::kind_of(code), framing::stage_of(code) - 1);
        s.parts.iter().all(|p| self.bag.count(p.item) >= p.count as u32)
    }

    // Brings what is at hand to a plan, from the bag first, then what lies near it. How many things that were.
    pub fn raise_feed(&mut self, world: &mut World, b: &Built) -> u32 {
        let i = match world.blocks.plan_at(b) {
            Some(i) => i,
            None => return 0,
        };
        let s = world.blocks.plans[i].stage();
        let mut brought = 0u32;
        for k in 0..MAX_PARTS {
            let what = s.parts[k].item;
            let need = structure::missing(&s, &world.blocks.plans[i].filled, k);
            if need == 0 {
                continue;
            }
            let came = self.fort_fetch(what, need, b.x, b.y);
            if came > 0 {
                world.blocks.plans[i].filled[k] += came;
                brought += came as u32;
                self.event(EventKind::CraftPart, b.x, b.y, b.z, what as f64);
            }
        }
        brought
    }

    // E at a plan: brings what is at hand, and once all is there the work begins, for as long as the key is held. False: there was nothing to do.
    fn raise_press(&mut self, world: &mut World, b: &Built) -> bool {
        let came = self.raise_feed(world, b);
        match world.blocks.plan_at(b) {
            Some(i) if world.blocks.plans[i].ready() => {
                let p = world.blocks.plans[i];
                if !world.borne(&p.b, false, None) {
                    self.fort_say(UNHELD);
                    return true;
                }
                self.raise.work = Some(Work { b: p.b, down: false, done: p.progress });
                true
            }
            _ => came > 0,
        }
    }

    // Is what is looked at a plan that E would work at, or a door of one's own? It goes before a town house's door beside it.
    pub(crate) fn raise_early(&self) -> bool {
        let looked = match (self.raise.door, self.raise.piece) {
            (Some(d), Some(b)) => d.x == b.x && d.y == b.y && d.z == b.z,
            _ => false,
        };
        (self.raise.first && self.raise.wants) || looked
    }

    // E, if there is a plan to work at or a door to open. True if that was what E was for.
    pub fn raise_use(&mut self, world: &mut World) -> bool {
        if let Some(p) = self.raise.plan.filter(|_p| self.raise.wants) {
            return self.raise_press(world, &p.b);
        }
        match self.raise.door {
            Some(d) => self.raise_door(world, &d),
            None => false,
        }
    }

    // E where it is for nothing else.
    pub fn raise_lacks(&mut self) -> bool {
        if self.raise.plan.is_some() {
            self.fort_say("Something is missing for it");
        } else if self.raise.away {
            self.fort_say("Step closer to build it");
        }
        self.raise.plan.is_some()
    }

    // Runs once a step, after the hands have done all else. `able`: on foot, with the hands free. `right`: that button is down.
    pub fn raise_step(&mut self, s: &Step, world: &mut World, ch: &mut Character, able: bool, right: bool) {
        for w in world.blocks.swings.iter_mut() {
            w.done += s.dt / framing::SECONDS_SWING;
        }
        world.blocks.swings.retain(|w| w.done < 1.0);
        world.blocks.settle();
        if !able || self.dead || self.leap.is_some() {
            self.raise.rest();
            return;
        }
        if world.blocks.plans.is_empty() && !world.blocks.framed {
            // (of a house that is gone altogether it is still known what stood there, where T mends: survive_mend.rs)
            if !self.mode.voxel_build {
                self.raise.lost.clear();
            }
            if self.raise.lost.is_empty() {
                self.raise.rest();
                return;
            }
        }
        self.raise_work(s, world, ch, right);
        self.raise_bolt(s, world);
        self.raise_seek(world, &s.aim);
        self.raise.flows = self.raise.flows && s.keys.interact_held;
        if self.raise.flows && self.raise.work.is_none() {
            // with the key still down it goes on with the next plan, the one that is looked at before the nearest
            let looked = self.raise.plan.filter(|p| p.ready() || self.raise_affords(p.b.kind)).map(|p| p.b);
            if let Some(b) = looked.or_else(|| self.raise_nearest(world)) {
                let _ = self.raise_press(world, &b);
            }
        }
    }

    // The nearest plan in reach that there is material for, floors before what stands on them.
    fn raise_nearest(&self, world: &World) -> Option<Built> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let mut best = framing::REACH;
        let mut out = None;
        for p in world.blocks.plans.iter() {
            let off = off_from(world, &p.b, px, py);
            if off > framing::REACH || p.b.z > pz + OVER || p.b.top() < pz - 40.0 {
                continue;
            }
            let rank = if kind_of(&p.b) == FLOOR && p.b.z < pz + 40.0 { off - framing::REACH } else { off };
            if rank < best && (p.ready() || self.raise_affords(p.b.kind)) && world.borne(&p.b, false, None) {
                best = rank;
                out = Some(p.b);
            }
        }
        out
    }

    // What is before the player now, for the keys of the next step and for the screen.
    fn raise_seek(&mut self, world: &World, aim: &Aim) {
        self.raise.plan = None;
        self.raise.piece = None;
        self.raise.door = None;
        self.raise.first = false;
        self.raise.wants = false;
        self.raise.away = false;
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let along = ((aim.chest[0] - aim.eye[0]) * aim.look[0] + (aim.chest[1] - aim.eye[1]) * aim.look[1] + (aim.chest[2] - aim.eye[2]) * aim.look[2]).max(0.0);
        let from = [aim.eye[0] + aim.look[0] * along, aim.eye[1] + aim.look[1] * along, aim.eye[2] + aim.look[2] * along];
        let to = [from[0] + aim.look[0] * RAY, from[1] + aim.look[1] * RAY, from[2] + aim.look[2] * RAY];
        let (gx, gy) = (-(sin(self.gaze) as f64), -(cos(self.gaze) as f64));
        // how far along the look it is met; None: out of reach, or not looked at
        let hit = |b: &Built, grow: f64| -> Option<f64> {
            let (pu, pv) = b.local(from[0], from[1]);
            let (qu, qv) = b.local(to[0], to[1]);
            let t = enter_box([pu, pv, from[2]], [qu, qv, to[2]], &Block::new(-HALF, HALF, -b.half(), b.half(), b.z, b.top()), grow);
            if t <= 1.0 { Some(t) } else { None }
        };
        let met = |b: &Built, grow: f64| if off_to(b, px, py) > framing::REACH || b.z > pz + OVER || b.top() < pz - 40.0 { None } else { hit(b, grow) };
        let mut best = 9.0;
        for p in world.blocks.plans.iter() {
            self.raise.away = self.raise.away || (off_to(&p.b, px, py) > framing::REACH && hit(&p.b, BESIDE).is_some());
            // (one that is looked past a little only if no other is looked at)
            let t = met(&p.b, 0.5).or_else(|| met(&p.b, BESIDE).map(|t| t + 2.0));
            if let Some(t) = t.filter(|t| *t < best) {
                best = t;
                self.raise.plan = Some(*p);
                self.raise.first = t <= 1.0;
            }
        }
        let mut near = 9.0;
        let mut swings = 1.0e9;
        for b in world.blocks.list.iter() {
            if !b.framed() || (b.x - px).abs() > 120.0 || (b.y - py).abs() > 120.0 {
                continue;
            }
            let t = met(b, 0.5);
            if let Some(t) = t.filter(|t| *t < near) {
                near = t;
                self.raise.piece = Some(*b);
            }
            if kind_of(b) == DOORWAY && stage_of(b) >= HUNG && (b.z - pz).abs() < 30.0 {
                let (dx, dy) = (b.x - px, b.y - py);
                let far = (dx * dx + dy * dy).sqrt();
                let ahead = far < 14.0 || (dx * gx + dy * gy) / far > AHEAD;
                let reach = if (dx * gx + dy * gy) > AT_IT * far { door::REACH } else { DOOR_REACH };
                let rank = far - if t.is_some() { 40.0 } else { 0.0 };
                if gap(b, px, py) < reach && ahead && rank < swings {
                    swings = rank;
                    self.raise.door = Some(*b);
                }
            }
        }
        if let (Some(p), Some(b)) = (self.raise.plan, self.raise.piece) {
            // (the plan on a piece is where that is)
            let same = (p.b.x - b.x).abs() + (p.b.y - b.y).abs() + (p.b.z - b.z).abs() < 1.0;
            self.raise.first = self.raise.first && (same || best < near + 0.01);
        }
        self.mend_seek(world, aim, &|b: &Built| if off_to(b, px, py) > building::REACH || b.z > pz + OVER || b.top() < pz - 40.0 { None } else { hit(b, 0.5) });
        if self.raise.plan.is_none() && self.raise.door.is_none() && self.loot.target.is_none() && self.fort.target.is_none() {
            // where E is for nothing else, the nearest one need not be looked at
            if let Some(b) = self.raise_nearest(world) {
                self.raise.plan = world.blocks.plan_at(&b).map(|i| world.blocks.plans[i]);
            }
        }
        self.raise.wants = self.raise.plan.map(|p| p.ready() || self.raise_feeds(&p)).unwrap_or(false);
    }

    // The hammering, and the taking down.
    fn raise_work(&mut self, s: &Step, world: &mut World, ch: &mut Character, right: bool) {
        let mut w = match self.raise.work.take() {
            Some(w) => w, // (it is put back where the work goes on)
            None => return,
        };
        let (px, py) = (self.player.x, self.player.y);
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != px || e.y != py));
        let holds = if w.down { right && self.building.on } else { s.keys.interact_held };
        if struck || !holds || self.ui_open() || off_from(world, &w.b, px, py) > framing::REACH + structure::LEAVES {
            return;
        }
        let plan = world.blocks.plan_at(&w.b);
        let (seconds, noise, before) = if w.down {
            if world.frame_at(&w.b).is_none() {
                return;
            }
            (structure::TAKE_DOWN, structure::TAKE_HEARD, w.done)
        } else {
            match plan {
                Some(i) if world.blocks.plans[i].ready() => {
                    let q = world.blocks.plans[i].stage();
                    (q.seconds, q.noise, world.blocks.plans[i].progress)
                }
                _ => return,
            }
        };
        let done = before + s.dt;
        if (done / structure::TICK).floor() > (before / structure::TICK).floor() {
            self.foes.noise(w.b.x, w.b.y, w.b.z, noise);
            self.event(EventKind::CraftTick, w.b.x, w.b.y, w.b.z, (EVENT + kind_of(&w.b)) as f64);
        }
        if done < seconds - 1.0e-9 {
            if let (false, Some(i)) = (w.down, plan) {
                world.blocks.plans[i].progress = done;
            }
            w.done = done;
            self.raise.work = Some(w);
            return;
        }
        if w.down {
            if let Some(i) = world.frame_at(&w.b) {
                if self.raise_down(world, i) {
                    w.done = 0.0;
                    self.raise.work = Some(w);
                }
            }
            return;
        }
        if let Some(i) = plan {
            if !self.raise_done(world, ch, i) {
                return;
            }
        }
        self.raise.flows = true;
        // planks follow on the studs, and one board after the other, if there is material
        if let Some(i) = world.frame_at(&w.b) {
            let b = world.blocks.list[i];
            let (kind, count) = (kind_of(&b), stage_of(&b));
            if framing::goes_on(kind, count) && world.blocks.plan_at(&b).is_none() {
                if self.raise_affords(framing::code(kind, count + 1)) {
                    if self.raise_further(world, &b, kind) {
                        let _ = self.raise_press(world, &b);
                    }
                } else if count == 1 {
                    // (it is said, as one would not know that there is more to it)
                    self.fort_say(if kind == DOORWAY { DOOR_TAKES } else { PLANKS_TAKE });
                }
            }
        }
    }

    // The stage that plan `i` is for stands now. False: somebody is in the way.
    fn raise_done(&mut self, world: &mut World, ch: &mut Character, i: usize) -> bool {
        let p = world.blocks.plans[i];
        let mut b = p.b;
        let (kind, count) = (kind_of(&b), stage_of(&b));
        let new = count == 1;
        if new || (kind == DOORWAY && count == HUNG) {
            for z in self.foes.list.iter() {
                if z.alive() && b.catches(z.x, z.y, wall_radius(z.kind) - 1.0, z.z) {
                    self.fort_say("Somebody is in the way");
                    return false;
                }
            }
        }
        if new {
            if !world.borne(&b, false, None) {
                self.fort_say(UNHELD);
                return false;
            }
            b.left = 1.0;
            if !world.blocks.add(b) {
                self.fort_say("Something stands there");
                return false;
            }
            if kind == FLOOR {
                self.raise_lift(ch, &b);
            }
        } else {
            let j = match world.frame_at(&b) {
                Some(j) => j,
                None => return false,
            };
            // (a new stage mends what is under it)
            let mut turn = world.blocks.list[j].turn;
            if (kind == WINDOW || kind == PLATED) && count == 2 {
                turn = if b.local(self.player.x, self.player.y).1 > 0.0 { FAR_SIDE } else { 0 };
            } else if kind == DOORWAY {
                turn = 0;
            }
            world.blocks.become_kind(j, b.kind, turn, 1.0);
        }
        world.blocks.plans.remove(i);
        world.blocks.settle();
        self.mend_done(&b);
        // whoever builds is moved out of its way
        let (x, y) = (ch.x, ch.y);
        if world.blocks.push(&mut ch.x, &mut ch.y, BODY_RADIUS, ch.z) && (ch.x != x || ch.y != y) {
            self.player.x = ch.x;
            self.player.y = ch.y;
        }
        self.foes.forget_ways();
        self.event(EventKind::CraftDone, b.x, b.y, b.z, (EVENT + kind) as f64);
        true
    }

    // A new floor comes up under who and what is there.
    fn raise_lift(&mut self, ch: &mut Character, b: &Built) {
        let top = b.top();
        let under = |x: f64, y: f64, z: f64| b.has(x, y) && z < top && z > top - 40.0;
        if under(ch.x, ch.y, ch.z) {
            ch.z = top;
            self.player.z = top;
        }
        for z in self.foes.list.iter_mut() {
            if under(z.x, z.y, z.z) {
                z.z = top;
            }
        }
        for g in self.loot.ground.iter_mut() {
            if under(g.x, g.y, g.z) {
                g.z = top;
            }
        }
    }

    // The last stage of piece `i` comes off by hand. One that is more whole than broken gives back all it cost. What rested on the whole of it
    // comes down, and nobody says so before (Yoav, 2026-12-28). True if something of it is left.
    fn raise_down(&mut self, world: &mut World, i: usize) -> bool {
        let b = world.blocks.list[i];
        let (kind, count) = (kind_of(&b), stage_of(&b));
        let _ = self.raise_cancel(world, &b);
        self.mend_forget(&b);
        let s = framing::stage(kind, count - 1);
        let good = framing::whole_enough(kind, count, b.left);
        if count == 1 {
            let _ = world.blocks.remove(i);
        } else {
            let kind = if kind == PLATED { WINDOW } else { kind };
            let left = if kind == DOORWAY && count == BARRED { bars_off(&b) } else { 1.0 };
            world.blocks.become_kind(i, framing::code(kind, count - 1), if kind == DOORWAY { 0 } else { b.turn }, left);
        }
        if good {
            for k in 0..MAX_PARTS {
                self.fort_give(s.parts[k].item, s.parts[k].count);
            }
        } else if s.parts[0].count > 0 {
            self.leave(world, s.stuff, 1.0, self.player.x, self.player.y, self.player.z);
        }
        if count == 1 {
            self.settle(world, &b);
        }
        self.foes.forget_ways();
        self.event(EventKind::CraftRefund, b.x, b.y, b.z, (EVENT + kind) as f64);
        if count == 1 {
            self.raise_fall(world);
        }
        count > 1
    }

    // ---- doors

    fn raise_blocked(&self, b: &Built) -> Option<&'static str> {
        let inside = |x: f64, y: f64, z: f64, r: f64| {
            let (u, v) = b.local(x, y);
            u.abs() < framing::DOOR_HALF && v.abs() < framing::THIN + r && z < b.z + framing::DOOR_HIGH && z > b.z - 40.0
        };
        if inside(self.player.x, self.player.y, self.player.z, BODY_RADIUS - 1.0) {
            return Some("You stand in the doorway");
        }
        let other = self.foes.list.iter().any(|z| z.alive() && inside(z.x, z.y, z.z, wall_radius(z.kind) - 1.0))
            || self.npcs.list.iter().any(|n| {
                let p = n.place();
                n.id != 0 && !n.dead && inside(p[0], p[1], p[2], BODY_RADIUS - 1.0)
            });
        other.then_some("Somebody stands in the doorway")
    }

    // The side of a wall one is on, as `turn` has it.
    fn raise_side(&self, b: &Built) -> u8 {
        if b.local(self.player.x, self.player.y).1 > 0.0 { FAR_SIDE } else { 0 }
    }

    // E at a door of one's own.
    fn raise_door(&mut self, world: &mut World, d: &Built) -> bool {
        let i = match world.frame_at(d) {
            Some(i) => i,
            None => return false,
        };
        let b = world.blocks.list[i];
        if kind_of(&b) != DOORWAY || stage_of(&b) < HUNG {
            return false;
        }
        if stage_of(&b) == BARRED {
            if self.raise_side(&b) != b.turn & FAR_SIDE {
                self.fort_say("Barred from the other side");
                return true;
            }
            let kind = framing::code(DOORWAY, HUNG);
            world.blocks.become_kind(i, kind, 0, bars_off(&b));
            self.event(EventKind::Barred, b.x, b.y, b.z, 0.0);
            return true;
        }
        let open = !b.open();
        if let Some(why) = self.raise_blocked(&b).filter(|_w| !open) {
            self.fort_say(why);
            return true;
        }
        // away from who opens it
        let far = if open { self.raise_side(&b) == 0 } else { b.turn & FAR_SIDE != 0 };
        world.blocks.become_kind(i, b.kind, if open { OPEN | if far { FAR_SIDE } else { 0 } } else { 0 }, b.left);
        world.blocks.swings.retain(|s| (s.at[0] - b.x).abs() + (s.at[1] - b.y).abs() + (s.at[2] - b.z).abs() > 1.0);
        world.blocks.swings.push(Swing { at: [b.x, b.y, b.z], far: far, open: open, done: 0.0 });
        self.foes.forget_ways();
        self.event(EventKind::Door, b.x, b.y, b.z, if open { 1.0 } else { 0.0 });
        true
    }

    // B at a shut door of one's own: barring it takes a while of standing still. True if that was what B was for.
    pub fn raise_bar(&mut self) -> bool {
        let d = match self.raise_barrable() {
            Some(d) => d,
            None => return false,
        };
        if self.raise.bolting.is_none() {
            self.raise.bolting = Some(Bolting { b: d, x: self.player.x, y: self.player.y, done: 0.0 });
        }
        true
    }

    fn raise_barrable(&self) -> Option<Built> {
        self.raise.door.filter(|d| (self.door.is_none() || self.raise_early()) && stage_of(d) == HUNG && !d.open() && !self.ui_open() && self.loot.search.is_none() && !self.dead)
    }

    fn raise_bolt(&mut self, s: &Step, world: &mut World) {
        let mut w = match self.raise.bolting.take() {
            Some(w) => w,
            None => return,
        };
        let (px, py) = (self.player.x, self.player.y);
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != px || e.y != py));
        let i = match world.frame_at(&w.b) {
            Some(i) => i,
            None => return,
        };
        let b = world.blocks.list[i];
        if struck || self.ui_open() || (px - w.x).abs() + (py - w.y).abs() > 6.0 || stage_of(&b) != HUNG || b.open() {
            return;
        }
        w.done += s.dt;
        if w.done < door::BAR_SECONDS {
            self.raise.bolting = Some(w);
            return;
        }
        let kind = framing::code(DOORWAY, BARRED);
        let worn = framing::worn_bits(b.left * building::def(b.kind).hp);
        world.blocks.become_kind(i, kind, self.raise_side(&b) | worn, 1.0);
        self.event(EventKind::Barred, b.x, b.y, b.z, 1.0);
        self.loud(building::HEARD);
    }

    // ---- what breaks them

    // Takes a part of what piece `i` bears. Stages it no longer bears go, the last one first, and a plan on top of them with them; what was
    // brought for that falls to the ground. True if nothing of it is left.
    pub fn wear_frame(&mut self, world: &mut World, i: usize, part: f64, told: bool) -> bool {
        let b = world.blocks.list[i];
        let (kind, count) = (kind_of(&b), stage_of(&b));
        let whole = building::def(b.kind).hp;
        let mut hp = (b.left - part) * whole;
        if hp < 1.0e-6 {
            hp = 0.0;
        }
        let mut stays = framing::standing(kind, count, hp).min(count);
        if kind == DOORWAY && count == BARRED && stays < count {
            // (the bars were all that it was whole for)
            hp = (hp - framing::worn_by(b.turn)).max(0.0);
            stays = framing::standing(kind, stays, hp);
        }
        let stuff = building::def(b.kind).stuff;
        let mid = [b.x, b.y, (b.z + b.top()) * 0.5];
        self.event(EventKind::Chop, mid[0], mid[1], mid[2], stuff as f64);
        if told {
            self.tell(stuff, hp / whole, false);
            self.breaking.named = framing::told_name(b.kind);
        }
        if stays == count {
            world.blocks.list[i].left = hp / whole;
            return false;
        }
        self.mend_note(&b, stays);
        if stays == 0 {
            let _ = world.blocks.remove(i);
        } else {
            let kind = if kind == PLATED && stays == 1 { WINDOW } else { kind };
            world.blocks.become_kind(i, framing::code(kind, stays), if kind == DOORWAY { 0 } else { b.turn }, hp / framing::strength(kind, stays));
        }
        self.raise_spill(world, &b);
        for k in stays..count {
            let s = framing::stage(kind, k);
            self.debris.burst(mid, (0.0, 0.0), 6, HALF, s.stuff);
            self.gone(s.stuff, 1.0, mid);
            if s.parts[0].count > 0 {
                let side = b.world(0.0, if !framing::upright(kind) { 0.0 } else { 14.0 });
                self.leave(world, s.stuff, 1.0, side.0, side.1, b.z);
            }
        }
        if stays == 0 {
            self.settle(world, &b);
            // who was at it comes in, and knows for a while where to look
            for z in self.foes.list.iter_mut() {
                if (z.mind == Mind::Hunt || z.mind == Mind::Chase) && z.alive() && (z.x - b.x).abs().max((z.y - b.y).abs()) < BURST {
                    z.hunt = z.hunt.max(BURST_HUNT);
                }
            }
        }
        self.foes.forget_ways();
        if stays == 0 {
            self.raise_fall(world);
        }
        stays == 0
    }

    // What nothing holds up any more comes down, and what lay on that.
    pub(crate) fn raise_fall(&mut self, world: &mut World) {
        if self.raise.falling || !world.blocks.framed {
            return;
        }
        self.raise.falling = true;
        let mut down = world.unborne();
        while down.len() > 0 {
            for b in down.iter() {
                if let Some(i) = world.frame_at(b) {
                    let _ = self.wear_frame(world, i, 2.0, false);
                }
            }
            down = world.unborne();
        }
        self.raise.falling = false;
        world.blocks.settle();
    }

    // What was brought for the plan at this place lies there.
    fn raise_spill(&mut self, world: &mut World, b: &Built) {
        let i = match world.blocks.plan_at(b) {
            Some(i) => i,
            None => return,
        };
        let p = world.blocks.plans.remove(i);
        let s = p.stage();
        for k in 0..MAX_PARTS {
            if p.filled[k] > 0 {
                let (x, y) = b.world((k as f64) * 6.0 - 6.0, if !framing::upright(kind_of(b)) { 0.0 } else { 14.0 });
                let z = world.stand(x, y, b.z + 4.0);
                self.drop_stack(Stack { item: s.parts[k].item, count: p.filled[k] }, x, y, z);
            }
        }
    }

    // A bullet that was stopped by one of them. True if it was.
    pub(crate) fn chip_frame(&mut self, world: &mut World, a: [f64; 3], b: [f64; 3], damage: f64) -> bool {
        if !world.blocks.framed {
            return false;
        }
        let (t, i) = world.blocks.enter(a, b, 0.0);
        if t > 1.0 || !world.blocks.list[i].framed() {
            return false;
        }
        let p = world.blocks.list[i];
        if let Some(stuff) = framing::shot(p.kind) {
            // of what the last stage bears, as a wall of a town house of all
            let last = framing::stage(kind_of(&p), stage_of(&p) - 1).hp;
            let part = survival::breaking::worn(damage, stuff, 1.0) * last / building::def(p.kind).hp;
            let _ = self.wear_frame(world, i, part, (p.x - self.player.x).abs().max((p.y - self.player.y).abs()) < TOLD_FROM);
        }
        true
    }

    // What of a piece comes back when the ground it stands on is cleared: all of its stages, but the last only if it is more whole than
    // broken, and what was brought for the next.
    pub(crate) fn frame_gives(world: &mut World, b: &Built) -> Vec<(ItemId, u16)> {
        let mut made = Vec::new();
        let good = framing::whole_enough(kind_of(b), stage_of(b), b.left);
        for n in 0..stage_of(b) - if good { 0 } else { 1 } {
            for p in framing::stage(kind_of(b), n).parts.iter() {
                made.push((p.item, p.count));
            }
        }
        if let Some(i) = world.blocks.plan_at(b) {
            made.extend(world.blocks.plans.remove(i).brought());
        }
        made
    }

    // ---- words

    pub fn raise_progress(&self) -> Option<(f64, &'static str)> {
        if let Some(w) = self.raise.bolting {
            return Some(((w.done / door::BAR_SECONDS).min(1.0), "barring the door"));
        }
        let w = self.raise.work?;
        if w.down {
            return Some(((w.done / structure::TAKE_DOWN).min(1.0), "taking it down"));
        }
        let seconds = framing::stage(kind_of(&w.b), stage_of(&w.b) - 1).seconds;
        Some(((w.done / seconds).min(1.0), "hammering"))
    }

    fn raise_needs(p: &Plan) -> String {
        let s = p.stage();
        let mut out = String::new();
        for k in 0..MAX_PARTS {
            let n = structure::missing(&s, &p.filled, k);
            if n > 0 {
                if out.len() > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!("{} {}", n, survival::item::def(s.parts[k].item).name.to_lowercase()));
            }
        }
        out
    }

    // What E would do here. `early`: what goes before the things that lie there; else the rest.
    pub fn raise_prompt(&self, early: bool) -> Option<String> {
        if let Some(p) = self.raise.plan.filter(|_p| self.raise.wants == early) {
            if p.ready() {
                return Some(format!("Hold E: build the {}", p.stage().name));
            }
            if early {
                return Some(format!("Bring {}", Survival::raise_needs(&p)));
            }
            if self.raise.door.is_none() {
                return Some(format!("{}: {}", p.stage().name, Survival::raise_needs(&p)));
            }
        }
        let d = self.raise.door.filter(|_d| early)?;
        Some(if d.open() {
            "Close door"
        } else if stage_of(&d) == HUNG {
            "Open door"
        } else if self.raise_side(&d) == d.turn & FAR_SIDE {
            "Take the bars off"
        } else {
            "Barred from the other side"
        }
        .to_string())
    }

    // And B.
    pub fn raise_bar_prompt(&self) -> Option<String> {
        self.raise_barrable().filter(|_d| self.raise.bolting.is_none()).map(|_d| "bar the door".to_string())
    }

    // What T would do here, for who has something to do it with.
    pub fn raise_hint(&self) -> Option<&'static str> {
        if !self.mode.blueprint_build || (self.mode.voxel_build && !self.mends()) || self.dead || self.building.on || self.raise.work.is_some() {
            return None;
        }
        if let Some(p) = self.raise.plan.filter(|_p| self.raise.first).or(self.raise.drops) {
            let window = kind_of(&p.b) == WINDOW && stage_of(&p.b) == 2 && !p.fed();
            // (it is planned from farther off than it is built from, and E may be for something that lies nearer)
            let far = !self.raise.first && off_to(&p.b, self.player.x, self.player.y) > framing::REACH;
            return Some(match (window, far) {
                (true, _) => "a metal plate instead",
                (false, true) => "drop the plan, or step closer to build it",
                _ => "drop the plan",
            });
        }
        if let Some(b) = self.raise.hole {
            let s = framing::stage(kind_of(&b), 0);
            return if s.parts.iter().any(|p| p.count > 0 && self.bag.count(p.item) == 0) { None } else { Some(Survival::mend_words(&b)) };
        }
        let (b, kind) = if self.mode.voxel_build { self.mend_piece()? } else { self.raise.piece.map(|b| (b, kind_of(&b)))? };
        let count = stage_of(&b);
        if count >= framing::stages(kind) {
            return None;
        }
        let s = framing::stage(kind, count);
        if s.parts.iter().any(|p| p.count > 0 && self.bag.count(p.item) == 0) {
            return None;
        }
        Some(match (kind, count) {
            (WALL, 1) => "planks on the frame",
            (WALL, _) => "metal on the wall",
            (DOORWAY, _) => "hang a door",
            (WINDOW, 1) => "board up the window",
            (PLATED, _) => "a metal plate on the window",
            (framing::ROOF, _) => "metal on the roof",
            _ => "one more plank",
        })
    }

    // While pieces are being planned: what the next one is, what it takes, and what is against it. The second: is that something bad?
    pub fn raise_line(&self) -> (String, bool) {
        let kind = framing::kind_of(self.building.kind);
        let s = framing::stage(kind, 0);
        let mut out = String::from(framing::name(kind));
        let mut first = true;
        for p in s.parts.iter().filter(|p| p.count > 0) {
            out.push_str(if first { ": " } else { ", " });
            // (stairs are two pieces)
            let n = if kind == framing::FLIGHT { p.count * 2 } else { p.count };
            out.push_str(&format!("{} {}", n, survival::item::def(p.item).name.to_lowercase()));
            first = false;
        }
        match &self.building.spot {
            Some(p) if p.why.len() > 0 => {
                out.push_str(" - ");
                out.push_str(p.why);
                (out, true)
            }
            Some(_p) if self.raise.out => {
                out.push_str(" - it stands out beyond the walls");
                (out, false)
            }
            _ => (out, false),
        }
    }
}

// The places under a piece whose ground is looked at.
fn under(floor: bool) -> [(f64, f64); 9] {
    let e = HALF - 1.0;
    let v = if floor { e } else { 0.0 };
    [(-e, -v), (0.0, -v), (e, -v), (-e, 0.0), (0.0, 0.0), (e, 0.0), (-e, v), (0.0, v), (e, v)]
}

fn ground_under(world: &World, b: &Built, floor: bool) -> (f64, f64, f64) {
    let (mut low, mut high, mut water) = (1.0e9f64, -1.0e9f64, -1.0e9f64);
    for (u, v) in under(floor) {
        let (x, y) = b.world(u, v);
        let g = world.footing(x, y);
        low = low.min(g);
        high = high.max(g);
        let w = world.water(x, y);
        if w > g {
            water = water.max(w);
        }
    }
    (low, high, water)
}

fn same_place(near: &Vec<Built>, x: f64, y: f64, floor: bool) -> Option<Built> {
    near.iter().find(|b| (kind_of(b) == FLOOR) == floor && (b.x - x).abs() < 1.0 && (b.y - y).abs() < 1.0).copied()
}

// The tile for a point that is looked at: the one it is in, or where that is taken the nearest free one beside it; level with those round
// it, or a step up where the ground is higher.
fn tile(world: &World, near: &Vec<Built>, g: &Grid, p: [f64; 3]) -> Built {
    let mut b = blank(FLOOR);
    b.ux = g.ux;
    b.uy = g.uy;
    let (u, v) = g.local(p[0], p[1]);
    let (cu, cv) = ((u / SIDE).round() * SIDE, (v / SIDE).round() * SIDE);
    let mut best = 1.0e9;
    for (du, dv) in [(0.0, 0.0), (SIDE, 0.0), (-SIDE, 0.0), (0.0, SIDE), (0.0, -SIDE)] {
        let (tu, tv) = (cu + du, cv + dv);
        let (x, y) = g.world(tu, tv);
        let d = (tu - u) * (tu - u) + (tv - v) * (tv - v);
        if d < best && same_place(near, x, y, true).is_none() {
            best = d;
            b.x = x;
            b.y = y;
            if du == 0.0 && dv == 0.0 {
                break;
            }
        }
    }
    if best > 1.0e8 {
        let (x, y) = g.world(cu, cv);
        b.x = x;
        b.y = y;
    }
    let (low, high, water) = ground_under(world, &b, true);
    let own = high.max(water) + RAISED;
    let mut top = own;
    let mut lies = 1.0e9;
    for n in near.iter() {
        // the tiles beside it, or walls on its edges, say how high it lies
        let d = (n.x - b.x).abs().max((n.y - b.y).abs());
        let at = if kind_of(n) == FLOOR { n.top() } else { n.z };
        if d < lies && gap(n, b.x, b.y) < SIDE && at >= high + 0.5 && at - own < LONGEST {
            lies = d;
            top = at;
        }
        if kind_of(n) == FLOOR && d < lies && gap(n, b.x, b.y) < SIDE && at < high + 0.5 && own - at <= STEP {
            lies = d;
            top = own;
        }
    }
    b.z = top - DECK;
    b.foot = if low < b.z - 0.5 { low - 3.0 } else { b.z };
    b
}

// How far (x, y) is from what is worked at there: of stairs from the nearer half, as they are one piece to who builds them.
fn off_to(b: &Built, x: f64, y: f64) -> f64 {
    let d = gap(b, x, y);
    if b.flight() { d.min(gap(&storeys::other_half(b), x, y)) } else { d }
}

// The same for one to be put up: the tile that one comes up on is part of the work at its stairs, and follows on them. (At a walk one is off
// their end before one has built it from there.)
fn off_from(world: &World, b: &Built, x: f64, y: f64) -> f64 {
    let mut off = off_to(b, x, y);
    if kind_of(b) == FLOOR && b.over {
        let far = SIDE * 3.0;
        for i in world.blocks.pick(b.x - far, b.x + far, b.y - far, b.y + far) {
            let f = world.blocks.list[i];
            if !f.flight() || !f.framed() || storeys::upper(&f) {
                continue;
            }
            let o = world.landing(&f);
            if (o.x - b.x).abs() < 1.0 && (o.y - b.y).abs() < 1.0 && (o.z - b.z).abs() < 1.0 {
                off = off.min(off_to(&f, x, y));
            }
        }
    }
    off
}

// Who stands on a floor and looks out of an opening means that, not what is beyond it: how far towards p the floor goes.
pub(crate) fn kept_in(near: &Vec<Built>, from: (f64, f64), p: (f64, f64)) -> (f64, f64) {
    let floored = |x: f64, y: f64| near.iter().any(|b| kind_of(b) == FLOOR && gap(b, x, y) < 0.5);
    if !floored(from.0, from.1) || floored(p.0, p.1) {
        return p;
    }
    let (dx, dy) = (p.0 - from.0, p.1 - from.1);
    let steps = ((dx * dx + dy * dy).sqrt() / STRIDE).ceil().max(1.0) as i32;
    let mut s = 1.0;
    for n in 1..steps {
        let t = (n as f64) / (steps as f64);
        if !floored(from.0 + dx * t, from.1 + dy * t) {
            break;
        }
        s = t;
    }
    (from.0 + dx * s, from.1 + dy * s)
}

// The edge for a wall: of the tile that is looked at the one that is nearest, before others one with a floor beside it.
pub(crate) fn edge(world: &World, near: &Vec<Built>, g: &Grid, p: [f64; 3], kind: u8) -> Built {
    let mut b = blank(kind);
    let (u, v) = g.local(p[0], p[1]);
    let (cu, cv) = ((u / SIDE).round() * SIDE, (v / SIDE).round() * SIDE);
    let mut best = 1.0e9;
    for du in -1..2 {
        for dv in -1..2 {
            let (tu, tv) = (cu + SIDE * (du as f64), cv + SIDE * (dv as f64));
            for (eu, ev, across) in [(0.0, HALF, false), (HALF, 0.0, true)] {
                let (mu, mv) = (tu + eu, tv + ev);
                // from the point to the edge, which is a stretch of a line
                let (gu, gv) = if across { ((u - mu).abs(), ((v - mv).abs() - HALF).max(0.0)) } else { (((u - mu).abs() - HALF).max(0.0), (v - mv).abs()) };
                let (x, y) = g.world(mu, mv);
                let sides = if across { [g.world(tu, tv), g.world(tu + SIDE, tv)] } else { [g.world(tu, tv), g.world(tu, tv + SIDE)] };
                let on = sides.iter().filter_map(|q| same_place(near, q.0, q.1, true)).map(|f| f.top()).fold(-1.0e9, f64::max);
                let taken = same_place(near, x, y, false).is_some();
                let floors = near.iter().any(|n| kind_of(n) == FLOOR);
                // (rather where the house is open than between two of its tiles)
                let between = sides.iter().all(|q| same_place(near, q.0, q.1, true).is_some());
                let d = (gu * gu + gv * gv).sqrt() + if between { INNER } else { 0.0 } + if floors && on < -1.0e8 { SIDE * 1.5 } else { 0.0 } + if taken { SIDE * 3.0 } else { 0.0 };
                if d >= best {
                    continue;
                }
                best = d;
                b.x = x;
                b.y = y;
                b.ux = if across { -g.uy } else { g.ux };
                b.uy = if across { g.ux } else { g.uy };
                b.z = on;
            }
        }
    }
    let (low, _high, water) = ground_under(world, &b, false);
    if b.z < -1.0e8 {
        // on the ground, level with the wall it goes on from if it can be
        b.z = low.max(water);
        for n in near.iter() {
            if kind_of(n) != FLOOR && gap(n, b.x, b.y) < HALF + 1.0 && (n.z - b.z).abs() < 12.0 {
                b.z = n.z;
                break;
            }
        }
    }
    b.foot = if low < b.z - 0.5 { low - 3.0 } else { b.z };
    b
}

impl World {
    // The doors of one's own houses, and what was brought to the plans, for a batch about (ox, oy); with the pieces on town houses.
    pub fn draw_raising(&self, x: f64, y: f64, ox: f64, oy: f64, out: &mut Batch) {
        frames::draw_leaves(&self.blocks, x, y, SEEN_FROM, ox, oy, out);
        for p in self.blocks.plans.iter() {
            if !p.fed() || (p.b.x - x).abs() > SEEN_FROM || (p.b.y - y).abs() > SEEN_FROM {
                continue;
            }
            let s = p.stage();
            for n in 0..MAX_PARTS {
                if p.filled[n] > 0 {
                    let (qx, qy) = p.b.world((n as f64) * 12.0 - 12.0, if !framing::upright(kind_of(&p.b)) { 0.0 } else { 10.0 });
                    let z = self.stand(qx, qy, p.b.z + 10.0);
                    survive_loot::shape(out, qx - ox, qy - oy, z + 0.25, (n as f32) * 0.7, s.parts[n].item);
                }
            }
        }
        out.mat = MAT_PLAIN;
    }

    // The plans, to be drawn see-through: blue while something is missing, amber when it only has to be put up.
    pub fn draw_raise_plans(&self, ox: f64, oy: f64, out: &mut Batch) {
        for p in self.blocks.plans.iter() {
            let from = out.colors.len();
            frames::draw_ghost(&p.b, ox, oy, out);
            tint(out, from, if p.ready() { AMBER } else { CYAN });
        }
        out.mat = MAT_PLAIN;
    }
}

fn tint(out: &mut Batch, from: usize, col: Color) {
    for n in from..out.colors.len() {
        out.colors[n] = col;
    }
}

impl Survival {
    // The piece that the left button would plan now, see-through; red where it cannot be.
    pub fn draw_raise_spot(&self, ox: f64, oy: f64, out: &mut Batch) {
        if let Some(s) = self.building.spot.as_ref().filter(|s| self.building.on && s.block.framed()) {
            let from = out.colors.len();
            frames::draw_ghost(&s.block, ox, oy, out);
            if s.block.flight() {
                frames::draw_ghost(&storeys::other_half(&s.block), ox, oy, out);
            }
            tint(out, from, if s.why.len() == 0 { CYAN } else { RED });
        }
    }

    // The console's words: `fort floor|wall|doorway|window` begin to plan these.
    pub fn raise_command(&mut self, arg: &str) -> Option<String> {
        let k = framing::find(arg)?;
        self.fort.ask(ASK + k);
        Some(format!("planning: {}", framing::name(k)))
    }
}
