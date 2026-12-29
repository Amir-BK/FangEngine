// survive_rush - Onslaught's gun and what breaks in it (docs/design/onslaught.md). The horde of that mode is not survival's own (survive_foes.rs) but the cheap one of
// onslaught.rs, so what the player's rounds, bottles and blasts do goes through the marks here: the host (rush.rs) lays out who stands where before the step
// and takes the hits off the list after it. Nothing of this is there in survival itself (`Survival::rush` is None).

use fang::math::atan2;
use survival::blast;
use survival::breaking;
use survival::rush;
use survival::weapon;

use crate::angles::wrap_angle;
use crate::breakwall::WallHit;
use crate::doors::DoorAt;
use crate::obstacle::Obstacle;
use crate::onslaught::{Beat, Mark, Tracer};
use crate::survive::{Aim, EventKind, Survival};
use crate::survive_fire::Bottle;
use crate::survive_harm::{By, Harmed};
use crate::world::World;
use crate::wreck::{made_of, PieceHit};

// A round that met one of them.
#[derive(Clone, Copy)]
pub struct HordeHit {
    pub index: usize,
    pub harm: f64,
    pub push: (f64, f64),
}

// What the host says before a step, and what it reads after it.
pub struct RushGun {
    pub marks: Vec<Mark>,
    pub target: Option<[f64; 3]>, // the chest it fires at by itself
    pub damage: f64,
    pub cooldown: f64,
    pub pierce: u32,
    pub magazine: u16,
    pub reload: f64,
    pub fire_wide: f64, // how wide a bottle's petrol burns
    pub hits: Vec<HordeHit>,
    aims: bool, // it aims by itself in this step
}

impl RushGun {
    pub fn new() -> RushGun {
        RushGun { marks: Vec::new(), target: None, damage: 0.0, cooldown: 1.0, pierce: 1, magazine: 1, reload: 1.0, fire_wide: 0.0, hits: Vec::new(), aims: false }
    }
}

const PUSH: f64 = 120.0; // game units a second that a round gives who it meets
const TALL: f64 = 60.0; // times the scale
const HEAD: f64 = 48.0; // from here up it is the head,
const HEAD_COUNTS: f64 = 1.8;
const DEEP: f64 = 14.0; // how far into what it hits a round is looked for
const ARM: f64 = 30.0; // how far beyond its own width a zombie reaches

// What stands in the way of something.
enum Before {
    Door(DoorAt),
    Piece(PieceHit),
    Wall(WallHit),
    Thing(Obstacle, u8, f64),
}

impl Survival {
    // The aim of this step: with nobody's finger on the button the gun looks after itself. True: it fires.
    pub(crate) fn rush_aim(&mut self, aim: &mut Aim, held: bool) -> bool {
        let r = match self.rush.as_mut() {
            Some(r) => r,
            None => return held,
        };
        r.aims = false;
        let to = match r.target {
            Some(t) if !held => t,
            _ => return held,
        };
        let c = aim.chest;
        let d = [to[0] - c[0], to[1] - c[1], to[2] - c[2]];
        let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if far < 1.0 {
            return held;
        }
        r.aims = true;
        let dir = [d[0] / far, d[1] / far, d[2] / far];
        *aim = Aim { chest: c, dir: dir, eye: c, look: dir, target: to };
        true
    }

    // The way the figure turns to while the gun aims by itself, or a moment after.
    pub fn rush_yaw(&self) -> Option<f32> {
        let r = self.rush.as_ref()?;
        let t = r.target?;
        if !r.aims {
            return None;
        }
        Some(wrap_angle(atan2(-(t[0] - self.player.x) as f32, -(t[1] - self.player.y) as f32)))
    }

    // Seconds between two shots of the gun in the hands.
    pub(crate) fn between_shots(&self, w: u8) -> f64 {
        self.rush.as_ref().map_or(weapon::def(w).cooldown, |r| r.cooldown)
    }

    // Rounds of the kind it takes that are in the bag; in Onslaught they do not run out.
    pub(crate) fn reserve(&self, w: u8) -> u32 {
        if self.rush.is_some() { 999 } else { self.bag.count(weapon::def(w).ammo) }
    }

