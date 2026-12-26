// survive_hide - B at a wardrobe: into it, and the doors pulled to. Whoever has not seen the player get in loses the trail, comes to
// where it ended and stands about; whoever has seen it drags the player out. It is no place for the night: after a while they smell
// one. The player looks out through the slats (game.rs puts the camera there, the screen draws them). Ours, not ZombieGame's.

use fang::math::{atan2, cos, sin};
use survival::senses::Mind;
use worldgen::furnish::{front_of, REMOVED, WARDROBE};

use crate::character::Character;
use crate::housewalk;
use crate::survive::{EventKind, Survival};
use crate::shelves::score_of;
use crate::world::World;

const REACH: f64 = 80.0; // game units from the middle of the wardrobe
const EYES: f64 = 46.0; // the height one looks out at,
const OUT: f64 = 16.0; // and how far before the middle
const TURN: f32 = 0.75; // so far one can look to either side
const SMELT_AFTER: f64 = 45.0; // seconds in it after which
const SMELT: f64 = 260.0; // one this near finds the player
const SEEN_FROM: f64 = 700.0; // one that chases the player and is this near has seen where they went
const PASSES: [(f64, f64); 9] = [(2.6, -230.0), (3.5, -165.0), (4.5, -100.0), (5.6, -40.0), (8.6, 15.0), (12.5, 70.0), (13.4, 130.0), (14.2, 200.0), (24.0, -60.0)]; // seconds in it when
// somebody treads behind the wall, and how far along it: past the wardrobe, where he stands a while
const PASSES_BEHIND: f64 = 60.0;
const PASSES_NEAR: f64 = 1100.0; // if there is anybody this near
const LOST: f64 = 6.0; // seconds the others go on looking

// The wardrobe one stands before, or is in.
#[derive(Clone, Copy)]
pub struct Hide {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,          // out of it
    pub from: (f64, f64),  // where the player stood
    pub seconds: f64,      // in it
    pub found: bool,       // somebody knows
}

impl Hide {
    // Where the camera is, and which way it may look.
    pub fn eye(&self, yaw: f32) -> (f64, f64, f64, f32) {
        let mut off = yaw - self.yaw;
        while off > fang::math::PI {
            off -= fang::math::TWO_PI;
        }
        while off < -fang::math::PI {
            off += fang::math::TWO_PI;
        }
        (self.x - (sin(self.yaw) as f64) * OUT, self.y - (cos(self.yaw) as f64) * OUT, self.z + EYES, self.yaw + off.max(-TURN).min(TURN))
    }
}

