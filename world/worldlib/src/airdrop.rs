// airdrop - how a round of battle royale begins (docs/design/modes.md, "Battle Royale, alone against bots"): an An-2 flies straight over the
// island with everybody aboard, and each jumps where he likes. The aeroplane is no flight model: a line and a time say where it is, so nothing
// of it is kept and nobody can crash it. The player's own fall is Game's (start_dive); a bot's is the same step (skydive::step), here with
// hands that steer it to the place it has chosen.

use fang::host::Input;
use fang::math::{atan2, cos, sin, TWO_PI};
use fang::rng::Rng;
use worldgen::island;

use crate::character::wrap_angle;
use crate::convoy::Rolling;
use crate::fleetair::{PLANE, TOLD_FROM};
use crate::flight::{self, PlaneView, GU};
use crate::flightshown;
use crate::game::Game;
use crate::skydive::{self, Dive, Landed, Pull};
use crate::survive::{Survival, MAX_DT};
use crate::survive_npcs::{Npc, STEP};
use crate::world::World;

const SPEED: f64 = 45.0;            // m/s
const OUT: f64 = 1300.0;            // metres from the island's middle where it comes into the picture
const ASIDE: f64 = 200.0;           // it passes the middle no farther off than this
const HIGH: f64 = 400.0;            // metres over the sea,
const CLEAR: f64 = 300.0;           // and over the highest ground on its way at least
const GONE: f64 = 100.0;            // seconds until nobody sees it any more
const DOWN: f64 = 75.0;             // seconds from the last who may jump until the circle's clock begins
const BEFORE: f64 = 9.0;           // seconds before the far coast at which everybody is out: the fall carries one on
const BELOW: f64 = 3.0;             // metres under its middle one is out of the door
const CAMERA: f64 = 24.0;           // metres behind it
const MINUTE: f32 = 2200.0;         // turns of its engine in one

// The way of the aeroplane, a function of the time alone. Game units and seconds.
#[derive(Clone, Copy)]
pub struct Line {
    pub from: [f64; 2],
    pub dir: [f64; 2],
    pub z: f64,
    pub opens: f64, // over the coast: from here one may jump,
    pub shuts: f64, // and here whoever is still aboard is put out
}

impl Line {
    // Over the island, whose ground is loaded.
    pub fn over(world: &World, dice: &mut Rng) -> Line {
        let a = dice.next_f32() * TWO_PI;
        let dir = [cos(a) as f64, sin(a) as f64];
        let off = (2.0 * dice.next_f32() as f64 - 1.0) * ASIDE * GU;
        let from = [-dir[0] * OUT * GU - dir[1] * off, -dir[1] * OUT * GU + dir[0] * off];
        let mut line = Line { from: from, dir: dir, z: 0.0, opens: -1.0, shuts: 0.0 };
        let mut top: f64 = 0.0;
        let mut t = 0.0;
        while t * SPEED < 2.0 * OUT {
            let p = line.at(t);
            if island::on_land(&world.seed, p[0], p[1], 0.0) {
                if line.opens < 0.0 {
                    line.opens = t;
                }
                line.shuts = t;
                top = top.max(world.footing(p[0], p[1]));
            }
            t += 0.5;
        }
        line.opens = line.opens.max(0.0);
        line.shuts = (line.shuts - BEFORE).max(line.opens + 5.0);
        line.z = (HIGH * GU).max(top + CLEAR * GU);
        line
    }

    pub fn at(&self, t: f64) -> [f64; 3] {
        let d = SPEED * GU * t;
        [self.from[0] + self.dir[0] * d, self.from[1] + self.dir[1] * d, self.z]
    }

    // m/s east, south and up.
    pub fn speed(&self) -> [f64; 3] {
        [self.dir[0] * SPEED, self.dir[1] * SPEED, 0.0]
    }

    // As a figure faces that looks ahead.
    pub fn yaw(&self) -> f32 {
        atan2(-(self.dir[0] as f32), -(self.dir[1] as f32))
    }

    // Seconds from the beginning until the circle's clock begins.
    pub fn down(&self) -> f64 {
        self.shuts + DOWN
    }

    // When it is beside a place, and how far off that is (game units).
    pub fn beside(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.from[0], y - self.from[1]);
        ((dx * self.dir[0] + dy * self.dir[1]) / (SPEED * GU), (dx * self.dir[1] - dy * self.dir[0]).abs())
    }

    fn told(&self, t: f64) -> Rolling {
        let p = self.at(t);
        Rolling { id: 0, kind: PLANE, looks: [0; 3], x: p[0], y: p[1], z: p[2], angle: atan2(self.dir[1] as f32, self.dir[0] as f32) as f64, pitch: 0.0, roll: 0.0, steer: 0.9, speed: SPEED * GU, slows: false, seats: Vec::new() }
    }
}

