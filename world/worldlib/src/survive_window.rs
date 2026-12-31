// survive_window - the jump key at a window: out through it, or in (E is for boards and all else there). The way out of a house whose doors are lost: whoever is inside has to go round by a
// door. From upstairs it costs health, and the glass is heard down the street. Nobody gets through the bars before the windows of a
// police station's ground floor. A window wall the player built (survive_raise.rs) is climbed through both ways, while nothing is nailed on
// it: it has no glass, so that is quiet. Ours, not ZombieGame's.

use survival::breaking;
use survival::framing;
use worldgen::civic;

use fang::math::{cos, sin};

use crate::character::Character;
use crate::doorways::AHEAD;
use crate::housewalk;
use crate::survive::{EventKind, Survival};
use crate::shelves::score_of;
use crate::survive_sill::{fits, REACH_UP};
use crate::world::World;

const REACH: f64 = 62.0; // game units from the pane
const SIDE: f64 = 14.0; // so far beside the frame one still gets hold of it
const LANDS: [f64; 4] = [52.0, 70.0, 95.0, 125.0]; // before the wall, the first that is free
const TAKES: f64 = 0.62; // seconds
const HOP: f64 = 16.0; // over the sill
const FALL_FREE: f64 = 70.0; // a drop that does no harm
const FALL_COSTS: f64 = 0.12; // health a unit beyond it
const FALL_LEAVES: f64 = 4.0; // it kills nobody
const HEARD: f64 = 620.0;
const BODY: f64 = 14.0;

// The same at a window wall of the player's own.
const OWN_REACH: f64 = 48.0;
const OWN_LANDS: [f64; 4] = [26.0, 34.0, 44.0, 56.0];
const OWN_HIGH: f64 = 72.0; // the sill is no higher than this over the feet
const OWN_IN: f64 = 1.0; // seconds, when one has to climb up to it
const OWN_HEARD: f64 = 220.0; // as over a fence
// In at a window of any other house.
const IN_LANDS: [f64; 3] = [16.0, 24.0, 34.0]; // behind the wall
const OVER_SILL: f64 = 14.0; // so far over the sill nothing may be in the way: a chest of drawers one goes over, a wardrobe not
const OVER: f64 = 8.0; // so far under the sill are the feet as one goes over it, legs drawn up

// A window one stands at, and where one comes down.
#[derive(Clone, Copy)]
pub struct Leap {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub t: f64, // seconds of the jump
    pub sill: Option<[f64; 3]>, // the middle of its sill, where one climbs up to it or the player built it
    pub glass: bool, // it is heard down the street
    pub into: bool, // from the open into a house
}

impl Leap {
    pub fn high(&self) -> f64 {
        self.from[2] - self.to[2]
    }

    fn takes(&self) -> f64 {
        if self.sill.is_some() && self.high() < -1.0 { OWN_IN } else { TAKES }
    }

    // How high the feet are at `p` of the way.
    fn foot(&self, p: f64) -> f64 {
        match self.sill {
            Some(s) => {
                // up to the sill, and down from it
                let top = (s[2] - OVER).max(self.from[2]).max(self.to[2]);
                if p < 0.5 {
                    let u = 1.0 - p * 2.0;
                    top - (top - self.from[2]) * u * u
                } else {
                    let u = p * 2.0 - 1.0;
                    top - (top - self.to[2]) * u * u
                }
            }
            None => {
                // over the sill first, then down
                let down = ((p - 0.45) / 0.55).max(0.0);
                self.from[2] - self.high() * down * down + HOP * 4.0 * p * (1.0 - p)
            }
        }
    }
}

