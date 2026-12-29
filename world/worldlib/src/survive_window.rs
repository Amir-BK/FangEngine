// survive_window - E held at a window: out through it. The way out of a house whose doors are lost: whoever is inside has to go round by a
// door. From upstairs it costs health, and the glass is heard down the street. Nobody gets through the bars before the windows of a
// police station's ground floor. Ours, not ZombieGame's.

use survival::breaking;
use worldgen::civic;

use fang::math::{cos, sin};

use crate::character::Character;
use crate::doorways::AHEAD;
use crate::housewalk;
use crate::survive::{EventKind, Survival};
use crate::shelves::score_of;
use crate::world::World;

const REACH: f64 = 62.0; // game units from the pane
const SIDE: f64 = 14.0; // so far beside the frame one still gets hold of it
const LANDS: [f64; 4] = [52.0, 70.0, 95.0, 125.0]; // before the wall, the first that is free
const TAKES: f64 = 0.62; // seconds
const HOLD: f64 = 0.5; // seconds E is held first: let go of sooner, it does what E does there anyway
const HOP: f64 = 16.0; // over the sill
const FALL_FREE: f64 = 70.0; // a drop that does no harm
const FALL_COSTS: f64 = 0.12; // health a unit beyond it
const FALL_LEAVES: f64 = 4.0; // it kills nobody
const HEARD: f64 = 620.0;
const BODY: f64 = 14.0;

// A window one stands at, and where one comes down.
#[derive(Clone, Copy)]
pub struct Leap {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub t: f64, // seconds of the jump
}

impl Leap {
    pub fn high(&self) -> f64 {
        self.from[2] - self.to[2]
    }
}

impl Survival {
    // The window before the player.
    fn window_ahead(&mut self, world: &World) -> Option<Leap> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        if !self.player.indoors {
            return None;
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
                                    best = Some(Leap { from: [px, py, pz], to: [x, y, z], t: 0.0 });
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
        self.leap_hold = None;
        self.leap = Some(l);
        self.sneaking = false;
        self.sights.up = false;
        ch.begin_window_vault(l.from, l.to);
        self.foes.noise(l.from[0], l.from[1], l.from[2], HEARD);
        self.event(EventKind::Smash, l.from[0], l.from[1], l.from[2], breaking::PLANKS as f64);
    }

    // Before the zombies think: the prompt, the jump and the landing.
    // At a window E waits: whether it is a tap, which opens, takes or searches what else is there, or is held is not known before.
    pub fn window_step(&mut self, world: &World, ch: &mut Character, pressed: bool, held: bool, dt: f64) {
        self.leap_at = None;
        let hold = self.leap_hold;
        self.leap_hold = None;
        if let Some(mut l) = self.leap {
            l.t += dt;
            let p = (l.t / TAKES).min(1.0);
            ch.x = l.from[0] + (l.to[0] - l.from[0]) * p;
            ch.y = l.from[1] + (l.to[1] - l.from[1]) * p;
            // over the sill first, then down
            let down = ((p - 0.45) / 0.55).max(0.0);
            ch.z = l.from[2] - l.high() * down * down + HOP * 4.0 * p * (1.0 - p);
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
        // (E held puts a filled blueprint in reach together: survive_craft.rs)
        self.leap_at = if self.craft_ready() { None } else { self.window_ahead(world) };
        let hold = if pressed && self.leap_at.is_some() { Some(0.0) } else { hold };
        let done = match hold {
            Some(h) => h + dt,
            None => return,
        };
        if !held || self.leap_at.is_none() {
            self.use_late = true;
        } else if done < HOLD {
            self.leap_hold = Some(done);
        } else if let Some(l) = self.leap_at {
            self.launch_window_leap(ch, l);
        }
    }

    // How long E has been held at a window, 0 to 1.
    pub fn leap_progress(&self) -> Option<f64> {
        match self.leap_hold {
            Some(h) => Some((h / HOLD).min(1.0)),
            None => None,
        }
    }
}