// Where a bot is before it is on its feet.
#[derive(Clone, Copy, PartialEq)]
pub enum Air {
    No,
    Aboard { at: f64, to: [f64; 2] }, // it jumps at this second of the round, to land there
    Falls { dive: Dive, to: [f64; 2] },
}

// What a bot's hands do in the air: straight to its place, the canopy opened as late as it still gets there by.
fn hands(d: &Dive, world: &World, to: [f64; 2]) -> Pull {
    let (dx, dy) = (to[0] - d.x, to[1] - d.y);
    let far = (dx * dx + dy * dy).sqrt() / GU;
    let high = d.height(world);
    let mut p = Pull::nothing(atan2(-(dx as f32), -(dy as f32)));
    p.auto = true;
    if d.state == skydive::FALLS {
        p.ahead = if far > 40.0 { 1 } else { 0 };
        p.open = high < 190.0 || far > (high - 120.0) * 1.6;
        return p;
    }
    let off = wrap_angle(p.yaw - d.yaw);
    if far < 35.0 && high > 25.0 {
        p.aside = 1; // round and down
    } else if off.abs() > 0.12 {
        p.aside = if off < 0.0 { 1 } else { -1 };
    }
    if high < 7.0 {
        p.ahead = -1;
        p.aside = 0;
    } else if far < 60.0 && high > 60.0 {
        p.ahead = 1;
    }
    p
}

impl Survival {
    // A step of one that is not down yet.
    pub(crate) fn npc_air(&mut self, world: &World, n: &mut Npc) {
        let round = match &self.round {
            Some(r) => (r.line, r.t),
            None => {
                n.air = Air::No;
                return;
            }
        };
        let mut landed: Option<Landed> = None;
        match n.air {
            Air::No => {}
            Air::Aboard { at, to } => {
                let p = round.0.at(round.1);
                let yaw = round.0.yaw();
                n.put(p, yaw);
                if round.1 >= at {
                    n.air = Air::Falls { dive: Dive::new(p[0], p[1], p[2] - BELOW * GU, round.0.speed(), yaw), to: to };
                }
            }
            Air::Falls { mut dive, to } => {
                n.age += STEP;
                self.npc_needs(n); // (it can be shot on its way down)
                if n.dead {
                    // he hangs in his harness no longer
                    let mut near = Vec::new();
                    dive.z -= 45.0 * GU * STEP;
                    dive.open = 0.0;
                    let floor = skydive::floor(world, dive.x, dive.y, dive.z + 45.0 * GU * STEP, &mut near);
                    if dive.z <= floor.0 {
                        n.air = Air::No;
                        n.put([dive.x, dive.y, floor.0], dive.yaw);
                        return;
                    }
                } else {
                    let p = hands(&dive, world, to);
                    landed = skydive::step(&mut dive, world, &p);
                }
                n.put([dive.x, dive.y, dive.z], dive.yaw);
                n.air = Air::Falls { dive: dive, to: to };
            }
        }
        if let Some(l) = landed {
            n.air = Air::No;
            self.npcs.cloths.push((l, 0.0, (n.id % crate::chute::PAIRS as u32) as u8));
            let (x, y) = off_roofs(world, l.x, l.y);
            if let Some(b) = self.npcs.body.as_mut() {
                b.place(x, y, l.yaw);
                b.ground(world);
                b.speed = 0.0;
                n.feet = b.feet();
                n.before = n.feet;
            }
            n.course = l.yaw;
        }
    }
}

// The nearest place to (x, y) where one stands on the ground out of doors: a bot knows no way down from a roof.
fn off_roofs(world: &World, x: f64, y: f64) -> (f64, f64) {
    let mut near = Vec::new();
    for ring in 0..40 {
        let k = if ring == 0 { 1 } else { 16 };
        for i in 0..k {
            let a = i as f32 / 16.0 * TWO_PI;
            let (mut px, mut py) = (x + cos(a) as f64 * 30.0 * ring as f64, y + sin(a) as f64 * 30.0 * ring as f64);
            let z = world.footing(px, py);
            if world.water_over(px, py) <= 0.0 && !world.inside_building(px, py, z + 10.0, &mut near) && !world.collide_circle(&mut px, &mut py, 12.0, z, &mut near) {
                return (px, py);
            }
        }
    }
    (x, y)
}

impl Game {
    // The player sits in the aeroplane of a round: its line and the round's second.
    pub fn carried(&self) -> Option<(Line, f64)> {
        self.round().filter(|r| r.aboard).map(|r| (r.line, r.t))
    }

    // Neither on foot nor in anything he could get out of.
    pub(crate) fn aloft_or_carried(&self) -> bool {
        self.dive.is_some() || self.carried().is_some()
    }