impl Survival {
    // The wardrobe before the player, if B has nothing better to do.
    fn wardrobe(&self, world: &World) -> Option<Hide> {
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
                    let at = match housewalk::find_plan(&world.plans, &h.spec) {
                        Some(p) if world.plans[p].ready() => p,
                        _ => continue,
                    };
                    for p in world.plans[at].pieces.iter() {
                        if p.kind != WARDROBE || p.state == REMOVED || p.floor >= h.storeys || (h.floor_z(p.floor) - pz).abs() > 30.0 {
                            continue;
                        }
                        let (x, y) = housewalk::to_world(&h.spec, h.a0 + p.x, h.f0 + p.y);
                        let front = front_of(p.turn);
                        let (fx, fy) = housewalk::to_world(&h.spec, h.a0 + p.x + front.0, h.f0 + p.y + front.1);
                        let (ux, uy) = (fx - x, fy - y);
                        let (wx, wy) = (x - px, y - py);
                        let d = (wx * wx + wy * wy).sqrt();
                        // only from before it
                        if d > REACH || d < 1.0 || -(wx * ux + wy * uy) < d * 0.5 {
                            continue;
                        }
                        if let Some(s) = score_of(d, self.facing(wx, wy, d)) {
                            if s < near {
                                near = s;
                                best = Some(Hide { x: x, y: y, z: h.floor_z(p.floor), yaw: atan2(-ux as f32, -uy as f32), from: (px, py), seconds: 0.0, found: false });
                            }
                        }
                    }
                }
            }
        }
        best
    }

    // Before the zombies think: getting in and out, and the figure in its place.
    pub fn hide_step(&mut self, world: &World, ch: &mut Character, pressed: bool, away: bool, dt: f64) {
        self.hide_at = None;
        if let Some(mut h) = self.hide {
            let was = h.seconds;
            h.seconds += dt;
            if pressed || away {
                self.hide = Some(h);
                self.leave_wardrobe(ch);
                return;
            }
            let mut smelt = false;
            let mut about = false;
            for z in self.foes.list.iter() {
                let d = ((z.x - h.x) * (z.x - h.x) + (z.y - h.y) * (z.y - h.y)).sqrt();
                about = about || (z.alive() && d < PASSES_NEAR);
                smelt = smelt || (z.alive() && z.knock <= 0.0 && d < SMELT && (z.z - h.z).abs() < 40.0);
            }
            for n in 0..PASSES.len() {
                let (when, along) = PASSES[n];
                if about && !h.found && was < when && h.seconds >= when {
                    let (bx, by) = (sin(h.yaw) as f64, cos(h.yaw) as f64); // to the wall behind it
                    self.event(EventKind::Creak, h.x + bx * PASSES_BEHIND + by * along, h.y + by * PASSES_BEHIND - bx * along, h.z, 0.0);
                }
            }
            if h.seconds > SMELT_AFTER && smelt && !h.found {
                h.found = true;
                self.event(EventKind::Smelt, h.x, h.y, h.z, 0.0);
            }
            ch.x = h.x;
            ch.y = h.y;
            ch.z = h.z;
            ch.speed = 0.0;
            self.player.x = h.x;
            self.player.y = h.y;
            self.player.z = h.z;
            self.hide = Some(h);
            return;
        }
        if self.ui_open() || self.loot.search.is_some() || self.barring.is_some() || self.slip.is_some() || self.bar_prompt() {
            return;
        }
        self.hide_at = self.wardrobe(world);
        if !pressed {
            return;
        }
        let mut h = match self.hide_at {
            Some(h) => h,
            None => return,
        };
        for z in self.foes.list.iter_mut() {
            let d = ((z.x - h.x) * (z.x - h.x) + (z.y - h.y) * (z.y - h.y)).sqrt();
            if !z.alive() || z.after != 0 {
                continue;
            }
            if z.mind == Mind::Chase && z.sees && d < SEEN_FROM {
                h.found = true;
            } else if z.mind == Mind::Chase || z.mind == Mind::Hunt {
                // it comes to where the trail ends
                z.mind = Mind::Hunt;
                z.hunt = z.hunt.min(LOST);
                z.goal_x = h.from.0;
                z.goal_y = h.from.1;
            }
        }
        self.hide_at = None;
        self.torch = false;
        self.hide = Some(h);
        self.event(EventKind::Hides, h.x, h.y, h.z, 1.0);
    }

    // After the zombies: a blow is a hand that has the player by the collar.
    pub fn hide_dragged(&mut self, ch: &mut Character) {
        let h = match self.hide {
            Some(h) => h,
            None => return,
        };
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != self.player.x || e.y != self.player.y));
        if struck && h.found {
            self.leave_wardrobe(ch);
            self.event(EventKind::Dragged, h.x, h.y, h.z, 0.0);
        }
    }

    fn leave_wardrobe(&mut self, ch: &mut Character) {
        if let Some(h) = self.hide {
            ch.x = h.from.0;
            ch.y = h.from.1;
            ch.yaw = h.yaw;
            self.player.x = ch.x;
            self.player.y = ch.y;
            self.guide_from = (ch.x, ch.y);
            self.hide = None;
            self.event(EventKind::Hides, h.x, h.y, h.z, 0.0);
        }
    }

    // In a wardrobe, or on the way out of a window: nothing else can be got into.
    pub fn tucked(&self) -> bool {
        self.hide.is_some() || self.leap.is_some()
    }

    // The player has been put somewhere else.
    pub fn moved_away(&mut self) {
        self.hide = None;
        self.leap = None;
        self.hid = false;
    }

    // Does nobody know where the player is?
    pub fn unseen(&self) -> bool {
        self.npcs.ghost || self.hide.map(|h| !h.found).unwrap_or(false)
    }
}