impl Survival {
    // The open window wall before the player that they built themselves, from whichever side.
    fn own_window(&mut self, world: &World) -> Option<Leap> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        if !world.blocks.framed || self.player.swimming {
            return None;
        }
        let mut near = 1.0e12;
        let mut best = None;
        for i in world.blocks.pick(px - OWN_REACH, px + OWN_REACH, py - OWN_REACH, py + OWN_REACH) {
            let b = world.blocks.list[i];
            // (one board is enough to shut it)
            if !b.framed() || framing::kind_of(b.kind) != framing::WINDOW || framing::stage_of(b.kind) != 1 {
                continue;
            }
            let (u, v) = b.local(px, py);
            let sill = b.z + framing::SILL;
            if u.abs() > framing::WINDOW_HALF + SIDE || v.abs() > OWN_REACH || sill - pz > OWN_HIGH || pz > sill {
                continue;
            }
            let side = if v > 0.0 { -1.0 } else { 1.0 };
            let (gx, gy) = b.world(u.max(-framing::WINDOW_HALF).min(framing::WINDOW_HALF), side * framing::THIN);
            let (gx, gy) = (gx - px, gy - py);
            if -((sin(self.gaze) as f64) * gx + (cos(self.gaze) as f64) * gy) < AHEAD * (gx * gx + gy * gy).sqrt() {
                continue;
            }
            for n in 0..OWN_LANDS.len() {
                // through the middle of it: the shoulders are as wide as the hole
                let (x, y) = b.world(0.0, side * OWN_LANDS[n]);
                let z = world.house_surface(x, y, b.z).unwrap_or(world.footing(x, y));
                let (mut cx, mut cy) = (x, y);
                if world.collide_circle(&mut cx, &mut cy, BODY, z, &mut self.scratch) {
                    continue;
                }
                let (wx, wy) = (x - px, y - py);
                let far = (wx * wx + wy * wy).sqrt().max(1.0);
                if let Some(s) = score_of(v.abs(), self.facing(wx, wy, far)) {
                    if s < near {
                        near = s;
                        let into = !self.player.indoors && world.indoors(x, y, z + 30.0);
                        best = Some(Leap { from: [px, py, pz], to: [x, y, z], t: 0.0, sill: Some([b.x, b.y, sill]), glass: false, into: into });
                    }
                }
                break;
            }
        }
        best
    }

    // The window on the ground floor before the player who stands outside: the same that the dead get in by (survive_sill.rs).
    fn window_in(&mut self, world: &World) -> Option<Leap> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        if self.player.swimming {
            return None;
        }
        let ccx = (px / 1000.0).floor() as i32;
        let ccy = (py / 1000.0).floor() as i32;
        let mut near = 1.0e12;
        let mut best = None;
        for k in 0..9 {
            let slot = match world.get(ccx + k % 3 - 1, ccy + k / 3 - 1) {
                Some(i) => i,
                None => continue,
            };
            for h in world.slots[slot].open.iter() {
                if (h.cx - px).abs() > h.reach + OWN_REACH || (h.cy - py).abs() > h.reach + OWN_REACH {
                    continue;
                }
                let (a, f) = housewalk::to_local(&h.spec, px, py);
                let floor = h.floor_z(0);
                for c in h.cuts.iter() {
                    if !fits(h, c) || c.z0 - pz > REACH_UP || pz > c.z0 {
                        continue;
                    }
                    let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                    let forth = if c.side == 0 || c.side == 2 { 1.0 } else { -1.0 };
                    let (face, back) = if forth > 0.0 { (c.t0, c.t1) } else { (c.t1, c.t0) };
                    let d = (face - v) * forth;
                    if u < c.lo - SIDE || u > c.hi + SIDE || d < 0.0 || d > OWN_REACH || world.boarded(&h.spec, c) {
                        continue;
                    }
                    let at = |u: f64, v: f64| if c.along_i { housewalk::to_world(&h.spec, u, v) } else { housewalk::to_world(&h.spec, v, u) };
                    let glass = at(u.max(c.lo).min(c.hi), face);
                    let (gx, gy) = (glass.0 - px, glass.1 - py);
                    if -((sin(self.gaze) as f64) * gx + (cos(self.gaze) as f64) * gy) < AHEAD * (gx * gx + gy * gy).sqrt() {
                        continue;
                    }
                    let half = BODY.min((c.hi - c.lo) * 0.5);
                    let mid = u.max(c.lo + half).min(c.hi - half);
                    let lip = at(mid, face);
                    let eye = c.z0 + OVER_SILL;
                    for n in 0..IN_LANDS.len() {
                        let (x, y) = at(mid, back + forth * IN_LANDS[n]);
                        let (mut cx, mut cy) = (x, y);
                        let stands = world.house_surface(x, y, floor).map_or(false, |z| (z - floor).abs() < 2.0);
                        if !stands || !world.indoors(x, y, floor + 30.0) || world.collide_circle(&mut cx, &mut cy, BODY, floor, &mut self.scratch) {
                            continue;
                        }
                        // (to the glass from where one stands, and on from there)
                        if world.sight_blocked([px, py, eye], [lip.0, lip.1, eye], &mut self.scratch).is_some() || world.sight_blocked([lip.0, lip.1, eye], [x, y, eye], &mut self.scratch).is_some() {
                            continue;
                        }
                        let (wx, wy) = (x - px, y - py);
                        let far = (wx * wx + wy * wy).sqrt().max(1.0);
                        if let Some(s) = score_of(d, self.facing(wx, wy, far)) {
                            if s < near {
                                near = s;
                                best = Some(Leap { from: [px, py, pz], to: [x, y, floor], t: 0.0, sill: Some([lip.0, lip.1, c.z0]), glass: true, into: true });
                            }
                        }
                        break;
                    }
                }
            }
        }
        best
    }

    // The window before the player.
    fn window_ahead(&mut self, world: &World) -> Option<Leap> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        if let Some(l) = self.own_window(world) {
            return Some(l);
        }
        if !self.player.indoors {
            return self.window_in(world);
        }
        let ccx = (px / 1000.0).floor() as i32;
        let ccy = (py / 1000.0).floor() as i32;
        let mut near = 1.0e12;
        let mut best = None;
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match world.get(ccx + dx, ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                for h in world.slots[slot].open.iter() {
                    if (h.cx - px).abs() > h.reach || (h.cy - py).abs() > h.reach {
                        continue;
                    }
                    let (a, f) = housewalk::to_local(&h.spec, px, py);
                    if !h.inside_footprint(a, f) {
                        continue;
                    }
                    for c in h.cuts.iter() {
                        if c.door || c.side < 0 || (h.floor_z(c.floor) - pz).abs() > 30.0 || (c.floor == 0 && h.spec.civic == civic::POLICE) {
                            continue;
                        }
                        let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                        if u < c.lo - SIDE || u > c.hi + SIDE || world.boarded(&h.spec, c) {
                            continue;
                        }
                        // out of the house is towards the low end for the sides 0 and 2
                        let out = if c.side == 0 || c.side == 2 { -1.0 } else { 1.0 };
                        let face = if out < 0.0 { c.t0 } else { c.t1 };
                        let d = (face - v) * out;
                        if d < 0.0 || d > REACH {
                            continue;
                        }
                        // the glass itself has to be ahead, not a wall beside it: nobody jumps out who turned to do something else
                        let glass = u.max(c.lo).min(c.hi);
                        let (ga, gf) = if c.along_i { (glass, face + out * 4.0) } else { (face + out * 4.0, glass) };
                        let (gx, gy) = housewalk::to_world(&h.spec, ga, gf);
                        let (gx, gy) = (gx - px, gy - py);
                        if -((sin(self.gaze) as f64) * gx + (cos(self.gaze) as f64) * gy) < AHEAD * (gx * gx + gy * gy).sqrt() {
                            continue;
                        }
                        let mid = u.max(c.lo + BODY).min((c.hi - BODY).max(c.lo + BODY));
                        for n in 0..LANDS.len() {
                            let w = face + out * LANDS[n];
                            let (la, lf) = if c.along_i { (mid, w) } else { (w, mid) };
                            let (x, y) = housewalk::to_world(&h.spec, la, lf);
                            let z = world.footing(x, y);
                            let (mut cx, mut cy) = (x, y);
                            if world.indoors(x, y, z + 30.0) || world.collide_circle(&mut cx, &mut cy, BODY, z, &mut self.scratch) {
                                continue;
                            }
                            let (wx, wy) = (x - px, y - py);
                            let far = (wx * wx + wy * wy).sqrt().max(1.0);
                            if let Some(s) = score_of(d, self.facing(wx, wy, far)) {
                                if s < near {
                                    near = s;
                                    best = Some(Leap { from: [px, py, pz], to: [x, y, z], t: 0.0, sill: None, glass: true, into: false });
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
        best
    }

    pub(crate) fn launch_window_leap(&mut self, ch: &mut Character, l: Leap) {
        self.leap_at = None;
        self.leap = Some(l);
        self.sneaking = false;
        self.sights.up = false;
        ch.begin_window_vault(l.from, l.to, l.sill);
        if !l.glass {
            self.foes.noise(l.from[0], l.from[1], l.from[2], OWN_HEARD);
            return;
        }
        self.foes.noise(l.from[0], l.from[1], l.from[2], HEARD);
    }

    // Before the zombies think: the window ahead, for the prompt and the jump key (game.rs), and the jump and the landing.
    pub fn window_step(&mut self, world: &World, ch: &mut Character, dt: f64) {
        self.leap_at = None;
        if let Some(mut l) = self.leap {
            if l.glass && l.t == 0.0 {
                // (here and not where it begins: a step first forgets the events there were)
                self.event(EventKind::Smash, l.from[0], l.from[1], l.from[2], breaking::PLANKS as f64);
            }
            l.t += dt;
            let p = (l.t / l.takes()).min(1.0);
            ch.x = l.from[0] + (l.to[0] - l.from[0]) * p;
            ch.y = l.from[1] + (l.to[1] - l.from[1]) * p;
            ch.z = l.foot(p);
            self.player.x = ch.x;
            self.player.y = ch.y;
            self.player.z = ch.z;
            ch.sync_window_vault(p as f32);
            self.leap = Some(l);
            if p >= 1.0 {
                ch.z = l.to[2];
                self.player.z = ch.z;
                self.guide_from = (ch.x, ch.y);
                self.leap = None;
                let harm = ((l.high() - FALL_FREE).max(0.0) * FALL_COSTS).min((self.needs.health - FALL_LEAVES).max(0.0));
                if harm > 0.0 {
                    self.needs.health -= harm;
                    self.event(EventKind::Hurt, ch.x, ch.y, ch.z, harm);
                }
                ch.finish_window_vault(if harm > 0.0 { 1.0 } else { 0.68 });
                self.event(EventKind::Lands, ch.x, ch.y, ch.z, harm);
            }
            return;
        }
        if self.hid || self.ui_open() || self.loot.search.is_some() || self.barring.is_some() || self.slip.is_some() {
            return;
        }
        self.leap_at = self.window_ahead(world);
    }
}