    // One frame aboard: the mouse looks round, Space or F jumps once the coast is passed, and at the far coast everybody is out.
    // The speed over the ground, game units a second.
    pub(crate) fn carried_frame(&mut self, input: &Input, jumps: bool) -> f32 {
        // (the round's clock moves on only after this, in survival's step, and the aeroplane and who falls round it are drawn by it then: the
        // camera is where it will be, or the aeroplane would shake before it as much as one frame is longer than the next)
        let (line, t) = match self.carried() {
            Some(c) => (c.0, c.1 + (input.dt as f64).max(0.0).min(MAX_DT)),
            None => return 0.0,
        };
        let (dx, dy) = (input.mouse_dx(), input.mouse_dy());
        if dx != 0 || dy != 0 {
            self.boom.look(-(dx as f32) * self.mouse_sens, (dy as f32) * self.mouse_sens);
        }
        let p = line.at(t);
        self.ch.x = p[0];
        self.ch.y = p[1];
        self.ch.z = p[2];
        self.ch.speed = 0.0;
        if t >= line.shuts || jumps && t >= line.opens {
            let yaw = self.boom.yaw;
            let tilt = self.boom.tilt;
            self.start_dive([p[0], p[1], p[2] - BELOW * GU], line.speed(), yaw);
            self.boom.tilt = tilt;
        }
        let (yaw, pitch) = (self.boom.yaw, -self.boom.tilt - 0.25);
        let back = CAMERA * GU * cos(pitch) as f64;
        self.cam.x = p[0] + sin(yaw) as f64 * back;
        self.cam.y = p[1] + cos(yaw) as f64 * back;
        self.cam.alt = p[2] - sin(pitch) as f64 * CAMERA * GU;
        self.cam.yaw = yaw;
        self.cam.pitch = pitch;
        (SPEED * GU) as f32
    }

    // The aeroplane as the renderers draw it, while there is one.
    pub(crate) fn carrier_view(&self, out: &mut Vec<PlaneView>) {
        if let Some((_, _, v)) = self.carrier() {
            out.push(v);
        }
    }

    // The aeroplane of the round: its middle, its speed (renderer's axes, m/s) and its picture.
    fn carrier(&self) -> Option<([f64; 3], fang::math::Vec3, PlaneView)> {
        let r = self.round()?;
        if r.t > GONE {
            return None;
        }
        let told = r.line.told(r.t);
        let origin = flight::origin_at(told.x, told.y).0;
        let turned = (r.t * flightshown::spin(MINUTE, false) as f64) % TWO_PI as f64;
        let plane = flightshown::told_plane(&self.world, &told, origin, turned as f32);
        let at = (told.x, told.y, told.z);
        let (dx, dy, dz) = (at.0 - self.cam.x, at.1 - self.cam.y, at.2 - self.cam.alt);
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 > TOLD_FROM as f64 * TOLD_FROM as f64 {
            return None;
        }
        Some(([at.0, at.1, at.2], plane.vel, flight::picture_of(&plane, at, (self.ox, self.oy), d2, plane.rpm, true, false)))
    }

    // Where it is heard from, and how it moves.
    pub(crate) fn carrier_heard(&self) -> Option<([f64; 3], fang::math::Vec3)> {
        self.carrier().map(|c| (c.0, c.1))
    }

    // The canopies of the bots, in the air and lying, into `b`.
    pub(crate) fn bots_canopies(&self, b: &mut fang::batch::Batch) {
        let s = match &self.survival {
            Some(s) if s.round.is_some() => s,
            _ => return,
        };
        let between = s.npcs.between();
        for n in s.npcs.list.iter() {
            if let Air::Falls { dive, .. } = n.air {
                if dive.open <= 0.0 {
                    continue;
                }
                let (p, q) = (n.before.place(), n.feet.place());
                let at = [p[0] + (q[0] - p[0]) * between, p[1] + (q[1] - p[1]) * between, p[2] + (q[2] - p[2]) * between];
                let (dx, dy) = (at[0] - self.cam.x, at[1] - self.cam.y);
                let far = dx * dx + dy * dy > (80.0 * GU) * (80.0 * GU);
                let c = crate::chute::Canopy { at: at, yaw: dive.yaw, open: dive.open, tip: dive.tip, brakes: dive.brakes, turn: dive.turn, hue: (n.id % crate::chute::PAIRS as u32) as u8, time: self.seconds as f32 + n.id as f32 * 0.7 };
                crate::chute::canopy(&c, self.ox, self.oy, far, b);
            }
        }
        for l in s.npcs.cloths.iter() {
            self.lies(&l.0, l.1, l.2, b);
        }
    }
}