    // A round of the player's from `from` along `d`, `stop` far at most: it goes through as many as it may, the nearest first. Where it ends.
    pub(crate) fn rush_round(&mut self, world: &mut World, from: [f64; 3], d: [f64; 3], stop: f64, solid: bool, w: u8, muzzle: [f64; 3]) {
        let mut met: Vec<(f64, usize, bool)> = Vec::new(); // how far, which mark, in the head
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1.0e-3);
        let (ux, uy) = (d[0] / flat, d[1] / flat);
        let mut end = stop;
        let (mut harm, mut pierce) = (0.0, 1);
        if let Some(r) = self.rush.as_ref() {
            harm = r.damage;
            pierce = r.pierce;
            for k in 0..r.marks.len() {
                let m = r.marks[k];
                let (x, y) = (m.x - from[0], m.y - from[1]);
                let along = x * ux + y * uy;
                let wide = m.radius + weapon::HIT_SLACK;
                if along < -wide || (x * uy - y * ux).abs() > wide {
                    continue;
                }
                let near = ((along - m.radius * 0.6) / flat).max(0.0);
                if near > stop {
                    continue;
                }
                let h = from[2] + d[2] * (along.max(0.0) / flat) - m.z;
                if h < -4.0 || h > TALL * m.scale + 4.0 {
                    continue;
                }
                met.push((near, k, h > HEAD * m.scale));
            }
        }
        met.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let through = met.len() >= pierce as usize;
        met.truncate(pierce as usize);
        for (near, k, head) in met.iter() {
            let at = [from[0] + d[0] * near, from[1] + d[1] * near, from[2] + d[2] * near];
            self.fight.mark(at, true);
            if let Some(r) = self.rush.as_mut() {
                let index = r.marks[*k].index;
                r.hits.push(HordeHit { index: index, harm: if *head { harm * HEAD_COUNTS } else { harm }, push: (ux * PUSH, uy * PUSH) });
            }
            if through {
                end = *near;
            }
        }
        let at = [from[0] + d[0] * end, from[1] + d[1] * end, from[2] + d[2] * end];
        if !through && solid {
            self.fight.mark(at, false);
            let damage = weapon::def(w).damage * rush::SHOT_WEARS;
            self.rush_breaks(world, at, d, damage);
        }
        self.fight.tracers.push(Tracer { ax: muzzle[0], ay: muzzle[1], az: muzzle[2] as f32, bx: at[0], by: at[1], bz: at[2] as f32, ttl: crate::survive_fight::TRACER_LIFE });
    }

    // What stands first on the line from a to b that can break.
    fn rush_met(&mut self, world: &World, a: [f64; 3], b: [f64; 3], feet: f64) -> Option<Before> {
        let mut near = 2.0;
        let mut best = None;
        if let Some((t, d)) = world.door_met(a, b) {
            near = t;
            best = Some(Before::Door(d));
        }
        if let Some(m) = world.wall_met(a, b, true) {
            if m.t < near {
                near = m.t;
                best = Some(Before::Wall(m));
            }
        }
        if let Some(m) = world.furniture_met(a, b) {
            if m.t < near {
                near = m.t;
                best = Some(Before::Piece(m));
            }
        }
        if let Some((t, o, stuff, size)) = world.thing_met(a, b, feet, &mut self.scratch) {
            if t < near {
                best = Some(Before::Thing(o, stuff, size));
            }
        }
        best
    }

    // `damage` as of rounds, at `at` on the way `d`: whatever stands there takes it, the player's own cars too. True: something was there.
    fn rush_breaks(&mut self, world: &mut World, at: [f64; 3], d: [f64; 3], damage: f64) -> bool {
        let a = [at[0] - d[0] * DEEP, at[1] - d[1] * DEEP, at[2] - d[2] * DEEP];
        let b = [at[0] + d[0] * DEEP, at[1] + d[1] * DEEP, at[2] + d[2] * DEEP];
        let what = match self.rush_met(world, a, b, at[2] - 20.0) {
            Some(w) => w,
            None => return false,
        };
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1.0e-3);
        let way = (d[0] / flat, d[1] / flat);
        let of = |stuff: u8| if blast::strength(stuff) > 0.0 { damage / blast::strength(stuff) } else { 0.0 };
        match what {
            Before::Door(k) => self.harm(world, Harmed::Door(k, way), of(breaking::DOOR), By::Blast),
            Before::Piece(m) => {
                let part = made_of(m.piece.kind).map_or(0.0, |q| of(q.1) / q.2.max(0.2));
                self.harm(world, Harmed::Piece(m, way), part, By::Blast)
            }
            Before::Wall(m) => self.harm(world, Harmed::Wall(m, way), of(m.stuff), By::Blast),
            Before::Thing(o, breaking::CAR, _size) => {
                self.breaking.shot.push((o.x, o.y, damage, true));
                false
            }
            Before::Thing(o, stuff, size) => self.harm(world, Harmed::Things(vec![(o, stuff, size)], way), of(stuff) / size.max(0.2), By::Blast),
        };
        true
    }

    // A zombie of the horde strikes what keeps it from the player. False: nothing there that it could break, and it is to go round.
    pub fn rush_beat(&mut self, world: &mut World, b: &Beat) -> bool {
        let far = b.radius + ARM;
        // straight on, and if there is nothing (it has slid along to a corner) to both sides
        for turn in [(1.0, 0.0), (0.5, 0.87), (0.5, -0.87)].iter() {
            let way = (b.way.0 * turn.0 - b.way.1 * turn.1, b.way.0 * turn.1 + b.way.1 * turn.0);
            let to = [b.at[0] + way.0 * far, b.at[1] + way.1 * far, b.at[2]];
            let feet = b.at[2] - 34.0;
            let kind = b.kind as usize;
            let hit = match self.rush_met(world, b.at, to, feet) {
                Some(Before::Door(d)) => {
                    let _ = self.harm(world, Harmed::Door(d, way), rush::beats(kind, breaking::DOOR), By::Zombie);
                    true
                }
                Some(Before::Wall(m)) => {
                    let _ = self.harm(world, Harmed::Wall(m, way), rush::beats(kind, m.stuff), By::Zombie);
                    true
                }
                Some(Before::Piece(m)) => match made_of(m.piece.kind) {
                    Some((_name, stuff, size)) if rush::beats(kind, stuff) > 0.0 => {
                        let _ = self.harm(world, Harmed::Piece(m, way), rush::beats(kind, stuff) / size.max(0.2), By::Zombie);
                        true
                    }
                    _ => false,
                },
                Some(Before::Thing(o, breaking::CAR, _size)) => {
                    self.breaking.beaten.push((o, if kind == 2 { 0.12 } else { 0.015 }, way));
                    true
                }
                Some(Before::Thing(o, stuff, size)) if rush::beats(kind, stuff) > 0.0 => {
                    let _ = self.harm(world, Harmed::Things(vec![(o, stuff, size)], way), rush::beats(kind, stuff) / size.max(0.2), By::Zombie);
                    true
                }
                _ => false,
            };
            if hit {
                return true;
            }
        }
        false
    }

    // Something leaves the player's hand so that it comes down at `to` after `t` seconds: the velocity for that.
    fn rush_toss(&self, to: [f64; 3], t: f64, gravity: f64) -> ([f64; 3], [f64; 3]) {
        let from = [self.player.x, self.player.y, self.player.z + 52.0];
        (from, [(to[0] - from[0]) / t, (to[1] - from[1]) / t, (to[2] - from[2]) / t + 0.5 * gravity * t])
    }

    pub fn rush_grenade(&mut self, to: [f64; 3], kind: u8) {
        let what = if kind == blast::PIPE_BOMB { survival::item::PIPE_BOMB } else { survival::item::GRENADE };
        let far = ((to[0] - self.player.x).powi(2) + (to[1] - self.player.y).powi(2)).sqrt();
        let t = 0.55 + far / 900.0;
        let (from, v) = self.rush_toss(to, t, blast::GRAVITY);
        self.light(kind, what, from, v, t + 0.15, crate::survive_npcs::PLAYER);
        self.event(EventKind::Throws, from[0], from[1], from[2], what as f64);
    }

    pub fn rush_bottle(&mut self, to: [f64; 3]) {
        let far = ((to[0] - self.player.x).powi(2) + (to[1] - self.player.y).powi(2)).sqrt();
        let (from, v) = self.rush_toss(to, 0.55 + far / 900.0, crate::survive_fire::GRAVITY);
        self.fires.flying.push(Bottle::thrown(from, v));
        self.event(EventKind::Throws, from[0], from[1], from[2], 0.0);
    }
}
